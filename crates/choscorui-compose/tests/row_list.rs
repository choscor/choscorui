use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Binding, Button, Cx, Env, RowList, State, Text, View, ViewHost, move_rows,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    DesignTokens, Key, KeyEvent, NodeId, Point, PointerButton, PointerDetails, PointerEvent,
    SemanticAction, SemanticRole, Size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ROW: f64 = 20.0;
const NONE: ShortcutModifiers = ShortcutModifiers {
    command: false,
    control: false,
    option: false,
    shift: false,
};
const SHIFT: ShortcutModifiers = ShortcutModifiers {
    shift: true,
    ..NONE
};
const COMMAND: ShortcutModifiers = ShortcutModifiers {
    command: true,
    ..NONE
};
const OPTION: ShortcutModifiers = ShortcutModifiers {
    option: true,
    ..NONE
};

#[derive(Clone, Copy)]
struct Data {
    items: State<Vec<String>>,
    chosen: State<Vec<String>>,
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

struct Page {
    count: usize,
    single: bool,
    data: Rc<Cell<Option<Data>>>,
    log: Log,
}

impl View for Page {
    fn body(&self, cx: &mut Cx) -> impl View {
        let items = cx.state((0..self.count).map(|index| index.to_string()).collect());
        let chosen = cx.state(Vec::new());
        self.data.set(Some(Data { items, chosen }));
        let (opened, pressed) = (self.log.clone(), self.log.clone());
        let list = RowList::new(items, String::clone, ROW, move |item: &String| {
            let log = pressed.clone();
            let name = item.clone();
            (
                Text::new(format!("Row {item}")),
                Button::new(format!("Open {item}"), move || {
                    log.0.borrow_mut().push(format!("press {name}"));
                }),
            )
        })
        .on_activate(move |key| opened.0.borrow_mut().push(format!("open {key}")))
        .on_delete(move |keys| items.update(|items| items.retain(|item| !keys.contains(item))))
        .on_move(move |rows, to| items.update(|items| move_rows(items, rows, to)));
        if self.single {
            list.selected(Binding::new(
                move || chosen.get().first().cloned(),
                move |key: Option<String>| chosen.set(key.into_iter().collect()),
            ))
        } else {
            list.selection(chosen.binding())
        }
    }
}

struct Stage {
    host: ViewHost,
    data: Data,
    log: Log,
}

impl Stage {
    fn new(count: usize, single: bool) -> Self {
        let (data, log) = (Rc::new(Cell::new(None)), Log::default());
        let mut host = ViewHost::new(
            Size::new(300.0, 100.0),
            DesignTokens::light(),
            Env::default(),
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        host.mount(Page {
            count,
            single,
            data: data.clone(),
            log: log.clone(),
        });
        host.layout();
        assert_eq!(host.take_errors(), Vec::new());
        Self {
            host,
            data: data.get().unwrap(),
            log,
        }
    }

    fn down(&mut self, y: f64, modifiers: ShortcutModifiers, clicks: u32) {
        let details = PointerDetails {
            click_count: clicks,
            ..PointerDetails::default()
        };
        let event = PointerEvent::Down {
            position: Point::new(250.0, y),
            button: PointerButton::Primary,
        };
        self.host.pointer_with(event, modifiers, details);
    }

    fn up(&mut self, y: f64, modifiers: ShortcutModifiers) {
        let event = PointerEvent::Up {
            position: Point::new(250.0, y),
            button: PointerButton::Primary,
        };
        self.host.pointer(event, modifiers);
        self.host.layout();
    }

    fn click(&mut self, index: usize, modifiers: ShortcutModifiers) {
        let y = (index as f64 + 0.5) * ROW;
        self.down(y, modifiers, 1);
        self.up(y, modifiers);
    }

    fn drag(&mut self, from: f64, to: f64) {
        self.down(from, NONE, 1);
        self.host.pointer(
            PointerEvent::Move {
                position: Point::new(250.0, to),
            },
            NONE,
        );
        self.host.layout();
    }

    fn key(&mut self, key: Key, modifiers: ShortcutModifiers) -> bool {
        let event = KeyEvent::Down { key, repeat: false };
        let used = self.host.key(event, modifiers);
        self.host.layout();
        used
    }

    fn chosen(&self) -> Vec<String> {
        self.data.chosen.get()
    }

    fn order(&self) -> String {
        self.data.items.get().join(" ")
    }

    fn rows(&mut self) -> Vec<(NodeId, bool)> {
        let (snapshot, _) = self.host.semantics();
        snapshot
            .into_iter()
            .filter(|entry| entry.node.role == SemanticRole::ListItem)
            .map(|entry| (entry.id, entry.node.state.selected == Some(true)))
            .collect()
    }
}

#[test]
fn clicks_select_rows_like_a_desktop_list() {
    let mut stage = Stage::new(5, false);
    stage.click(1, NONE);
    assert_eq!(stage.chosen(), ["1"]);
    stage.click(3, SHIFT);
    assert_eq!(stage.chosen(), ["1", "2", "3"]);
    stage.click(2, COMMAND);
    assert_eq!(stage.chosen(), ["1", "3"]);
    stage.click(3, NONE);
    assert_eq!(stage.chosen(), ["3"]);
    let shown: Vec<bool> = stage.rows().into_iter().map(|(_, on)| on).collect();
    assert_eq!(shown, [false, false, false, true, false]);
    stage.down(10.0, NONE, 2);
    assert_eq!(*stage.log.0.borrow(), ["open 0"]);
}

#[test]
fn a_single_selection_holds_one_row() {
    let mut stage = Stage::new(5, true);
    stage.click(1, NONE);
    stage.click(3, SHIFT);
    assert_eq!(stage.chosen(), ["3"]);
    stage.click(3, COMMAND);
    assert!(stage.chosen().is_empty());
}

#[test]
fn a_control_in_a_row_works_without_selecting_the_row() {
    let mut stage = Stage::new(5, false);
    let button = stage.host.find("Open 2").unwrap();
    assert!(stage.host.perform(button, SemanticAction::Activate, None));
    assert_eq!(*stage.log.0.borrow(), ["press 2"]);
    let center = stage.host.tree().bounds(button).unwrap().center();
    for event in [
        PointerEvent::Down {
            position: center,
            button: PointerButton::Primary,
        },
        PointerEvent::Up {
            position: center,
            button: PointerButton::Primary,
        },
    ] {
        stage.host.pointer(event, NONE);
    }
    assert_eq!(*stage.log.0.borrow(), ["press 2", "press 2"]);
    assert!(stage.chosen().is_empty());
    let row = stage.rows()[4].0;
    assert!(stage.host.perform(row, SemanticAction::Activate, None));
    assert_eq!(stage.chosen(), ["4"]);
}

#[test]
fn the_keyboard_walks_extends_and_reveals_rows() {
    let mut stage = Stage::new(1_000, false);
    stage.click(0, NONE);
    for _ in 0..6 {
        assert!(stage.key(Key::ArrowDown, NONE));
    }
    assert_eq!(stage.chosen(), ["6"]);
    let row = stage.host.find("Row 6").unwrap();
    assert!(stage.host.tree().bounds(row).unwrap().max_y() <= 100.0);
    stage.key(Key::ArrowDown, SHIFT);
    stage.key(Key::ArrowDown, SHIFT);
    assert_eq!(stage.chosen(), ["6", "7", "8"]);
    stage.key(Key::PageUp, NONE);
    assert_eq!(stage.chosen(), ["4"]);
    stage.key(Key::End, NONE);
    assert_eq!(stage.chosen(), ["999"]);
    assert!(stage.host.find("Row 999").is_some());
    stage.key(Key::Enter, NONE);
    assert_eq!(*stage.log.0.borrow(), ["open 999"]);
    stage.key(Key::Character('a'), COMMAND);
    assert_eq!(stage.chosen().len(), 1_000);
    assert!(stage.rows().len() < 20);
    stage.key(Key::Delete, NONE);
    assert_eq!(stage.order(), "");
    assert!(!stage.key(Key::ArrowDown, NONE));
}

#[test]
fn a_drag_moves_the_selected_rows() {
    let mut stage = Stage::new(5, false);
    stage.click(0, NONE);
    stage.click(2, COMMAND);
    stage.drag(50.0, 99.0);
    stage.up(99.0, NONE);
    assert_eq!(stage.order(), "1 3 4 0 2");
    assert_eq!(stage.chosen(), ["0", "2"]);
    stage.drag(10.0, 45.0);
    assert!(stage.key(Key::Escape, NONE));
    stage.up(45.0, NONE);
    assert_eq!(stage.order(), "1 3 4 0 2");
    stage.drag(10.0, 25.0);
    stage.up(25.0, NONE);
    assert_eq!(stage.order(), "1 3 4 0 2");
}

#[test]
fn the_keyboard_moves_rows_and_stops_at_the_ends() {
    let mut stage = Stage::new(4, false);
    stage.click(1, NONE);
    stage.key(Key::ArrowDown, OPTION);
    assert_eq!(stage.order(), "0 2 1 3");
    for _ in 0..3 {
        stage.key(Key::ArrowDown, OPTION);
    }
    assert_eq!(stage.order(), "0 2 3 1");
    for _ in 0..5 {
        stage.key(Key::ArrowUp, OPTION);
    }
    assert_eq!(stage.order(), "1 0 2 3");
    assert_eq!(stage.chosen(), ["1"]);
}

#[test]
fn rows_land_before_the_target_position() {
    let moved = |rows: &[usize], to| {
        let mut items = vec!['a', 'b', 'c', 'd'];
        move_rows(&mut items, rows, to);
        items.into_iter().collect::<String>()
    };
    assert_eq!(moved(&[0], 2), "bacd");
    assert_eq!(moved(&[3], 0), "dabc");
    assert_eq!(moved(&[0, 2], 4), "bdac");
    assert_eq!(moved(&[1], 99), "acdb");
    assert_eq!(moved(&[], 1), "abcd");
}

struct Players(Rc<Cell<Option<State<i32>>>>);

impl View for Players {
    fn body(&self, cx: &mut Cx) -> impl View {
        let score = cx.state(3);
        self.0.set(Some(score));
        RowList::new(
            vec!["An", "Binh"],
            |name| *name,
            ROW,
            move |name| {
                (
                    Text::new(*name),
                    Text::new(move || format!("{} points", score.get())),
                )
            },
        )
    }
}

#[test]
fn the_text_in_a_row_names_it_and_stays_current() {
    let score = Rc::new(Cell::new(None));
    let mut host = ViewHost::new(
        Size::new(300.0, 100.0),
        DesignTokens::light(),
        Env::default(),
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(Players(score.clone()));
    let names = |host: &mut ViewHost| -> Vec<String> {
        let (snapshot, _) = host.semantics();
        let rows = snapshot
            .into_iter()
            .filter(|entry| entry.node.role == SemanticRole::ListItem);
        rows.map(|entry| entry.node.name).collect()
    };
    assert_eq!(names(&mut host), ["An, 3 points", "Binh, 3 points"]);
    score.get().unwrap().set(4);
    host.flush();
    assert_eq!(names(&mut host), ["An, 4 points", "Binh, 4 points"]);
}
