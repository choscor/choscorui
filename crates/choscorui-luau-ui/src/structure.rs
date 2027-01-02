use crate::motion;
use crate::node::{Node, build, child};
use crate::parse::{self, Parsed, field};
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Binding, Cx, Field, Form, FormRow, GroupBox, KeyframeAnimator, Keyframes, Resizable,
    State, Timeline, View,
};
use choscorui::controls::{FieldOrientation, SplitOrientation};
use choscorui::core::{Animation, Axis};
use choscorui_luau::mlua::Value;
use std::time::Duration;

pub(crate) fn group_box(node: &Node) -> AnyView {
    GroupBox::new(node.label(), node.content()).into_any()
}

pub(crate) fn form(node: &Node) -> AnyView {
    let mut form = Form::new(node.children());
    if let Some(spacing) = node.optional("spacing", parse::length) {
        form = form.row_spacing(spacing);
    }
    form.into_any()
}

fn control(node: &Node) -> AnyView {
    child(&node.place.script, &node.get("control"), Some(&node.place))
}

pub(crate) fn form_row(node: &Node) -> AnyView {
    FormRow::new(node.label(), control(node)).into_any()
}

pub(crate) fn labelled(node: &Node) -> AnyView {
    let mut view = Field::new(node.label(), control(node));
    if node.optional("horizontal", parse::boolean) == Some(true) {
        view = view.orientation(FieldOrientation::Horizontal);
    }
    if !node.get("description").is_nil() {
        view = view.description(node.words("description"));
    }
    if let Some(error) = node.live_option("error", None, |value| {
        if value.is_nil() {
            Ok(None)
        } else {
            parse::text(value).map(Some)
        }
    }) {
        let message = error.clone().map(|error| error.unwrap_or_default().into());
        view = view.error::<_, _>(message, error.map(|error| error.is_some()));
    }
    view.into_any()
}

pub(crate) fn split_view(node: &Node) -> Option<AnyView> {
    let sizes = node.state(
        |value| parse::list(value, parse::length),
        |sizes: Vec<f64>| sizes,
    )?;
    let orientation = match node.optional("axis", parse::axis) {
        Some(Axis::Vertical) => SplitOrientation::Vertical,
        _ => SplitOrientation::Horizontal,
    };
    let panes = node.children();
    let count = choscorui::Runtime::untracked(|| sizes.get()).len() + 1;
    if count < 2 || panes.len() != count {
        node.place.report(format!(
            "give one size for each pane but the last; the state has {} sizes for {} panes",
            count - 1,
            panes.len()
        ));
        return None;
    }
    let minimums = node
        .optional("min", |value| parse::list(value, parse::length))
        .unwrap_or_else(|| vec![0.0; count]);
    Some(
        Resizable::new(node.label(), orientation, panes, sizes)
            .minimums(minimums)
            .grip(node.optional("grip", parse::boolean) == Some(true))
            .into_any(),
    )
}

struct Followed<V> {
    now: State<f64>,
    seconds: Binding<f64>,
    content: V,
}

impl<V: View> View for Followed<V> {
    fn mount(self, cx: &mut Cx) {
        let (now, seconds) = (self.now, self.seconds);
        cx.effect(move || seconds.set(now.get()));
        self.content.mount(cx);
    }
}

fn frame(value: &Value) -> Parsed<(Option<f64>, Animation)> {
    let Value::Table(table) = value else {
        return Err("expected { to = ..., animation = ... } or { hold = seconds }".to_owned());
    };
    parse::only(table, &["to", "animation", "hold"])?;
    if let Some(hold) = field(table, "hold", motion::seconds)? {
        return Ok((None, Animation::linear(hold)));
    }
    let to = field(table, "to", parse::number)?.ok_or("the frame needs a to or a hold")?;
    let animation = field(table, "animation", motion::animation)?;
    Ok((Some(to), animation.unwrap_or_default()))
}

pub(crate) fn keyframes(node: &Node) -> Option<AnyView> {
    let value = node.state(parse::number, |value| value)?;
    let start = choscorui::Runtime::untracked(|| value.get());
    let frames = node.optional("frames", |frames| parse::list(frames, frame))?;
    let (frames, _) = frames.into_iter().fold(
        (Keyframes::new(start), start),
        |(frames, last), (to, animation)| {
            let to = to.unwrap_or(last);
            (frames.to(to, animation), to)
        },
    );
    let content = node.function("content")?;
    let script = node.place.script.clone();
    let animator = KeyframeAnimator::new(frames, move |now| Followed {
        now,
        seconds: value,
        content: build(&script, Phase::Build, &content, ()),
    });
    Some(
        match node.live_option("trigger", 0, |value| Ok(parse::number(value)?.to_bits())) {
            Some(trigger) => animator.trigger(trigger).into_any(),
            None => animator.into_any(),
        },
    )
}

pub(crate) fn timeline(node: &Node) -> Option<AnyView> {
    let seconds = node.state(parse::number, |seconds| seconds)?;
    let content = node.function("content")?;
    let script = node.place.script.clone();
    let content = move |now| Followed {
        now,
        seconds,
        content: build(&script, Phase::Build, &content, ()),
    };
    Some(match node.optional("every", parse::length) {
        Some(period) => Timeline::every(Duration::from_secs_f64(period), content).into_any(),
        None => Timeline::frames(content).into_any(),
    })
}
