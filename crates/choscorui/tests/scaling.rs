use choscorui::Property;
use choscorui::Runtime;
use choscorui::compose::view::*;
use choscorui::controls::{CanvasView, CommandItem, ControlKind, ShortcutModifiers, TextMeasure};
use choscorui::core::{
    Color, DesignTokens, ItemData, ItemShape, ItemStyle, Key, KeyEvent, ListStore, Point,
    PointerEvent, Rect, Role, Scene, SceneItem, SemanticAction, SemanticRole, Size, TextRun,
    TypeSpec, Value, WheelUnit,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Default)]
struct Meter {
    measured_bytes: Rc<Cell<usize>>,
    model_reads: Rc<Cell<usize>>,
}

fn add(counter: &Cell<usize>, amount: usize) {
    counter.set(counter.get() + amount);
}

impl TextMeasure for Meter {
    fn width(&self, text: &str, spec: &TypeSpec) -> f64 {
        add(&self.measured_bytes, text.len());
        text.chars().count() as f64 * spec.size * 0.5
    }

    fn run_width(&self, text: &str, run: &TextRun<'_>) -> f64 {
        add(&self.measured_bytes, text.len());
        text.chars().count() as f64 * run.size * 0.5
    }
}

struct Row(usize, Rc<Cell<usize>>);

impl ItemData for Row {
    fn data(&self, _: usize, role: Role) -> Value {
        add(&self.1, 1);
        match role {
            Role::Display | Role::Sort => Value::Text(format!("Row {:06}", self.0)),
            _ => Value::None,
        }
    }
}

