use crate::harness::{Running, run};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Color, DisplayCommand, Key, Paint, Point, SemanticAction, SemanticRole};

const PEOPLE: &str = r#"
return App(function()
	local people = ui.state({
		{ id = "b", name = "Binh", age = 30 },
		{ id = "a", name = "An", age = 4 },
		{ id = "c", name = "Chi", age = 200 },
	})
	local chosen = ui.state({ "c" })
	return VStack({
		ui.Table("People", people, {
			{ title = "Name", value = "name" },
			{ title = "Age", value = function(person) return person.age end },
		}, { selection = chosen, filter = "Find a person" }),
		Button("Add", function()
			people:update(function(list) table.insert(list, 1, { id = "d", name = "Dao", age = 9 }) end)
		end),
		Text(function() return table.concat(chosen.value, "+") end),
	})
end, { width = 600, height = 700 })"#;

fn rows(app: &mut Running) -> Vec<String> {
    let (snapshot, _) = app.host().semantics();
    snapshot
        .into_iter()
        .filter(|entry| matches!(entry.node.role, SemanticRole::Row | SemanticRole::TreeItem))
        .map(|entry| entry.node.name)
        .collect()
}

fn shown(app: &mut Running) -> String {
    app.texts().pop().expect("the summary")
}

#[test]
fn a_table_keeps_its_selection_by_id_when_rows_move() {
    let mut app = run(PEOPLE);
    assert_eq!(rows(&mut app), ["People", "Binh, 30", "An, 4", "Chi, 200"]);
    app.press("Add");
    assert_eq!(
        rows(&mut app),
        ["People", "Dao, 9", "Binh, 30", "An, 4", "Chi, 200"]
    );
    assert_eq!(shown(&mut app), "c");
    app.press("Binh");
    assert_eq!(shown(&mut app), "b+c");
    app.assert_clean();
}

#[test]
fn a_table_sorts_numbers_by_value_and_filters_by_text() {
    let mut app = run(PEOPLE);
    app.press("Age");
    assert_eq!(rows(&mut app), ["People", "An, 4", "Binh, 30", "Chi, 200"]);
    let (snapshot, _) = app.host().semantics();
    let field = snapshot
        .iter()
        .find(|entry| entry.node.role == SemanticRole::SearchField)
        .expect("the filter");
    assert!(field.bounds.size.height >= 20.0, "{:?}", field.bounds);
    let point = Point::new(field.bounds.min_x() + 4.0, field.bounds.min_y() + 4.0);
    app.drag_by(point, 0.0, 0.0);
    app.host().text("bi");
    app.ui.update();
    assert_eq!(rows(&mut app), ["People", "Binh, 30"]);
    app.assert_clean();
}

#[test]
fn a_tree_opens_selects_and_activates_by_id() {
    let mut app = run(FILES);
    assert_eq!(rows(&mut app), ["src", "docs", "guide.md"]);
    let (snapshot, _) = app.host().semantics();
    let src = snapshot.iter().find(|entry| entry.node.name == "src");
    let (node, part) = src.map(|entry| (entry.id, entry.part)).expect("a row");
    let part = part.expect("a part of the tree");
    assert!(app.host().perform_part(node, part, SemanticAction::Expand));
    app.ui.update();
    assert_eq!(rows(&mut app), ["src", "main.luau", "docs", "guide.md"]);
    app.press("guide.md");
    assert_eq!(shown(&mut app), "4|");
    app.key(Key::Enter, ShortcutModifiers::default());
    assert_eq!(shown(&mut app), "4|4");
    app.press("Move");
    assert_eq!(rows(&mut app), ["docs", "guide.md", "src", "main.luau"]);
    assert_eq!(shown(&mut app), "4|4");
    app.press("main.luau");
    app.key(Key::Enter, ShortcutModifiers::default());
    assert_eq!(shown(&mut app), "2|42");
    app.assert_clean();
}

