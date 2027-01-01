use super::View;
use super::env::Metric;
use super::host::{Cx, Flex, Inner};
use choscorui_controls::{
    ControlContext, ControlEvent, ControlKind, ControlMessage, ControlValue, CustomControl,
    MeasureContext, OverlayScrollBar, PaintContext, ScrollOrientation, Separator,
    SeparatorOrientation, Slot, StyleQuery,
};
use choscorui_core::{
    Axis, ChildMeasure, Constraints, CustomLayout, DesignTokens, Dirty, EventPhase, EventReply,
    ItemAlign, Key, KeyEvent, LayoutDirection, LayoutKind, LayoutStyle, MainAlign, Measured,
    NodeId, Point, PointerEvent, Rect, SemanticAction, SemanticNode, SemanticRole, SemanticState,
    SharedLayout, Size, Space, Track, WheelUnit,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HorizontalAlignment {
    Leading,
    #[default]
    Center,
    Trailing,
    Fill,
}

impl HorizontalAlignment {
    pub(crate) fn item(self) -> ItemAlign {
        match self {
            Self::Leading => ItemAlign::Start,
            Self::Center => ItemAlign::Center,
            Self::Trailing => ItemAlign::End,
            Self::Fill => ItemAlign::Stretch,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum VerticalAlignment {
    Top,
    #[default]
    Center,
    Bottom,
    FirstBaseline,
    Fill,
}

impl VerticalAlignment {
    pub(super) fn item(self) -> ItemAlign {
        match self {
            Self::Top => ItemAlign::Start,
            Self::Center => ItemAlign::Center,
            Self::Bottom => ItemAlign::End,
            Self::FirstBaseline => ItemAlign::Baseline,
            Self::Fill => ItemAlign::Stretch,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Alignment {
    pub horizontal: HorizontalAlignment,
    pub vertical: VerticalAlignment,
}

impl Alignment {
    pub const CENTER: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Center);
    pub const LEADING: Self = Self::new(HorizontalAlignment::Leading, VerticalAlignment::Center);
    pub const TRAILING: Self = Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Center);
    pub const TOP: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Top);
    pub const BOTTOM: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Bottom);
    pub const TOP_LEADING: Self = Self::new(HorizontalAlignment::Leading, VerticalAlignment::Top);
    pub const TOP_TRAILING: Self = Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Top);
    pub const BOTTOM_LEADING: Self =
        Self::new(HorizontalAlignment::Leading, VerticalAlignment::Bottom);
    pub const BOTTOM_TRAILING: Self =
        Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Bottom);
    pub const FILL: Self = Self::new(HorizontalAlignment::Fill, VerticalAlignment::Fill);

    pub const fn new(horizontal: HorizontalAlignment, vertical: VerticalAlignment) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    pub(crate) fn items(self) -> (ItemAlign, ItemAlign) {
        (self.vertical.item(), self.horizontal.item())
    }
}

impl Default for Alignment {
    fn default() -> Self {
        Self::CENTER
    }
}

pub(super) const DEFAULT_SPACING: Space = Space::S2;

pub(crate) fn parent_tokens(cx: &Cx) -> DesignTokens {
    cx.inner
        .themes
        .resolve(&cx.inner.tree, cx.parent)
        .unwrap_or_else(|_| cx.inner.themes.application())
}

fn stack<C: View>(
    cx: &mut Cx,
    axis: Axis,
    children: C,
    spacing: Metric,
    cross: ItemAlign,
    main: MainAlign,
) -> NodeId {
    let node = stack_node(cx, axis, spacing, cross, main);
    let env = cx.env.clone();
    cx.within(node, env).mount(children);
    node
}

#[inline(never)]
pub(super) fn stack_node(
    cx: &mut Cx,
    axis: Axis,
    spacing: Metric,
    cross: ItemAlign,
    main: MainAlign,
) -> NodeId {
    let tokens = parent_tokens(cx);
    let style = LayoutStyle {
        kind: LayoutKind::Stack {
            axis,
            spacing: spacing.resolve(&tokens),
            main_align: main,
            cross_align: cross,
        },
        ..LayoutStyle::default()
    };
    cx.node(style)
}

pub(crate) struct WrapRow<C>(pub(crate) C, pub(crate) Space);

impl<C: View> View for WrapRow<C> {
    fn mount(self, cx: &mut Cx) {
        let node = wrap_node(cx, self.1);
        let env = cx.env.clone();
        cx.within(node, env).mount(self.0);
    }
}

#[inline(never)]
fn wrap_node(cx: &mut Cx, spacing: Space) -> NodeId {
    let gap = parent_tokens(cx).gap(spacing);
    cx.node(LayoutStyle {
        kind: LayoutKind::Custom(SharedLayout::new(WrapLayout { gap })),
        ..LayoutStyle::default()
    })
}

struct WrapLayout {
    gap: f64,
}

impl CustomLayout for WrapLayout {
    fn layout(
        &self,
        space: Constraints,
        direction: LayoutDirection,
        children: &mut dyn ChildMeasure,
    ) -> (Size, Vec<Rect>) {
        let limit = space.max.width;
        let sizes: Vec<Size> = (0..children.len())
            .map(|index| {
                let loose = Constraints::loose(Size::new(limit, f64::INFINITY));
                children.measure(index, loose).size
            })
            .collect();
        let mut rects = Vec::with_capacity(sizes.len());
        let (mut x, mut y, mut line, mut width) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        let mut start = 0;
        let finish = |rects: &mut Vec<Rect>, start: usize, y: f64, line: f64| {
            for rect in &mut rects[start..] {
                rect.origin.y = y + (line - rect.size.height) / 2.0;
            }
        };
        for size in sizes {
            if x > 0.0 && x + size.width > limit {
                finish(&mut rects, start, y, line);
                start = rects.len();
                (x, y, line) = (0.0, y + line + self.gap, 0.0);
            }
            rects.push(Rect::new(Point::new(x, 0.0), size));
            width = width.max(x + size.width);
            line = line.max(size.height);
            x += size.width + self.gap;
        }
        finish(&mut rects, start, y, line);
        let size = space.constrain(Size::new(width, y + line));
        if direction == LayoutDirection::Rtl {
            for rect in &mut rects {
                rect.origin.x = size.width - rect.max_x();
            }
        }
        (size, rects)
    }
}

pub struct VStack<C> {
    children: C,
    spacing: Metric,
    alignment: HorizontalAlignment,
    distribution: MainAlign,
}

impl<C: View> VStack<C> {
    pub fn new(children: C) -> Self {
        Self {
            children,
            spacing: DEFAULT_SPACING.into(),
            alignment: HorizontalAlignment::Center,
            distribution: MainAlign::Start,
        }
    }

    #[must_use]
    pub fn spacing(mut self, spacing: impl Into<Metric>) -> Self {
        self.spacing = spacing.into();
        self
    }

    #[must_use]
    pub fn alignment(mut self, alignment: HorizontalAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    #[must_use]
    pub fn distribution(mut self, distribution: MainAlign) -> Self {
        self.distribution = distribution;
        self
    }
}

impl<C: View> View for VStack<C> {
    fn mount(self, cx: &mut Cx) {
        stack(
            cx,
            Axis::Vertical,
            self.children,
            self.spacing,
            self.alignment.item(),
            self.distribution,
        );
    }
}

pub struct HStack<C> {
    children: C,
    spacing: Metric,
    alignment: VerticalAlignment,
    distribution: MainAlign,
}

impl<C: View> HStack<C> {
    pub fn new(children: C) -> Self {
        Self {
            children,
            spacing: DEFAULT_SPACING.into(),
            alignment: VerticalAlignment::Center,
            distribution: MainAlign::Start,
        }
    }

    #[must_use]
    pub fn spacing(mut self, spacing: impl Into<Metric>) -> Self {
        self.spacing = spacing.into();
        self
    }

    #[must_use]
    pub fn alignment(mut self, alignment: VerticalAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    #[must_use]
    pub fn distribution(mut self, distribution: MainAlign) -> Self {
        self.distribution = distribution;
        self
    }
}

impl<C: View> View for HStack<C> {
    fn mount(self, cx: &mut Cx) {
        stack(
            cx,
            Axis::Horizontal,
            self.children,
            self.spacing,
            self.alignment.item(),
            self.distribution,
        );
    }
}

pub struct ZStack<C> {
    children: C,
    alignment: Alignment,
}

impl<C: View> ZStack<C> {
    pub fn new(children: C) -> Self {
        Self {
            children,
            alignment: Alignment::CENTER,
        }
    }

    #[must_use]
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }
}

impl<C: View> View for ZStack<C> {
    fn mount(self, cx: &mut Cx) {
        let node = overlay_node(cx, self.alignment);
        let env = cx.env.clone();
        cx.within(node, env).mount(self.children);
    }
}

#[inline(never)]
pub(super) fn overlay_node(cx: &mut Cx, alignment: Alignment) -> NodeId {
    let style = LayoutStyle {
        kind: LayoutKind::Overlay,
        ..LayoutStyle::default()
    };
    let node = cx.node(style);
    cx.inner.data(node).child_align = Some(alignment.items());
    node
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Spacer {
    min: f64,
}

impl Spacer {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn min_length(mut self, min: f64) -> Self {
        self.min = min.max(0.0);
        self
    }
}

impl View for Spacer {
    fn mount(self, cx: &mut Cx) {
        let style = LayoutStyle {
            min: Size::new(self.min, self.min),
            shrink: true,
            ..LayoutStyle::default()
        };
        let flex = match stack_axis(cx.inner, cx.parent) {
            Some(Axis::Horizontal) => Flex {
                wide: true,
                tall: false,
            },
            Some(Axis::Vertical) => Flex {
                wide: false,
                tall: true,
            },
            None => Flex::default(),
        };
        let node = cx.node(style);
        cx.inner.make_flexible(node, flex);
    }
}

fn stack_axis(inner: &Inner, parent: NodeId) -> Option<Axis> {
    match inner.engine.style(parent).map(|style| &style.kind) {
        Some(LayoutKind::Stack { axis, .. }) => Some(*axis),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Divider;

impl Divider {
    pub fn oriented(orientation: SeparatorOrientation) -> impl View {
        Oriented(orientation)
    }
}

impl View for Divider {
    fn mount(self, cx: &mut Cx) {
        let vertical = stack_axis(cx.inner, cx.parent) == Some(Axis::Horizontal);
        divider_node(
            cx,
            if vertical {
                SeparatorOrientation::Vertical
            } else {
                SeparatorOrientation::Horizontal
            },
        );
    }
}

struct Oriented(SeparatorOrientation);

impl View for Oriented {
    fn mount(self, cx: &mut Cx) {
        divider_node(cx, self.0);
    }
}

#[inline(never)]
fn divider_node(cx: &mut Cx, orientation: SeparatorOrientation) {
    let vertical = orientation == SeparatorOrientation::Vertical;
    let node = cx.control(Box::new(Separator::new(orientation)));
    let style = LayoutStyle {
        align_self: Some(ItemAlign::Stretch),
        ..LayoutStyle::default()
    };
    if let Err(error) = cx.inner.engine.set_style(&cx.inner.tree, node, style) {
        cx.inner.report(super::host::ViewError::Layout(error));
    }
    if !vertical {
        let flex = Flex {
            wide: true,
            tall: false,
        };
        cx.inner.make_flexible(node, flex);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridItem {
    Fixed(f64),
    Flexible { min: f64, max: f64 },
    Fit,
}

impl GridItem {
    fn track(self) -> Track {
        match self {
            Self::Fixed(width) => Track::Fixed(width),
            Self::Flexible { min, max } => Track::Flex {
                weight: 1.0,
                min,
                max,
            },
            Self::Fit => Track::Auto,
        }
    }
}

pub struct Grid<C> {
    columns: Vec<GridItem>,
    children: C,
    spacing: Metric,
}

impl<C: View> Grid<C> {
    pub fn new(columns: Vec<GridItem>, children: C) -> Self {
        Self {
            columns,
            children,
            spacing: DEFAULT_SPACING.into(),
        }
    }

    #[must_use]
    pub fn spacing(mut self, spacing: impl Into<Metric>) -> Self {
        self.spacing = spacing.into();
        self
    }
}

impl<C: View> View for Grid<C> {
    fn mount(self, cx: &mut Cx) {
        let node = grid_node(cx, &self.columns, self.spacing);
        let env = cx.env.clone();
        cx.within(node, env).mount(self.children);
    }
}

#[inline(never)]
fn grid_node(cx: &mut Cx, columns: &[GridItem], spacing: Metric) -> NodeId {
    let tokens = parent_tokens(cx);
    let gap = spacing.resolve(&tokens);
    let columns: Vec<Track> = columns.iter().map(|item| item.track()).collect();
    let count = columns.len().max(1);
    let style = LayoutStyle::grid(columns, Vec::new(), gap);
    let node = cx.node(style);
    cx.inner.data(node).grid_columns = Some(count);
    node
}

pub struct Group<C>(C);

impl<C: View> Group<C> {
    pub fn new(children: C) -> Self {
        Self(children)
    }
}

impl<C: View> View for Group<C> {
    fn mount(self, cx: &mut Cx) {
        cx.mount(self.0);
    }
}

#[derive(Default)]
pub(crate) struct ScrollShared {
    pub offset: Cell<Point>,
    pub content: Cell<Size>,
    pub rtl: Cell<bool>,
}

const WHEEL_LINE: f64 = 40.0;

struct ScrollControl {
    shared: Rc<ScrollShared>,
    axis: Axis,
    bar: OverlayScrollBar,
}

impl ScrollControl {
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
            return if self.scroll_to(cx, self.bar.offset() + amount) {
                EventReply::Stop
            } else {
                EventReply::Continue
            };
        }
        if cx.phase() == EventPhase::Bubble {
            return EventReply::Continue;
        }
        let dragging = self.bar.dragging();
        let reply = self.bar.pointer(event);
        if dragging != self.bar.dragging() {
            cx.capture_pointer(self.bar.dragging());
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
        let mut bar = self.bar.clone();
        bar.set_scroll(content, offset);
        bar.paint(cx);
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

pub struct ScrollView<C> {
    content: C,
    axis: Axis,
}

impl<C: View> ScrollView<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            axis: Axis::Vertical,
        }
    }

    #[must_use]
    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }
}

impl<C: View> View for ScrollView<C> {
    fn mount(self, cx: &mut Cx) {
        let (node, content) = scroll_nodes(cx, self.axis);
        let env = cx.env.clone();
        let mut inside = cx.within(node, env);
        let env = inside.env.clone();
        inside.within(content, env).mount(self.content);
    }
}

#[inline(never)]
fn scroll_nodes(cx: &mut Cx, axis: Axis) -> (NodeId, NodeId) {
    let shared = Rc::new(ScrollShared::default());
    let orientation = match axis {
        Axis::Vertical => ScrollOrientation::Vertical,
        Axis::Horizontal => ScrollOrientation::Horizontal,
    };
    let node = cx.control(Box::new(ScrollControl {
        shared: shared.clone(),
        axis,
        bar: OverlayScrollBar::new(orientation),
    }));
    let style = LayoutStyle {
        kind: LayoutKind::Scroll { axis },
        shrink: true,
        ..LayoutStyle::default()
    };
    if let Err(error) = cx.inner.engine.set_style(&cx.inner.tree, node, style) {
        cx.inner.report(super::host::ViewError::Layout(error));
    }
    let flex = match axis {
        Axis::Vertical => Flex::BOTH,
        Axis::Horizontal => Flex {
            wide: true,
            tall: false,
        },
    };
    cx.inner.make_flexible(node, flex);
    let data = cx.inner.data(node);
    data.scroll = Some(shared.clone());
    cx.inner.scrolls.insert(node);
    let _ = cx.inner.tree.set_clips(node, true);
    let data = cx.inner.data(node);
    data.internal = Some(Rc::new(
        move |inner: &mut Inner, message: &ControlMessage| {
            if let ControlMessage::Changed(ControlValue::Number(along)) = message {
                let offset = inner.engine.scroll_offset(node);
                let next = match axis {
                    Axis::Vertical => Point::new(offset.x, *along),
                    Axis::Horizontal => Point::new(*along, offset.y),
                };
                set_scroll(inner, node, next);
            }
        },
    ));
    let column = LayoutStyle {
        kind: LayoutKind::Stack {
            axis: Axis::Vertical,
            spacing: 0.0,
            main_align: MainAlign::Start,
            cross_align: ItemAlign::Stretch,
        },
        ..LayoutStyle::default()
    };
    let env = cx.env.clone();
    let content = cx.within(node, env).node(column);
    (node, content)
}

pub(crate) fn set_scroll(inner: &mut Inner, node: NodeId, offset: Point) {
    let bounds = inner.tree.bounds(node).unwrap_or_default();
    let content = inner.engine.content_size(node).unwrap_or(bounds.size);
    let max = Point::new(
        (content.width - bounds.size.width).max(0.0),
        (content.height - bounds.size.height).max(0.0),
    );
    let clamped = Point::new(offset.x.clamp(0.0, max.x), offset.y.clamp(0.0, max.y));
    if clamped != inner.engine.scroll_offset(node) {
        inner.engine.set_scroll_offset(node, clamped);
        if let Some(shared) = inner.nodes.get(&node).and_then(|data| data.scroll.as_ref()) {
            shared.offset.set(clamped);
        }
        inner.needs_layout = true;
        inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
    }
}
