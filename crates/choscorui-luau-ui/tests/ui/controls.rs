use crate::harness::{Running, run};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Key, SemanticAction, SemanticRole};

const FORM: &str = r#"
return App(function()
	local name, note = ui.state(""), ui.state("")
	local agreed, dark = ui.state(false), ui.state(true)
	local volume, speed = ui.state(20), ui.state(0.5)
	local sort = ui.state("Date")
	local open = ui.state(false)
	return VStack({
		ui.TextField("Name", name):onSubmit(function() note.value = `sent {name.value}` end),
		ui.TextEditor("Note", note),
		ui.Checkbox("Agree", agreed),
		ui.Toggle("Dark", dark),
		ui.Slider("Volume", volume, { min = 0, max = 50, step = 5 }),
		ui.Slider("Speed", speed, { min = 0, max = 1, step = 0.25 }),
		ui.Picker("Sort", sort, { "Name", "Date" }),
		ui.Progress("Done", function() return volume.value / 50 end),
		ui.Spinner("Busy"),
		ui.Divider(),
		ui.Spacer(),
		Button("Save", function() open.value = true end, { icon = "check" })
			:disabled(function() return not agreed.value end)
			:shortcut("cmd+s", function() note.value = "saved" end)
			:dialog("Saved", open, function() return Text("All done") end),
		Text(function()
			return `{name.value}|{note.value}|{agreed.value}|{dark.value}|{volume.value}|{speed.value}|{sort.value}`
		end),
	})
end, { height = 900 })"#;

#[test]
fn every_control_writes_to_its_state() {
    let mut app = run(FORM);
    app.assert_clean();
    app.type_into("Name", "Lan");
    app.key(Key::Enter, ShortcutModifiers::default());
    app.press("Agree");
    app.press("Dark");
    for name in ["Volume", "Speed"] {
        let slider = app.node(name);
        assert!(app.host().perform(slider, SemanticAction::Increment, None));
        app.ui.update();
    }
    assert_eq!(
        app.texts().last().map(String::as_str),
        Some("Lan|sent Lan|true|false|25|0.75|Date")
    );
    app.assert_clean();
}

#[test]
fn controls_publish_their_role_and_value() {
    let mut app = run(FORM);
    for (name, role, value) in [
        ("Name", SemanticRole::TextField, Some("")),
        ("Agree", SemanticRole::Checkbox, None),
        ("Volume", SemanticRole::Slider, Some("20")),
        ("Speed", SemanticRole::Slider, Some("0.5")),
        ("Save", SemanticRole::Button, None),
    ] {
        let node = app.node(name);
        let semantic = app.host().semantic(node).expect("a semantic node");
        assert_eq!(semantic.role, role, "{name}");
        if value.is_some() {
            assert_eq!(semantic.value.as_deref(), value, "{name}");
        }
    }
}

#[test]
fn a_disabled_button_opens_its_dialog_only_after_it_is_enabled() {
    let mut app = run(FORM);
    let save = app.node("Save");
    assert!(!app.host().perform(save, SemanticAction::Activate, None));
    app.press("Agree");
    app.press("Save");
    assert!(app.texts().contains(&"All done".to_owned()));
    app.assert_clean();
}

#[test]
fn a_shortcut_runs_its_action() {
    let mut app = run(FORM);
    let command = ShortcutModifiers {
        command: true,
        ..ShortcutModifiers::default()
    };
    app.key(Key::Character('s'), command);
    assert!(app.texts().last().expect("text").contains("|saved|"));
}

