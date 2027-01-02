use choscorui::Runtime;
use choscorui::compose::LoweredMenus;
use choscorui::compose::view::StoredValue;
use choscorui::compose::view::*;
use choscorui::controls::{EditCommand, EstimatedText, ShortcutModifiers};
use choscorui::core::{
    CompositionEvent, DesignTokens, Key, KeyEvent, Point, PointerButton, PointerEvent, Rect,
    SemanticAction, SettingsSchema, Size,
};
use choscorui::{DisplayCommand, MenuCommandId, MenuEntry};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone)]
struct Session {
    title: State<String>,
    pinned: State<bool>,
    volume: State<i32>,
}

struct Notes(Rc<Cell<Option<Session>>>);

impl View for Notes {
    fn body(&self, cx: &mut Cx) -> impl View {
        let session = Session {
            title: cx.stored("note.title", String::new()),
            pinned: cx.stored("note.pinned", false),
            volume: cx.stored("note.volume", 20),
        };
        self.0.set(Some(session.clone()));
        let (title, pinned) = (session.title, session.pinned);
        VStack::new((
            TextField::new("Title", title.binding()),
            Checkbox::new("Pinned", pinned.binding()),
            Slider::new("Volume", session.volume.binding()),
            Text::new(move || {
                let mark = if pinned.get() { "pinned" } else { "loose" };
                format!("{} is {mark}", title.get())
            }),
        ))
    }
}

struct Window {
    host: ViewHost,
    session: Session,
    storage: Storage,
}

