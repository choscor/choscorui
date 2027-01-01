use crate::InputFilter;
use crate::custom::{ControlContext, ControlEvent};
use crate::hosted::Parts;
use crate::range_controls::paint_stepper_box;
use crate::style::{PaintContext, VisualState};
use crate::text_field::{TextField, ValidationState};
use choscorui_core::{
    EventReply, Key, Localizer, Point, PointerButton, PointerEvent, Rect, SemanticNode,
};

pub(crate) struct StepText {
    editor: TextField,
    steppers: Parts<Key>,
    repeat: Repeat,
}

impl StepText {
    pub fn new(name: &str, text: &str, filter: InputFilter) -> Self {
        Self {
            editor: TextField::new(name, text).with_filter(filter).quiet(),
            steppers: Parts::default(),
            repeat: Repeat::default(),
        }
    }

    pub fn text(&self) -> &str {
        self.editor.value()
    }

    pub fn set(&mut self, text: &str) {
        self.editor.replace_value(text);
        self.editor.select_all_text();
    }

    pub fn select_all(&mut self) {
        self.editor.select_all_text();
    }

    pub fn set_filter(&mut self, filter: InputFilter) {
        self.editor.set_filter(filter);
    }

    pub fn set_validation(&mut self, validation: ValidationState) {
        self.editor.set_validation_state(validation);
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.repeat.release();
        self.editor.set_enabled_state(enabled);
    }

    pub fn event(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        text: Rect,
    ) -> (EventReply, bool) {
        let before = self.text().to_owned();
        let reply = self.editor.hosted_event(cx, event, text);
        (reply, self.text() != before)
    }

    pub fn track_steppers(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        steppers: Rect,
    ) -> Option<Key> {
        self.steppers
            .track(cx, event, |point| stepper_at(steppers, point));
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                button: PointerButton::Primary,
                ..
            }) => {
                let key = self.steppers.pressed?;
                self.repeat.press(key == Key::ArrowUp, cx.time());
                Some(key)
            }
            ControlEvent::Timer => {
                let up = self.repeat.fire(cx.time())?;
                let key = if up { Key::ArrowUp } else { Key::ArrowDown };
                (self.steppers.shown_pressed() == Some(key)).then_some(key)
            }
            ControlEvent::Pointer(PointerEvent::Up { .. })
            | ControlEvent::Dismiss
            | ControlEvent::FocusChanged(false) => {
                self.repeat.release();
                None
            }
            _ => None,
        }
    }

    pub fn deadline(&self) -> Option<f64> {
        self.repeat.deadline()
    }

    pub fn semantics(&self, strings: &Localizer) -> SemanticNode {
        self.editor.hosted_semantics(strings)
    }

    pub fn state(&self, host: VisualState) -> VisualState {
        self.editor.hosted_state(host)
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        state: VisualState,
        steppers: Rect,
        ends: (bool, bool),
    ) {
        let arrows = [(Key::ArrowUp, ends.0), (Key::ArrowDown, ends.1)].map(|(key, end)| {
            let arrow = self.steppers.state(key, state);
            arrow.set(VisualState::DISABLED, arrow.disabled() || end)
        });
        paint_stepper_box(cx, state, steppers, arrows, |cx, rect| {
            self.editor.paint_hosted_text(cx, rect, state);
        });
    }
}

fn stepper_at(steppers: Rect, point: Point) -> Option<Key> {
    let up = point.y < steppers.center().y;
    steppers
        .contains(point)
        .then_some(if up { Key::ArrowUp } else { Key::ArrowDown })
}

pub(crate) fn text_rect(bounds: Rect, steppers: Rect) -> Rect {
    let width = (bounds.size.width - steppers.size.width).max(0.0);
    let x = if steppers.origin.x <= bounds.origin.x {
        steppers.max_x()
    } else {
        bounds.origin.x
    };
    Rect::from_xywh(x, bounds.origin.y, width, bounds.size.height)
}

const REPEAT_DELAY: f64 = 0.4;
const REPEAT_INTERVAL: f64 = 0.06;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Repeat {
    held: Option<(bool, f64)>,
}

impl Repeat {
    pub fn press(&mut self, forward: bool, time: f64) {
        self.held = Some((forward, time + REPEAT_DELAY));
    }

    pub fn release(&mut self) -> bool {
        self.held.take().is_some()
    }

    pub fn deadline(&self) -> Option<f64> {
        self.held.map(|(_, at)| at)
    }

    pub fn fire(&mut self, time: f64) -> Option<bool> {
        let (forward, at) = self.held?;
        if time < at {
            return None;
        }
        self.held = Some((forward, time + REPEAT_INTERVAL));
        Some(forward)
    }
}
