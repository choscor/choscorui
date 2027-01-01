use choscorui_compose::Runtime;
use choscorui_compose::view::{Button, Env, Text, VStack, View, ViewHost};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    DesignTokens, DisplayCommand, Key, KeyEvent, Log, LogBuffer, LogLevel, LogSink, Point,
    PointerButton, PointerEvent, Size,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const TOGGLE: ShortcutModifiers = ShortcutModifiers {
    command: true,
    control: false,
    option: true,
    shift: false,
};

fn host_with(view: impl View, env: Env) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(400.0, 300.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.paint();
    host
}

fn toggle(host: &mut ViewHost) -> bool {
    host.key(
        KeyEvent::Down {
            key: Key::Character('i'),
            repeat: false,
        },
        TOGGLE,
    )
}

fn texts(host: &mut ViewHost) -> Vec<String> {
    host.paint()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::DrawText { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_shortcut_works_only_when_the_app_allows_the_inspector() {
    let mut host = host_with(Text::new("Hello"), Env::default());
    assert!(!toggle(&mut host));
    assert!(!host.is_inspecting());

    host.allow_inspector(true);
    assert!(toggle(&mut host));
    assert!(host.is_inspecting());
    assert!(host.needs_frame());
    assert!(toggle(&mut host));
    assert!(!host.is_inspecting());

    toggle(&mut host);
    host.allow_inspector(false);
    assert!(!host.is_inspecting());
}

#[test]
fn an_open_inspector_names_the_view_and_does_not_press_it() {
    let kept = LogBuffer::new(8);
    let mut env = Env::default();
    env.set_log(Log::new([(
        LogLevel::Info,
        Box::new(kept.clone()) as Box<dyn LogSink>,
    )]));
    let presses = Rc::new(Cell::new(0));
    let count = presses.clone();
    let mut host = host_with(
        VStack::new((Button::new("Save", move || count.set(count.get() + 1)),)),
        env,
    );
    let save = host
        .views()
        .into_iter()
        .find(|view| view.kind == "Button")
        .unwrap();
    assert_eq!(save.name, "Save");
    let centre = Point::new(
        save.bounds.min_x() + save.bounds.size.width / 2.0,
        save.bounds.min_y() + save.bounds.size.height / 2.0,
    );
    let click = |host: &mut ViewHost| {
        for event in [
            PointerEvent::Move { position: centre },
            PointerEvent::Down {
                position: centre,
                button: PointerButton::Primary,
            },
            PointerEvent::Up {
                position: centre,
                button: PointerButton::Primary,
            },
        ] {
            host.pointer(event, ShortcutModifiers::default());
        }
    };

    host.set_inspecting(true);
    click(&mut host);
    assert_eq!(presses.get(), 0);
    assert!(
        texts(&mut host)
            .iter()
            .any(|text| text.contains("Button “Save”"))
    );
    let records = kept.records();
    let picked = records
        .iter()
        .find(|record| record.message == "a view was picked")
        .unwrap();
    let path = picked.value("path").unwrap().to_string();
    assert!(path.contains("VStack > Button"), "{path}");

    host.set_inspecting(false);
    click(&mut host);
    assert_eq!(presses.get(), 1);
}

#[test]
fn an_open_inspector_shows_the_last_and_longest_frame() {
    let mut host = host_with(Text::new("Hello"), Env::default());
    host.record_frame(Duration::from_millis(900));
    for _ in 0..60 {
        host.record_frame(Duration::from_millis(4));
    }
    host.record_frame(Duration::from_millis(20));
    host.record_frame(Duration::from_millis(3));
    assert_eq!(texts(&mut host), ["Hello"]);

    host.set_inspecting(true);
    assert!(texts(&mut host).contains(&"Frame 3.0 ms, longest 20.0 ms".to_owned()));
}