impl Window {
    fn open(path: &Path) -> Self {
        let storage = Storage::open(SettingsSchema::new(1), path.to_owned());
        let mut env = Env::default();
        env.set_storage(storage.clone());
        let mut host = ViewHost::new(
            Size::new(320.0, 240.0),
            DesignTokens::light(),
            env,
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        let session = Rc::new(Cell::new(None));
        host.mount(Notes(session.clone()));
        let mut window = Self {
            host,
            session: session.take().unwrap(),
            storage,
        };
        window.frame();
        window
    }

    fn frame(&mut self) -> Vec<String> {
        self.host.flush();
        self.host.layout();
        let painted = self.host.paint();
        assert_eq!(self.host.take_errors(), []);
        assert_eq!(self.storage.take_errors(), []);
        painted
            .commands()
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawText { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn rect(&mut self, name: &str) -> Rect {
        let (snapshot, _) = self.host.semantics();
        let found = snapshot.into_iter().find(|entry| entry.node.name == name);
        found.unwrap_or_else(|| panic!("{name} shows")).bounds
    }

    fn drag(&mut self, from: Point, to: Point) {
        let button = PointerButton::Primary;
        for event in [
            PointerEvent::Move { position: from },
            PointerEvent::Down {
                position: from,
                button,
            },
            PointerEvent::Move { position: to },
            PointerEvent::Up {
                position: to,
                button,
            },
        ] {
            self.host.pointer(event, ShortcutModifiers::default());
            self.frame();
        }
    }

    fn key(&mut self, key: Key) {
        let down = KeyEvent::Down { key, repeat: false };
        self.host.key(down, ShortcutModifiers::default());
        self.host
            .key(KeyEvent::Up { key }, ShortcutModifiers::default());
        self.frame();
    }

    fn compose(&mut self, event: CompositionEvent) {
        assert!(self.host.composition(event));
        self.frame();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("choscorui-journey-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("settings.txt")
}

#[test]
fn what_a_person_enters_by_keyboard_input_method_and_pointer_survives_a_restart() {
    let path = scratch("restart");
    let mut window = Window::open(&path);

    let field = window.rect("Title").center();
    window.drag(field, field);
    assert!(window.host.text("Xin "));
    window.compose(CompositionEvent::Mark {
        text: "chaof".into(),
        selected_utf16: 5..5,
        replacement_utf16: None,
    });
    assert_eq!(window.session.title.get(), "Xin ");
    window.compose(CompositionEvent::Commit {
        text: "chào".into(),
        replacement_utf16: None,
    });
    window.key(Key::Tab);
    window.key(Key::Space);
    assert!(window.frame().contains(&"Xin chào is pinned".to_owned()));

    let slider = window.rect("Volume");
    let end = Point::new(slider.max_x() + 40.0, slider.center().y);
    window.drag(slider.center(), end);
    assert_eq!(window.session.volume.get(), 100);
    assert_eq!(window.storage.save(), Ok(true));
    drop(window);

    let mut reopened = Window::open(&path);
    assert!(reopened.frame().contains(&"Xin chào is pinned".to_owned()));
    assert_eq!(reopened.session.volume.get(), 100);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn undo_reaches_the_bound_state_and_the_saved_file() {
    let path = scratch("undo");
    let mut window = Window::open(&path);
    let field = window.host.find("Title").unwrap();
    assert!(window.host.perform(field, SemanticAction::Focus, None));
    window.host.text("draft");
    assert!(window.host.edit(EditCommand::SelectAll));
    window.host.text("final");
    window.frame();
    assert!(window.host.edit(EditCommand::Undo));
    window.frame();
    assert_eq!(window.session.title.get(), "draft");
    window.storage.save().unwrap();
    assert_eq!(Window::open(&path).session.title.get(), "draft");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn losing_the_window_focus_ends_a_drag() {
    let path = scratch("focus");
    let mut window = Window::open(&path);
    let slider = window.rect("Volume");
    let button = PointerButton::Primary;
    let none = ShortcutModifiers::default();
    let position = slider.center();
    window
        .host
        .pointer(PointerEvent::Down { position, button }, none);
    let held = window.session.volume.get();
    window.host.cancel_interaction();
    let position = Point::new(slider.max_x(), slider.center().y);
    window.host.pointer(PointerEvent::Move { position }, none);
    window.frame();
    assert_eq!(window.session.volume.get(), held);
}

#[test]
fn a_command_menu_reads_live_state_and_each_item_runs_its_own_action() {
    let runtime = Runtime::new();
    let count = runtime.property(0);
    let wide = runtime.property(false);
    let tab = runtime.property("notes");
    let command = ShortcutModifiers {
        command: true,
        shift: true,
        ..ShortcutModifiers::default()
    };
    let menu = {
        let (count, wide, tab) = (count.clone(), wide.clone(), tab.clone());
        CommandMenu::new("View", move |_: &Env| {
            let (shown, added, empty) = (count.clone(), count.clone(), count.clone());
            let (is_wide, set_wide) = (wide.clone(), wide.clone());
            let radio = |label: &'static str, value: &'static str| {
                let (read, write) = (tab.clone(), tab.clone());
                let binding = Binding::new(move || read.get(), move |next| write.set(next));
                MenuChoice::radio(label, binding, value)
            };
            vec![
                MenuChoice::label("Notes"),
                MenuChoice::action(
                    move || format!("Add to {}", shown.get()),
                    move || added.set(added.get() + 1),
                )
                .keyboard_shortcut('n', command),
                MenuChoice::separator(),
                MenuChoice::submenu(
                    "Layout",
                    vec![
                        MenuChoice::checkbox(
                            "Wide",
                            Binding::new(move || is_wide.get(), move |on| set_wide.set(on)),
                        ),
                        radio("Show notes", "notes"),
                        radio("Show tags", "tags"),
                    ],
                ),
                MenuChoice::action("Clear", || panic!("a disabled item ran"))
                    .disabled(move || empty.get() == 0),
            ]
        })
    };
    let lower =
        || LoweredMenus::lower(std::slice::from_ref(&menu), &Env::default()).expect("valid");
    let choose = |title: &str| {
        let menus = lower();
        let id = menus.model().find(title).expect("the item shows");
        menus.action(id).expect("the item has an action")();
    };
    let state = |title: &str| {
        let menus = lower();
        let id = menus.model().find(title).expect("the item shows");
        menus.model().state(id).unwrap().clone()
    };

    assert!(!state("Notes").enabled, "a label is not a command");
    let shortcut = state("Add to 0").shortcut.unwrap();
    assert_eq!(shortcut.key, "n");
    assert!(shortcut.modifiers.command && shortcut.modifiers.shift);
    assert!(!shortcut.modifiers.option && !shortcut.modifiers.control);
    assert!(!state("Clear").enabled);

    choose("Add to 0");
    assert_eq!(count.get(), 1);
    assert!(state("Add to 1").enabled && state("Clear").enabled);

    assert!(!state("Wide").checked);
    choose("Wide");
    assert!(wide.get() && state("Wide").checked);

    assert!(state("Show notes").checked && !state("Show tags").checked);
    choose("Show tags");
    assert_eq!(tab.get(), "tags");
    assert!(!state("Show notes").checked && state("Show tags").checked);

    let menus = lower();
    assert_eq!(menus.model().menus()[0].entries[2], MenuEntry::Separator);
    assert!(menus.action(MenuCommandId(0)).is_none());
    assert!(menus.action(MenuCommandId(99)).is_none());
}

struct Saved<T>(T, Rc<Cell<Option<State<T>>>>);

impl<T: StoredValue> View for Saved<T> {
    fn body(&self, cx: &mut Cx) -> impl View {
        self.1.set(Some(cx.stored("kind.value", self.0.clone())));
        Text::new("Saved")
    }
}

fn reopen<T: StoredValue + Default + std::fmt::Debug>(name: &str, default: T, value: T) {
    let path = scratch(name);
    let open = || {
        let storage = Storage::open(SettingsSchema::new(1), path.clone());
        let mut env = Env::default();
        env.set_storage(storage.clone());
        let mut host = ViewHost::new(
            Size::new(100.0, 100.0),
            DesignTokens::light(),
            env,
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        let state = Rc::new(Cell::new(None));
        host.mount(Saved(default.clone(), state.clone()));
        (host, storage, state.take().unwrap())
    };
    let (mut host, storage, state) = open();
    assert_eq!(state.get(), default, "{name} default");
    state.set(value.clone());
    host.flush();
    assert_eq!(storage.save(), Ok(true), "{name}");
    let (_host, storage, state) = open();
    assert_eq!(state.get(), value, "{name}");
    assert_eq!(storage.take_errors(), []);
}

#[test]
fn every_kind_of_stored_value_reads_back_from_the_file_unchanged() {
    reopen("bool", false, true);
    reopen("i64", 0, i64::MIN);
    reopen("i32", 0, i32::MIN);
    reopen("u32", 0, u32::MAX);
    reopen("u64", 0, 1_u64 << 62);
    reopen("usize", 0, 7_usize);
    reopen("whole", 0.5, 3.0);
    reopen("fraction", 0.0, 0.1 + 0.2);
    let text = " \"a\" = b\\\n\r\t# Tiếng Việt 👩‍👩‍👧 ".to_owned();
    reopen("text", "default".to_owned(), text.clone());
    reopen("no text", "default".to_owned(), String::new());
    reopen("list", Vec::new(), vec![String::new(), "a,b".into(), text]);
    reopen("no list", vec!["a".to_owned()], Vec::new());
    let frame = Rect::from_xywh(-1_440.0, 25.5, 640.0, 480.25);
    reopen("frame", Rect::from_xywh(0.0, 0.0, 1.0, 1.0), frame);
}