type Input = (&'static str, fn(&mut ViewHost));

#[derive(Debug, Eq, PartialEq)]
struct Work {
    measured_bytes: usize,
    model_reads: usize,
    changed_nodes: usize,
    commands: usize,
    semantic_changes: usize,
}

struct Window {
    host: ViewHost,
    meter: Meter,
}

impl Window {
    fn open(runtime: Runtime, meter: &Meter, view: impl View) -> Self {
        let mut host = ViewHost::new(
            Size::new(400.0, 300.0),
            DesignTokens::light(),
            Env::default(),
            runtime,
            Rc::new(meter.clone()),
        );
        host.mount(view);
        let mut window = Self {
            host,
            meter: meter.clone(),
        };
        window.work(|_| {});
        window.work(|_| {});
        window
    }

    fn work(&mut self, input: impl FnOnce(&mut ViewHost)) -> Work {
        self.meter.measured_bytes.set(0);
        self.meter.model_reads.set(0);
        self.host.take_dirty_count();
        input(&mut self.host);
        self.host.flush();
        self.host.layout();
        let commands = self.host.paint().len();
        let (_, changes) = self.host.semantics();
        assert_eq!(self.host.take_errors(), []);
        Work {
            measured_bytes: self.meter.measured_bytes.get(),
            model_reads: self.meter.model_reads.get(),
            changed_nodes: self.host.take_dirty_count(),
            commands,
            semantic_changes: changes.len(),
        }
    }
}

fn press(host: &mut ViewHost, key: Key) {
    let down = KeyEvent::Down { key, repeat: false };
    host.key(down, ShortcutModifiers::default());
}

fn wheel(host: &mut ViewHost, distance: f64) {
    let event = PointerEvent::Wheel {
        position: Point::new(200.0, 150.0),
        delta: Point::new(0.0, distance),
        unit: WheelUnit::Points,
    };
    host.pointer(event, ShortcutModifiers::default());
}

fn column(rows: usize) -> (Window, Vec<Property<u32>>) {
    let runtime = Runtime::new();
    let values: Vec<Property<u32>> = (0..rows).map(|_| runtime.property(0)).collect();
    let shown = values.clone();
    let view = ScrollView::new(VStack::new(ForEach::new(
        (0..rows).collect::<Vec<_>>(),
        |row| *row,
        move |row: &usize| {
            let value = shown[*row].clone();
            Button::new(move || format!("{:03} edits", value.get()), || {})
        },
    )));
    (Window::open(runtime, &Meter::default(), view), values)
}

fn list(rows: usize) -> Window {
    let meter = Meter::default();
    let reads = meter.model_reads.clone();
    let runtime = Runtime::new();
    let selection = runtime.property(Vec::<usize>::new());
    let (get, set) = (selection.clone(), selection);
    let binding = Binding::new(move || get.get(), move |next| set.set(next));
    let model = move || {
        let mut store = ListStore::new(1);
        let items: Vec<Row> = (0..rows).map(|row| Row(row, reads.clone())).collect();
        store.insert(None, 0, items).unwrap();
        Box::new(store) as Box<dyn choscorui::core::ItemModel>
    };
    let mut window = Window::open(runtime, &meter, List::new("Rows", model, binding));
    let node = window.host.find("Rows").unwrap();
    window.work(|host| host.focus(Some(node)));
    window.work(|host| press(host, Key::ArrowDown));
    window
}

fn steps(window: &mut Window, inputs: &[Input]) -> Vec<(&'static str, Work)> {
    inputs
        .iter()
        .map(|(name, input)| (*name, window.work(input)))
        .collect()
}

const INPUTS: &[Input] = &[
    ("nothing", |_| {}),
    ("move the pointer", |host| {
        let position = Point::new(200.0, 40.0);
        host.pointer(
            PointerEvent::Move { position },
            ShortcutModifiers::default(),
        );
    }),
    ("press tab", |host| press(host, Key::Tab)),
    ("press down", |host| press(host, Key::ArrowDown)),
    ("scroll", |host| wheel(host, 1_200.0)),
];

#[test]
fn a_frame_of_a_column_costs_the_same_in_a_ten_times_longer_column() {
    let measure = |rows: usize| {
        let (mut window, values) = column(rows);
        let edit = window.work(|_| values[2].set(7));
        let hidden = window.work(|_| values[rows - 1].set(7));
        let mut work = steps(&mut window, INPUTS);
        work.extend([("edit a shown row", edit), ("edit a hidden row", hidden)]);
        work
    };
    assert_eq!(measure(300), measure(3_000));
}

#[test]
fn a_frame_of_a_list_costs_the_same_in_a_ten_times_longer_list() {
    let measure = |rows: usize| steps(&mut list(rows), INPUTS);
    let small = measure(5_000);
    assert_eq!(small, measure(50_000));
    for (name, work) in small {
        assert!(work.model_reads < 200, "{name}: {work:?}");
    }
}

#[test]
fn a_key_in_a_text_editor_measures_the_same_text_in_a_ten_times_longer_document() {
    let measure = |lines: usize| {
        let text = "The quick brown fox\n".repeat(lines);
        let runtime = Runtime::new();
        let value = runtime.property(text);
        let (get, set) = (value.clone(), value);
        let binding = Binding::new(move || get.get(), move |next| set.set(next));
        let view = TextEditor::new("Notes", binding);
        let mut window = Window::open(runtime, &Meter::default(), view);
        let node = window.host.find("Notes").unwrap();
        window.work(|host| {
            host.perform(node, SemanticAction::Focus, None);
        });
        window.work(|host| {
            host.text("x");
        })
    };
    assert_eq!(measure(100).measured_bytes, measure(1_000).measured_bytes);
}

fn walk(view: impl View, name: &str, key: Key) -> (usize, usize) {
    let mut window = Window::open(Runtime::new(), &Meter::default(), view);
    let host = &mut window.host;
    let node = host.find(name).unwrap();
    host.perform(node, SemanticAction::Focus, None);
    let mut focused = Vec::new();
    let mut published = 0;
    for _ in 0..60 {
        press(host, key);
        let (snapshot, _) = host.semantics();
        published = published.max(snapshot.len());
        let part = snapshot
            .into_iter()
            .find(|entry| entry.id == node && entry.part.is_some() && entry.focused);
        focused.push(part.map(|entry| entry.node.name));
    }
    assert_eq!(host.take_errors(), []);
    focused.dedup();
    (published, focused.len())
}

#[test]
fn a_command_palette_publishes_the_shown_items_of_a_ten_times_longer_list() {
    let measure = |count: usize| {
        let items: Vec<_> = (0..count)
            .map(|index| CommandItem::new(format!("Command {index:05}")))
            .collect();
        let view = Command::new("Commands", "Search", vec![("All".to_owned(), items)]);
        walk(view, "Commands", Key::ArrowDown)
    };
    let (published, moves) = measure(1_000);
    assert_eq!((published, moves), measure(10_000));
    assert!(published <= 40 && moves == 60, "{published}, {moves}");
}

#[test]
fn a_canvas_publishes_the_shown_items_of_a_ten_times_larger_scene() {
    let measure = |count: usize| {
        let view = Configured::custom(ControlKind::Canvas, move |_| {
            let mut scene = Scene::new();
            for index in 0..count {
                let (x, y) = ((index % 50) as f64 * 40.0, (index / 50) as f64 * 40.0);
                let shape = ItemShape::Rect(Rect::from_xywh(x, y, 28.0, 28.0));
                let style = ItemStyle::filled(Color::BLACK);
                let item = SceneItem::new(shape, style)
                    .named(format!("Node {index}"), SemanticRole::Button);
                scene.add(item).unwrap();
            }
            CanvasView::new("Canvas", Rect::from_xywh(0.0, 0.0, 400.0, 300.0)).hosted(scene)
        });
        walk(view, "Canvas", Key::Tab)
    };
    let (published, moves) = measure(1_000);
    assert_eq!((published, moves), measure(10_000));
    assert!(published <= 200 && moves == 60, "{published}, {moves}");
}
