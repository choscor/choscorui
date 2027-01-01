use crate::custom::{ControlContext, ControlEvent};
use crate::style::{PaintContext, VisualState};
use choscorui_core::{
    DesignTokens, EventPhase, EventReply, Key, KeyEvent, Point, PointerButton, PointerEvent, Rect,
    SemanticAction, SemanticNode, SemanticPart, SemanticParts, SemanticRole, SemanticState,
    Transform,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PressOutcome {
    Ignored,
    Handled,
    Activated(Option<Point>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Press {
    pub pressed: bool,
    key: bool,
}

impl Press {
    pub fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> PressOutcome {
        if cx.phase() != EventPhase::Target {
            return PressOutcome::Ignored;
        }
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if cx.bounds().contains(*position) => {
                self.pressed = true;
                cx.capture_pointer(true);
                cx.request_paint();
                PressOutcome::Handled
            }
            ControlEvent::Pointer(PointerEvent::Up { position, .. })
                if self.pressed && !self.key =>
            {
                self.pressed = false;
                cx.capture_pointer(false);
                cx.request_paint();
                if cx.bounds().contains(*position) {
                    PressOutcome::Activated(Some(*position))
                } else {
                    PressOutcome::Handled
                }
            }
            ControlEvent::Key(_) if cx.modifiers().is_chord() => PressOutcome::Ignored,
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Enter,
                repeat: false,
            }) => PressOutcome::Activated(None),
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Space,
                repeat: false,
            }) => {
                (self.pressed, self.key) = (true, true);
                cx.request_paint();
                PressOutcome::Handled
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Space | Key::Enter,
                repeat: true,
            }) => PressOutcome::Handled,
            ControlEvent::Key(KeyEvent::Up { key: Key::Space }) if self.key => {
                (self.pressed, self.key) = (false, false);
                cx.request_paint();
                PressOutcome::Activated(None)
            }
            ControlEvent::FocusChanged(false) | ControlEvent::Dismiss if self.pressed => {
                (self.pressed, self.key) = (false, false);
                cx.capture_pointer(false);
                cx.request_paint();
                PressOutcome::Handled
            }
            _ => PressOutcome::Ignored,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Parts<K = usize> {
    pub hovered: Option<K>,
    pub pressed: Option<K>,
}

impl<K> Default for Parts<K> {
    fn default() -> Self {
        Self {
            hovered: None,
            pressed: None,
        }
    }
}

impl<K: Copy + PartialEq> Parts<K> {
    pub fn track(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        hit: impl Fn(Point) -> Option<K>,
    ) {
        if cx.phase() != EventPhase::Target {
            return;
        }
        let before = *self;
        match event {
            ControlEvent::Pointer(PointerEvent::Move { position }) => {
                self.hovered = hit(*position);
            }
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) => {
                self.hovered = hit(*position);
                self.pressed = self.hovered;
                if self.pressed.is_some() {
                    cx.capture_pointer(true);
                }
            }
            ControlEvent::Pointer(PointerEvent::Up { position, .. }) => {
                self.hovered = hit(*position);
                if self.pressed.take().is_some() {
                    cx.capture_pointer(false);
                }
            }
            ControlEvent::Hover(false) => self.hovered = None,
            ControlEvent::FocusChanged(false) | ControlEvent::Dismiss if self.pressed.is_some() => {
                self.pressed = None;
                cx.capture_pointer(false);
            }
            _ => {}
        }
        if *self != before {
            cx.request_paint();
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn map<L>(&self, local: impl Fn(K) -> Option<L>) -> Parts<L> {
        Parts {
            hovered: self.hovered.and_then(&local),
            pressed: self.pressed.and_then(&local),
        }
    }

    pub fn shown_pressed(&self) -> Option<K> {
        self.pressed.filter(|part| self.hovered == Some(*part))
    }

    pub fn state(&self, part: K, host: VisualState) -> VisualState {
        let enabled = !host.disabled();
        VisualState::NONE
            .set(VisualState::DISABLED, !enabled)
            .set(VisualState::HOVERED, enabled && self.hovered == Some(part))
            .set(
                VisualState::PRESSED,
                enabled && self.shown_pressed() == Some(part),
            )
    }
}

pub(crate) fn dismissed(cx: &mut ControlContext<'_>, closed: bool) -> EventReply {
    if closed {
        cx.emit(crate::ControlMessage::Dismissed);
        EventReply::Stop
    } else {
        EventReply::Continue
    }
}

pub(crate) fn reply(outcome: PressOutcome) -> EventReply {
    match outcome {
        PressOutcome::Ignored => EventReply::Continue,
        PressOutcome::Handled | PressOutcome::Activated(_) => EventReply::Stop,
    }
}

pub(crate) fn is_repeat(event: &ControlEvent) -> bool {
    matches!(
        event,
        ControlEvent::Key(KeyEvent::Down { repeat: true, .. })
    )
}

pub(crate) fn key_down(event: &ControlEvent) -> Option<Key> {
    match event {
        ControlEvent::Key(KeyEvent::Down { key, .. }) => Some(*key),
        _ => None,
    }
}

pub(crate) fn rove(
    key: Key,
    current: usize,
    count: usize,
    horizontal: bool,
    rtl: bool,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let (next, previous) = if horizontal {
        (Key::ArrowRight, Key::ArrowLeft)
    } else {
        (Key::ArrowDown, Key::ArrowUp)
    };
    match key.in_reading_order(rtl) {
        Key::Home => Some(0),
        Key::End => Some(count - 1),
        key if key == next => Some((current + 1) % count),
        key if key == previous => Some((current + count - 1) % count),
        _ => None,
    }
}

pub(crate) fn roving_entry(
    count: usize,
    enabled: &dyn Fn(usize) -> bool,
    checked: &dyn Fn(usize) -> bool,
) -> Option<usize> {
    (0..count)
        .find(|index| enabled(*index) && checked(*index))
        .or_else(|| (0..count).find(|index| enabled(*index)))
}

pub(crate) fn tab_stop(current: usize, count: usize, back: bool) -> Option<usize> {
    if back {
        current.checked_sub(1)
    } else {
        (current + 1 < count).then_some(current + 1)
    }
}

pub(crate) fn hit(rects: &[Rect], point: Point) -> Option<usize> {
    rects.iter().position(|rect| rect.contains(point))
}

pub(crate) fn node(
    role: SemanticRole,
    name: impl Into<String>,
    actions: Vec<SemanticAction>,
) -> SemanticNode {
    SemanticNode {
        role,
        name: name.into(),
        description: String::new(),
        value: None,
        state: SemanticState::default(),
        relations: Vec::new(),
        actions,
        text: None,
    }
}

pub(crate) fn pressable<'a>(
    parts: &'a mut SemanticParts,
    parent: Option<usize>,
    role: SemanticRole,
    name: &str,
    bounds: Rect,
    enabled: bool,
) -> &'a mut SemanticPart {
    let part = parts.push(parent, role, name, bounds);
    part.node.state.disabled = !enabled;
    if enabled {
        part.node.actions.push(SemanticAction::Activate);
    }
    part
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    pub open: bool,
    pub changed_at: f64,
}

