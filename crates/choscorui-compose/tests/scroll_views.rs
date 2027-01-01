use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Cx, Env, Frame, LazyVStack, ScrollAlign, ScrollMetrics, ScrollPosition, ScrollSnap,
    ScrollTarget, ScrollView, Text, VStack, View, ViewExt, ViewHost, with_animation,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    Animation, DesignTokens, Key, KeyEvent, Point, PointerEvent, Rect, Size, Space, WheelUnit,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const ROW: f64 = 20.0;
const VIEW: f64 = 100.0;

struct Feed {
    shape: Box<dyn Fn(Rows, ScrollPosition) -> ScrollView<Rows>>,
    position: Rc<Cell<Option<ScrollPosition>>>,
    count: Rc<dyn Fn() -> usize>,
}

type Rows = LazyVStack;

impl View for Feed {
    fn body(&self, cx: &mut Cx) -> impl View {
        let position = cx.scroll_position();
        self.position.set(Some(position));
        let count = self.count.clone();
        let rows = LazyVStack::new(
            move || count(),
            ROW,
            |index| Text::new(format!("Row {index}")),
        );
        (self.shape)(rows.spacing(0.0), position)
    }
}

struct Stage {
    host: ViewHost,
    position: ScrollPosition,
    time: f64,
}

fn stage(
    runtime: Runtime,
    count: impl Fn() -> usize + 'static,
    shape: impl Fn(Rows, ScrollPosition) -> ScrollView<Rows> + 'static,
) -> Stage {
    let position = Rc::new(Cell::new(None));
    let feed = Feed {
        shape: Box::new(shape),
        position: position.clone(),
        count: Rc::new(count),
    };
    let host = host(runtime, feed);
    Stage {
        host,
        position: position.get().unwrap(),
        time: 0.0,
    }
}

fn host(runtime: Runtime, view: impl View) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(200.0, VIEW),
        DesignTokens::light(),
        Env::default(),
        runtime,
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    assert_eq!(host.take_errors(), Vec::new());
    host
}

impl Stage {
    fn go(&mut self, target: ScrollTarget) {
        self.position.scroll_to(target);
        self.host.flush();
        self.host.layout();
    }

    fn wheel(&mut self, delta: f64) {
        wheel(&mut self.host, delta);
    }

    fn run(&mut self, seconds: f64) {
        let end = self.time + seconds;
        while self.time < end {
            self.time += 1.0 / 60.0;
            self.host.advance(self.time);
            self.host.layout();
        }
    }

    fn offset(&self) -> f64 {
        self.position.metrics().offset
    }

    fn top(&mut self, name: &str) -> f64 {
        bounds(&mut self.host, name).min_y()
    }
}

fn wheel(host: &mut ViewHost, delta: f64) {
    host.pointer(
        PointerEvent::Wheel {
            position: Point::new(50.0, 50.0),
            delta: Point::new(0.0, delta),
            unit: WheelUnit::Points,
        },
        ShortcutModifiers::default(),
    );
    host.layout();
}

fn bounds(host: &mut ViewHost, name: &str) -> Rect {
    let node = host.find(name).unwrap();
    host.tree().bounds(node).unwrap()
}

#[test]
fn a_position_reports_and_moves_the_scroll_offset() {
    let mut stage = stage(
        Runtime::new(),
        || 1_000,
        |rows, at| ScrollView::new(rows).position(at),
    );
    assert_eq!(
        stage.position.metrics(),
        ScrollMetrics {
            offset: 0.0,
            viewport: VIEW,
            content: 20_000.0
        }
    );
    stage.go(ScrollTarget::item(500).align(ScrollAlign::Start));
    assert_eq!(stage.offset(), 10_000.0);
    assert_eq!(stage.top("Row 500"), 0.0);
    stage.go(ScrollTarget::item(502));
    assert_eq!(stage.offset(), 10_000.0);
    stage.go(ScrollTarget::item(505));
    assert_eq!(stage.offset(), 10_020.0);
    stage.go(ScrollTarget::item(500).align(ScrollAlign::Center));
    assert_eq!(stage.offset(), 9_960.0);
    stage.go(ScrollTarget::END);
    assert!(stage.position.metrics().at_end());
    stage.go(ScrollTarget::START);
    stage.wheel(30.0);
    assert_eq!(stage.offset(), 30.0);
    stage.go(ScrollTarget::START);
    assert_eq!(stage.offset(), 0.0);
    stage.go(ScrollTarget::item(5_000));
    stage.go(ScrollTarget::offset(f64::NAN));
    assert_eq!(stage.offset(), 0.0);
}

