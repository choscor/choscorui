use crate::harness::{Folder, PRELUDE, open, run};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{DisplayCommand, Key, Paint, SemanticAction};
use std::time::{Duration, Instant};

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    command: true,
    shift: false,
    option: false,
    control: false,
};

#[test]
fn a_state_moves_a_scroll_view_and_follows_it() {
    let mut app = run(r#"
return App(function()
	local at, target, left = ui.state(0), ui.state(nil :: any), ui.state(0)
	local rows = {}
	for index = 1, 50 do
		table.insert(rows, Text(`row {index}`):frame({ height = 20 }):scrollId(index))
	end
	rows.spacing = 0
	return VStack({
		Text(function() return `{at.value} {left.value}` end):frame({ height = 20 }),
		Button("Down", function() at.value = 100 end),
		Button("End", function() at.value = math.huge end),
		Button("Row", function() target.value = 11 end),
		ui.ScrollView({
			position = at,
			target = target,
			align = "start",
			onScroll = function(_, remaining) left.value = remaining end,
			VStack(rows),
		}):frame({ height = 200 }),
	})
end)"#);
    for (button, said) in [
        ("Down", "100 700"),
        ("End", "800 0"),
        ("Row", "200 600"),
        ("Row", "200 600"),
    ] {
        app.press(button);
        app.ui.update();
        app.ui.update();
        assert_eq!(app.texts()[0], said, "{button}");
    }
    app.assert_clean();
}

#[test]
fn a_list_selects_moves_and_deletes_rows_by_id() {
    let mut app = run(r#"
return App(function()
	local items = ui.state({ "a", "b", "hidden", "c" })
	local chosen = ui.state({} :: { string })
	return VStack({
		Text(function() return `{table.concat(items.value, "")} [{table.concat(chosen.value, "")}]` end),
		ui.List(items, function(item) return Text(function() return `Row {item.value}` end) end, {
			where = function(item) return item ~= "hidden" end,
			rowHeight = 20,
			selection = chosen,
			reorder = true,
			onDelete = function(ids)
				items:update(function(list)
					for _, id in ids do table.remove(list, table.find(list, id)) end
				end)
			end,
		}):frame({ height = 100 }),
	})
end)"#);
    let at = app.center("Row a");
    app.drag_by(at, 0.0, 0.0);
    assert_eq!(app.texts()[0], "abhiddenc [a]");
    app.key(
        Key::ArrowDown,
        ShortcutModifiers {
            option: true,
            ..ShortcutModifiers::default()
        },
    );
    assert_eq!(app.texts()[0], "bhiddenac [a]");
    app.key(Key::Backspace, ShortcutModifiers::default());
    assert!(app.texts()[0].starts_with("bhiddenc ["));
    app.assert_clean();
}

#[test]
fn markdown_opens_links_and_find_counts_matches() {
    let mut app = run(r##"
return App(function()
	local opened = ui.state("")
	return VStack({
		ui.Markdown("# Bear\n\nA bear reads [the bear](https://example.com/bear).", {
			onLink = function(url) opened.value = url end,
		}),
		Text(function() return `opened {opened.value}` end),
	}):findable()
end)"##);
    app.press("the bear");
    app.node("opened https://example.com/bear");
    app.key(Key::Character('f'), COMMAND);
    app.host().text("bear");
    app.ui.update();
    app.ui.update();
    app.node("1 of 4");
    app.assert_clean();
}

#[test]
fn an_image_starts_at_the_folder_of_the_app_and_says_why_it_failed() {
    let source = format!(
        "{PRELUDE}{}",
        r#"
return App(function()
	local problem = ui.state("waiting")
	return VStack({
		ui.Image("dot.png", "A dot", { onLoad = function(text) problem.value = text or "loaded" end }),
		ui.Image("gone.png", "Gone"),
		Text(function() return problem.value end),
	})
end)"#
    );
    let mut app = open(Folder::with(&[("main.luau", &source), ("dot.png", "")])).expect("it opens");
    let started = Instant::now();
    while app.texts() == ["waiting"] {
        assert!(started.elapsed() < Duration::from_secs(20), "still loading");
        app.host().advance(started.elapsed().as_secs_f64());
        app.ui.update();
        std::thread::yield_now();
    }
    assert_eq!(app.texts(), ["no image decoder is available"]);
    let errors = app.errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("no file is at gone.png"));
}

#[test]
fn a_scroll_view_fades_the_edge_that_hides_rows() {
    let mut app = run(r#"
return App(function()
	local rows = {}
	for index = 1, 50 do table.insert(rows, Text(`row {index}`)) end
	return ui.ScrollView({ fade = 24, VStack(rows) }):frame({ height = 200 })
end)"#);
    let list = app.host().paint();
    let fades = list.commands().iter().filter(|command| {
        matches!(
            command,
            DisplayCommand::FillPath { path, paint: Paint::LinearGradient { .. }, .. }
                if path.bounds().size.height == 24.0
        )
    });
    assert_eq!(fades.count(), 1);
    app.assert_clean();
}

#[test]
fn assistive_technology_reads_and_runs_what_a_script_describes() {
    let mut app = run(r#"
return App(function()
	local starred = ui.state(false)
	return VStack({
		Button("Letter", function() end)
			:accessibilityHint("Opens it")
			:accessibilityValue(function() return if starred.value then "starred" else "plain" end)
			:accessibilityAction(
				function() return if starred.value then "Unstar" else "Star" end,
				function() starred.value = not starred.value end
			),
		Text("decoration"):accessibilityHidden(),
	})
end)"#);
    assert_eq!(app.texts(), Vec::<String>::new());
    let letter = app.node("Letter");
    for (action, value) in [("Star", "plain"), ("Unstar", "starred")] {
        let (snapshot, _) = app.host().semantics();
        let entry = snapshot.iter().find(|entry| entry.id == letter).unwrap();
        assert_eq!(entry.node.description, "Opens it");
        assert_eq!(entry.node.value.as_deref(), Some(value));
        assert_eq!(entry.custom_actions, [action]);
        assert!(app.host().perform(letter, SemanticAction::Custom(0), None));
        app.ui.update();
    }
    app.assert_clean();
}