#[test]
fn modifiers_change_the_layout() {
    let mut app = run(r#"
return App(function()
	return HStack({ spacing = 10, alignment = "top",
		Text("a"):frame({ width = 100, height = 40, alignment = "topLeading" }),
		Text("b"):frame({ width = 50, height = 20 }):padding({ leading = 7, vertical = 3 }),
	})
end, { width = 300, height = 100 })"#);
    let (a, b) = (app.node("a"), app.node("b"));
    let tree = app.host().tree();
    let (a, b) = (
        tree.bounds(a).expect("placed"),
        tree.bounds(b).expect("placed"),
    );
    let box_width = 50.0;
    let expected = a.min_x() + 100.0 + 10.0 + 7.0 + (box_width - b.size.width) / 2.0;
    assert!((b.min_x() - expected).abs() <= 1.0, "{a:?} {b:?}");
    app.assert_clean();
}

#[test]
fn a_frame_sets_the_width_of_every_wide_control() {
    for view in [
        "ui.Slider(\"x\", ui.state(1))",
        "ui.Progress(\"x\", 0.5)",
        "ui.TextField(\"x\", ui.state(\"\"))",
    ] {
        let mut app = run(&format!(
            "return App(function() return HStack({{ {view}:frame({{ width = 240 }}) }}) end)"
        ));
        let node = app.node("x");
        let bounds = app.host().tree().bounds(node).expect("placed");
        assert_eq!(bounds.size.width, 240.0, "{view}");
        app.assert_clean();
    }
}

#[test]
fn a_row_that_grows_along_one_axis_keeps_its_height() {
    let mut app = run(r#"
return App(function()
	return VStack({ spacing = 0, alignment = "fill",
		HStack({ ui.TextField("name", ui.state("")):grow("horizontal"), Button("add", print) }),
		Text("rest"):grow(),
	})
end, { width = 300, height = 400 })"#);
    let (field, button) = (app.node("name"), app.node("add"));
    let tree = app.host().tree();
    let (field, button) = (
        tree.bounds(field).expect("placed"),
        tree.bounds(button).expect("placed"),
    );
    assert_eq!(field.min_y(), 0.0);
    assert!(field.size.width > 200.0, "{field:?}");
    assert_eq!(button.max_x(), 300.0);
    app.assert_clean();
}

const PLACES: &str = r#"
return App(function()
	local filters, tools, more, side = ui.state(false), ui.state(false), ui.state(false), ui.state(true)
	local stop, query = ui.state(2), ui.state("")
	return ui.SidePanel({
		open = side,
		width = 200,
		panel = function() return Text("Details") end,
		ui.Searchable({
			label = "Find",
			query = query,
			Text(function() return `for {query.value} at {stop.value}` end),
			Button("Filters", function() filters.value = true end),
			Button("Tools", function() tools.value = true end),
			Button("More", function() more.value = true end),
		}),
	})
		:sheet("Filter rows", filters, function() return Button("Smaller", function() stop.value = 1 end) end,
			{ stops = { 120, 0.5 }, stop = stop })
		:drawer("Tool list", tools, function() return Text("Hammer") end, { side = "left" })
		:popover(more, function() return Text("And more") end)
end, { width = 800, height = 600 })"#;

#[test]
fn a_script_opens_sheets_drawers_popovers_and_a_side_panel() {
    let mut app = run(PLACES);
    app.assert_clean();
    app.type_into("Find", "tea");
    assert_eq!(app.texts(), ["for tea at 2", "Details"]);
    app.press("Filters");
    let size = |app: &mut Running, name: &str| {
        app.host().advance(1.0);
        app.host().layout();
        let (snapshot, _) = app.host().semantics();
        let entry = snapshot.iter().find(|entry| entry.node.name == name);
        entry.expect("a node with this name").bounds.size
    };
    let tree = app.host().tree();
    let window = tree.bounds(tree.root()).unwrap();
    assert_eq!(
        size(&mut app, "Filter rows").height,
        window.size.height / 2.0
    );
    app.press("Smaller");
    assert_eq!(size(&mut app, "Filter rows").height, 120.0);
    app.key(Key::Escape, ShortcutModifiers::default());
    app.press("Tools");
    assert_eq!(size(&mut app, "Tool list").height, window.size.height);
    app.key(Key::Escape, ShortcutModifiers::default());
    app.press("More");
    assert!(app.texts().contains(&"And more".to_owned()));
    app.assert_clean();
}