#[test]
fn an_animated_scroll_travels_and_the_wheel_takes_over() {
    let mut stage = stage(
        Runtime::new(),
        || 100,
        |rows, at| ScrollView::new(rows).position(at),
    );
    let linear = Animation::linear(Duration::from_secs(1));
    with_animation(linear, || {
        stage.position.scroll_to(ScrollTarget::offset(600.0))
    });
    stage.run(0.5);
    let middle = stage.offset();
    assert!((200.0..400.0).contains(&middle), "{middle}");
    stage.wheel(-10.0);
    stage.run(1.0);
    assert_eq!(stage.offset(), middle - 10.0);
    with_animation(linear, || {
        stage.position.scroll_to(ScrollTarget::offset(600.0))
    });
    stage.run(1.2);
    assert_eq!(stage.offset(), 600.0);
}

#[test]
fn a_marked_view_is_a_target_and_reports_when_it_is_visible() {
    let seen: Rc<RefCell<Vec<bool>>> = Rc::default();
    let log = seen.clone();
    struct Page(Rc<Cell<Option<ScrollPosition>>>, Rc<RefCell<Vec<bool>>>);
    impl View for Page {
        fn body(&self, cx: &mut Cx) -> impl View {
            let position = cx.scroll_position();
            self.0.set(Some(position));
            let log = self.1.clone();
            ScrollView::new(
                VStack::new((
                    Text::new("Top").frame(choscorui_compose::view::Frame::size(50.0, 400.0)),
                    Text::new("Goal")
                        .scroll_id("goal")
                        .on_visible(move |shown| log.borrow_mut().push(shown)),
                    Text::new("Rest").frame(choscorui_compose::view::Frame::size(50.0, 400.0)),
                ))
                .spacing(0.0),
            )
            .position(position)
        }
    }
    let position = Rc::new(Cell::new(None));
    let mut host = host(Runtime::new(), Page(position.clone(), log));
    assert!(seen.borrow().is_empty());
    let position = position.get().unwrap();
    position.scroll_to(ScrollTarget::view("goal").align(ScrollAlign::Start));
    host.flush();
    host.layout();
    assert_eq!(bounds(&mut host, "Goal").min_y(), 0.0);
    position.scroll_to(ScrollTarget::view("missing"));
    position.scroll_to(ScrollTarget::START);
    host.flush();
    host.layout();
    assert_eq!(*seen.borrow(), [true, false]);
}

