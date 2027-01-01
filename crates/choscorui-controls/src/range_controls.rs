use crate::form::step_text::StepText;
use crate::style::fill_area;
use crate::style::{
    ControlKind, PaintContext, Slot, StyleQuery, TextAlign, VisualState, fill_shape,
};
use crate::{InputFilter, NumberInput};
use choscorui_core::{
    Dirty, Icon, Key, KeyEvent, LayoutDirection, Locale, NodeId, Path, Point, PointerButton,
    PointerEvent, Rect, SemanticAction, SemanticNode, SemanticRange, SemanticRole, SemanticState,
    Tree, TreeError,
};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RangeError {
    Reversed,
    ZeroStep,
    InvalidMaximum,
    MissingNode,
    NotANumber,
}

impl std::fmt::Display for RangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reversed => f.write_str("the minimum is greater than the maximum"),
            Self::ZeroStep => f.write_str("the step must be positive"),
            Self::InvalidMaximum => f.write_str("the maximum must be greater than zero"),
            Self::MissingNode => f.write_str("the control's node is not in the tree"),
            Self::NotANumber => f.write_str("a bound is not a number"),
        }
    }
}

impl std::error::Error for RangeError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntegerRange {
    minimum: i32,
    maximum: i32,
    value: i32,
    step: u32,
    page_step: u32,
}

impl IntegerRange {
    pub fn new(
        minimum: i32,
        maximum: i32,
        value: i32,
        step: u32,
        page_step: u32,
    ) -> Result<Self, RangeError> {
        if minimum > maximum {
            return Err(RangeError::Reversed);
        }
        if step == 0 || page_step == 0 {
            return Err(RangeError::ZeroStep);
        }
        Ok(Self {
            minimum,
            maximum,
            value: value.clamp(minimum, maximum),
            step,
            page_step,
        })
    }

    pub const fn minimum(&self) -> i32 {
        self.minimum
    }
    pub const fn maximum(&self) -> i32 {
        self.maximum
    }
    pub const fn value(&self) -> i32 {
        self.value
    }
    pub const fn step(&self) -> u32 {
        self.step
    }
    pub const fn page_step(&self) -> u32 {
        self.page_step
    }

    pub fn set_value(&mut self, value: i32) -> i32 {
        self.value = value.clamp(self.minimum, self.maximum);
        self.value
    }

    pub fn increment(&mut self) -> i32 {
        self.add(self.step as i64)
    }
    pub fn decrement(&mut self) -> i32 {
        self.add(-(self.step as i64))
    }
    pub fn page_increment(&mut self) -> i32 {
        self.add(self.page_step as i64)
    }
    pub fn page_decrement(&mut self) -> i32 {
        self.add(-(self.page_step as i64))
    }

    pub fn snap(&self, value: i32) -> i32 {
        snap_to_step(
            f64::from(value),
            f64::from(self.minimum),
            f64::from(self.maximum),
            f64::from(self.step),
        ) as i32
    }

    fn add(&mut self, delta: i64) -> i32 {
        let candidate = i64::from(self.value) + delta;
        self.value = candidate.clamp(i64::from(self.minimum), i64::from(self.maximum)) as i32;
        self.value
    }

    pub(crate) fn fraction(&self) -> f64 {
        let span = i64::from(self.maximum) - i64::from(self.minimum);
        if span == 0 {
            0.0
        } else {
            (i64::from(self.value) - i64::from(self.minimum)) as f64 / span as f64
        }
    }

    fn value_at_fraction(&self, fraction: f64) -> i32 {
        let span = i64::from(self.maximum) - i64::from(self.minimum);
        let offset = (fraction.clamp(0.0, 1.0) * span as f64).round() as i64;
        (i64::from(self.minimum) + offset) as i32
    }
}

pub(crate) fn snap_to_step(value: f64, minimum: f64, maximum: f64, step: f64) -> f64 {
    if value >= maximum {
        return maximum;
    }
    let snapped = minimum + ((value - minimum) / step).round() * step;
    let scale = 10f64.powi(step_decimals(step));
    ((snapped * scale).round() / scale).clamp(minimum, maximum)
}

fn step_decimals(step: f64) -> i32 {
    (0..9)
        .find(|&decimals| {
            let scaled = step * 10f64.powi(decimals);
            (scaled - scaled.round()).abs() < 1e-9 * scaled.abs().max(1.0)
        })
        .unwrap_or(9)
}

fn travel(bounds: Rect, vertical: bool, thumb: f64) -> (f64, f64) {
    let (start, length) = if vertical {
        (bounds.origin.y, bounds.size.height)
    } else {
        (bounds.origin.x, bounds.size.width)
    };
    let inset = (thumb / 2.0).min(length / 2.0).max(0.0);
    (start + inset, length - 2.0 * inset)
}

