use choscorui_compose::view::{
    Branch, Button, Env, FocusedValue, ForEach, Gathered, HStack, Menubar, Text, VStack, View,
    ViewExt, ViewHost, ViewModifier, WindowAction, WindowActions, WindowBar,
};
use choscorui_compose::{Property, Runtime};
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

fn tracked(runtime: &Runtime) -> (WindowActions, Property<WindowState>) {
    let state = runtime.property(WindowState {
        focused: true,
        ..WindowState::default()
    });
    let live = state.clone();
    let window = WindowActions::tracking(WindowStyle::default(), move || live.get());
    (window, state)
}

fn focus(host: &mut ViewHost, name: &str) {
    let node = host.find(name).unwrap();
    host.focus(Some(node));
    host.flush();
}

#[test]
fn the_innermost_focused_view_of_the_active_window_gives_the_value() {
    let runtime = Runtime::new();
    let document = FocusedValue::<String>::new(&runtime);
    let show = runtime.property(true);
    let editor = |name: &'static str| Button::new(name, || {});
    let build = |window: &WindowActions, title: &'static str, show: Property<bool>| {
        let extra = document.clone();
        let notes = VStack::new((
            editor("Body").focused_value(&document, format!("{title} body")),
            editor("Footer"),
            Branch::new(
                move || show.get(),
                move |shown| {
                    let value = "extra".to_owned();
                    shown.then(|| Button::new("Extra", || {}).focused_value(&extra, value))
                },
            ),
        ));
        let view = VStack::new((
            notes.focused_value(&document, format!("{title} notes")),
            editor("Aside"),
            Menubar::new("Menus", |_: &Env| Vec::new()),
        ))
        .window_value(&document, title.to_owned());
        host(window, runtime.clone(), view)
    };
    let (first, first_state) = tracked(&runtime);
    let (second, second_state) = tracked(&runtime);
    second_state.update(|state| state.focused = false);
    let mut one = build(&first, "one", show.clone());
    let mut two = build(&second, "two", show.clone());
    let value = || document.get_untracked().unwrap_or_default();
    assert_eq!(value(), "one");
    for (name, expected) in [
        ("Body", "one body"),
        ("Menus", "one body"),
        ("Footer", "one notes"),
        ("Extra", "extra"),
        ("Aside", "one"),
        ("Extra", "extra"),
    ] {
        focus(&mut one, name);
        assert_eq!(value(), expected, "{name}");
    }
    show.set(false);
    one.flush();
    assert_eq!(value(), "one", "a removed view takes its value with it");

    second_state.update(|state| state.focused = true);
    two.flush();
    first_state.update(|state| state.focused = false);
    one.flush();
    assert_eq!(value(), "two");
    drop((one, two));
    second_state.update(|state| state.focused = false);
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

struct Titled(Gathered<String>, &'static str);

impl ViewModifier for Titled {
    fn modify(self, content: impl View) -> impl View {
        VStack::new((Text::new(self.1), content)).gives(&self.0, self.1.to_owned())
    }
}

#[test]
fn a_parent_gathers_the_values_of_its_children_in_their_order() {
    let runtime = Runtime::new();
    let titles = Gathered::<String>::new(&runtime);
    let rows = runtime.property(vec!["b", "d"]);
    let last = runtime.property("end".to_owned());
    let (shown, listed, given) = (titles.clone(), rows.clone(), titles.clone());
    let end = last.clone();
    let view = VStack::new((
        Text::new(move || shown.get().join(" ")),
        Button::new("Body", || {}).modifier(Titled(titles.clone(), "first")),
        ForEach::new(
            move || listed.get(),
            |row| *row,
            move |row: &&'static str| Text::new(*row).gives(&given, (*row).to_owned()),
        ),
        Text::new("last").gives(&titles, move || end.get()),
    ));
    let mut host = host(&WindowActions::default(), runtime, view);
    let mut check = |expected: &str| {
        for _ in 0..2 {
            host.flush();
            host.layout();
        }
        assert_eq!(titles.get_untracked().join(" "), expected);
        assert!(host.find(expected).is_some(), "{expected}");
    };
    check("first b d end");
    rows.set(vec!["d", "a", "b"]);
    check("first d a b end");
    last.set("done".to_owned());
    check("first d a b done");
    rows.set(Vec::new());
    check("first done");
}
