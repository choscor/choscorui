use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Branch, Button, Edge, Env, Fill, ForEach, Frame, KeyframeAnimator, Keyframes, PhaseAnimator,
    Text, Timeline, Transition, VStack, View, ViewExt, ViewHost, with_animation,
    with_animation_then,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    Animation, BaseColor, Color, ColorScheme, DesignTokens, DisplayCommand, Point, PointerButton,
    PointerEvent, Size, Transform,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const SECOND: Duration = Duration::from_secs(1);

fn linear() -> Animation {
    Animation::linear(SECOND)
}

#[derive(Debug, PartialEq)]
struct Drawn {
    text: String,
    place: Point,
    opacity: f64,
}

struct Stage {
    host: ViewHost,
    time: f64,
}

impl Stage {
    fn new(runtime: &Runtime, view: impl View) -> Self {
        Self::with(
            DesignTokens::new(BaseColor::default(), ColorScheme::Light),
            runtime,
            view,
        )
    }

    fn with(tokens: DesignTokens, runtime: &Runtime, view: impl View) -> Self {
        let size = Size::new(400.0, 400.0);
        let text = Rc::new(EstimatedText);
        let mut host = ViewHost::new(size, tokens, Env::default(), runtime.clone(), text);
        host.mount(view);
        host.layout();
        host.paint();
        Self { host, time: 0.0 }
    }

    fn at(&mut self, time: f64) -> &mut Self {
        for now in [self.time, time] {
            self.host.flush();
            self.host.layout();
            self.host.advance(now);
        }
        self.time = time;
        self
    }

    fn texts(&mut self) -> Vec<Drawn> {
        let list = self.host.paint();
        let mut transforms = vec![Transform::IDENTITY];
        let mut opacities = vec![1.0];
        let mut drawn = Vec::new();
        for command in list.commands() {
            match command {
                DisplayCommand::PushTransform(own) => {
                    transforms.push(own.then(*transforms.last().unwrap()));
                }
                DisplayCommand::PopTransform => drop(transforms.pop()),
                DisplayCommand::PushOpacity(own) => opacities.push(own * opacities.last().unwrap()),
                DisplayCommand::PopOpacity => drop(opacities.pop()),
                DisplayCommand::DrawText { text, baseline, .. } => drawn.push(Drawn {
                    text: text.clone(),
                    place: transforms.last().unwrap().apply(*baseline),
                    opacity: *opacities.last().unwrap(),
                }),
                _ => {}
            }
        }
        drawn
    }

    fn text(&mut self, name: &str) -> Option<Drawn> {
        self.texts().into_iter().find(|drawn| drawn.text == name)
    }

    fn fill(&mut self) -> Option<Color> {
        let list = self.host.paint();
        list.commands().iter().find_map(|command| match command {
            DisplayCommand::FillRect { color, .. } => Some(*color),
            _ => None,
        })
    }

    fn width(&mut self, name: &str) -> f64 {
        self.host.layout();
        let node = self.host.find(name).unwrap();
        let frame = self.host.tree().parent(node).unwrap();
        self.host.tree().bounds(frame).unwrap().size.width
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.51, "{a} is not near {b}");
}

#[test]
fn only_a_change_inside_with_animation_moves_over_time() {
    let runtime = Runtime::new();
    let opacity = runtime.property(1.0);
    let live = opacity.clone();
    let mut stage = Stage::new(&runtime, Text::new("dot").opacity(move || live.get()));
    opacity.set(0.5);
    assert_eq!(stage.at(0.0).text("dot").unwrap().opacity, 0.5);
    assert!(!stage.host.needs_frame());

    with_animation(linear(), || opacity.set(1.0));
    near(stage.at(0.5).text("dot").unwrap().opacity * 100.0, 75.0);
    assert!(stage.host.needs_frame());
    with_animation(None, || opacity.set(0.0));
    assert_eq!(stage.at(0.6).text("dot").unwrap().opacity, 0.0);
    assert!(!stage.host.needs_frame());
}

#[test]
fn a_new_target_continues_from_the_shown_value() {
    let runtime = Runtime::new();
    let offset = runtime.property(Point::new(0.0, 0.0));
    let live = offset.clone();
    let view = Text::new("dot")
        .offset(move || live.get())
        .animation(linear());
    let mut stage = Stage::new(&runtime, view);
    let home = stage.text("dot").unwrap().place.x;
    offset.set(Point::new(100.0, 0.0));
    near(stage.at(0.5).text("dot").unwrap().place.x - home, 50.0);
    offset.set(Point::new(0.0, 0.0));
    near(stage.at(1.0).text("dot").unwrap().place.x - home, 25.0);
    near(stage.at(2.0).text("dot").unwrap().place.x - home, 0.0);
}

