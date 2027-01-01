use crate::harness::App;
use choscorui_luau::{Kind, Runtime};
use std::time::Duration;

const LIMIT: Duration = Duration::from_millis(100);

fn limited() -> App {
    App::build(Runtime::builder().task_limit(LIMIT))
}

#[test]
fn an_endless_loop_is_stopped_even_if_it_catches_errors() {
    let app = limited();
    for source in [
        "while true do end",
        "while true do pcall(function() while true do end end) end",
    ] {
        let failure = app.run::<()>(source).unwrap_err();
        assert_eq!(failure.kind, Kind::Timeout, "{source}");
        assert_eq!(failure.line, Some(1), "{source}");
    }
    assert_eq!(app.run::<i64>("return 1").unwrap(), 1);
}

#[test]
fn a_direct_call_has_the_same_limit() {
    let app = limited();
    let body = app.function("while true do end");
    let failure = app.runtime.call::<()>(&body, ()).unwrap_err();
    assert_eq!(failure.kind, Kind::Timeout);
}

#[test]
fn time_spent_waiting_does_not_count_against_the_limit() {
    let app = limited();
    app.run::<()>("require('@choscorui/task').sleep(0.3)")
        .unwrap();
}

#[test]
fn a_burst_of_tasks_is_spread_over_several_polls() {
    let app = App::new();
    let task = app.start(
        r#"
        local task = require("@choscorui/task")
        local works = {}
        for index = 1, 200 do
            works[index] = function()
                local stop = os.clock() + 0.001
                while os.clock() < stop do end
            end
        end
        task.all(works)
        "#,
    );
    let mut polls = 0;
    while task.outcome().is_none() {
        app.wait();
        polls += 1;
    }
    assert!(polls >= 20, "{polls} polls");
}