pub(crate) fn track_fraction(
    bounds: Rect,
    vertical: bool,
    rtl: bool,
    thumb: f64,
    point: Point,
) -> f64 {
    let (start, length) = travel(bounds, vertical, thumb);
    if length <= 0.0 {
        return 0.0;
    }
    let along = (if vertical { point.y } else { point.x } - start) / length;
    let along = along.clamp(0.0, 1.0);
    if vertical || rtl { 1.0 - along } else { along }
}

pub(crate) fn track_point(
    bounds: Rect,
    vertical: bool,
    rtl: bool,
    thumb: f64,
    fraction: f64,
) -> Point {
    let (start, length) = travel(bounds, vertical, thumb);
    let fraction = fraction.clamp(0.0, 1.0);
    let along = if vertical || rtl {
        1.0 - fraction
    } else {
        fraction
    };
    let at = start + length.max(0.0) * along;
    if vertical {
        Point::new(bounds.center().x, at)
    } else {
        Point::new(at, bounds.center().y)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SliderOrientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SliderSemanticAction {
    SetValue(i32),
    Increment,
    Decrement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderInput {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Semantic(SliderSemanticAction),
    Cancel,
}

pub struct Slider {
    label: String,
    range: IntegerRange,
    orientation: SliderOrientation,
    enabled: bool,
    dragging: bool,
    hovered: bool,
    direction: LayoutDirection,
    thumb: f64,
}

impl Slider {
    pub fn new(
        label: impl Into<String>,
        range: IntegerRange,
        orientation: SliderOrientation,
    ) -> Self {
        Self {
            label: label.into(),
            range,
            orientation,
            enabled: true,
            dragging: false,
            hovered: false,
            direction: LayoutDirection::Ltr,
            thumb: 0.0,
        }
    }

    pub fn set_direction(&mut self, direction: LayoutDirection) {
        self.direction = direction;
    }
    pub const fn value(&self) -> i32 {
        self.range.value()
    }
    pub const fn range(&self) -> IntegerRange {
        self.range
    }
    pub const fn orientation(&self) -> SliderOrientation {
        self.orientation
    }

    pub fn set_enabled(
        &mut self,
        tree: &mut Tree,
        id: NodeId,
        enabled: bool,
    ) -> Result<(), TreeError> {
        require_node(tree, id)?;
        if self.enabled == enabled {
            return Ok(());
        }
        self.enabled = enabled;
        if !enabled {
            self.dragging = false;
            self.hovered = false;
            if tree.pointer_capture() == Some(id) {
                tree.set_pointer_capture(None)?;
            }
        }
        invalidate_value(tree, id)
    }

    pub fn handle(
        &mut self,
        tree: &mut Tree,
        id: NodeId,
        input: SliderInput,
    ) -> Result<Option<i32>, TreeError> {
        let bounds = tree.bounds(id).ok_or(TreeError::MissingNode)?;
        if !self.enabled {
            return Ok(None);
        }
        let old = self.range.value();
        match input {
            SliderInput::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if tree.hit_test(position) == Some(id) => {
                tree.focus_by_pointer(id)?;
                tree.set_pointer_capture(Some(id))?;
                self.dragging = true;
                self.set_from_point(bounds, position);
            }
            SliderInput::Pointer(PointerEvent::Move { position }) => {
                let hovered = bounds.contains(position)
                    && (tree.pointer_capture() == Some(id) || tree.hit_test(position) == Some(id));
                if hovered != self.hovered {
                    self.hovered = hovered;
                    tree.invalidate(id, Dirty::PAINT)?;
                }
                if self.dragging && tree.pointer_capture() == Some(id) {
                    self.set_from_point(bounds, position);
                }
            }
            SliderInput::Pointer(PointerEvent::Up {
                position,
                button: PointerButton::Primary,
            }) if self.dragging => {
                if tree.pointer_capture() == Some(id) {
                    self.set_from_point(bounds, position);
                    tree.set_pointer_capture(None)?;
                }
                self.dragging = false;
            }
            SliderInput::Key(KeyEvent::Down { key, .. }) if tree.focus() == Some(id) => {
                self.handle_key(key)
            }
            SliderInput::Semantic(action) => self.handle_semantic(action),
            SliderInput::Cancel => {
                self.dragging = false;
                if tree.pointer_capture() == Some(id) {
                    tree.set_pointer_capture(None)?;
                }
            }
            _ => {}
        }
        changed_value(tree, id, old, self.range.value())
    }

    fn set_from_point(&mut self, bounds: Rect, point: Point) {
        let vertical = self.orientation == SliderOrientation::Vertical;
        let rtl = self.direction == LayoutDirection::Rtl;
        let fraction = track_fraction(bounds, vertical, rtl, self.thumb, point);
        let value = self.range.value_at_fraction(fraction);
        self.range.set_value(self.range.snap(value));
    }

    fn handle_key(&mut self, key: Key) {
        let rtl = self.direction == LayoutDirection::Rtl
            && self.orientation == SliderOrientation::Horizontal;
        match key.in_reading_order(rtl) {
            Key::ArrowRight | Key::ArrowUp => {
                self.range.increment();
            }
            Key::ArrowLeft | Key::ArrowDown => {
                self.range.decrement();
            }
            Key::PageUp => {
                self.range.page_increment();
            }
            Key::PageDown => {
                self.range.page_decrement();
            }
            Key::Home => {
                self.range.set_value(self.range.minimum());
            }
            Key::End => {
                self.range.set_value(self.range.maximum());
            }
            _ => {}
        }
    }

    fn handle_semantic(&mut self, action: SliderSemanticAction) {
        match action {
            SliderSemanticAction::SetValue(value) => {
                self.range.set_value(self.range.snap(value));
            }
            SliderSemanticAction::Increment => {
                self.range.increment();
            }
            SliderSemanticAction::Decrement => {
                self.range.decrement();
            }
        }
    }

    pub fn visual_state(&self, tree: &Tree, id: NodeId) -> VisualState {
        VisualState::NONE
            .set(VisualState::DISABLED, !self.enabled)
            .set(VisualState::HOVERED, self.hovered || self.dragging)
            .set(VisualState::PRESSED, self.dragging)
            .set(VisualState::FOCUSED, tree.focus() == Some(id))
            .set(VisualState::FOCUS_VISIBLE, tree.focus_visible(id))
    }

    pub fn semantics(&self) -> SemanticNode {
        range_semantics(SemanticRole::Slider, &self.label, self.range, self.enabled)
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, tree: &Tree, id: NodeId) {
        let state = self.visual_state(tree, id);
        self.paint_state(cx, state);
    }

    pub fn paint_state(&self, cx: &mut PaintContext<'_>, state: VisualState) {
        let query = |slot| StyleQuery::new(ControlKind::Slider, slot).state(state);
        let (track, range, thumb) = (
            cx.style(query(Slot::Track)),
            cx.style(query(Slot::Range)),
            cx.style(query(Slot::Thumb)),
        );
        let bounds = cx.bounds;
        let vertical = self.orientation == SliderOrientation::Vertical;
        let along = if vertical {
            thumb.min_height
        } else {
            thumb.min_width
        };
        let center = track_point(bounds, vertical, cx.rtl, along, self.range.fraction());
        let (track_rect, range_rect) = if vertical {
            let t = track.min_width;
            let x = bounds.origin.x + (bounds.size.width - t) / 2.0;
            (
                Rect::from_xywh(x, bounds.origin.y, t, bounds.size.height),
                Rect::from_xywh(x, center.y, t, bounds.max_y() - center.y),
            )
        } else {
            let t = track.min_height;
            let y = bounds.origin.y + (bounds.size.height - t) / 2.0;
            let (start, end) = if cx.rtl {
                (center.x, bounds.max_x())
            } else {
                (bounds.origin.x, center.x)
            };
            (
                Rect::from_xywh(bounds.origin.x, y, bounds.size.width, t),
                Rect::from_xywh(start, y, end - start, t),
            )
        };
        cx.slot(track_rect, &track, |_, _| {});
        let faded = range.opacity < 1.0;
        if faded {
            let _ = cx.list.push_opacity(range.opacity);
        }
        fill_shape(
            cx.list,
            range_rect,
            &range.radius,
            cx.rtl,
            &range.background,
        );
        if faded {
            let _ = cx.list.pop_opacity();
        }
        let (w, h) = (thumb.min_width, thumb.min_height);
        let knob = Rect::from_xywh(center.x - w / 2.0, center.y - h / 2.0, w, h);
        cx.slot(knob, &thumb, |_, _| {});
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpinBoxSemanticAction {
    SetValue(i32),
    Increment,
    Decrement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpinBoxInput {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Semantic(SpinBoxSemanticAction),
}

pub const STEPPER_WIDTH: f64 = 24.0;

pub struct SpinBox {
    label: String,
    range: IntegerRange,
    enabled: bool,
    direction: LayoutDirection,
    text: StepText,
    locale: Locale,
}

impl SpinBox {
    pub fn new(label: impl Into<String>, range: IntegerRange) -> Self {
        let label = label.into();
        let locale = Locale::root();
        let text = StepText::new(
            &label,
            &locale.format_integer(range.value().into()),
            integer_filter(range, locale.clone()),
        );
        Self {
            label,
            range,
            enabled: true,
            direction: LayoutDirection::Ltr,
            text,
            locale,
        }
    }

    #[must_use]
    pub fn with_locale(mut self, locale: Locale) -> Self {
        self.text
            .set_filter(integer_filter(self.range, locale.clone()));
        self.locale = locale;
        self.text.set(&self.formatted());
        self
    }

    fn formatted(&self) -> String {
        self.locale.format_integer(self.range.value().into())
    }

    pub fn set_direction(&mut self, direction: LayoutDirection) {
        self.direction = direction;
    }

    pub fn stepper_rect(&self, bounds: Rect) -> Rect {
        let width = STEPPER_WIDTH.min(bounds.size.width);
        let x = match self.direction {
            LayoutDirection::Ltr => bounds.max_x() - width,
            LayoutDirection::Rtl => bounds.origin.x,
        };
        Rect::from_xywh(x, bounds.origin.y, width, bounds.size.height)
    }
    pub const fn value(&self) -> i32 {
        self.range.value()
    }
    pub const fn range(&self) -> IntegerRange {
        self.range
    }
    pub fn set_enabled(
        &mut self,
        tree: &mut Tree,
        id: NodeId,
        enabled: bool,
    ) -> Result<(), TreeError> {
        require_node(tree, id)?;
        if self.enabled != enabled {
            self.enabled = enabled;
            invalidate_value(tree, id)?;
        }
        Ok(())
    }
    pub fn handle(
        &mut self,
        tree: &mut Tree,
        id: NodeId,
        input: SpinBoxInput,
    ) -> Result<Option<i32>, TreeError> {
        let bounds = tree.bounds(id).ok_or(TreeError::MissingNode)?;
        if !self.enabled {
            return Ok(None);
        }
        let old = self.range.value();
        match input {
            SpinBoxInput::Key(KeyEvent::Down { key, .. }) if tree.focus() == Some(id) => {
                match key {
                    Key::ArrowUp => {
                        self.range.increment();
                    }
                    Key::ArrowDown => {
                        self.range.decrement();
                    }
                    Key::PageUp => {
                        self.range.page_increment();
                    }
                    Key::PageDown => {
                        self.range.page_decrement();
                    }
                    Key::Home => {
                        self.range.set_value(self.range.minimum());
                    }
                    Key::End => {
                        self.range.set_value(self.range.maximum());
                    }
                    _ => {}
                }
            }
            SpinBoxInput::Semantic(action) => match action {
                SpinBoxSemanticAction::SetValue(value) => {
                    self.range.set_value(value);
                }
                SpinBoxSemanticAction::Increment => {
                    self.range.increment();
                }
                SpinBoxSemanticAction::Decrement => {
                    self.range.decrement();
                }
            },
            SpinBoxInput::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if tree.hit_test(position) == Some(id) => {
                tree.focus_by_pointer(id)?;
                if self.stepper_rect(bounds).contains(position) {
                    if position.y < bounds.origin.y + bounds.size.height / 2.0 {
                        self.range.increment();
                    } else {
                        self.range.decrement();
                    }
                }
            }
            _ => {}
        }
        changed_value(tree, id, old, self.range.value())
    }
    pub fn visual_state(&self, tree: &Tree, id: NodeId) -> VisualState {
        VisualState::NONE
            .set(VisualState::DISABLED, !self.enabled)
            .set(VisualState::FOCUSED, tree.focus() == Some(id))
            .set(VisualState::FOCUS_VISIBLE, tree.focus() == Some(id))
    }
    pub fn semantics(&self) -> SemanticNode {
        range_semantics(
            SemanticRole::SpinButton,
            &self.label,
            self.range,
            self.enabled,
        )
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, tree: &Tree, id: NodeId) {
        let state = self.visual_state(tree, id);
        paint_stepper_field(cx, &self.formatted(), state, self.stepper_rect(cx.bounds));
    }
}

pub(crate) fn paint_stepper_field(
    cx: &mut PaintContext<'_>,
    text: &str,
    state: VisualState,
    steppers: Rect,
) {
    let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root).state(state));
    let arrow = VisualState::NONE.set(VisualState::DISABLED, state.disabled());
    paint_stepper_box(cx, state, steppers, [arrow; 2], |cx, rect| {
        cx.label(rect, text, &style, TextAlign::Start);
    });
}

pub(crate) fn paint_stepper_box(
    cx: &mut PaintContext<'_>,
    state: VisualState,
    steppers: Rect,
    arrows: [VisualState; 2],
    text: impl FnOnce(&mut PaintContext<'_>, Rect),
) {
    let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root).state(state));
    let bounds = cx.bounds;
    cx.slot(bounds, &style, |cx, rect| {
        let width = (rect.size.width - steppers.size.width).max(0.0);
        let x = if cx.rtl {
            rect.max_x() - width
        } else {
            rect.origin.x
        };
        text(
            cx,
            Rect::from_xywh(x, rect.origin.y, width, rect.size.height),
        );
        let half = steppers.size.height / 2.0;
        let up = Rect::from_xywh(
            steppers.origin.x,
            steppers.origin.y,
            steppers.size.width,
            half,
        );
        let down = up.translate(0.0, half);
        for ((rect, glyph), arrow) in [(up, Icon::ChevronUp), (down, Icon::ChevronDown)]
            .into_iter()
            .zip(arrows)
        {
            let query = StyleQuery::new(ControlKind::Input, Slot::Icon).state(arrow);
            let mut chevron = cx.style(query);
            chevron.icon_size = chevron.icon_size.min(half + 2.0);
            cx.slot(rect, &chevron, |cx, rect| cx.icon(rect, glyph, &chevron));
        }
    });
}

#[deprecated(since = "0.1.0", note = "renamed to `Progress`")]
pub type ProgressBar = Progress;

pub struct Progress {
    label: String,
    value: Option<(u32, u32)>,
    fill: Cell<(f64, Option<f64>)>,
    shown: Cell<f64>,
    motion_ms: u32,
    maximum: u32,
}
impl Progress {
    pub fn new(label: impl Into<String>, value: u32, maximum: u32) -> Result<Self, RangeError> {
        if maximum == 0 {
            return Err(RangeError::InvalidMaximum);
        }
        let value = value.min(maximum);
        let fraction = f64::from(value) / f64::from(maximum);
        Ok(Self {
            label: label.into(),
            value: Some((value, maximum)),
            fill: Cell::new((fraction, Some(f64::NEG_INFINITY))),
            shown: Cell::new(fraction),
            motion_ms: 0,
            maximum,
        })
    }
    pub fn indeterminate(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: None,
            fill: Cell::new((0.0, Some(f64::NEG_INFINITY))),
            shown: Cell::new(0.0),
            motion_ms: 0,
            maximum: 100,
        }
    }

    fn change(&mut self, value: u32, maximum: u32) {
        self.value = Some((value, maximum));
        self.maximum = maximum;
        self.fill.set((self.shown.get(), None));
    }

    fn clear(&mut self) -> bool {
        if self.value.take().is_none() {
            return false;
        }
        self.fill.set((0.0, Some(f64::NEG_INFINITY)));
        self.shown.set(0.0);
        true
    }

    fn shown_at(&self, tokens: &choscorui_core::DesignTokens, time: f64) -> f64 {
        let target = self.fraction().unwrap_or(0.0).clamp(0.0, 1.0);
        let (from, started) = self.fill.get();
        let started = started.unwrap_or(time);
        self.fill.set((from, Some(started)));
        let linear = if tokens.motion.reduced || self.motion_ms == 0 {
            1.0
        } else {
            ((time - started) * 1000.0 / f64::from(self.motion_ms)).clamp(0.0, 1.0)
        };
        let shown = from + (target - from) * tokens.motion.easing.solve(linear);
        self.shown.set(shown);
        shown
    }
    pub const fn value(&self) -> Option<(u32, u32)> {
        self.value
    }
    pub fn set_value(
        &mut self,
        tree: &mut Tree,
        id: NodeId,
        value: u32,
        maximum: u32,
    ) -> Result<(), RangeError> {
        if maximum == 0 {
            return Err(RangeError::InvalidMaximum);
        }
        if !tree.contains(id) {
            return Err(RangeError::MissingNode);
        }
        let next = Some((value.min(maximum), maximum));
        if self.value != next {
            self.change(value.min(maximum), maximum);
            invalidate_value(tree, id).map_err(|_| RangeError::MissingNode)?;
        }
        Ok(())
    }
    pub fn set_indeterminate(&mut self, tree: &mut Tree, id: NodeId) -> Result<(), TreeError> {
        require_node(tree, id)?;
        if self.clear() {
            invalidate_value(tree, id)?;
        }
        Ok(())
    }
    pub fn needs_frame(&self, visible: bool) -> bool {
        visible && self.value.is_none()
    }
    pub fn fraction(&self) -> Option<f64> {
        self.value
            .map(|(value, maximum)| f64::from(value) / f64::from(maximum))
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = cx.state;
        let track = cx.style(StyleQuery::new(ControlKind::Progress, Slot::Track).state(state));
        let fill = cx.style(StyleQuery::new(ControlKind::Progress, Slot::Indicator).state(state));
        let bounds = cx.bounds;
        let height = track.min_height.min(bounds.size.height);
        let bar = Rect::from_xywh(
            bounds.origin.x,
            bounds.origin.y + (bounds.size.height - height) / 2.0,
            bounds.size.width,
            height,
        );
        let reduced = cx.tokens.motion.reduced;
        let shown = self.shown_at(cx.tokens, cx.time);
        cx.slot(bar, &track, |cx, _| {
            let segments: Vec<(f64, f64)> = match self.fraction() {
                Some(_) => vec![(0.0, bar.size.width * shown)],
                None if reduced => {
                    let stripe = (bar.size.height * 2.0).max(1.0);
                    let count = (bar.size.width / (stripe * 2.0)).ceil() as usize;
                    (0..count)
                        .map(|index| (index as f64 * stripe * 2.0, stripe))
                        .collect()
                }
                None => {
                    let width = bar.size.width * 0.3;
                    let phase = (cx.time / INDETERMINATE_PERIOD).fract();
                    vec![(-width + (bar.size.width + width) * phase, width)]
                }
            };
            let path = Path::rounded_rect_corners(bar, track.radius.physical(cx.rtl));
            if cx.list.push_clip_path(path).is_err() {
                cx.list.push_clip(bar);
            }
            for (start, width) in segments {
                let x = if cx.rtl {
                    bar.max_x() - start - width
                } else {
                    bar.origin.x + start
                };
                let indicator = Rect::from_xywh(x, bar.origin.y, width, bar.size.height);
                fill_area(cx.list, indicator, cx.rtl, &fill.background);
            }
            let _ = cx.list.pop_clip();
        });
    }

    pub fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::ProgressIndicator,
            name: self.label.clone(),
            description: String::new(),
            value: self.value.map(|(value, maximum)| {
                format!("{}%", u64::from(value) * 100 / u64::from(maximum))
            }),
            state: SemanticState {
                range: self.value.map(|(value, maximum)| SemanticRange {
                    value: value.into(),
                    minimum: 0.0,
                    maximum: maximum.into(),
                    step: 1.0,
                }),
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }
}

impl From<IntegerRange> for SemanticRange {
    fn from(range: IntegerRange) -> Self {
        Self {
            value: range.value().into(),
            minimum: range.minimum().into(),
            maximum: range.maximum().into(),
            step: range.step().into(),
        }
    }
}

pub const INDETERMINATE_PERIOD: f64 = 1.2;

fn range_semantics(
    role: SemanticRole,
    label: &str,
    range: IntegerRange,
    enabled: bool,
) -> SemanticNode {
    SemanticNode {
        role,
        name: label.to_owned(),
        description: String::new(),
        value: Some(range.value().to_string()),
        state: SemanticState {
            disabled: !enabled,
            range: Some(range.into()),
            ..SemanticState::default()
        },
        relations: Vec::new(),
        actions: if enabled {
            vec![
                SemanticAction::SetValue,
                SemanticAction::Increment,
                SemanticAction::Decrement,
                SemanticAction::Focus,
            ]
        } else {
            Vec::new()
        },
        text: None,
    }
}

fn integer(value: f64) -> Option<i32> {
    value.is_finite().then(|| {
        value
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    })
}

fn parse_integer(value: Option<&str>) -> Option<i32> {
    integer(value?.trim().parse::<f64>().ok()?)
}

fn range_reply(routed: crate::hosted::Routed) -> choscorui_core::EventReply {
    use crate::hosted::Routed;
    match routed {
        Routed::Pointer(PointerEvent::Down { .. } | PointerEvent::Up { .. })
        | Routed::Key(KeyEvent::Down {
            key:
                Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::PageUp
                | Key::PageDown
                | Key::Home
                | Key::End,
            ..
        }) => choscorui_core::EventReply::Stop,
        _ => choscorui_core::EventReply::Continue,
    }
}

fn emit_number(cx: &mut crate::ControlContext<'_>, changed: Result<Option<i32>, TreeError>) {
    if let Ok(Some(value)) = changed {
        cx.emit(crate::ControlMessage::Changed(crate::ControlValue::Number(
            f64::from(value),
        )));
        cx.request_semantics();
    }
}

impl crate::CustomControl for Slider {
    fn measure(&mut self, cx: &crate::MeasureContext<'_>) -> choscorui_core::Measured {
        let root = cx.style(StyleQuery::new(ControlKind::Slider, Slot::Root));
        let size = match self.orientation {
            SliderOrientation::Horizontal => {
                choscorui_core::Size::new(root.min_width, root.min_height)
            }
            SliderOrientation::Vertical => {
                choscorui_core::Size::new(root.min_height, root.min_width)
            }
        };
        choscorui_core::Measured::new(cx.constraints.constrain(size))
    }

    fn arrange(&mut self, cx: &crate::MeasureContext<'_>, _bounds: Rect) {
        self.direction = cx.direction;
        let thumb = cx.style(StyleQuery::new(ControlKind::Slider, Slot::Thumb));
        self.thumb = match self.orientation {
            SliderOrientation::Horizontal => thumb.min_width,
            SliderOrientation::Vertical => thumb.min_height,
        };
    }

    fn event(
        &mut self,
        cx: &mut crate::ControlContext<'_>,
        event: &crate::ControlEvent,
    ) -> choscorui_core::EventReply {
        if *event == crate::ControlEvent::Hover(false) && self.hovered {
            self.hovered = false;
            cx.request_paint();
        }
        let Some(routed) = crate::hosted::route(cx, event) else {
            return choscorui_core::EventReply::Continue;
        };
        let input = match routed {
            crate::hosted::Routed::Pointer(event) => SliderInput::Pointer(event),
            crate::hosted::Routed::Key(event) => SliderInput::Key(event),
            crate::hosted::Routed::Cancel => SliderInput::Cancel,
        };
        let node = cx.node();
        let changed = self.handle(cx.tree_mut(), node, input);
        emit_number(cx, changed);
        cx.request_paint();
        range_reply(routed)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = cx
            .state
            .set(VisualState::HOVERED, cx.state.hovered() || self.dragging)
            .set(VisualState::PRESSED, self.dragging)
            .set(VisualState::DISABLED, cx.state.disabled() || !self.enabled);
        self.paint_state(cx, state);
    }

    fn semantics(&self) -> SemanticNode {
        range_semantics(SemanticRole::Slider, &self.label, self.range, self.enabled)
    }

    fn perform(
        &mut self,
        cx: &mut crate::ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        let semantic = match action {
            SemanticAction::SetValue => match parse_integer(value) {
                Some(value) => SliderSemanticAction::SetValue(value),
                None => return false,
            },
            SemanticAction::Increment => SliderSemanticAction::Increment,
            SemanticAction::Decrement => SliderSemanticAction::Decrement,
            SemanticAction::Focus => {
                cx.request_focus();
                return true;
            }
            _ => return false,
        };
        let node = cx.node();
        let changed = self.handle(cx.tree_mut(), node, SliderInput::Semantic(semantic));
        emit_number(cx, changed);
        cx.request_paint();
        true
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.dragging = false;
            self.hovered = false;
        }
    }

    fn set_value(&mut self, value: &crate::ControlValue) -> bool {
        match value {
            crate::ControlValue::Number(value) => integer(*value).is_some_and(|value| {
                self.range.set_value(value);
                true
            }),
            _ => false,
        }
    }
}

fn integer_filter(range: IntegerRange, locale: Locale) -> InputFilter {
    NumberInput::new(locale, 0)
        .with_range(
            Some(f64::from(range.minimum())),
            Some(f64::from(range.maximum())),
        )
        .filter()
}

impl SpinBox {
    fn pending(&self) -> Option<i32> {
        let value = self.locale.parse_integer(self.text.text().trim()).ok()?;
        let value = value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        Some(value.clamp(self.range.minimum(), self.range.maximum()))
    }

    fn commit(&mut self, cx: &mut crate::ControlContext<'_>) {
        if let Some(value) = self.pending()
            && value != self.range.value()
        {
            self.range.set_value(value);
            cx.emit(crate::ControlMessage::Changed(crate::ControlValue::Number(
                f64::from(value),
            )));
        }
        self.text.set(&self.formatted());
        cx.request_paint();
        cx.request_semantics();
    }

    fn step(&mut self, cx: &mut crate::ControlContext<'_>, key: Key) {
        let before = self.range.value();
        if let Some(value) = self.pending() {
            self.range.set_value(value);
        }
        let pending = self.range.value();
        match key {
            Key::ArrowUp => self.range.increment(),
            Key::ArrowDown => self.range.decrement(),
            Key::PageUp => self.range.page_increment(),
            Key::PageDown => self.range.page_decrement(),
            Key::Home => self.range.set_value(self.range.minimum()),
            _ => self.range.set_value(self.range.maximum()),
        };
        if self.range.value() == pending {
            cx.beep();
        }
        if self.range.value() != before {
            cx.emit(crate::ControlMessage::Changed(crate::ControlValue::Number(
                f64::from(self.range.value()),
            )));
        }
        self.text.set(&self.formatted());
        cx.request_paint();
        cx.request_semantics();
    }

    fn steppers(bounds: Rect, rtl: bool) -> Rect {
        let width = STEPPER_WIDTH.min(bounds.size.width);
        let x = if rtl {
            bounds.origin.x
        } else {
            bounds.max_x() - width
        };
        Rect::from_xywh(x, bounds.origin.y, width, bounds.size.height)
    }
}

impl crate::CustomControl for SpinBox {
    fn measure(&mut self, cx: &crate::MeasureContext<'_>) -> choscorui_core::Measured {
        let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root));
        let text = [self.range.minimum(), self.range.maximum()]
            .iter()
            .map(|&bound| {
                cx.text
                    .width(&self.locale.format_integer(bound.into()), &style.text)
            })
            .fold(0.0, f64::max);
        let size = choscorui_core::Size::new(
            (text + style.padding.horizontal() + STEPPER_WIDTH).max(style.min_width),
            (style.text.line_height + style.padding.vertical()).max(style.min_height),
        );
        choscorui_core::Measured::new(cx.constraints.constrain(size))
    }

    fn arrange(&mut self, cx: &crate::MeasureContext<'_>, _bounds: Rect) {
        self.direction = cx.direction;
    }

    fn event(
        &mut self,
        cx: &mut crate::ControlContext<'_>,
        event: &crate::ControlEvent,
    ) -> choscorui_core::EventReply {
        use crate::ControlEvent;
        use choscorui_core::EventReply;
        if cx.phase() != choscorui_core::EventPhase::Target {
            return EventReply::Continue;
        }
        let rtl = self.direction == LayoutDirection::Rtl;
        let steppers = Self::steppers(cx.bounds(), rtl);
        if let Some(key) = self.text.track_steppers(cx, event, steppers) {
            self.step(cx, key);
            cx.request_focus();
            return EventReply::Stop;
        }
        match event {
            ControlEvent::Key(KeyEvent::Down { key, .. })
                if cx.is_focused()
                    && matches!(
                        key,
                        Key::ArrowUp
                            | Key::ArrowDown
                            | Key::PageUp
                            | Key::PageDown
                            | Key::Home
                            | Key::End
                    ) =>
            {
                self.step(cx, *key);
                EventReply::Stop
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Enter, ..
            }) if cx.is_focused() => {
                self.commit(cx);
                EventReply::Stop
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Escape, ..
            }) if cx.is_focused() => {
                self.text.set(&self.formatted());
                cx.request_paint();
                EventReply::Continue
            }
            ControlEvent::FocusChanged(true) => {
                self.text.select_all();
                cx.request_paint();
                EventReply::Continue
            }
            ControlEvent::FocusChanged(false) => {
                self.commit(cx);
                EventReply::Continue
            }
            _ => {
                let rect = crate::form::step_text::text_rect(cx.bounds(), steppers);
                let (reply, edited) = self.text.event(cx, event, rect);
                if edited {
                    cx.request_semantics();
                }
                reply
            }
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = cx
            .state
            .set(VisualState::FOCUS_VISIBLE, cx.state.focused())
            .set(VisualState::DISABLED, cx.state.disabled() || !self.enabled);
        let steppers = Self::steppers(cx.bounds, cx.rtl);
        let range = self.range;
        let ends = (
            range.value() >= range.maximum(),
            range.value() <= range.minimum(),
        );
        self.text.paint(cx, self.text.state(state), steppers, ends);
    }

    fn deadline(&self) -> Option<f64> {
        self.text.deadline()
    }

    fn semantics(&self) -> SemanticNode {
        range_semantics(
            SemanticRole::SpinButton,
            &self.label,
            self.range,
            self.enabled,
        )
    }

    fn perform(
        &mut self,
        cx: &mut crate::ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        let semantic = match action {
            SemanticAction::SetValue => match parse_integer(value) {
                Some(value) => SpinBoxSemanticAction::SetValue(value),
                None => return false,
            },
            SemanticAction::Increment => SpinBoxSemanticAction::Increment,
            SemanticAction::Decrement => SpinBoxSemanticAction::Decrement,
            SemanticAction::Focus => {
                cx.request_focus();
                return true;
            }
            _ => return false,
        };
        let node = cx.node();
        let changed = self.handle(cx.tree_mut(), node, SpinBoxInput::Semantic(semantic));
        self.text.set(&self.formatted());
        emit_number(cx, changed);
        cx.request_paint();
        true
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.text.set_enabled(enabled);
    }

    fn set_value(&mut self, value: &crate::ControlValue) -> bool {
        match value {
            crate::ControlValue::Number(value) => integer(*value).is_some_and(|value| {
                self.range.set_value(value);
                self.text.set(&self.formatted());
                true
            }),
            _ => false,
        }
    }
}

