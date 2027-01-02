use crate::harness::run;
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{PointerEvent, SemanticAction, SemanticRole};

#[test]
fn a_toolbar_runs_its_items_and_follows_states() {
    let mut app = run(r#"
local bold, log = ui.state(false), ui.state("")
return App(function()
	return VStack({
		ui.Toolbar("Format", function()
			return {
				{ label = "Bold", icon = "check", checked = bold.value, action = function() bold.value = not bold.value end },
				"separator",
				{ label = "Send", icon = "x", disabled = not bold.value, action = function() log.value ..= "sent" end },
				"space",
			}
		end),
		Text(function() return `{bold.value} {log.value}` end),
	})
end)"#);
    let send = |app: &mut crate::harness::Running| {
        let (snapshot, _) = app.host().semantics();
        let item = snapshot.into_iter().find(|entry| entry.node.name == "Send");
        let item = item.expect("the item");
        let part = item.part.expect("a part of the toolbar");
        app.host()
            .perform_part(item.id, part, SemanticAction::Activate);
        app.ui.update();
    };
    send(&mut app);
    assert_eq!(app.texts(), ["false "], "a disabled item does nothing");
    app.press("Bold");
    send(&mut app);
    assert_eq!(app.texts(), ["true sent"]);
    app.assert_clean();
}

#[test]
fn a_column_browser_follows_a_path_of_ids() {
    let mut app = run(r#"
local path = ui.state({ "asia", "hue" })
local places = ui.state({
	{ id = "asia", title = "Asia", children = { { id = "hanoi", title = "Hanoi" }, { id = "hue", title = "Hue" } } },
	{ id = "europe", title = "Europe", children = { { id = "rome", title = "Rome" } } },
})
return App(function()
	return VStack({
		ui.ColumnBrowser("Places", places, { path = path }):frame({ width = 400, height = 200 }),
		Text(function() return table.concat(path.value, "/") end),
		Button("Grow", function()
			places:update(function(draft)
				local europe = table.clone(draft[2])
				europe.children = { { id = "oslo", title = "Oslo" }, { id = "rome", title = "Rome" } }
				draft[2] = europe
			end)
		end),
		Button("Go", function() path.value = { "europe", "rome" } end),
	})
end)"#);
    let chosen = |app: &mut crate::harness::Running| -> Vec<String> {
        let (snapshot, _) = app.host().semantics();
        snapshot
            .into_iter()
            .filter(|entry| entry.node.state.selected == Some(true))
            .map(|entry| entry.node.name)
            .collect()
    };
    assert_eq!(chosen(&mut app), ["Asia", "Hue"]);
    app.press("Europe");
    assert_eq!(app.texts(), ["europe"]);
    app.press("Go");
    app.press("Grow");
    assert_eq!(chosen(&mut app), ["Europe", "Rome"]);
    assert_eq!(app.texts(), ["europe/rome"]);
    app.assert_clean();
}

#[test]
fn a_horizontal_list_builds_only_the_rows_on_the_screen() {
    let mut app = run(r#"
local items = {}
for number = 1, 1000 do items[number] = { id = number } end
return App(function()
	return ui.List(items, function(row)
		return Text(function() return tostring(row.value.id) end)
	end, { axis = "horizontal", rowWidth = 100 }):frame({ width = 300, height = 40 })
end)"#);
    let shown = app.texts();
    assert!(shown.len() < 30, "{} rows are built", shown.len());
    let (first, second) = (app.center("1"), app.center("2"));
    assert_eq!((second.x - first.x, second.y), (100.0, first.y));
    app.assert_clean();
}

#[test]
fn rich_text_has_formats_links_and_lines() {
    let mut app = run(r##"
local opened = ui.state("")
return App(function()
	return VStack({
		ui.RichText({ "Read ", { text = "this", bold = true, color = "#ff0000" }, "\nand ", { text = "that", link = "note:1" } }, {
			onLink = function(link) opened.value = link end,
		}),
		Text(function() return opened.value end),
		ui.RichText({ { text = "bad", link = "file:///etc" } }),
	})
end)"##);
    assert!(
        app.texts().iter().any(|text| text == "Read this\nand that"),
        "{:?}",
        app.texts()
    );
    let (snapshot, _) = app.host().semantics();
    assert!(
        snapshot
            .iter()
            .any(|entry| entry.node.role == SemanticRole::Link && entry.node.name == "that")
    );
    app.press("that");
    assert!(app.texts().iter().any(|text| text == "note:1"));
    assert!(app.errors()[0].contains("is not an http, https, or mailto link"));
}

#[test]
fn a_text_field_keeps_to_its_rules() {
    let mut app = run(r#"
local short, even, phone = ui.state(""), ui.state(""), ui.state("")
return App(function()
	return VStack({
		ui.TextField("Short", short, { maxLength = 3 }),
		ui.TextField("Lower", even, { accepts = function(text) return text == string.lower(text) end }),
		ui.TextField("Code", phone, { mask = "00-00" }),
		Text(function() return `{short.value} {even.value} {phone.value}` end),
	})
end)"#);
    app.type_into("Short", "abcdef");
    app.type_into("Lower", "ok");
    app.type_into("Lower", "NO");
    app.type_into("Code", "12x34");
    assert_eq!(app.texts(), ["abc ok 12-34"]);
    app.assert_clean();
}

#[test]
fn a_hover_card_opens_while_the_pointer_rests() {
    let mut app = run(r#"
return App(function()
	return Text("Person"):hoverCard(function() return Text("Details") end)
end)"#);
    let position = app.center("Person");
    let none = ShortcutModifiers::default();
    app.host().pointer(PointerEvent::Move { position }, none);
    assert_eq!(app.texts(), ["Person"]);
    app.host().advance(5.0);
    app.ui.update();
    assert!(
        app.texts().contains(&"Details".to_owned()),
        "{:?}",
        app.texts()
    );
    app.assert_clean();
}
