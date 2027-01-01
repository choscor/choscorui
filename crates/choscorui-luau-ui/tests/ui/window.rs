use crate::harness::{Folder, PRELUDE, open_in, run};
use choscorui::compose::view::{Env, WindowAction, WindowActions};
use choscorui::core::{Size, TitleBar, WindowCommand, WindowLevel, WindowState, WindowStyle};

#[test]
fn actions_control_the_window() {
    let mut app = run(r#"
return App(function()
	return VStack({
		Button("Go", function()
			ui.window.center()
			ui.window.setFullScreen(true)
			ui.window.resize({ width = 640, height = 480 })
			ui.window.restyle({ level = "floating", titleBar = "overlay", opacity = 0.5 })
			ui.window.close()
		end),
		Text(function() return `full {ui.window.state().fullScreen}` end),
	})
end, { window = { resizable = false } })"#);
    app.press("Go");
    assert_eq!(app.texts(), ["full false"]);
    let actions = app.host().env().window().take();
    let [
        center,
        full,
        size,
        WindowAction::Run(WindowCommand::Restyle(style)),
        close,
    ] = actions.as_slice()
    else {
        panic!("unexpected actions: {actions:?}");
    };
    assert_eq!(*center, WindowAction::Run(WindowCommand::Center));
    assert_eq!(*full, WindowAction::Run(WindowCommand::SetFullScreen(true)));
    assert_eq!(
        *size,
        WindowAction::Run(WindowCommand::SetContentSize(Size::new(640.0, 480.0)))
    );
    assert_eq!(style.level, WindowLevel::Floating);
    assert_eq!(style.title_bar, TitleBar::Overlay);
    assert_eq!(*close, WindowAction::RequestClose);
    app.assert_clean();
}

#[test]
fn a_wrong_window_value_names_the_line_of_the_call() {
    let body = r#"
return App(function()
	return Button("Go", function()
		ui.window.restyle({ level = "flaoting" })
	end)
end)"#;
    let mut app = run(body);
    app.press("Go");
    let errors = app.errors();
    let line = crate::harness::line_of(body, "flaoting");
    assert!(
        errors[0].starts_with(&format!("main.luau:{line}: "))
            && errors[0].contains("did you mean \"floating\"?"),
        "{errors:?}"
    );
}

#[test]
fn a_command_reads_what_the_focused_view_offers() {
    let mut env = Env::default();
    let state = WindowState {
        focused: true,
        ..WindowState::default()
    };
    env.set_window(WindowActions::tracking(WindowStyle::default(), state));
    let source = format!(
        "{PRELUDE}{}",
        r#"
local note = ui.focusedValue()
return App(function()
	return VStack({
		Text(function() return `on {note.value}` end),
		Button("First", function() end):focusedValue(note, "one"),
		Button("Second", function() end):focusedValue(note, function() return "two" end),
		Button("Plain", function() end),
		Button("Wrong", function() end):focusedValue("note", 1),
	}):windowValue(note, "window")
end)"#
    );
    let folder = Folder::with(&[("main.luau", &source)]);
    let mut app = open_in(folder, |app| app, env).expect("the app opens");
    assert_eq!(app.texts()[0], "on window");
    for (name, said) in [
        ("First", "on one"),
        ("Second", "on two"),
        ("Plain", "on window"),
    ] {
        let node = app.node(name);
        app.host().focus(Some(node));
        app.ui.update();
        assert_eq!(app.texts()[0], said, "{name}");
    }
    let problems = app.problems.borrow();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].message.contains("ui.focusedValue()"));
}

#[test]
fn a_script_gathers_the_values_of_the_views_inside() {
    let mut app = run(r#"
local titles = ui.gathered()
local more = ui.state(false)
return App(function()
	return VStack({
		Text(function() return table.concat(titles.value, ",") end),
		Text("x"):gives(titles, "one"),
		ui.Show(more, function() return Text("y"):gives(titles, "two") end),
		Button("More", function() more.value = true end):gives(titles, function() return "three" end),
		Text("z"):gives(more, 1),
	})
end)"#);
    assert_eq!(app.texts()[0], "one,three");
    app.press("More");
    assert_eq!(app.texts()[0], "one,two,three");
    let problems = app.problems.borrow();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].message.contains("ui.gathered()"));
}
