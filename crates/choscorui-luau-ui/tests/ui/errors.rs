use crate::harness::{Folder, PRELUDE, line_of, open, open_with, run};
use choscorui::core::{Log, LogBuffer, LogLevel, LogSink};
use choscorui_luau_ui::LuauAppError;

fn first_error(body: &str) -> String {
    let app = run(body);
    let errors = app.errors();
    assert!(!errors.is_empty(), "no error for {body}");
    errors[0].clone()
}

#[test]
fn each_mistake_names_its_line_and_the_fix() {
    for (code, expected) in [
        (
            r#"Button("x", function() end, { colour = "red" })"#,
            "Button: unknown option \"colour\"",
        ),
        (
            r#"Button("x", function() end, { icon = "chek" })"#,
            "did you mean \"check\"?",
        ),
        (r#"Text("x"):font("titel")"#, "did you mean \"title\"?"),
        (
            r#"Text("x"):foreground("forground")"#,
            "did you mean \"foreground\"?",
        ),
        (
            r#"Text("x"):pading(4)"#,
            "a view has no modifier \"pading\"",
        ),
        (
            r#"Text("x"):frame({ widht = 4 })"#,
            "did you mean \"width\"?",
        ),
        (r#"Text("x"):style("loud")"#, "unknown Text style \"loud\""),
        (r#"Text({})"#, "expected text, got a table"),
        (
            r#"ui.Checkbox("x", true)"#,
            "expected a state, got a boolean",
        ),
        (
            r#"ui.Checkbox("x", ui.state(true).value)"#,
            "pass the state itself, without .value",
        ),
        (
            r#"ui.Toggle("x", ui.state("on"))"#,
            "expected true or false, got a string",
        ),
        (r#"Button("x", print("now"))"#, "without calling it"),
        (
            r#"Button("x", function() end):shortcut("cmd+nope", print)"#,
            "unknown key \"nope\"",
        ),
        (r#"Text("x"):grow("sideways")"#, "unknown axis \"sideways\""),
        (
            r#"ui.Slider("x", ui.state(1), { min = 5, max = 1 })"#,
            "must be less than max",
        ),
        (
            r#"ui.ForEach(5, print)"#,
            "ForEach needs a state that holds a list",
        ),
        (r#""just text""#, "write ui.Text(...) around it"),
        (r#"ui.state(1)"#, "write ui.Text(state) to show it"),
        (r#"ui.state(1).count"#, "a state has no field \"count\""),
        (
            r#"Text("x"):animation("bounce")"#,
            "did you mean \"bouncy\"?",
        ),
        (
            r#"Text("x"):animation({ duration = -1 })"#,
            "duration: expected a size of 0 or more",
        ),
        (
            r#"Text("x"):transition({ edge = "botom" })"#,
            "did you mean \"bottom\"?",
        ),
        (r#"Text("x"):onTap(print("now"))"#, "without calling it"),
        (
            r#"Text("x"):cursor("poniter")"#,
            "did you mean \"pointer\"?",
        ),
        (
            r#"Text("x"):onDrop({ "file" }, print)"#,
            "did you mean \"files\"?",
        ),
        (
            r#"Text("x"):contextMenu({ { titel = "Copy" } })"#,
            "unknown item option \"titel\"",
        ),
        (
            r#"Text("x"):contextMenu({ { label = "Copy", shortcut = "cmd+enter" } })"#,
            "a menu shortcut needs a letter or a digit",
        ),
        (r#"Text("x"):lineLimit(0)"#, "a whole number of 1 or more"),
        (r#"Text("x"):aspectRatio(0)"#, "width divided by height"),
        (r#"Text("x"):offset({ x = 1 / 0 })"#, "not infinite"),
        (
            r#"ui.ScrollView({ snap = 0 })"#,
            "\"page\" or a distance of more than 0",
        ),
        (
            r#"ui.ScrollView({ position = 4 })"#,
            "expected a state, got a number",
        ),
        (
            r#"ui.Image({ bytes = "" }, "A", { fit = "contains" })"#,
            "did you mean \"contain\"?",
        ),
        (
            r#"ui.List(function() return { 1 } end, print, { reorder = true })"#,
            "only a list in a state can reorder itself",
        ),
        (
            r#"ui.task.sleep(1)"#,
            "attempt to index function with 'sleep'",
        ),
    ] {
        let body = format!("return App(function()\n\treturn VStack({{\n\t\t{code},\n\t}})\nend)");
        let error = first_error(&body);
        assert!(error.contains(expected), "{code}\n  gave {error}");
        let wrong_child = expected.starts_with("write ui.Text");
        let line = line_of(&body, if wrong_child { "return VStack" } else { code });
        assert!(
            error.starts_with(&format!("main.luau:{line}: ")),
            "{code}\n  gave {error}, not line {line}"
        );
    }
}

#[test]
fn reading_a_state_while_building_warns_with_the_line() {
    let body = r#"
return App(function()
	local count = ui.state(0)
	return VStack({
		Text(`Count: {count.value}`),
		Text(`Start: {count:peek()}`),
		Text(function() return `Live: {count.value}` end),
	})
end)"#;
    let app = run(body);
    let warnings = app.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let line = line_of(body, "Count:");
    assert!(warnings[0].starts_with(&format!("main.luau:{line}: this state was read while")));
    assert!(app.errors().is_empty());
}

#[test]
fn an_error_in_one_part_leaves_the_rest_working() {
    let mut app = run(r#"
return App(function()
	local count, broken = ui.state(0), ui.state(false)
	return VStack({
		Text(function() return `Count: {count.value}` end),
		Button("Add", function() count.value += 1 end),
		Button("Break", function() broken.value = true end),
		Button("Fail", function() error("no luck") end),
		ui.Show(broken, function() return (nil :: any).field end),
		Text(function() if broken.value then error("bad text") end return "fine" end),
	})
end)"#);
    app.press("Fail");
    app.press("Break");
    app.press("Add");
    let texts = app.texts();
    assert_eq!(texts[0], "Count: 1");
    assert!(texts[1].contains("attempt to index nil with 'field'"));
    assert_eq!(texts[2], "fine");
    let errors = app.errors().join("\n");
    for expected in ["no luck", "bad text", "attempt to index nil"] {
        assert!(errors.contains(expected), "{errors}");
    }
}

#[test]
fn changing_a_held_table_in_place_explains_update() {
    let mut app = run(r#"
return App(function()
	local items = ui.state({ 1 })
	return Button("Add", function() table.insert(items.value, 2) end)
end)"#);
    app.press("Add");
    assert!(
        app.errors()[0].contains("use state:update"),
        "{:?}",
        app.errors()
    );
}

#[test]
fn a_view_value_cannot_change_a_state_or_wait() {
    let changed = first_error(
        r#"
return App(function()
	local count = ui.state(0)
	return Text(function() count.value = 1; return "x" end)
end)"#,
    );
    assert!(changed.contains("a state was changed while a view value was computed"));
    let waited = first_error(
        r#"
local task = require("@choscorui/task")
return App(function()
	return Text(function() task.sleep(1); return "x" end)
end)"#,
    );
    assert!(waited.contains("must run inside a task"), "{waited}");
}

#[test]
fn an_effect_that_changes_its_own_state_stops() {
    let app = run(r#"
return App(function()
	local count = ui.state(0)
	ui.effect(function() count.value += 1 end)
	return Button("Go", function() count.value = 0 end)
end)"#);
    let mut app = app;
    app.press("Go");
    assert!(!app.errors().is_empty());
    assert!(app.host().find("Go").is_some());
}

#[test]
fn a_broken_main_file_reports_why_it_cannot_open() {
    for (source, expected) in [
        ("local x =", "main.luau:1: "),
        ("return 5", "the main file must return ui.App"),
        ("error('early')", "main.luau:1: early"),
        (
            "return require('@choscorui/ui').App({ title = 'x' })",
            "body must be a function",
        ),
        (
            "local ui = require('@choscorui/ui')\nreturn ui.App({ body = function() end })",
            "main.luau:2: App: the app needs a title",
        ),
    ] {
        let error = match open(Folder::with(&[("main.luau", source)])) {
            Ok(_) => panic!("{source} opened"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains(expected), "{source}\n  gave {error}");
    }
    let missing = choscorui_luau_ui::LuauApp::builder().open("/nowhere/main.luau");
    assert!(matches!(missing, Err(LuauAppError::NoFile(_))));
}

#[test]
fn a_built_app_writes_its_problems_to_the_log() {
    let source = "return ui.App({ title = \"x\", body = function()\n\treturn Text(\"x\"):font(\"huge\")\nend })\n";
    let folder = Folder::with(&[("main.luau", &format!("{PRELUDE}{source}"))]);
    let records = LogBuffer::new(8);
    let log = Log::new([(
        LogLevel::Warn,
        Box::new(records.clone()) as Box<dyn LogSink>,
    )]);
    let app = open_with(folder, |app| app.log(log).log_problems()).expect("the app opens");
    assert!(app.problems.borrow().is_empty());
    let records = records.records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].level, LogLevel::Error);
    assert!(records[0].message.contains("unknown font \"huge\""));
}