#[test]
fn a_chart_describes_each_category() {
    let mut app = run(CHARTS);
    let (snapshot, _) = app.host().semantics();
    let values: Vec<_> = snapshot
        .into_iter()
        .filter_map(|entry| Some((entry.node.name, entry.node.value?)))
        .filter(|(name, _)| name == "Mon" || name == "Tue")
        .collect();
    let expected = [("Mon", "Tea 1"), ("Tue", "Tea 2")];
    assert_eq!(values, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    app.assert_clean();
}

fn line_width(app: &mut Running) -> Option<f64> {
    app.paint().iter().find_map(|command| match command {
        DisplayCommand::StrokePath { style, .. } => Some(style.width),
        _ => None,
    })
}

#[test]
fn a_canvas_draws_its_marks_and_draws_again_after_a_change() {
    let mut app = run(CHARTS);
    let painted = app.paint();
    let solid = |red| Paint::Solid(Color::rgb8(red, red + 1, red + 2));
    for red in [1, 7, 10] {
        assert!(painted.iter().any(|command| matches!(
            command,
            DisplayCommand::FillPath { paint, .. } if *paint == solid(red)
        )));
    }
    assert!(painted.iter().any(|command| matches!(
        command,
        DisplayCommand::DrawText { text, .. } if &**text == "drawn"
    )));
    assert_eq!(line_width(&mut app), Some(10.0));
    app.press("Wider");
    assert_eq!(line_width(&mut app), Some(33.0));
    app.assert_clean();
}

#[test]
fn a_canvas_names_the_mistake_in_a_mark() {
    for (mark, problem) in [
        (r#"{ shape = "circle" }"#, "the circle needs a radius"),
        (
            r#"{ shape = "line", points = { { 1, 1 } } }"#,
            "the line needs at least two points",
        ),
        (
            r#"{ shape = "path", steps = { { 0, 0 }, { 1, 2, 3 } } }"#,
            "step 2 has 3 numbers",
        ),
    ] {
        let app = run(&format!(
            "return App(function() return ui.Canvas(function() return {{ {mark} }} end) end)"
        ));
        assert!(app.errors()[0].contains(problem), "{:?}", app.errors());
    }
}

#[test]
fn a_command_list_filters_and_runs_the_command_that_it_shows() {
    let mut app = run(CHARTS);
    app.type_into("Commands", "sav");
    app.key(Key::Enter, ShortcutModifiers::default());
    assert_eq!(shown(&mut app), "save");
    app.assert_clean();
}

#[test]
fn keyframes_move_a_state_and_start_again_on_the_trigger() {
    let mut app = run(r#"
return App(function()
	local runs = ui.state(0)
	return VStack({
		ui.Keyframes(0, {
			{ to = 10, animation = { duration = 1, curve = "linear" } },
			{ hold = 1 },
			{ to = 0, animation = { duration = 1, curve = "linear" } },
		}, function(value)
			return Text(function() return math.round(value.value) end)
		end, { trigger = runs }),
		Button("Again", function() runs.value += 1 end),
	})
end)"#);
    app.host().advance(1.0);
    app.ui.update();
    assert_eq!(app.texts(), ["0"]);
    app.press("Again");
    for (time, value) in [(2.0, "0"), (2.5, "5"), (3.5, "10"), (4.5, "5"), (6.0, "0")] {
        app.host().advance(time);
        app.ui.update();
        assert_eq!(app.texts(), [value], "at {time}");
    }
    app.assert_clean();
}

const FILES: &str = r#"
return App(function()
	local files = ui.state({
		{ id = 1, title = "src", children = { { id = 2, title = "main.luau" } } },
		{ id = 3, title = "docs", children = { { id = 4, title = "guide.md" } } },
	})
	local chosen: any, log = ui.state(nil :: number?), ui.state("")
	return VStack({
		ui.Tree("Files", files, { open = { 3 }, selected = chosen, onActivate = function(id) log.value ..= id end }),
		Button("Move", function()
			files:update(function(list) table.insert(list, table.remove(list, 1)) end)
		end),
		Text(function() return `{chosen.value}|{log.value}` end),
	})
end, { width = 400, height = 400 })"#;

const CHARTS: &str = r##"
return App(function()
	local width, log = ui.state(10), ui.state("")
	return VStack({
		ui.Chart("bar", "Sales", { "Mon", "Tue" }, { { label = "Tea", values = { 1, 2 } } }, { legend = true }),
		ui.Canvas(function(size)
			return {
				{ shape = "rectangle", width = size.width, height = 2, fill = "#010203" },
				{ shape = "line", points = { { 0, 0 }, { 5, 5 } }, stroke = "#040506", width = width.value },
				{ shape = "path", steps = { { 0, 0 }, { 1, 1, 2, 2 }, { 1, 1, 2, 2, 3, 3 } }, closed = true, fill = "#070809" },
				{ shape = "circle", x = 5, y = 5, radius = 3, fill = "#0a0b0c" },
				{ shape = "ellipse", width = 3, height = 4 },
				{ shape = "text", x = 1, y = 9, text = "drawn", size = 20, fill = "#0d0e0f" },
			}
		end, { label = "Plan" }):frame({ width = 120, height = 40 }),
		ui.CommandList("Commands", {
			{ title = "File", items = {
				{ label = "Open", shortcut = "cmd+o", action = function() log.value = "open" end },
				{ label = "Save", action = function() log.value = "save" end },
			} },
		}, { empty = "Nothing" }),
		Button("Wider", function() width.value = 33 end),
		Text(function() return log.value end),
	})
end, { width = 500, height = 900 })"##;
