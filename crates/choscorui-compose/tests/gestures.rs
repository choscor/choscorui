use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Button, Drag, DragPhase, Env, Frame, Spacer, Text, VStack, View, ViewExt, ViewHost,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BaseColor, ColorScheme, CursorShape, DesignTokens, DragEvent, DragFormat, DragItem,
    DragOperation, DragOperations, GestureEvent, Point, PointerButton, PointerDetails,
    PointerEvent, Size, WheelUnit,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const NONE: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: false,
    command: false,
};

type Log = Rc<RefCell<Vec<String>>>;

struct Stage {
    host: ViewHost,
    log: Log,
}

impl Stage {
    fn new<V: View>(view: impl FnOnce(&Log) -> V) -> Self {
        let log = Log::default();
        let mut host = ViewHost::new(
            Size::new(200.0, 200.0),
            DesignTokens::new(BaseColor::default(), ColorScheme::Light),
            Env::default(),
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        host.mount(view(&log));
        host.layout();
        host.paint();
        Self { host, log }
    }

    fn down(&mut self, x: f64, y: f64, clicks: u32) {
        self.host.pointer_with(
            PointerEvent::Down {
                position: Point::new(x, y),
                button: PointerButton::Primary,
            },
            NONE,
            PointerDetails {
                click_count: clicks,
                ..PointerDetails::default()
            },
        );
    }

    fn up(&mut self, x: f64, y: f64) {
        self.host.pointer(
            PointerEvent::Up {
                position: Point::new(x, y),
                button: PointerButton::Primary,
            },
            NONE,
        );
    }

    fn click(&mut self, x: f64, y: f64, clicks: u32) {
        self.down(x, y, clicks);
        self.up(x, y);
    }

    fn move_to(&mut self, x: f64, y: f64) {
        self.host.pointer(
            PointerEvent::Move {
                position: Point::new(x, y),
            },
            NONE,
        );
    }

    fn take(&self) -> Vec<String> {
        self.log.take()
    }
}

fn note(log: &Log, text: &str) -> impl Fn() + use<> {
    let (log, text) = (log.clone(), text.to_owned());
    move || log.borrow_mut().push(text.clone())
}

fn write_drag(log: &Log) -> impl Fn(Drag) + use<> {
    let log = log.clone();
    move |drag| {
        let moved = drag.translation();
        log.borrow_mut()
            .push(format!("{:?} {},{}", drag.phase, moved.x, moved.y));
    }
}

#[test]
fn a_tap_belongs_to_the_innermost_view_and_a_control_keeps_its_own() {
    let mut stage = Stage::new(|log| {
        let (outer, inner, button) = (note(log, "outer"), note(log, "inner"), note(log, "button"));
        VStack::new((
            Text::new("a")
                .frame(Frame::size(200.0, 60.0))
                .on_tap(move |_| inner()),
            Button::new("b", button).frame(Frame::size(200.0, 60.0)),
            Spacer::new(),
        ))
        .frame(Frame::size(200.0, 200.0))
        .on_tap(move |_| outer())
    });
    let button = stage.host.find("b").unwrap();
    let button = stage.host.tree().bounds(button).unwrap().center();
    stage.click(100.0, 20.0, 1);
    stage.click(button.x, button.y, 1);
    stage.click(100.0, 190.0, 1);
    assert_eq!(stage.take(), ["inner", "button", "outer"]);

    stage.down(100.0, 20.0, 1);
    stage.up(100.0, 190.0);
    assert_eq!(stage.take(), ["outer"], "the view that holds both ends");
    stage.down(100.0, 20.0, 1);
    stage.up(300.0, 20.0);
    assert!(stage.take().is_empty(), "the pointer left every view");
}

#[test]
fn a_double_tap_and_a_tap_share_one_view() {
    let mut stage = Stage::new(|log| {
        let (one, two) = (note(log, "one"), note(log, "two"));
        Text::new("a")
            .frame(Frame::size(200.0, 200.0))
            .on_tap(move |_| one())
            .on_double_tap(move |_| two())
    });
    for clicks in 1..=4 {
        stage.click(50.0, 50.0, clicks);
    }
    assert_eq!(stage.take(), ["one", "two", "one", "two"]);
}

#[test]
fn a_drag_starts_after_a_small_distance_and_cancels_the_tap() {
    let mut stage = Stage::new(|log| {
        let (tap, drag) = (note(log, "tap"), write_drag(log));
        VStack::new((Text::new("a")
            .frame(Frame::size(60.0, 60.0))
            .on_tap(move |_| tap()),))
        .frame(Frame::size(200.0, 200.0))
        .on_drag(drag)
    });
    stage.down(100.0, 100.0, 1);
    stage.move_to(102.0, 100.0);
    stage.up(102.0, 100.0);
    assert_eq!(stage.take(), ["tap"]);

    stage.down(100.0, 100.0, 1);
    stage.move_to(110.0, 100.0);
    stage.move_to(500.0, 100.0);
    stage.up(500.0, 120.0);
    assert_eq!(
        stage.take(),
        ["Began 10,0", "Changed 400,0", "Ended 400,20"]
    );

    stage.down(100.0, 100.0, 1);
    stage.move_to(110.0, 100.0);
    stage.host.cancel_interaction();
    stage.up(110.0, 100.0);
    assert_eq!(stage.take(), ["Began 10,0", "Cancelled 10,0"]);
}

#[test]
fn a_drag_reports_points_per_second() {
    let velocity = Rc::new(Cell::new(Point::new(0.0, 0.0)));
    let seen = velocity.clone();
    let mut stage = Stage::new(|_| {
        Text::new("a")
            .frame(Frame::size(200.0, 200.0))
            .on_drag(move |drag| {
                if drag.phase == DragPhase::Ended {
                    seen.set(drag.velocity);
                }
            })
    });
    stage.host.advance(1.0);
    stage.down(10.0, 10.0, 1);
    for step in 1..=5 {
        stage.host.advance(1.0 + f64::from(step) * 0.02);
        stage.move_to(10.0 + f64::from(step) * 10.0, 10.0);
    }
    stage.up(60.0, 10.0);
    assert!((velocity.get().x - 500.0).abs() < 1e-6, "{velocity:?}");
}

#[test]
fn a_long_press_fires_at_its_deadline_instead_of_the_tap() {
    let mut stage = Stage::new(|log| {
        let (tap, long) = (note(log, "tap"), note(log, "long"));
        Text::new("a")
            .frame(Frame::size(200.0, 200.0))
            .on_tap(move |_| tap())
            .on_long_press(Duration::from_millis(500), move |_| long())
    });
    stage.host.advance(2.0);
    stage.down(50.0, 50.0, 1);
    assert_eq!(stage.host.next_deadline(), Some(2.5));
    stage.host.advance(2.4);
    assert!(stage.take().is_empty());
    stage.host.advance(2.5);
    stage.up(50.0, 50.0);
    assert_eq!(stage.take(), ["long"]);
    assert_eq!(stage.host.next_deadline(), None);
}

#[test]
fn hover_and_the_pointer_shape_follow_the_pointer() {
    let points: Rc<RefCell<Vec<Option<Point>>>> = Rc::default();
    let seen = points.clone();
    let mut stage = Stage::new(|log| {
        let log = log.clone();
        VStack::new((
            Text::new("a")
                .frame(Frame::size(200.0, 50.0))
                .cursor(CursorShape::Crosshair)
                .on_hover(move |over| log.borrow_mut().push(over.to_string()))
                .on_pointer_move(move |point| seen.borrow_mut().push(point)),
            Spacer::new(),
        ))
        .spacing(0.0)
        .frame(Frame::size(200.0, 200.0))
    });
    stage.move_to(20.0, 30.0);
    assert_eq!(stage.host.cursor(), CursorShape::Crosshair);
    stage.move_to(21.0, 30.0);
    stage.move_to(21.0, 150.0);
    stage.move_to(21.0, 151.0);
    assert_eq!(stage.host.cursor(), CursorShape::Arrow);
    assert_eq!(stage.take(), ["true", "false"]);
    assert_eq!(
        points.take(),
        [
            Some(Point::new(20.0, 30.0)),
            Some(Point::new(21.0, 30.0)),
            None
        ]
    );
}

#[test]
fn a_disabled_view_ignores_taps_and_touch_gestures_reach_the_view() {
    let mut stage = Stage::new(|log| {
        let tap = note(log, "tap");
        let (zoom, wheel) = (log.clone(), log.clone());
        VStack::new((Text::new("a")
            .frame(Frame::size(200.0, 50.0))
            .on_tap(move |_| tap())
            .disabled(true),))
        .frame(Frame::size(200.0, 200.0))
        .on_magnify(move |scale, _| zoom.borrow_mut().push(format!("zoom {scale}")))
        .on_wheel(move |event| {
            wheel.borrow_mut().push(format!("wheel {}", event.delta.y));
            true
        })
    });
    let position = Point::new(100.0, 100.0);
    stage.click(100.0, 100.0, 1);
    assert!(stage.host.gesture(
        GestureEvent::Magnify {
            position,
            scale: 1.5
        },
        NONE
    ));
    assert!(!stage.host.gesture(
        GestureEvent::Rotate {
            position,
            radians: 1.0
        },
        NONE
    ));
    stage.host.pointer(
        PointerEvent::Wheel {
            position,
            delta: Point::new(0.0, 3.0),
            unit: WheelUnit::Points,
        },
        NONE,
    );
    assert_eq!(stage.take(), ["zoom 1.5", "wheel 3"]);
}

#[test]
fn a_drop_reaches_the_innermost_view_that_takes_its_format() {
    let mut stage = Stage::new(|log| {
        let (files, text, hover) = (log.clone(), log.clone(), log.clone());
        VStack::new((Text::new("a")
            .frame(Frame::size(200.0, 50.0))
            .on_drop(&[DragFormat::Text], move |drop| {
                text.borrow_mut().push(format!("{:?}", drop.items));
            })
            .on_drop_hover(move |over| hover.borrow_mut().push(over.to_string())),))
        .frame(Frame::size(200.0, 200.0))
        .on_drop(&[DragFormat::Files], move |drop| {
            files
                .borrow_mut()
                .push(format!("file at {:?}", drop.position));
        })
    });
    assert_eq!(
        stage.host.drop_formats(),
        [DragFormat::Text, DragFormat::Files]
    );
    assert_eq!(stage.host.drop_regions().len(), 2);
    let inside = Point::new(100.0, 100.0);
    let enter = |format| DragEvent::Enter {
        position: inside,
        formats: vec![format],
        allowed: DragOperations::ALL,
    };
    let drop = |item| DragEvent::Drop {
        position: inside,
        items: vec![item],
        operation: DragOperation::Copy,
    };
    assert!(stage.host.drag(enter(DragFormat::Text)));
    assert!(stage.host.drag(drop(DragItem::Text("hi".to_owned()))));
    assert_eq!(stage.take(), ["true", "false", "[Text(\"hi\")]"]);

    assert!(stage.host.drag(enter(DragFormat::Files)));
    assert!(
        stage
            .host
            .drag(drop(DragItem::Files(vec!["/tmp/a".into()])))
    );
    assert_eq!(stage.take(), ["file at Point { x: 100.0, y: 100.0 }"]);

    assert!(!stage.host.drag(enter(DragFormat::Url)));
    assert!(!stage.host.drag(DragEvent::Leave));
    assert!(stage.take().is_empty());
}

#[test]
fn a_draggable_view_asks_for_a_drag_and_hears_how_it_ended() {
    let mut stage = Stage::new(|log| {
        let (tap, log) = (note(log, "tap"), log.clone());
        Text::new("a")
            .frame(Frame::size(200.0, 200.0))
            .on_tap(move |_| tap())
            .draggable(|| vec![DragItem::Text("card".to_owned())])
            .on_drag_ended(move |operation| log.borrow_mut().push(format!("{operation:?}")))
    });
    stage.down(50.0, 50.0, 1);
    assert_eq!(stage.host.take_drag_request(), None);
    stage.move_to(60.0, 50.0);
    let request = stage.host.take_drag_request().unwrap();
    assert_eq!(request.items, [DragItem::Text("card".to_owned())]);
    assert_eq!(request.position, Point::new(50.0, 50.0));
    assert_eq!(request.frame.size, Size::new(200.0, 200.0));
    stage.up(60.0, 50.0);
    stage.host.drag_ended(DragOperation::Move);
    stage.host.drag_ended(DragOperation::Move);
    assert_eq!(stage.take(), ["Move"]);
}