#[test]
fn the_end_asks_for_more_once_for_each_length() {
    let runtime = Runtime::new();
    let count = runtime.property(20usize);
    let (asked, rows) = (Rc::new(Cell::new(0)), count.clone());
    let counter = asked.clone();
    let mut stage = stage(
        runtime,
        move || rows.get(),
        move |rows, at| {
            let counter = counter.clone();
            ScrollView::new(rows)
                .position(at)
                .on_near_end(50.0, move || counter.set(counter.get() + 1))
        },
    );
    stage.wheel(200.0);
    assert_eq!(asked.get(), 0);
    stage.wheel(60.0);
    stage.wheel(10.0);
    assert_eq!(asked.get(), 1);
    count.set(40);
    stage.host.flush();
    stage.host.layout();
    assert_eq!(asked.get(), 1);
    stage.wheel(1_000.0);
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_log_follows_its_end_until_the_user_scrolls_away() {
    let runtime = Runtime::new();
    let count = runtime.property(20usize);
    let rows = count.clone();
    let mut stage = stage(
        runtime,
        move || rows.get(),
        |rows, at| ScrollView::new(rows).position(at).follow_end(),
    );
    assert!(stage.position.metrics().at_end());
    let grow = |stage: &mut Stage, to| {
        count.set(to);
        stage.host.flush();
        stage.host.layout();
    };
    grow(&mut stage, 30);
    assert_eq!(stage.offset(), 500.0);
    stage.wheel(-40.0);
    grow(&mut stage, 40);
    assert_eq!(stage.offset(), 460.0);
    stage.wheel(1_000.0);
    grow(&mut stage, 50);
    assert_eq!(stage.offset(), 900.0);
}

#[test]
fn a_snapping_view_rests_on_a_step() {
    let mut stage = stage(
        Runtime::new(),
        || 100,
        |rows, at| ScrollView::new(rows).position(at).snap(ScrollSnap::Page),
    );
    stage.wheel(70.0);
    stage.run(0.05);
    assert_eq!(stage.offset(), 70.0);
    stage.run(2.0);
    assert_eq!(stage.offset(), 100.0);
}

#[test]
fn a_bouncing_view_stretches_past_its_end_and_returns() {
    let mut stage = stage(
        Runtime::new(),
        || 10,
        |rows, at| ScrollView::new(rows).position(at).bounces(true),
    );
    let shift = |stage: &mut Stage| {
        let node = stage.host.find("Row 0").unwrap();
        let tree = stage.host.tree();
        let mut node = tree.parent(node).unwrap();
        while tree.pose(node).is_identity() {
            let Some(parent) = tree.parent(node) else {
                return 0.0;
            };
            node = parent;
        }
        tree.pose(node).offset.y
    };
    stage.wheel(-20.0);
    let pulled = shift(&mut stage);
    assert!(pulled > 0.0 && pulled < 20.0, "{pulled}");
    for _ in 0..50 {
        stage.wheel(-20.0);
    }
    assert!(shift(&mut stage) <= VIEW * 0.25);
    stage.run(2.0);
    assert_eq!(shift(&mut stage), 0.0);
    assert_eq!(stage.offset(), 0.0);
}

#[test]
fn hidden_indicators_keep_the_keyboard() {
    let mut stage = stage(
        Runtime::new(),
        || 100,
        |rows, at| ScrollView::new(rows).position(at).indicators(false),
    );
    let area = stage
        .host
        .semantics()
        .0
        .into_iter()
        .find(|entry| entry.node.role == choscorui_core::SemanticRole::ScrollArea);
    stage.host.focus(area.map(|area| area.id));
    stage.host.key(
        KeyEvent::Down {
            key: Key::End,
            repeat: false,
        },
        ShortcutModifiers::default(),
    );
    stage.host.layout();
    assert!(stage.position.metrics().at_end());
}

#[test]
fn a_scroll_view_with_a_fixed_frame_does_not_stretch_the_views_around_it() {
    let fixed = ScrollView::new(Text::new("Inside")).frame(Frame::size(80.0, 30.0));
    let group = VStack::new((fixed, Text::new("Below"))).spacing(Space::S0);
    let mut host = host(
        Runtime::new(),
        VStack::new((group, Text::new("Next group"))).spacing(Space::S0),
    );
    let mut top = |name: &str| {
        let node = host.find(name).unwrap();
        host.tree().bounds(node).unwrap()
    };
    assert_eq!(top("Next group").min_y(), top("Below").max_y());

    let tall = ScrollView::new(Text::new("Inside")).frame(Frame::new().width(80.0));
    let mut filled = self::host(
        Runtime::new(),
        VStack::new((VStack::new((tall, Text::new("Below"))), Text::new("Last"))),
    );
    let last = filled.find("Last").unwrap();
    assert!((filled.tree().bounds(last).unwrap().max_y() - VIEW).abs() < 0.5);
}
