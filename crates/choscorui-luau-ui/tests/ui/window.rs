use crate::harness::run;
use choscorui::compose::view::WindowAction;
use choscorui::core::{Size, TitleBar, WindowCommand, WindowLevel};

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