impl Default for Reveal {
    fn default() -> Self {
        Self {
            open: false,
            changed_at: f64::NEG_INFINITY,
        }
    }
}

impl Reveal {
    pub fn set(&mut self, open: bool, time: f64) {
        if self.open != open {
            self.open = open;
            self.changed_at = time;
        }
    }

    pub fn progress(&self, tokens: &DesignTokens, duration_ms: u32, time: f64) -> f64 {
        let linear = if tokens.motion.reduced || duration_ms == 0 {
            1.0
        } else {
            ((time - self.changed_at) * 1000.0 / f64::from(duration_ms)).clamp(0.0, 1.0)
        };
        let eased = tokens.motion.easing.solve(linear);
        if self.open { eased } else { 1.0 - eased }
    }

    pub fn animating(&self, duration_ms: u32, time: f64) -> bool {
        (time - self.changed_at) * 1000.0 < f64::from(duration_ms)
    }

    pub fn paint(
        cx: &mut PaintContext<'_>,
        rect: Rect,
        progress: f64,
        slide: (f64, f64),
        content: impl FnOnce(&mut PaintContext<'_>),
    ) {
        if progress >= 1.0 {
            content(cx);
            return;
        }
        let _ = cx.list.push_opacity(progress.clamp(0.0, 1.0));
        let _ = cx
            .list
            .push_transform(Self::transform(rect, progress, slide));
        content(cx);
        let _ = cx.list.pop_transform();
        let _ = cx.list.pop_opacity();
    }

    pub fn transform(rect: Rect, progress: f64, slide: (f64, f64)) -> Transform {
        let scale = 0.95 + 0.05 * progress;
        let center = rect.center();
        let rest = 1.0 - progress;
        Transform::translate(-center.x, -center.y)
            .then(Transform::scale(scale, scale))
            .then(Transform::translate(
                center.x + slide.0 * rest,
                center.y + slide.1 * rest,
            ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Routed {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Cancel,
}

pub(crate) fn route(cx: &ControlContext<'_>, event: &ControlEvent) -> Option<Routed> {
    if cx.phase() != EventPhase::Target {
        return None;
    }
    match event {
        ControlEvent::Pointer(event) => Some(Routed::Pointer(*event)),
        ControlEvent::Key(event) => Some(Routed::Key(*event)),
        ControlEvent::FocusChanged(false) | ControlEvent::Dismiss => Some(Routed::Cancel),
        _ => None,
    }
}

pub(crate) fn routed_reply(routed: Routed) -> EventReply {
    match routed {
        Routed::Pointer(PointerEvent::Down { .. } | PointerEvent::Up { .. })
        | Routed::Key(KeyEvent::Down {
            key: Key::Space | Key::Enter,
            ..
        })
        | Routed::Key(KeyEvent::Up { key: Key::Space }) => EventReply::Stop,
        _ => EventReply::Continue,
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TypeAhead {
    typed: String,
    at: f64,
}

impl TypeAhead {
    pub fn find(
        &mut self,
        text: &str,
        time: f64,
        current: Option<usize>,
        count: usize,
        label: impl Fn(usize) -> String,
    ) -> Option<usize> {
        let since = time - self.at;
        if since.is_nan() || since > crate::TYPE_AHEAD_TIMEOUT.as_secs_f64() {
            self.typed.clear();
        }
        let before = self.typed.chars().count();
        for c in text.chars().filter(|c| !c.is_control()) {
            if c != ' ' || !self.typed.is_empty() {
                self.typed.push(c);
            }
        }
        if self.typed.chars().count() == before || count == 0 {
            return None;
        }
        self.at = time;
        let folded = choscorui_core::fold_for_search(&self.typed);
        let first = folded.chars().next()?;
        let repeated = folded.chars().all(|c| c == first);
        let (needle, after) = if repeated {
            (first.to_string(), true)
        } else {
            (folded, false)
        };
        let start = current.map_or(0, |index| index + usize::from(after));
        (0..count)
            .map(|step| (start + step) % count)
            .find(|index| choscorui_core::fold_for_search(&label(*index)).starts_with(&needle))
    }
}
