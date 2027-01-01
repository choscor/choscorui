use choscorui_compose::Runtime;
use choscorui_compose::view::{Cx, Env, Input, RowList, Text, VStack, View, ViewExt, ViewHost};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    Catalog, DesignTokens, Key, KeyConvention, KeyEvent, Locale, NodeId, PointerButton,
    PointerEvent, SemanticAction, Size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const CTRL: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: true,
    option: false,
    command: false,
};

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: false,
    command: true,
};

fn host(view: impl View, convention: Option<KeyConvention>) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(600.0, 400.0),
        DesignTokens::light(),
        Env::new(Rc::new(Catalog::new()), Locale::parse("en").unwrap()),
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    if let Some(convention) = convention {
        host.set_key_convention(convention);
    }
    host.mount(view);
    host.layout();
    assert_eq!(host.take_errors(), Vec::new());
    host
}

fn chord(host: &mut ViewHost, modifiers: ShortcutModifiers, key: Key) -> bool {
    let handled = host.key(KeyEvent::Down { key, repeat: false }, modifiers);
    host.key(KeyEvent::Up { key }, modifiers);
    host.layout();
    handled
}

fn saving(count: Rc<Cell<u32>>) -> impl View {
    Text::new("Document").keyboard_shortcut(Key::Character('s'), COMMAND, move || {
        count.set(count.get() + 1);
    })
}

#[test]
fn ctrl_s_runs_a_command_shortcut_on_pc_and_super_s_does_not() {
    let count = Rc::new(Cell::new(0));
    let mut pc = host(saving(count.clone()), Some(KeyConvention::Pc));
    assert_eq!(pc.key_convention(), KeyConvention::Pc);
    assert!(!chord(&mut pc, COMMAND, Key::Character('s')));
    assert_eq!(count.get(), 0, "Super never matches Command");
    assert!(chord(&mut pc, CTRL, Key::Character('s')));
    assert_eq!(count.get(), 1);
}

#[test]
fn a_new_host_runs_command_shortcuts_with_command() {
    let count = Rc::new(Cell::new(0));
    let mut mac = host(saving(count.clone()), None);
    assert_eq!(mac.key_convention(), KeyConvention::Mac);
    assert!(!chord(&mut mac, CTRL, Key::Character('s')));
    assert_eq!(count.get(), 0);
    assert!(chord(&mut mac, COMMAND, Key::Character('s')));
    assert_eq!(count.get(), 1);
}

struct Name;

impl View for Name {
    fn body(&self, cx: &mut Cx) -> impl View {
        let text = cx.state(String::from("hello world"));
        VStack::new((Input::new("Name", text.binding()),))
    }
}

fn value(host: &mut ViewHost) -> String {
    let node = host.find("Name").expect("the input");
    host.semantic(node).unwrap().value.unwrap_or_default()
}

#[test]
fn an_input_view_follows_the_pc_editing_keys() {
    let mut host = host(Name, Some(KeyConvention::Pc));
    let node = host.find("Name").expect("the input");
    assert!(host.perform(node, SemanticAction::Focus, None));
    chord(&mut host, CTRL, Key::ArrowLeft);
    host.text("big ");
    host.layout();
    assert_eq!(value(&mut host), "hello big world");
    chord(&mut host, ShortcutModifiers::default(), Key::Home);
    host.text(">");
    host.layout();
    assert_eq!(value(&mut host), ">hello big world");
    chord(&mut host, CTRL, Key::Character('z'));
    assert_eq!(value(&mut host), "hello big world");
    chord(&mut host, CTRL, Key::Character('y'));
    assert_eq!(value(&mut host), ">hello big world");
}

fn click(host: &mut ViewHost, node: NodeId, modifiers: ShortcutModifiers) {
    let position = host.tree().window_bounds(node).unwrap().center();
    let button = PointerButton::Primary;
    host.pointer(PointerEvent::Down { position, button }, modifiers);
    host.pointer(PointerEvent::Up { position, button }, modifiers);
    host.layout();
}

#[test]
fn a_tap_with_ctrl_reports_the_command_modifier_on_pc() {
    let seen = Rc::new(Cell::new(None));
    let tapped = seen.clone();
    let card = Text::new("Card").on_tap(move |tap| tapped.set(Some(tap.modifiers)));
    let mut pc = host(card, Some(KeyConvention::Pc));
    let card = pc.find("Card").unwrap();
    click(&mut pc, card, CTRL);
    assert_eq!(seen.get(), Some(COMMAND));
}

#[test]
fn ctrl_click_adds_a_row_to_the_selection_on_pc() {
    struct Rows(Rc<RefCell<Vec<u32>>>);

    impl View for Rows {
        fn body(&self, cx: &mut Cx) -> impl View {
            let rows = cx.state(vec![1_u32, 2, 3]);
            let chosen = cx.state(Vec::new());
            let seen = self.0.clone();
            cx.effect(move || *seen.borrow_mut() = chosen.get());
            RowList::new(
                rows,
                |row: &u32| *row,
                20.0,
                |row: &u32| Text::new(format!("Row {row}")),
            )
            .selection(chosen.binding())
        }
    }

    let chosen = Rc::new(RefCell::new(Vec::new()));
    let mut pc = host(Rows(chosen.clone()), Some(KeyConvention::Pc));
    let steps: [(&str, ShortcutModifiers, &[u32]); 3] = [
        ("Row 1", ShortcutModifiers::default(), &[1]),
        ("Row 3", CTRL, &[1, 3]),
        ("Row 2", COMMAND, &[2]),
    ];
    for (row, modifiers, expected) in steps {
        let row = pc.find(row).unwrap();
        click(&mut pc, row, modifiers);
        assert_eq!(*chosen.borrow(), expected);
    }
}
