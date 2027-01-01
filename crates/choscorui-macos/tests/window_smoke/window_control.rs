use super::pump_until;
use choscorui_core::{
    Attention, Image, Point, Size, TitleBar, WindowBackdrop, WindowCommand, WindowLevel,
    WindowMaterial, WindowState, WindowStyle,
};
use choscorui_macos::{
    AppEvent, Application, DesktopError, StatusItem, Window, WindowEvent, WindowOptions, badge,
    misspelled, pointer_position, request_attention, screens, set_badge, set_progress,
    spelling_suggestions,
};
use std::path::PathBuf;
use std::time::Duration;

pub(super) fn check(app: &Application) {
    let mut window = app
        .create_window(
            WindowOptions::new("style", 360.0, 240.0)
                .title_bar(TitleBar::Overlay)
                .backdrop(WindowBackdrop::Material(WindowMaterial::Sidebar))
                .minimum_size(Size::new(200.0, 120.0)),
        )
        .unwrap();
    window.show();
    check_title_bar(&window);
    check_commands(app, &mut window);
    check_child(app, &window);
    check_dock();
    check_spelling(app);
    check_status_click(app);
    let screens = screens();
    assert!(screens[0].primary && screens[0].scale >= 1.0);
    assert!(screens[0].frame.size.height >= screens[0].usable.size.height);
    assert!(pointer_position().is_some());
}

fn check_title_bar(window: &Window) {
    let state = window.state();
    assert_eq!(state.content, state.frame.size, "{state:?}");
    assert!(state.title_bar_height > 20.0, "{state:?}");
    assert!(state.buttons_width > 50.0, "{state:?}");

    let mut style = WindowStyle {
        title_bar: TitleBar::Overlay,
        buttons_at: Some(Point::new(20.0, 18.0)),
        level: WindowLevel::Floating,
        opacity: 0.9,
        every_desktop: true,
        private: true,
        ..WindowStyle::default()
    };
    window.set_style(&style).unwrap();
    let moved = window.state();
    assert!(moved.title_bar_height > state.title_bar_height, "{moved:?}");

    style.title_bar = TitleBar::Hidden;
    window.set_style(&style).unwrap();
    let hidden = window.state();
    assert_eq!((hidden.title_bar_height, hidden.buttons_width), (0.0, 0.0));
    assert_eq!(hidden.content, hidden.frame.size);

    window.set_style(&WindowStyle::default()).unwrap();
    let standard = window.state();
    assert!(standard.content.height < standard.frame.size.height);
    style.opacity = 7.0;
    assert!(window.set_style(&style).is_err());
}

fn wait_for(app: &Application, window: &Window, done: impl Fn(&WindowState) -> bool) -> bool {
    pump_until(
        app,
        Duration::from_secs(20),
        Duration::from_millis(10),
        || done(&window.state()),
    );
    done(&window.state())
}

fn check_commands(app: &Application, window: &mut Window) {
    window.take_events();
    let mut frame = window.state().frame;
    frame.origin.x += 25.0;
    window.run(&WindowCommand::SetFrame(frame)).unwrap();
    assert!((window.state().frame.origin.x - frame.origin.x).abs() <= 1.0);
    let moved = |event: &WindowEvent| matches!(event, WindowEvent::Moved(at) if (at.x - frame.origin.x).abs() <= 1.0);
    assert!(window.take_events().iter().any(moved));
    let size = Size::new(300.0, 200.0);
    window.run(&WindowCommand::SetContentSize(size)).unwrap();
    assert_eq!(window.state().content, size);
    window.run(&WindowCommand::SetEdited(true)).unwrap();
    assert!(window.is_edited());
    let document = Some(PathBuf::from("/tmp/notes.txt"));
    window.run(&WindowCommand::SetDocument(document)).unwrap();
    window.run(&WindowCommand::SetDocument(None)).unwrap();
    assert!(
        window.run(&WindowCommand::BeginDrag).is_err(),
        "a drag needs a pressed button"
    );
    window.run(&WindowCommand::Hide).unwrap();
    assert!(!window.state().visible);
    window.run(&WindowCommand::Show).unwrap();
    assert!(window.state().visible);
    window.run(&WindowCommand::Minimize).unwrap();
    assert!(wait_for(app, window, |state| state.minimized));
    window.run(&WindowCommand::Focus).unwrap();
    assert!(wait_for(app, window, |state| !state.minimized));
}

fn check_child(app: &Application, window: &Window) {
    let mut child = app
        .create_window(WindowOptions::new("child", 200.0, 100.0))
        .unwrap();
    window.attach(&child);
    assert!(!child.is_visible());
    for _ in 0..2 {
        child.show();
        assert!(child.is_visible() && child.is_attached());
        child.run(&WindowCommand::Hide).unwrap();
        assert!(!child.is_visible());
    }
    child.show();
    child.close();
    assert!(!child.is_attached());
}

fn check_spelling(app: &Application) {
    pump_until(
        app,
        Duration::from_secs(60),
        Duration::from_millis(50),
        || misspelled("quik") != Err(DesktopError::Starting),
    );
    let text = "😀 The quik brown fox";
    let found = misspelled(text).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(&text[found[0].clone()], "quik");
    assert!(misspelled("The quick brown fox").unwrap().is_empty());
    assert!(
        spelling_suggestions("quik")
            .unwrap()
            .contains(&"quick".to_owned())
    );
}

fn check_dock() {
    set_badge(Some("3")).unwrap();
    assert_eq!(badge().unwrap().as_deref(), Some("3"));
    set_badge(None).unwrap();
    assert!(badge().unwrap().is_none_or(|text| text.is_empty()));
    set_progress(Some(0.25)).unwrap();
    set_progress(Some(0.75)).unwrap();
    set_progress(None).unwrap();
    request_attention(Attention::Once).unwrap();
}

fn check_status_click(app: &Application) {
    let mut item = StatusItem::new("").unwrap();
    let image = Image::from_rgba8(2, 1, vec![0, 0, 0, 255, 0, 0, 0, 255]).unwrap();
    item.set_image(Some(&image), true).unwrap();
    item.set_identifier("sync").unwrap();
    app.take_app_events();
    item.simulate_click();
    let clicked = app.take_app_events();
    assert!(
        matches!(&clicked[..], [AppEvent::StatusClicked { identifier, .. }] if identifier == "sync"),
        "{clicked:?}"
    );
}