impl crate::CustomControl for Progress {
    fn measure(&mut self, cx: &crate::MeasureContext<'_>) -> choscorui_core::Measured {
        let track = cx.style(StyleQuery::new(ControlKind::Progress, Slot::Track));
        let width = crate::form::input::default_width(cx, &track);
        let size = choscorui_core::Size::new(width, track.min_height);
        choscorui_core::Measured::new(cx.constraints.constrain(size))
    }

    fn arrange(&mut self, cx: &crate::MeasureContext<'_>, _bounds: Rect) {
        self.motion_ms = cx
            .style(StyleQuery::new(ControlKind::Progress, Slot::Indicator))
            .motion_ms;
    }

    fn event(
        &mut self,
        _cx: &mut crate::ControlContext<'_>,
        _event: &crate::ControlEvent,
    ) -> choscorui_core::EventReply {
        choscorui_core::EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        Progress::paint(self, cx);
    }

    fn semantics(&self) -> SemanticNode {
        Progress::semantics(self)
    }

    fn focusable(&self) -> bool {
        false
    }

    fn set_value(&mut self, value: &crate::ControlValue) -> bool {
        let maximum = self.maximum;
        match value {
            crate::ControlValue::Number(number)
                if number.fract() == 0.0 && (0.0..=f64::from(maximum)).contains(number) =>
            {
                if self.value != Some((*number as u32, maximum)) {
                    self.change(*number as u32, maximum);
                }
                true
            }
            crate::ControlValue::Mixed(None) => {
                self.clear();
                true
            }
            _ => false,
        }
    }

    fn animating(&self, time: f64) -> bool {
        let (_, started) = self.fill.get();
        let filling =
            started.is_none_or(|started| (time - started) * 1000.0 < f64::from(self.motion_ms));
        self.needs_frame(true) || filling
    }
}

fn require_node(tree: &Tree, id: NodeId) -> Result<(), TreeError> {
    tree.contains(id)
        .then_some(())
        .ok_or(TreeError::MissingNode)
}
fn invalidate_value(tree: &mut Tree, id: NodeId) -> Result<(), TreeError> {
    tree.invalidate(id, Dirty::PAINT)?;
    tree.invalidate(id, Dirty::SEMANTICS)
}
fn changed_value(
    tree: &mut Tree,
    id: NodeId,
    old: i32,
    new: i32,
) -> Result<Option<i32>, TreeError> {
    if old == new {
        Ok(None)
    } else {
        invalidate_value(tree, id)?;
        Ok(Some(new))
    }
}
