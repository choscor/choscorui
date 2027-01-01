use super::env::Fill;
use choscorui_controls::{
    ControlContext, ControlEvent, ControlKind, ControlMessage, ControlValue, CustomControl,
    MeasureContext, OverlayScrollBar, PaintContext, ScrollOrientation, Slot, StyleQuery,
};
use choscorui_core::{
    Axis, EventPhase, EventReply, FillRule, GradientStop, Key, KeyEvent, Measured, Paint, Path,
    Point, PointerEvent, Rect, SemanticAction, SemanticNode, SemanticRole, SemanticState, Size,
    WheelUnit,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Default)]
pub(super) struct ScrollShared {
    pub offset: Cell<Point>,
    pub content: Cell<Size>,
    pub viewport: Cell<f64>,
    pub rtl: Cell<bool>,
    pub held: Cell<bool>,
    pub stretchy: Cell<bool>,
    pub pull: Cell<f64>,
}

const STRETCH: f64 = 0.25;
const RESISTANCE: f64 = 0.5;

impl ScrollShared {
    fn bend(&self, amount: f64, offset: f64, maximum: f64, viewport: f64) -> f64 {
        let pull = self.pull.get();
        let (pull, amount) = if pull * amount < 0.0 {
            let next = pull + amount;
            if next * pull > 0.0 {
                (next, 0.0)
            } else {
                (0.0, next)
            }
        } else {
            (pull, amount)
        };
        let target = offset + amount;
        let reached = target.clamp(0.0, maximum);
        let limit = (viewport * STRETCH).max(1.0);
        let slack = (1.0 - pull.abs() / limit).max(0.0);
        self.pull
            .set(pull + (target - reached) * slack * RESISTANCE);
        reached
    }
}

const WHEEL_LINE: f64 = 40.0;

#[derive(Clone, Copy)]
pub(super) struct EdgeFade {
    pub length: f64,
    pub fill: Fill,
}

impl EdgeFade {
    fn paint(self, cx: &mut PaintContext<'_>, axis: Axis, (first, last): (f64, f64)) {
        let color = self.fill.resolve(cx.tokens);
        let area = cx.bounds;
        let extent = match axis {
            Axis::Vertical => area.size.height,
            Axis::Horizontal => area.size.width,
        };
        let length = self.length.min(extent / 2.0);
        for (hidden, edge, inner) in [(first, 0.0, length), (last, extent, extent - length)] {
            let strength = (hidden / length).min(1.0);
            if strength <= 0.0 || !strength.is_finite() {
                continue;
            }
            let at = |distance: f64| match axis {
                Axis::Vertical => Point::new(area.min_x(), area.min_y() + distance),
                Axis::Horizontal => Point::new(area.min_x() + distance, area.min_y()),
            };
            let size = match axis {
                Axis::Vertical => Size::new(area.size.width, length),
                Axis::Horizontal => Size::new(length, area.size.height),
            };
            let stop = |offset, alpha| GradientStop {
                offset,
                color: color.with_alpha(alpha),
            };
            let paint = Paint::LinearGradient {
                start: at(edge),
                end: at(inner),
                stops: vec![stop(0.0, strength), stop(1.0, 0.0)],
            };
            let strip = Rect::new(at(edge.min(inner)), size);
            let _ = cx
                .list
                .fill_path(Path::rect(strip), paint, FillRule::NonZero);
        }
    }
}

pub(super) struct ScrollControl {
    shared: Rc<ScrollShared>,
    axis: Axis,
    bar: OverlayScrollBar,
    indicators: bool,
    fade: Option<EdgeFade>,
}

impl ScrollControl {
    pub(super) fn new(shared: Rc<ScrollShared>, axis: Axis, indicators: bool) -> Self {
        let orientation = match axis {
            Axis::Vertical => ScrollOrientation::Vertical,
            Axis::Horizontal => ScrollOrientation::Horizontal,
        };
        Self {
            shared,
            axis,
            bar: OverlayScrollBar::new(orientation),
            indicators,
            fade: None,
        }
    }

    pub(super) fn with_fade(mut self, fade: Option<EdgeFade>) -> Self {
        self.fade = fade;
        self
    }

    fn sync(&mut self) {
        let (content, offset) = self.along();
        self.bar.set_scroll(content, offset);
    }

    fn along(&self) -> (f64, f64) {
        let (content, offset) = (self.shared.content.get(), self.shared.offset.get());
        match self.axis {
            Axis::Vertical => (content.height, offset.y),
            Axis::Horizontal => (content.width, offset.x),
        }
    }

    fn scroll_to(&self, cx: &mut ControlContext<'_>, offset: f64) -> bool {
        let offset = offset.clamp(0.0, self.bar.maximum());
        let moved = offset != self.bar.offset();
        if moved {
            cx.emit(ControlMessage::Changed(ControlValue::Number(offset)));
        }
        moved
    }

    fn wheel(&self, delta: Point, unit: WheelUnit) -> f64 {
        let scale = match unit {
            WheelUnit::Points => 1.0,
            WheelUnit::Lines => WHEEL_LINE,
        };
        let amount = match self.axis {
            Axis::Vertical => delta.y,
            Axis::Horizontal if delta.x == 0.0 => delta.y,
            Axis::Horizontal if self.shared.rtl.get() => -delta.x,
            Axis::Horizontal => delta.x,
        };
        amount * scale
    }

