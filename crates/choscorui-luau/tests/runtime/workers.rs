use crate::harness::{App, Folder};
use choscorui_luau::{Kind, Permissions, Runtime};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const WORKERS: &[(&str, &str)] = &[
    ("echo.luau", "return function(input) return input end"),
    (
        "spin.luau",
        "return function() while true do pcall(function() while true do end end) end end",
    ),
    (
        "sum.luau",
        r#"
        local worker = require("@choscorui/worker")
        return function(start)
            local total = start
            while true do
                local value = worker.parent:receive()
                if value == nil then
                    return total
                end
                total += value
                worker.parent:send({ total = total })
            end
        end
        "#,
    ),
    (
        "fail.luau",
        r#"
        local errors = require("@choscorui/errors")
        return function()
            error(errors.new("notFound", "nothing here"), 0)
        end
        "#,
    ),
    (
        "busy.luau",
        "return function(seconds) local stop = os.clock() + seconds while os.clock() < stop do end return 'done' end",
    ),
    (
        "read.luau",
        r#"
        local fs = require("@choscorui/fs")
        local log = require("@choscorui/log")
        return function(path)
            log.info("reading")
            return fs.readText(path)
        end
        "#,
    ),
    ("value.luau", "return 7"),
];

const LIBRARIES: &str = r#"
local json = require("@choscorui/json")
local task = require("@choscorui/task")
local worker = require("@choscorui/worker")
"#;

fn app(folder: &Folder) -> App {
    App::build(Runtime::builder().app_root(folder.path()))
}

fn body(text: &str) -> String {
    format!("{LIBRARIES}{text}")
}

#[test]
fn plain_data_crosses_unchanged_and_other_values_are_refused() {
    let folder = Folder::with(WORKERS);
    let app = app(&folder);
    let copied: String = app
        .run(&body(
            r#"
            local copy = worker.run("echo", {
                bytes = buffer.fromstring("\0\xff"), raw = "\xff", list = { 1, 2.5, false },
                json = json.decode('{"a":[],"b":{},"c":null}'),
            })
            assert(buffer.tostring(copy.bytes) == "\0\xff" and copy.raw == "\xff")
            assert(copy.list[3] == false and worker.run("echo") == nil and worker.parent == nil)
            return json.encode({ copy.list, copy.json })
            "#,
        ))
        .unwrap();
    assert_eq!(copied, r#"[[1,2.5,false],{"a":[],"b":{},"c":null}]"#);
    for value in [
        "print",
        "task.spawn(print)",
        "(function() local t = {} t.t = t return t end)()",
    ] {
        let failure = app
            .run::<()>(&body(&format!("worker.run('echo', {value})")))
            .unwrap_err();
        assert_eq!(failure.kind, Kind::Invalid, "{value}: {failure}");
    }
}

#[test]
fn a_worker_exchanges_messages_until_its_input_is_closed() {
    let folder = Folder::with(WORKERS);
    let results: Vec<i64> = app(&folder)
        .run(&body(
            r#"
            local sum = worker.start("sum", 10)
            local results = {}
            for value = 1, 3 do
                sum:send(value)
                table.insert(results, sum:receive().total)
            end
            sum:close()
            table.insert(results, sum:await())
            assert(sum:receive() == nil)
            return results
            "#,
        ))
        .unwrap();
    assert_eq!(results, [11, 13, 16, 16]);
}

#[test]
fn a_worker_runs_beside_the_app_without_a_time_limit() {
    let folder = Folder::with(WORKERS);
    let limit = Duration::from_millis(100);
    let app = App::build(Runtime::builder().app_root(folder.path()).task_limit(limit));
    let task = app.start(&body("return worker.run('busy', 0.3)"));
    let mut longest = Duration::ZERO;
    while task.outcome().is_none() {
        let started = Instant::now();
        app.runtime.poll();
        longest = longest.max(started.elapsed());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.finish::<String>(&task).unwrap(), "done");
    assert!(longest < limit, "{longest:?}");
}

#[test]
fn cancelling_or_stopping_ends_a_worker_that_never_waits() {
    let folder = Folder::with(WORKERS);
    let started = Instant::now();
    app(&folder)
        .run::<()>(&body(
            r#"
            local ok, failure = pcall(task.timeout, 0.1, function()
                return worker.run("spin")
            end)
            assert(not ok and failure.kind == "timeout")
            for _, delay in { 0, 0.0005, 0.001, 0.002, 0.004, 0.05 } do
                local spin = worker.start("spin")
                if delay > 0 then
                    task.sleep(delay)
                end
                spin:stop()
                ok, failure = pcall(spin.await, spin)
                assert(not ok and failure.kind == "cancelled")
            end
            "#,
        ))
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn worker_failures_keep_their_kind_and_are_reported_when_nobody_waits() {
    let folder = Folder::with(WORKERS);
    let app = app(&folder);
    let kind: String = app
        .run(&body(
            r#"
            for _, file in { "missing", "value", "../fail" } do
                assert(not pcall(worker.run, file), file)
            end
            local _, failure = pcall(worker.run, "fail")
            return failure.kind
            "#,
        ))
        .unwrap();
    assert_eq!(kind, "notFound");
    assert!(app.reported.borrow().is_empty());
    app.run::<()>(&body("worker.start('fail')")).unwrap();
    while app.reported.borrow().is_empty() {
        app.wait();
    }
    assert_eq!(app.reported.borrow()[0].kind, Kind::NotFound);
}

#[test]
fn a_worker_has_the_permissions_and_the_log_of_the_app() {
    let folder = Folder::with(WORKERS);
    let (open, closed) = (folder.path().join("echo.luau"), folder.path().join("../x"));
    let messages: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = messages.clone();
    let app = App::build(
        Runtime::builder()
            .app_root(folder.path())
            .permissions(Permissions::none().allow_read(folder.path()))
            .on_log(move |record| sink.borrow_mut().push(record.message.clone())),
    );
    let read = |path: &std::path::Path| {
        app.run::<String>(&body(&format!(
            "return worker.run('read', [==[{}]==])",
            path.display()
        )))
    };
    assert_eq!(read(&open).unwrap(), WORKERS[0].1);
    assert_eq!(read(&closed).unwrap_err().kind, Kind::Permission);
    assert_eq!(*messages.borrow(), ["reading", "reading"]);
}
