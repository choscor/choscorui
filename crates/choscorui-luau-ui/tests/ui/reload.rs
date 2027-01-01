use crate::harness::{Folder, PRELUDE, Running, open};

const MAIN: &str = r#"
local counter = require("./parts/counter")
local total = ui.state(0)
return App(function()
	return VStack({
		counter("apples", total),
		counter("pears", total),
		Text(function() return `total {total.value}` end),
	})
end, { title = "Fruit" })"#;

const COUNTER: &str = r#"
local function row(name)
	local mine = ui.state(0)
	return Button(name .. " row", function() mine.value += 1 end)
end
return function(name, total)
	return VStack({
		Button("Add " .. name, function() total.value += 1 end),
		row(name),
	})
end"#;

fn fruit() -> Running {
    let (main, counter) = (format!("{PRELUDE}{MAIN}"), format!("{PRELUDE}{COUNTER}"));
    let files = [
        ("main.luau", main.as_str()),
        ("parts/counter.luau", &counter),
    ];
    let mut app = open(Folder::with(&files)).expect("the app opens");
    app.press("Add apples");
    app.press("Add pears");
    assert_eq!(app.texts(), ["total 2"]);
    app
}

#[test]
fn saving_a_view_file_shows_the_new_view_and_keeps_the_state() {
    let mut app = fruit();
    let counter = format!("{PRELUDE}{}", COUNTER.replace("\"Add \"", "\"Pick \""));
    app.folder.save("parts/counter.luau", &counter, 10);
    app.ui.update();
    app.press("Pick apples");
    assert_eq!(app.texts(), ["total 3"]);

    let main = MAIN
        .replace("\"Fruit\"", "\"Market\"")
        .replace("`total ", "`picked ");
    let main = format!("-- a new first line\n{PRELUDE}{main}");
    app.folder.save("main.luau", &main, 20);
    app.ui.update();
    assert_eq!(app.texts(), ["picked 3"]);
    assert_eq!(app.ui.app().title(), "Market");
    app.assert_clean();
}

#[test]
fn a_mistake_keeps_the_running_app_until_it_is_fixed() {
    let mut app = fruit();
    for (text, seconds) in [("return nonsense(", 10), ("return 5", 20)] {
        app.folder.save("main.luau", text, seconds);
        app.ui.update();
        assert!(
            app.errors()[0].starts_with("main.luau"),
            "{:?}",
            app.errors()
        );
        app.problems.borrow_mut().clear();
        app.press("Add apples");
    }
    assert_eq!(app.texts(), ["total 4"]);
    app.folder
        .save("main.luau", &format!("{PRELUDE}{MAIN}"), 30);
    app.ui.update();
    assert_eq!(app.texts(), ["total 4"]);
    app.assert_clean();
}

#[test]
fn only_a_state_with_one_place_in_the_app_keeps_its_value() {
    let source = |label: &str, first: &str| {
        format!(
            r#"{PRELUDE}
local a, b = ui.state({first}), ui.state("x")
return App(function()
	local function row(name)
		local mine = ui.state(0)
		return VStack({{
			Button(name, function() mine.value += 1 end),
			Text(function() return name .. mine.value end),
		}})
	end
	return VStack({{
		row("one"),
		row("two"),
		Button("Set", function() a.value, b.value = 7, "y" end),
		Text(function() return `{label} {{a.value}} {{b.value}}` end),
	}})
end)"#
        )
    };
    let mut app = open(Folder::with(&[("main.luau", &source("now", "1"))])).expect("the app opens");
    app.press("one");
    app.press("Set");
    assert_eq!(app.texts(), ["one1", "two0", "now 7 y"]);
    app.folder.save("main.luau", &source("then", "1"), 10);
    app.ui.update();
    assert_eq!(app.texts(), ["one0", "two0", "then 7 y"]);
    app.folder.save("main.luau", &source("then", "2"), 20);
    app.ui.update();
    assert_eq!(
        app.texts(),
        ["one0", "two0", "then 2 x"],
        "a new start value wins"
    );
    app.assert_clean();
}

#[test]
fn a_reload_stops_the_work_of_the_earlier_code() {
    let source = |step: u32| {
        format!(
            r#"{PRELUDE}
local task = require("@choscorui/task")
local count = ui.state(0)
task.spawn(function()
	while true do
		task.sleep(0.005)
		count.value += {step}
	end
end)
return App(function()
	return Text(function() return tostring(count.value) end)
end)"#
        )
    };
    let mut app = open(Folder::with(&[("main.luau", &source(1))])).expect("the app opens");
    let count = |app: &mut Running| app.texts()[0].parse::<u32>().expect("a count");
    while count(&mut app) == 0 {
        app.ui.update();
    }
    app.folder.save("main.luau", &source(1_000), 10);
    app.ui.update();
    let start = count(&mut app) % 1_000;
    while count(&mut app) < 5_000 {
        app.ui.update();
    }
    assert_eq!(count(&mut app) % 1_000, start);
    app.assert_clean();
}
