use crate::harness::App;
use choscorui_luau::{Fault, Kind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[test]
fn waiting_tasks_interleave_without_blocking_poll() {
    let app = App::new();
    let started = Instant::now();
    let task = app.start(
        r#"
        local task = require("@choscorui/task")
        local log = {}
        local slow = task.spawn(function()
            repeat
                task.sleep(0.001)
            until log[1] == "fast"
            table.insert(log, "slow")
        end)
        local fast = task.spawn(function()
            task.sleep(0.01)
            table.insert(log, "fast")
        end)
        slow:await()
        fast:await()
        return table.concat(log, " ")
        "#,
    );
    app.runtime.poll();
    assert!(started.elapsed() < Duration::from_millis(150));
    assert_eq!(app.finish::<String>(&task).unwrap(), "fast slow");
}

#[test]
fn a_call_can_wait_inside_pcall_and_a_nested_coroutine() {
    let app = App::new();
    let (ok, steps): (bool, String) = app
        .run(
            r#"
            local task = require("@choscorui/task")
            local steps = {}
            local ok = pcall(function()
                task.sleep(0.001)
                table.insert(steps, "protected")
            end)
            local nested = coroutine.create(function()
                task.sleep(0.001)
                table.insert(steps, "nested")
            end)
            coroutine.resume(nested)
            while #steps < 2 do
                task.sleep(0.001)
            end
            return ok, table.concat(steps, " ")
            "#,
        )
        .unwrap();
    assert!(ok);
    assert_eq!(steps, "protected nested");
}

#[test]
fn cancelling_a_task_stops_everything_it_started_and_runs_cleanup() {
    let app = App::new();
    let task = app.start(
        r#"
        local task = require("@choscorui/task")
        local errors = require("@choscorui/errors")
        cleaned = {}
        waiting = 0
        local function worker(name)
            return function()
                waiting += 1
                local ok, problem = pcall(task.sleep, 60)
                table.insert(cleaned, `{name} {errors.from(problem).kind}`)
                task.sleep(60)
                table.insert(cleaned, "unreachable")
            end
        end
        task.spawn(function()
            task.spawn(worker("grandchild"))
        end)
        task.spawn(worker("child"))
        worker("parent")()
        "#,
    );
    while app
        .runtime
        .lua()
        .globals()
        .get::<i64>("waiting")
        .unwrap_or(0)
        < 3
    {
        app.wait();
    }
    task.cancel();
    let failure = app.finish::<()>(&task).unwrap_err();
    assert_eq!(failure.kind, Kind::Cancelled);
    let cleaned: Vec<String> = app.runtime.lua().globals().get("cleaned").unwrap();
    assert_eq!(cleaned.len(), 3, "{cleaned:?}");
    for name in ["parent", "child", "grandchild"] {
        assert!(
            cleaned.contains(&format!("{name} cancelled")),
            "{cleaned:?}"
        );
    }
    assert!(app.reported.borrow().is_empty());
}

#[test]
fn a_cancelled_task_that_never_started_does_not_run() {
    let app = App::new();
    let task = app.start("ran = true");
    task.cancel();
    assert_eq!(app.finish::<()>(&task).unwrap_err().kind, Kind::Cancelled);
    assert!(!app.runtime.lua().globals().get::<bool>("ran").unwrap());
}

struct Dropped(Arc<AtomicBool>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn cancelling_a_task_drops_its_background_work() {
    let app = App::new();
    let dropped = Arc::new(AtomicBool::new(false));
    let flag = dropped.clone();
    let wait = app
        .runtime
        .waitable("test.wait", move |_, ()| {
            let guard = Dropped(flag.clone());
            Ok(async move {
                std::future::pending::<()>().await;
                drop(guard);
                Ok(())
            })
        })
        .unwrap();
    let task = app.runtime.spawn(&wait, ()).unwrap();
    app.runtime.poll();
    task.cancel();
    assert_eq!(app.finish::<()>(&task).unwrap_err().kind, Kind::Cancelled);
    let started = Instant::now();
    while !dropped.load(Ordering::SeqCst) {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::yield_now();
    }
}

#[test]
fn a_result_that_arrives_after_cancellation_is_ignored() {
    let app = App::new();
    let (send, receive) = tokio::sync::oneshot::channel::<()>();
    let receive = std::cell::Cell::new(Some(receive));
    let wait = app
        .runtime
        .waitable("test.wait", move |_, ()| {
            let receive = receive.take().ok_or(Fault::new(Kind::Invalid, "used"))?;
            Ok(async move {
                let _ = receive.await;
                Ok("late")
            })
        })
        .unwrap();
    let task = app.runtime.spawn(&wait, ()).unwrap();
    app.runtime.poll();
    send.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    task.cancel();
    assert_eq!(app.finish::<()>(&task).unwrap_err().kind, Kind::Cancelled);
    app.runtime.poll();
    assert!(app.reported.borrow().is_empty());
}

#[test]
fn all_keeps_the_order_and_stops_the_rest_after_a_failure() {
    let app = App::new();
    let (ordered, kind, stopped): (String, String, String) = app
        .run(
            r#"
            local task = require("@choscorui/task")
            local errors = require("@choscorui/errors")
            local function after(seconds, value)
                return function()
                    task.sleep(seconds)
                    return value
                end
            end
            local ordered = task.all({ after(0.03, "a"), after(0.01, "b"), after(0.02, "c") })
            local stopped
            local ok, problem = pcall(task.all, {
                function()
                    local _, reason = pcall(task.sleep, 60)
                    stopped = errors.from(reason).kind
                end,
                function()
                    error(errors.new("network", "down"))
                end,
            })
            return table.concat(ordered), errors.from(problem).kind, stopped
            "#,
        )
        .unwrap();
    assert_eq!(
        (ordered.as_str(), kind.as_str(), stopped.as_str()),
        ("abc", "network", "cancelled")
    );
    assert!(app.reported.borrow().is_empty());
}

#[test]
fn timeout_returns_the_value_or_throws_and_stops_the_work() {
    let app = App::new();
    let (value, kind, stopped): (i64, String, String) = app
        .run(
            r#"
            local task = require("@choscorui/task")
            local errors = require("@choscorui/errors")
            local value = task.timeout(10, function() return 7 end)
            local stopped
            local _, problem = pcall(task.timeout, 0.01, function()
                local _, reason = pcall(task.sleep, 60)
                stopped = errors.from(reason).kind
            end)
            return value, errors.from(problem).kind, stopped
            "#,
        )
        .unwrap();
    assert_eq!(
        (value, kind.as_str(), stopped.as_str()),
        (7, "timeout", "cancelled")
    );
}

#[test]
fn a_cycle_of_waiting_tasks_is_an_error() {
    let app = App::new();
    let kind: String = app
        .run(
            r#"
            local task = require("@choscorui/task")
            local errors = require("@choscorui/errors")
            local outer
            outer = task.spawn(function()
                return task.spawn(function()
                    local _, problem = pcall(outer.await, outer)
                    return errors.from(problem).kind
                end):await()
            end)
            return outer:await()
            "#,
        )
        .unwrap();
    assert_eq!(kind, "invalid");
}

#[test]
fn waiting_outside_a_task_is_an_error_instead_of_a_hang() {
    let app = App::new();
    let body = app.function(r#"require("@choscorui/task").sleep(1)"#);
    let failure = app.runtime.call::<()>(&body, ()).unwrap_err();
    assert_eq!(failure.kind, Kind::Invalid);
    assert_eq!(
        (failure.file.as_deref(), failure.line),
        (Some("test.luau"), Some(1))
    );
}

#[test]
fn a_raw_yield_that_nothing_resumes_fails_the_task() {
    let app = App::new();
    let failure = app.run::<()>("coroutine.yield()").unwrap_err();
    assert_eq!(failure.kind, Kind::Invalid);
}

#[test]
fn an_error_during_cleanup_is_reported() {
    let app = App::new();
    let task = app.start(
        r#"
        pcall(require("@choscorui/task").sleep, 60)
        error("cleanup failed")
        "#,
    );
    app.runtime.poll();
    task.cancel();
    assert_eq!(app.finish::<()>(&task).unwrap_err().kind, Kind::Runtime);
    assert_eq!(app.reported.borrow().len(), 1);
}

#[test]
fn dropping_the_runtime_does_not_wait_for_background_work() {
    let app = App::new();
    let _task = app.start(r#"require("@choscorui/task").sleep(3600)"#);
    app.runtime.poll();
    let started = Instant::now();
    drop(app);
    assert!(started.elapsed() < Duration::from_secs(5));
}
