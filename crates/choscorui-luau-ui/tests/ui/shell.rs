use crate::harness::run;

const PLACES: &str = r#"
local page = ui.state("inbox")
local groups = ui.state({
	{ title = "Mail", items = {
		{ id = "inbox", label = "Inbox", icon = "file", badge = "3" },
		{ id = "more", label = "More", items = { { id = "sent", label = "Sent" }, { id = "spam", label = "Spam" } } },
	} },
	{ title = "App", items = { { label = "Settings" } } },
})
return App(function()
	return HStack({
		ui.Sidebar("Places", page, groups, { collapse = "never" }):frame({ width = 200, height = 400 }),
		Text(function() return tostring(page.value) end),
		Button("Go", function() page.value = "spam" end),
		Button("Less", function() groups:update(function(draft) table.remove(draft, 1) end) end),
	})
end)"#;

#[test]
fn a_sidebar_writes_and_follows_the_id_of_an_item() {
    let mut app = run(PLACES);
    app.press("Settings");
    assert!(
        app.texts().contains(&"Settings".to_owned()),
        "{:?}",
        app.texts()
    );
    app.press("Go");
    let (snapshot, _) = app.host().semantics();
    let spam = snapshot.iter().find(|entry| entry.node.name == "Spam");
    assert!(spam.expect("an open menu").node.state.selected == Some(true));
    app.press("Sent");
    assert!(
        app.texts().contains(&"sent".to_owned()),
        "{:?}",
        app.texts()
    );
    app.press("Less");
    app.press("Settings");
    assert!(
        app.texts().contains(&"Settings".to_owned()),
        "{:?}",
        app.texts()
    );
    app.assert_clean();
}

#[test]
fn a_navigation_menu_and_an_input_group_run_their_actions() {
    let mut app = run(r#"
local log, text = ui.state(""), ui.state("a")
local function say(word) return function() log.value ..= word end end
return App(function()
	return VStack({
		ui.NavigationMenu("Site", {
			{ label = "Products", links = {
				{ label = "Phone", text = "To call", action = say("phone ") },
				{ label = "Watch", action = say("watch ") },
			} },
			{ label = "Help", action = say("help ") },
		}),
		ui.InputGroup("Address", text, {
			before = { "https://" },
			after = { { icon = "check" }, { label = "Clear", icon = "x", action = function() text.value = "" end } },
		}),
		Text(function() return log.value .. text.value end),
		Button("Type", function() text.value = "b" end),
	})
end)"#);
    app.press("Help");
    app.press("Products");
    app.press("Watch");
    assert_eq!(app.texts().last().map(String::as_str), Some("help watch a"));
    app.press("Type");
    app.press("Clear");
    assert_eq!(app.texts().last().map(String::as_str), Some("help watch "));
    app.assert_clean();
}

#[test]
fn bars_people_and_numbers_follow_their_states() {
    let mut app = run(r#"
local count = ui.state(1)
return App(function()
	return VStack({
		ui.WindowBar(Text("Top")),
		ui.NumericDisplay("Count", count, { digits = 4, base = "hexadecimal" }),
		ui.AvatarGroup("Team", { "Ana", { name = "Bo", initials = "B" } }),
		Button("More", function() count.value += 254 end),
		ui.StatusBar(function() return `{count.value} files` end, { { text = "UTF-8" } }),
	})
end)"#);
    app.press("More");
    let (snapshot, _) = app.host().semantics();
    let find = |name: &str| snapshot.iter().find(|entry| entry.node.name == name);
    let count = find("Count").expect("the number");
    assert_eq!(count.node.value.as_deref(), Some("FF"));
    for name in ["Top", "Team", "255 files"] {
        assert!(
            snapshot.iter().any(|entry| {
                entry.node.name.contains(name)
                    || entry
                        .node
                        .value
                        .as_deref()
                        .is_some_and(|text| text.contains(name))
            }),
            "{name}"
        );
    }
    app.assert_clean();
}

#[test]
fn a_wrong_item_names_its_problem() {
    for (view, problem) in [
        (
            r#"ui.Sidebar("A", ui.state(nil), { { items = { { icon = "file" } } } })"#,
            "the item needs a label",
        ),
        (
            r#"ui.NavigationMenu("A", { { label = "B" } })"#,
            "the item needs an action",
        ),
        (r#"ui.NumericDisplay("A", 1.5)"#, "expected a whole number"),
        (r#"ui.Questions("A", {}, print)"#, "at least one question"),
        (
            r#"ui.Messages("A", { { author = "Ana" } })"#,
            "the message needs a list of bubbles",
        ),
    ] {
        let app = run(&format!("return App(function() return {view} end)"));
        let errors = app.errors();
        assert!(
            errors.iter().any(|error| error.contains(problem)),
            "{view}: {errors:?}"
        );
    }
}
