use crate::harness::App;
use choscorui_luau::mlua::Error;
use choscorui_luau::{Failure, Fault, Kind};

#[test]
fn a_failure_names_the_file_the_line_and_the_callers() {
    let app = App::new();
    let failure = app
        .run::<()>("local function inner()\n  error('boom')\nend\nlocal function outer()\n  inner()\nend\nouter()\n")
        .unwrap_err();
    assert_eq!(failure.to_string(), "test.luau:2: runtime: boom");
    assert_eq!(
        failure.traceback,
        "test.luau:2 in inner\ntest.luau:5 in outer\ntest.luau:7"
    );
}

#[test]
fn a_failure_in_a_library_call_points_at_the_app_code() {
    let app = App::new();
    let failure = app
        .run::<()>("local task = require('@choscorui/task')\ntask.sleep(-1)\n")
        .unwrap_err();
    assert_eq!(failure.kind, Kind::Invalid);
    assert_eq!(
        (failure.file.as_deref(), failure.line),
        (Some("test.luau"), Some(2))
    );
}

#[test]
fn a_wrong_argument_names_the_function() {
    let app = App::new();
    let failure = app
        .run::<()>("require('@choscorui/task').sleep({})")
        .unwrap_err();
    assert_eq!(failure.kind, Kind::Invalid);
    assert!(failure.message.starts_with("task.sleep: "), "{failure}");
}

#[test]
fn only_a_failure_that_nobody_awaits_is_reported() {
    let app = App::new();
    app.run::<()>(
        r#"
        local task = require("@choscorui/task")
        task.spawn(function() error("lost") end)
        local handled = task.spawn(function() error("handled") end)
        pcall(handled.await, handled)
        task.sleep(0.01)
        "#,
    )
    .unwrap();
    let reported = app.reported.borrow();
    let messages: Vec<&str> = reported
        .iter()
        .map(|failure| failure.message.as_str())
        .collect();
    assert_eq!(messages, ["lost"]);
}

#[test]
fn an_awaited_failure_keeps_the_thrown_value() {
    let app = App::new();
    let same: bool = app
        .run(
            r#"
            local task = require("@choscorui/task")
            local thrown = { code = 12 }
            local failed = task.spawn(function() error(thrown) end)
            local _, caught = pcall(failed.await, failed)
            return caught == thrown
            "#,
        )
        .unwrap();
    assert!(same);
}

#[test]
fn every_kind_round_trips_and_is_part_of_the_luau_type() {
    let app = App::new();
    let types = include_str!("../../luau/errors.luau");
    for kind in Kind::ALL {
        let name = kind.name();
        assert!(types.contains(&format!("\"{name}\"")), "{name}");
        let failure = app
            .run::<()>(&format!(
                "local errors = require('@choscorui/errors')\nerror(errors.new('{name}', 'why'))"
            ))
            .unwrap_err();
        assert_eq!((failure.kind, failure.message.as_str()), (kind, "why"));
    }
}

#[test]
fn a_fault_from_a_plain_rust_function_keeps_its_kind() {
    let app = App::new();
    let native = app
        .runtime
        .lua()
        .create_function(|_, ()| -> Result<(), Error> {
            Err(Error::external(Fault::new(
                Kind::NotFound,
                "no such control",
            )))
        })
        .unwrap();
    let failure = app.runtime.call::<()>(&native, ()).unwrap_err();
    assert_eq!(
        (failure.kind, failure.message.as_str()),
        (Kind::NotFound, "no such control")
    );
}

#[test]
fn an_error_caught_by_the_host_keeps_its_location() {
    let app = App::new();
    let body = app.function("\nerror('broken view')");
    let failure = Failure::from_error(&body.call::<()>(()).unwrap_err());
    assert_eq!(failure.to_string(), "test.luau:2: runtime: broken view");
}