    fn page(&self) -> f64 {
        (self.bar.length() - WHEEL_LINE).max(WHEEL_LINE)
    }

    fn key_target(&self, key: Key, shift: bool) -> Option<f64> {
        let (back, forward) = match self.axis {
            Axis::Vertical => (Key::ArrowUp, Key::ArrowDown),
            Axis::Horizontal => (Key::ArrowLeft, Key::ArrowRight),
        };
        let offset = self.bar.offset();
        match key.in_reading_order(self.shared.rtl.get()) {
            key if key == back => Some(offset - WHEEL_LINE),
            key if key == forward => Some(offset + WHEEL_LINE),
            Key::Space if shift => Some(offset - self.page()),
            Key::PageUp => Some(offset - self.page()),
            Key::PageDown | Key::Space => Some(offset + self.page()),
            Key::Home => Some(0.0),
            Key::End => Some(self.bar.maximum()),
            _ => None,
        }
    }

    fn pointer(&mut self, cx: &mut ControlContext<'_>, event: &PointerEvent) -> EventReply {
        if let PointerEvent::Wheel { delta, unit, .. } = *event {
            let amount = self.wheel(delta, unit);
            if cx.phase() == EventPhase::Capture || amount == 0.0 {
                return EventReply::Continue;
            }
            let (offset, maximum) = (self.bar.offset(), self.bar.maximum());
            if self.shared.stretchy.get() && unit == WheelUnit::Points && maximum > 0.0 {
                let next = (self.shared).bend(amount, offset, maximum, self.bar.length());
                cx.emit(ControlMessage::Changed(ControlValue::Number(next)));
                return EventReply::Stop;
            }
            return if self.scroll_to(cx, self.bar.offset() + amount) {
                EventReply::Stop
            } else {
                EventReply::Continue
            };
        }
        if cx.phase() == EventPhase::Bubble || !self.indicators {
            return EventReply::Continue;
        }
        let dragging = self.bar.dragging();
        let reply = self.bar.pointer(event);
        if dragging != self.bar.dragging() {
            cx.capture_pointer(self.bar.dragging());
            self.shared.held.set(self.bar.dragging());
        }
        if reply.scrolled {
            cx.emit(ControlMessage::Changed(ControlValue::Number(
                self.bar.offset(),
            )));
        }
        if reply.repaint {
            cx.request_paint();
        }
        if reply.consumed {
            EventReply::Stop
        } else {
            EventReply::Continue
        }
    }

    fn release(&mut self, cx: &mut ControlContext<'_>) {
        let dragging = self.bar.dragging();
        if self.bar.release() {
            cx.request_paint();
        }
        if dragging {
            cx.capture_pointer(false);
            self.shared.held.set(false);
        }
    }
}

impl CustomControl for ScrollControl {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        Measured::new(cx.constraints.min)
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.shared.rtl.set(cx.rtl());
        self.bar.arrange(cx, bounds);
        self.sync();
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        self.sync();
        match event {
            ControlEvent::Pointer(event) => self.pointer(cx, event),
            ControlEvent::Key(KeyEvent::Down { key, .. })
                if cx.is_focused() && cx.phase() == EventPhase::Target =>
            {
                match self.key_target(*key, cx.modifiers().shift) {
                    Some(target) => {
                        self.scroll_to(cx, target);
                        EventReply::Stop
                    }
                    None => EventReply::Continue,
                }
            }
            ControlEvent::Hover(false) | ControlEvent::Dismiss => {
                self.release(cx);
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let (content, offset) = self.along();
        if let Some(fade) = self.fade {
            let (before, after) = (offset, content - self.bar.length() - offset);
            let hidden = match self.axis {
                Axis::Horizontal if self.shared.rtl.get() => (after, before),
                _ => (before, after),
            };
            fade.paint(cx, self.axis, hidden);
        }
        if self.indicators {
            let mut bar = self.bar.clone();
            bar.set_scroll(content, offset);
            bar.paint(cx);
        }
        let root = cx.style(StyleQuery::new(ControlKind::ScrollArea, Slot::Root).state(cx.state));
        cx.ring_inside(cx.bounds, &root);
    }

    fn semantics(&self) -> SemanticNode {
        let (extent, position) = self.along();
        let range = (extent - self.bar.length()).max(0.0);
        let percent = if range > 0.0 {
            (position / range * 100.0).round()
        } else {
            0.0
        };
        SemanticNode {
            role: SemanticRole::ScrollArea,
            name: String::new(),
            description: String::new(),
            value: Some(format!("{percent}%")),
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: vec![SemanticAction::Increment, SemanticAction::Decrement],
            text: None,
        }
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        self.sync();
        let page = match action {
            SemanticAction::Increment => self.page(),
            SemanticAction::Decrement => -self.page(),
            _ => return false,
        };
        self.scroll_to(cx, self.bar.offset() + page);
        true
    }

    fn focusable(&self) -> bool {
        false
    }
}
