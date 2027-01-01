use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Button, Env, HStack, Text, VStack, View, ViewHost, WindowAction, WindowActions, WindowBar,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BaseColor, ColorScheme, DesignTokens, Point, PointerButton, PointerDetails, PointerEvent, Size,
    WindowCommand, WindowLevel, WindowState, WindowStyle,
};
use std::rc::Rc;

fn host(window: &WindowActions, runtime: Runtime, view: impl View) -> ViewHost {
    let mut env = Env::default();
    env.set_window(window.clone());
    let mut host = ViewHost::new(
        Size::new(400.0, 200.0),
        DesignTokens::new(BaseColor::default(), ColorScheme::Light),
        env,
        runtime,
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    host
}

fn press(host: &mut ViewHost, position: Point, clicks: u32) {
    let button = PointerButton::Primary;
    let details = PointerDetails {
        click_count: clicks,
        ..PointerDetails::default()
    };
    for event in [
        PointerEvent::Down { position, button },
        PointerEvent::Up { position, button },
    ] {
        host.pointer_with(event, ShortcutModifiers::default(), details);
    }
}

fn drag(host: &mut ViewHost, from: Point) {
    let button = PointerButton::Primary;
    let to = Point::new(from.x + 30.0, from.y + 10.0);
    for event in [
        PointerEvent::Down {
            position: from,
            button,
        },
        PointerEvent::Move { position: to },
        PointerEvent::Move { position: to },
    ] {
        host.pointer(event, ShortcutModifiers::default());
    }
}

fn commands(window: &WindowActions) -> Vec<WindowCommand> {
    window
        .take()
        .into_iter()
        .map(|action| match action {
            WindowAction::Run(command) => command,
            other => panic!("{other:?} is not a command"),
        })
        .collect()
}

#[test]
fn an_empty_part_of_the_window_bar_moves_and_zooms_the_window() {
    let window = WindowActions::new();
    let bar = WindowBar::new(Button::new("Save", || {}));
    let mut host = host(
        &window,
        Runtime::new(),
        VStack::new((bar, Text::new("Page"))),
    );
    let button = host.find("Save").unwrap();
    let button = host.tree().bounds(button).unwrap().center();
    let empty = Point::new(300.0, button.y);

    drag(&mut host, button);
    assert_eq!(commands(&window), [], "the button keeps its own press");
    host.cancel_interaction();
    drag(&mut host, empty);
    assert_eq!(commands(&window), [WindowCommand::BeginDrag]);
    host.cancel_interaction();
    press(&mut host, empty, 1);
    press(&mut host, empty, 2);
    assert_eq!(commands(&window), [WindowCommand::Zoom]);
}

#[test]
fn the_window_bar_leaves_room_for_the_window_buttons() {
    let runtime = Runtime::new();
    let state = runtime.property(WindowState {
        title_bar_height: 52.0,
        buttons_width: 78.0,
        ..WindowState::default()
    });
    let live = state.clone();
    let window = WindowActions::tracking(WindowStyle::default(), move || live.get());
    let bar = HStack::new(WindowBar::new(Text::new("Title")));
    let mut host = host(&window, runtime, VStack::new((bar, Text::new("Page"))));
    let left = |host: &mut ViewHost, text: &str| {
        let node = host.find(text).unwrap();
        host.tree().bounds(node).unwrap().min_x()
    };
    assert!((left(&mut host, "Title") - 78.0).abs() < 0.5);
    state.update(|state| state.buttons_width = 0.0);
    host.flush();
    host.layout();
    assert!((left(&mut host, "Title") - 12.0).abs() < 0.5);
}

#[test]
fn restyling_adds_up_and_refuses_a_style_that_is_not_valid() {
    let window = WindowActions::new();
    assert!(window.restyle(|style| style.level = WindowLevel::Topmost));
    assert!(window.restyle(|style| style.opacity = 0.5));
    assert!(window.restyle(|style| style.opacity = 0.5));
    assert!(!window.restyle(|style| style.opacity = 2.0));
    let style = window.style();
    assert_eq!((style.level, style.opacity), (WindowLevel::Topmost, 0.5));
    let sent = commands(&window);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1], WindowCommand::Restyle(style));
}