#[test]
fn size_and_color_animate_and_end_on_the_exact_value() {
    let runtime = Runtime::new();
    let on = runtime.property(false);
    let (a, b) = (on.clone(), on.clone());
    let (black, white) = (Color::rgb8(0, 0, 0), Color::rgb8(255, 255, 255));
    let view = Text::new("box")
        .single_line()
        .frame(move || Frame::new().width(if a.get() { 300.0 } else { 100.0 }))
        .background(move || Fill::Color(if b.get() { white } else { black }));
    let mut stage = Stage::new(&runtime, view);
    assert_eq!((stage.width("box"), stage.fill()), (100.0, Some(black)));
    with_animation(linear(), || on.set(true));
    stage.at(0.5);
    near(stage.width("box"), 200.0);
    near(f64::from(stage.fill().unwrap().red), 128.0);
    stage.at(1.0);
    assert_eq!((stage.width("box"), stage.fill()), (300.0, Some(white)));
}

#[test]
fn a_scaled_button_takes_clicks_where_it_is_drawn() {
    let runtime = Runtime::new();
    let presses = Rc::new(Cell::new(0));
    let count = presses.clone();
    let view = VStack::new(
        Button::new("Go", move || count.set(count.get() + 1))
            .offset(Point::new(150.0, 200.0))
            .scale(2.0)
            .rotation(std::f64::consts::PI),
    );
    let mut stage = Stage::new(&runtime, view);
    let node = stage.host.find("Go").unwrap();
    let plain = stage.host.tree().bounds(node).unwrap();
    let shown = stage.host.tree().window_bounds(node).unwrap();
    near(shown.size.width, plain.size.width * 2.0);
    let mut click = |position: Point| {
        for event in [
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            },
            PointerEvent::Up {
                position,
                button: PointerButton::Primary,
            },
        ] {
            stage.host.pointer(event, ShortcutModifiers::default());
        }
        presses.get()
    };
    assert_eq!(click(plain.center()), 0);
    assert_eq!(
        click(Point::new(shown.min_x() + 3.0, shown.min_y() + 3.0)),
        1
    );
}

#[test]
fn a_completion_runs_once_after_the_last_change_ends() {
    let runtime = Runtime::new();
    let opacity = runtime.property(1.0);
    let live = opacity.clone();
    let mut stage = Stage::new(&runtime, Text::new("dot").opacity(move || live.get()));
    let ended = Rc::new(Cell::new(0));
    let count = ended.clone();
    with_animation_then(
        linear(),
        || opacity.set(0.0),
        move || count.set(count.get() + 1),
    );
    stage.at(0.9);
    assert_eq!(ended.get(), 0);
    stage.at(1.0).at(2.0);
    assert_eq!(ended.get(), 1);
}

#[test]
fn a_view_arrives_and_leaves_with_its_transition() {
    let runtime = Runtime::new();
    let page = runtime.property("one");
    let live = page.clone();
    let view = Branch::new(
        move || live.get(),
        |name: &&'static str| {
            Text::new(*name).transition(
                Transition::fade()
                    .and(Transition::move_from(Edge::Trailing))
                    .animation(linear()),
            )
        },
    );
    let mut stage = Stage::new(&runtime, view);
    let home = stage.text("one").unwrap();
    assert_eq!(home.opacity, 1.0);
    page.set("two");
    stage.at(0.25);
    let (one, two) = (stage.text("one").unwrap(), stage.text("two").unwrap());
    near(one.opacity * 100.0, 75.0);
    near(two.opacity * 100.0, 25.0);
    assert!(one.place.x > home.place.x && two.place.x > one.place.x);
    assert!(stage.host.find("one").is_none());

    page.set("three");
    stage.at(0.5);
    near(stage.text("two").unwrap().opacity * 100.0, 18.75);
    stage.at(3.0);
    let names: Vec<_> = stage.texts().into_iter().map(|drawn| drawn.text).collect();
    assert_eq!(names, ["three"]);
    assert!(!stage.host.needs_frame());
}

#[test]
fn rows_slide_to_a_new_order_and_removed_rows_fade() {
    let runtime = Runtime::new();
    let rows = runtime.property(vec!["a", "b", "c"]);
    let live = rows.clone();
    let view = VStack::new(ForEach::new(
        move || live.get(),
        |row: &&'static str| *row,
        |row: &&'static str| {
            Text::new(*row)
                .transition(Transition::fade().animation(linear()))
                .layout_animation(linear())
        },
    ));
    let mut stage = Stage::new(&runtime, view);
    let y = |stage: &mut Stage, name: &str| stage.text(name).unwrap().place.y;
    let (a, b, c) = (y(&mut stage, "a"), y(&mut stage, "b"), y(&mut stage, "c"));
    rows.set(vec!["c", "a"]);
    stage.at(0.0);
    near(y(&mut stage, "c"), c);
    near(y(&mut stage, "b"), b);
    stage.at(0.5);
    assert!(y(&mut stage, "c") < c && y(&mut stage, "a") > a);
    near(stage.text("b").unwrap().opacity * 100.0, 50.0);
    stage.at(1.0);
    assert!(y(&mut stage, "c") < y(&mut stage, "a"));
    assert!(stage.text("b").is_none());
}

