use crate::harness::{Running, run};
use choscorui::core::SemanticAction;

const PAGE: &str = r##"
return App(function()
	local page, slide, open = ui.state(1), ui.state(1), ui.state({ "Ports" })
	local log, problem = ui.state(""), ui.state(nil :: string?)
	local name, sizes = ui.state(""), ui.state({ 100 })
	return VStack({
		ui.Badge("New", { icon = "check" }),
		ui.Avatar("Lan Tran", "LT"),
		ui.Keys("cmd+k"),
		ui.Skeleton("Loading", { width = 80, height = 10 }),
		ui.Alert("Offline", "Check the cable", { kind = "error", actions = {
			{ label = "Retry", action = function() log.value ..= "retry " end },
		} }),
		ui.EmptyState("No files", "Add one", { icon = "x", actions = {
			{ label = "Add file", action = function() log.value ..= "add " end },
		} }),
		ui.Breadcrumb("Path", { "Home", "Music" }, function(index) log.value ..= `crumb{index} ` end),
		ui.Pagination("Pages", page, 9),
		ui.Carousel("Slides", slide, { "First", "Second" }),
		ui.Accordion("Help", open, {
			{ title = "Ports", text = "Use a cable" },
			{ title = "Power", text = "Press the button" },
		}, { multiple = true }),
		ui.GroupBox("Account", { ui.Text("inside") }),
		ui.Form({ ui.FormRow("City", ui.TextField("City field", name)) }),
		ui.Field("Email", ui.TextField("Email field", name), { description = "For news", error = problem }),
		ui.SplitView("Panes", sizes, { min = { 50, 50 }, ui.Text("left"), ui.Text("right") }):frame({ height = 40 }),
		Button("Fail", function() problem.value = "Write an address" end),
		Text(function()
			return `{page.value}|{slide.value}|{table.concat(open.value, "+")}|{log.value}|{sizes.value[1]}`
		end),
	})
end, { width = 800, height = 2000 })"##;

fn shown(app: &mut Running) -> String {
    app.texts().pop().expect("the summary")
}

#[test]
fn actions_and_states_of_the_display_controls_reach_the_script() {
    let mut app = run(PAGE);
    app.assert_clean();
    for name in ["Retry", "Add file", "Home", "Power"] {
        app.press(name);
    }
    for name in ["Pages", "Slides", "Panes"] {
        let node = app.node(name);
        assert!(app.host().perform(node, SemanticAction::Increment, None));
        app.ui.update();
    }
    assert_eq!(shown(&mut app), "2|2|Ports+Power|retry add crumb1 |110");
    app.assert_clean();
}

#[test]
fn a_field_shows_its_error_only_while_it_has_one() {
    let mut app = run(PAGE);
    assert!(!app.texts().contains(&"Write an address".to_owned()));
    app.press("Fail");
    assert!(app.texts().contains(&"Write an address".to_owned()));
    let field = app.node("Email field");
    let semantic = app.host().semantic(field).expect("a semantic node");
    assert!(semantic.description.contains("For news"), "{semantic:?}");
    app.assert_clean();
}

#[test]
fn a_form_puts_labels_and_controls_in_two_columns() {
    let mut app = run(r#"
return App(function()
	local text = ui.state("")
	return ui.Form({
		ui.FormRow("A", ui.TextField("first", text)),
		ui.FormRow("Long label", ui.TextField("second", text)),
	})
end)"#);
    let (first, second) = (app.node("first"), app.node("second"));
    let tree = app.host().tree();
    let (first, second) = (
        tree.bounds(first).expect("placed"),
        tree.bounds(second).expect("placed"),
    );
    assert_eq!(first.min_x(), second.min_x());
    assert!(first.max_y() <= second.min_y());
    app.assert_clean();
}

#[test]
fn a_split_view_needs_one_size_for_each_pane_but_the_last() {
    let app = run(r#"return App(function()
	return ui.SplitView("Panes", ui.state({ 1, 2 }), { Text("a"), Text("b") })
end)"#);
    assert!(app.errors()[0].contains("the state has 2 sizes for 2 panes"));
}

#[test]
fn a_timeline_gives_its_content_the_seconds_since_the_start() {
    let mut app = run(r#"
return App(function()
	return ui.Timeline(function(seconds)
		return Text(function() return math.floor(seconds.value) end)
	end)
end)"#);
    app.host().advance(10.0);
    app.host().advance(13.5);
    app.ui.update();
    assert_eq!(app.texts(), ["3"]);
    app.assert_clean();
}

const TOASTS: &str = r#"
return App(function()
	local log = ui.state("")
	local shown
	return VStack({
		Button("Show", function()
			shown = ui.toast({
				title = "Deleted",
				text = "One file",
				duration = false,
				action = { label = "Undo", run = function() log.value ..= "undo" end },
			})
		end),
		Button("Change", function() shown.update({ title = "Saved", kind = "success", duration = false }) end),
		Button("Hide", function() shown.dismiss() end),
		Button("Brief", function() ui.toast({ title = "Brief", duration = 1 }) end),
		Button("Wrong", function() ui.toast({ title = "Brief", kind = "bad" } :: any) end),
		Text(function() return log.value end),
	})
end, { width = 600, height = 600 })"#;

fn is_shown(app: &mut Running, name: &str) -> bool {
    app.host().find(name).is_some()
        || app
            .host()
            .semantics()
            .0
            .iter()
            .any(|entry| entry.node.name == name)
}

fn wait(app: &mut Running, until: f64) {
    for step in [0.5, 1.0] {
        app.host().advance(until - 1.0 + step);
        app.ui.update();
    }
}

#[test]
fn a_toast_runs_its_action_once_and_leaves() {
    let mut app = run(TOASTS);
    app.press("Show");
    wait(&mut app, 2.0);
    assert!(is_shown(&mut app, "Deleted"));
    app.press("Undo");
    wait(&mut app, 4.0);
    assert!(!is_shown(&mut app, "Deleted"));
    assert!(app.texts().contains(&"undo".to_owned()));
    app.assert_clean();
}

#[test]
fn a_script_changes_and_dismisses_its_toast() {
    let mut app = run(TOASTS);
    app.press("Show");
    wait(&mut app, 2.0);
    app.press("Change");
    wait(&mut app, 4.0);
    assert!(is_shown(&mut app, "Saved") && !is_shown(&mut app, "Undo"));
    app.press("Hide");
    wait(&mut app, 6.0);
    assert!(!is_shown(&mut app, "Saved"));
    app.press("Brief");
    wait(&mut app, 7.0);
    assert!(is_shown(&mut app, "Brief"));
    wait(&mut app, 10.0);
    app.assert_clean();
    app.press("Wrong");
    assert!(
        app.errors()[0].contains("ui.toast: kind: "),
        "{:?}",
        app.errors()
    );
}
