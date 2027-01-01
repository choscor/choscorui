use crate::custom::{ControlContext, ControlEvent, CustomControl, MeasureContext};
use crate::hosted;
use crate::style::{
    ControlKind, ControlSize, Corners, PaintContext, ResolvedStyle, Slot, StyleQuery,
};
use choscorui_core::{
    ColorRole, EventReply, Icon, Measured, Rect, SemanticNode, SemanticRole, Size, Transform,
};
use std::cell::Cell;
use std::f64::consts::TAU;

pub(crate) fn spin(time: f64, turn_ms: u32) -> f64 {
    if turn_ms == 0 {
        return 0.0;
    }
    let turn = f64::from(turn_ms) / 1000.0;
    (time / turn).fract() * TAU
}

pub(crate) fn paint_loader(
    cx: &mut PaintContext<'_>,
    rect: Rect,
    style: &ResolvedStyle,
    turn_ms: u32,
) {
    let center = rect.center();
    let rotation = Transform::translate(-center.x, -center.y)
        .then(Transform::rotate(spin(cx.time, turn_ms)))
        .then(Transform::translate(center.x, center.y));
    let pushed = cx.list.push_transform(rotation).is_ok();
    cx.icon(rect, Icon::LoaderCircle, style);
    if pushed {
        let _ = cx.list.pop_transform();
    }
}

fn pulse(time: f64, pulse_ms: u32) -> f64 {
    if pulse_ms == 0 {
        return 1.0;
    }
    let phase = (time * 1000.0 / f64::from(pulse_ms)).fract();
    1.0 - 0.5 * (1.0 - (phase * TAU).cos()) / 2.0
}

pub struct Spinner {
    label: String,
    size: ControlSize,
    color: Option<ColorRole>,
    turn_ms: Cell<u32>,
}

impl Spinner {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            size: ControlSize::Default,
            color: None,
            turn_ms: Cell::new(0),
        }
    }

    #[must_use]
    pub fn with_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn with_color(mut self, role: ColorRole) -> Self {
        self.color = Some(role);
        self
    }

    fn query(&self) -> StyleQuery {
        StyleQuery::new(ControlKind::Spinner, Slot::Root).size(self.size)
    }
}

impl CustomControl for Spinner {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let style = cx.style(self.query());
        Measured {
            size: Size::new(style.icon_size, style.icon_size),
            baseline: None,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, _bounds: Rect) {
        self.turn_ms.set(cx.style(self.query()).motion_ms);
    }

    fn event(&mut self, _cx: &mut ControlContext<'_>, _event: &ControlEvent) -> EventReply {
        EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let mut style = cx.style(self.query());
        if let Some(role) = self.color {
            style.foreground = cx.tokens.color(role);
        }
        self.turn_ms.set(style.motion_ms);
        paint_loader(cx, cx.bounds, &style, style.motion_ms);
    }

    fn animating(&self, _time: f64) -> bool {
        self.turn_ms.get() > 0
    }

    fn semantics(&self) -> SemanticNode {
        hosted::node(SemanticRole::ProgressIndicator, &self.label, Vec::new())
    }

    fn focusable(&self) -> bool {
        false
    }
}

pub struct Skeleton {
    label: String,
    size: Size,
    circle: bool,
    pulse_ms: u32,
}

impl Skeleton {
    pub fn new(label: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            label: label.into(),
            size: Size::new(width, height),
            circle: false,
            pulse_ms: 0,
        }
    }

    #[must_use]
    pub fn circle(mut self) -> Self {
        self.circle = true;
        self
    }
}

impl CustomControl for Skeleton {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let max = cx.constraints.max.width;
        let width = if self.size.width > 0.0 {
            self.size.width
        } else if max.is_finite() {
            max
        } else {
            cx.tokens.spacing * 16.0
        };
        Measured {
            size: Size::new(width, self.size.height),
            baseline: None,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, _bounds: Rect) {
        let style = cx.style(StyleQuery::new(ControlKind::Skeleton, Slot::Root));
        self.pulse_ms = style.motion_ms;
    }

    fn event(&mut self, _cx: &mut ControlContext<'_>, _event: &ControlEvent) -> EventReply {
        EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let mut style = cx.style(StyleQuery::new(ControlKind::Skeleton, Slot::Root));
        if self.circle {
            let bounds = cx.bounds;
            style.radius = Corners::all(bounds.size.width.min(bounds.size.height) / 2.0);
        }
        style.opacity = pulse(cx.time, style.motion_ms);
        cx.slot(cx.bounds, &style, |_, _| {});
    }

    fn animating(&self, _time: f64) -> bool {
        self.pulse_ms > 0
    }

    fn semantics(&self) -> SemanticNode {
        let mut node = hosted::node(SemanticRole::ProgressIndicator, &self.label, Vec::new());
        node.state.hidden = true;
        node
    }

    fn focusable(&self) -> bool {
        false
    }
}