#[test]
fn a_matched_view_grows_out_of_the_one_it_replaces() {
    let runtime = Runtime::new();
    let open = runtime.property(false);
    let live = open.clone();
    let view = Branch::new(
        move || live.get(),
        |open: &bool| {
            let side = if *open { 200.0 } else { 50.0 };
            Text::new("hero")
                .frame(Frame::size(side, side))
                .animation(linear())
                .matched_geometry("hero")
        },
    );
    let mut stage = Stage::new(&runtime, view);
    let small = stage.text("hero").unwrap().place;
    open.set(true);
    stage.at(0.0);
    let start = stage.text("hero").unwrap().place;
    let end = stage.at(1.0).text("hero").unwrap().place;
    assert!((start.x - small.x).abs() < 30.0);
    assert!((start.y - end.y).abs() > 10.0 || (start.x - end.x).abs() > 10.0);
}

#[test]
fn reduced_motion_jumps_to_the_end() {
    let runtime = Runtime::new();
    let shown = runtime.property(true);
    let live = shown.clone();
    let view = Branch::new(
        move || live.get(),
        |shown: &bool| {
            Text::new(if *shown { "yes" } else { "no" })
                .transition(Transition::fade().animation(linear()))
        },
    );
    let mut tokens = DesignTokens::new(BaseColor::default(), ColorScheme::Light);
    tokens.motion.reduced = true;
    let mut stage = Stage::with(tokens, &runtime, view);
    shown.set(false);
    let texts = stage.at(0.0).texts();
    assert_eq!(texts.len(), 1);
    assert_eq!((texts[0].text.as_str(), texts[0].opacity), ("no", 1.0));
}

#[test]
fn a_timeline_reports_time_and_sleeps_between_periods() {
    let runtime = Runtime::new();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let view = Timeline::every(SECOND, move |time| {
        Text::new(move || {
            log.borrow_mut().push(time.get());
            time.get().to_string()
        })
    });
    let mut stage = Stage::new(&runtime, view);
    stage.at(0.5);
    assert!(!stage.host.needs_frame() || stage.host.next_deadline().is_some());
    assert_eq!(stage.host.next_deadline(), Some(1.0));
    stage.at(1.0).at(3.2);
    assert_eq!(*seen.borrow(), [0.0, 1.0, 3.0]);
    assert_eq!(stage.host.next_deadline(), Some(4.0));
}

#[test]
fn phases_cycle_and_a_trigger_runs_them_once() {
    let runtime = Runtime::new();
    let view = PhaseAnimator::new(
        [1.0, 0.0],
        |_| linear(),
        |phase| Text::new("pulse").opacity(move || phase.get()),
    );
    let mut stage = Stage::new(&runtime, view);
    near(stage.at(0.5).text("pulse").unwrap().opacity * 100.0, 50.0);
    stage.at(1.0);
    near(stage.at(1.5).text("pulse").unwrap().opacity * 100.0, 50.0);

    let taps = runtime.property(0_u64);
    let live = taps.clone();
    let view = PhaseAnimator::new(
        [1.0, 0.0],
        |_| linear(),
        |phase| Text::new("pulse").opacity(move || phase.get()),
    )
    .trigger(move || live.get());
    let mut stage = Stage::new(&runtime, view);
    assert_eq!(stage.at(0.5).text("pulse").unwrap().opacity, 1.0);
    taps.set(1);
    near(stage.at(1.0).text("pulse").unwrap().opacity * 100.0, 50.0);
    for time in [1.5, 2.0, 2.5, 3.0, 4.0] {
        stage.at(time);
    }
    assert_eq!(stage.text("pulse").unwrap().opacity, 1.0);
    assert!(!stage.host.needs_frame());
    assert_eq!(stage.host.next_deadline(), None);
}

#[test]
fn keyframes_play_in_order() {
    let frames = Keyframes::new(0.0)
        .to(100.0, linear())
        .hold(SECOND)
        .jump(10.0)
        .to(20.0, linear());
    assert_eq!(frames.seconds(), 3.0);
    let values = [0.5, 1.5, 2.0, 2.5, 9.0].map(|time| frames.value(time));
    assert_eq!(values, [50.0, 100.0, 10.0, 15.0, 20.0]);

    let runtime = Runtime::new();
    let view = KeyframeAnimator::new(Keyframes::new(1.0).to(0.0, linear()), |value| {
        Text::new("dot").opacity(move || value.get())
    });
    let mut stage = Stage::new(&runtime, view);
    near(stage.at(0.25).text("dot").unwrap().opacity * 100.0, 75.0);
    near(stage.at(1.5).text("dot").unwrap().opacity * 100.0, 50.0);
}
