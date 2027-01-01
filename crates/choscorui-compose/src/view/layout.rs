use super::View;
use super::env::Metric;
use super::host::{Cx, Flex, Inner};
use choscorui_controls::{Separator, SeparatorOrientation};
use choscorui_core::{
    Axis, ChildMeasure, Constraints, CustomLayout, DesignTokens, ItemAlign, LayoutDirection,
    LayoutKind, LayoutStyle, MainAlign, NodeId, Point, Rect, SharedLayout, Size, Space, Track,
};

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
