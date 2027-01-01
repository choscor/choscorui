use super::View;
use super::animate::{Driver, Next, Ticker, Transaction};
use super::env::Fill;
use super::host::{Cx, Flex, Inner};
use super::scroll_control::{EdgeFade, ScrollControl, ScrollShared};
use super::state::State;
use super::transition::hashed;
use choscorui_controls::{ControlMessage, ControlValue};
use choscorui_core::{
    Animation, Axis, Components, Dirty, ItemAlign, LayoutKind, LayoutStyle, MainAlign, NodeId,
    Point, Rect, Spring,
};
use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::Rc;
use std::time::Duration;

const EDGE: f64 = 0.5;
const REST: f64 = 0.08;
const SETTLE: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollMetrics {
    pub offset: f64,
    pub viewport: f64,
    pub content: f64,
}

impl ScrollMetrics {
    pub fn maximum(&self) -> f64 {
        (self.content - self.viewport).max(0.0)
    }

    pub fn remaining(&self) -> f64 {
        (self.maximum() - self.offset).max(0.0)
    }

    pub fn at_start(&self) -> bool {
        self.offset <= EDGE
    }

    pub fn at_end(&self) -> bool {
        self.remaining() <= EDGE
    }

    pub fn progress(&self) -> f64 {
        let maximum = self.maximum();
        if maximum > 0.0 {
            (self.offset / maximum).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn aligned(&self, (start, end): (f64, f64), align: ScrollAlign) -> f64 {
        let last = end - self.viewport;
        match align {
            ScrollAlign::Start => start,
            ScrollAlign::Center => (start + last) / 2.0,
            ScrollAlign::End => last,
            ScrollAlign::Nearest if start < self.offset => start,
            ScrollAlign::Nearest => self.offset.max(last.min(start)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollAlign {
    #[default]
    Nearest,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Start,
    End,
    Offset(f64),
    View(u64),
    Item(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollTarget {
    spot: Spot,
    align: ScrollAlign,
}

impl ScrollTarget {
    pub const START: Self = Self::new(Spot::Start);
    pub const END: Self = Self::new(Spot::End);

    const fn new(spot: Spot) -> Self {
        Self {
            spot,
            align: ScrollAlign::Nearest,
        }
    }

    pub fn offset(points: f64) -> Self {
        Self::new(Spot::Offset(points))
    }

    pub fn view(id: impl Hash) -> Self {
        Self::new(Spot::View(hashed(&id)))
    }

    pub fn item(index: usize) -> Self {
        Self::new(Spot::Item(index))
    }

    #[must_use]
    pub fn align(mut self, align: ScrollAlign) -> Self {
        self.align = align;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollSnap {
    Page,
    Every(f64),
}

impl ScrollSnap {
    fn nearest(self, metrics: &ScrollMetrics) -> Option<f64> {
        let step = match self {
            Self::Page => metrics.viewport,
            Self::Every(step) => step,
        };
        let valid = step.is_finite() && step > 0.0 && !metrics.at_end();
        valid.then(|| ((metrics.offset / step).round() * step).min(metrics.maximum()))
    }
}

type Request = Option<(u64, ScrollTarget)>;

#[derive(Clone, Copy, Debug)]
pub struct ScrollPosition {
    metrics: State<ScrollMetrics>,
    request: State<Request>,
}

impl ScrollPosition {
    pub fn metrics(&self) -> ScrollMetrics {
        self.metrics.get()
    }

    pub(super) fn offset(&self) -> f64 {
        self.metrics
            .get_untracked()
            .map_or(0.0, |metrics| metrics.offset)
    }

    pub(super) fn viewport(&self) -> f64 {
        self.metrics
            .get_untracked()
            .map_or(0.0, |metrics| metrics.viewport)
    }

    pub fn scroll_to(&self, target: ScrollTarget) {
        self.request.update(|request| {
            let turn = request.map_or(0, |(turn, _)| turn + 1);
            *request = Some((turn, target));
        });
    }
}

impl Cx<'_> {
    pub fn scroll_position(&mut self) -> ScrollPosition {
        ScrollPosition {
            metrics: self.state(ScrollMetrics::default()),
            request: self.state(None),
        }
    }
}

type Told = Rc<dyn Fn(ScrollMetrics)>;

struct Options {
    axis: Axis,
    position: Option<ScrollPosition>,
    moved: Option<Told>,
    near_end: Option<(f64, Rc<dyn Fn()>)>,
    follow_end: bool,
    snap: Option<ScrollSnap>,
}

pub struct ScrollView<C> {
    content: C,
    options: Options,
    indicators: bool,
    bounces: bool,
    fade: Option<EdgeFade>,
}

impl<C: View> ScrollView<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            options: Options {
                axis: Axis::Vertical,
                position: None,
                moved: None,
                near_end: None,
                follow_end: false,
                snap: None,
            },
            indicators: true,
            bounces: false,
            fade: None,
        }
    }

    #[must_use]
    pub fn axis(mut self, axis: Axis) -> Self {
        self.options.axis = axis;
        self
    }

    #[must_use]
    pub fn position(mut self, position: ScrollPosition) -> Self {
        self.options.position = Some(position);
        self
    }

    #[must_use]
    pub fn on_scroll(mut self, action: impl Fn(ScrollMetrics) + 'static) -> Self {
        self.options.moved = Some(Rc::new(action));
        self
    }

    #[must_use]
    pub fn on_near_end(mut self, distance: f64, action: impl Fn() + 'static) -> Self {
        self.options.near_end = Some((distance, Rc::new(action)));
        self
    }

    #[must_use]
    pub fn follow_end(mut self) -> Self {
        self.options.follow_end = true;
        self
    }

    #[must_use]
    pub fn snap(mut self, snap: ScrollSnap) -> Self {
        self.options.snap = Some(snap);
        self
    }

    #[must_use]
    pub fn indicators(mut self, shown: bool) -> Self {
        self.indicators = shown;
        self
    }

    #[must_use]
    pub fn bounces(mut self, bounces: bool) -> Self {
        self.bounces = bounces;
        self
    }

    #[must_use]
    pub fn edge_fade(mut self, length: f64, into: impl Into<Fill>) -> Self {
        self.fade = (length > 0.0).then(|| EdgeFade {
            length,
            fill: into.into(),
        });
        self
    }
}

impl<C: View> View for ScrollView<C> {
    fn mount(self, cx: &mut Cx) {
        let shared = Rc::new(ScrollShared::default());
        shared.stretchy.set(self.bounces);
        let control = ScrollControl::new(shared.clone(), self.options.axis, self.indicators)
            .with_fade(self.fade);
        let node = cx.control(Box::new(control));
        let content = scroll_nodes(cx, node, shared, self.options);
        let env = cx.env.clone();
        let mut inside = cx.within(node, env);
        let env = inside.env.clone();
        inside.within(content, env).mount(self.content);
    }
}

#[inline(never)]
fn scroll_nodes(cx: &mut Cx, node: NodeId, shared: Rc<ScrollShared>, options: Options) -> NodeId {
    let axis = options.axis;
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
    let _ = cx.inner.tree.set_clips(node, true);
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
    let content = cx.within(node, env.clone()).node(column);
    let position = options.position;
    let scroller = Rc::new(Scroller::new(node, content, shared, options));
    cx.inner.scrolls.insert(node, scroller.clone());
    let moving = scroller.clone();
    cx.inner.data(node).internal = Some(Rc::new(
        move |inner: &mut Inner, message: &ControlMessage| {
            if let ControlMessage::Changed(ControlValue::Number(along)) = message {
                moving.take_over(inner, *along);
            }
        },
    ));
    if let Some(position) = position {
        cx.react(move |inner| {
            if let Ok(Some((_, target))) = position.request.try_get() {
                let transaction = inner.transaction_for(&env);
                *scroller.pending.borrow_mut() = Some((target, transaction));
                inner.needs_layout = true;
            }
        });
    }
    content
}

fn along(axis: Axis, point: Point) -> f64 {
    match axis {
        Axis::Vertical => point.y,
        Axis::Horizontal => point.x,
    }
}

fn set_along(inner: &mut Inner, node: NodeId, axis: Axis, offset: f64) {
    let current = inner.engine.scroll_offset(node);
    let next = match axis {
        Axis::Vertical => Point::new(current.x, offset),
        Axis::Horizontal => Point::new(offset, current.y),
    };
    set_scroll(inner, node, next);
}

fn single(value: f64) -> Components {
    let mut components = Components::default();
    components[0] = value;
    components
}

pub(crate) struct Scroller {
    node: NodeId,
    content: NodeId,
    shared: Rc<ScrollShared>,
    options: Options,
    heading: Rc<Cell<f64>>,
    travel: Rc<Driver>,
    recoil: Rc<Driver>,
    pending: RefCell<Option<(ScrollTarget, Option<Transaction>)>>,
    seen: Cell<Option<ScrollMetrics>>,
    told: Cell<Option<ScrollMetrics>>,
    ended: Cell<Option<f64>>,
    still_since: Cell<Option<f64>>,
}

impl Scroller {
    fn new(node: NodeId, content: NodeId, shared: Rc<ScrollShared>, options: Options) -> Self {
        let axis = options.axis;
        let heading = Rc::new(Cell::new(0.0));
        let target = heading.clone();
        let travel = Driver::new(move |inner, value| {
            let offset = value.map_or(target.get(), |value| value[0]);
            set_along(inner, node, axis, offset);
        });
        let pulled = shared.clone();
        let recoil = Driver::new(move |inner, value| {
            pulled.pull.set(value.map_or(0.0, |value| value[0]));
            show_pull(inner, content, axis, &pulled);
        });
        Self {
            node,
            content,
            shared,
            options,
            heading,
            travel,
            recoil,
            pending: RefCell::default(),
            seen: Cell::default(),
            told: Cell::default(),
            ended: Cell::default(),
            still_since: Cell::default(),
        }
    }

    fn metrics(&self) -> ScrollMetrics {
        let size = self.shared.content.get();
        let content = along(self.options.axis, Point::new(size.width, size.height));
        ScrollMetrics {
            offset: along(self.options.axis, self.shared.offset.get()),
            viewport: self.shared.viewport.get(),
            content,
        }
    }

    fn read(&self, inner: &Inner) -> ScrollMetrics {
        let size = inner.tree.bounds(self.node).unwrap_or_default().size;
        let content = inner.engine.content_size(self.node).unwrap_or(size);
        self.shared
            .offset
            .set(inner.engine.scroll_offset(self.node));
        self.shared.content.set(content);
        let viewport = along(self.options.axis, Point::new(size.width, size.height));
        self.shared.viewport.set(viewport);
        self.metrics()
    }

    fn take_over(self: &Rc<Self>, inner: &mut Inner, offset: f64) {
        self.pending.borrow_mut().take();
        self.travel.place(single(offset));
        self.recoil.place(single(self.shared.pull.get()));
        set_along(inner, self.node, self.options.axis, offset);
        if inner.themes.base().motion.reduced {
            self.shared.pull.set(0.0);
        }
        show_pull(inner, self.content, self.options.axis, &self.shared);
        if self.options.snap.is_some() || self.shared.pull.get() != 0.0 {
            self.still_since.set(None);
            let ticker: Rc<dyn Ticker> = self.clone();
            inner.tick_from(&ticker, Next::Frame);
        }
    }

    fn travel_to(&self, inner: &mut Inner, offset: f64, transaction: Option<Transaction>) {
        let metrics = self.metrics();
        let offset = offset.clamp(0.0, metrics.maximum());
        if !self.travel.is_flying() {
            self.travel.place(single(metrics.offset));
        }
        self.heading.set(offset);
        self.travel.go(inner, single(offset), transaction);
    }

    fn settle(&self, inner: &mut Inner) -> bool {
        let metrics = self.read(inner);
        let seen = self.seen.replace(Some(metrics));
        let resized = seen.is_none_or(|seen| {
            (seen.content, seen.viewport) != (metrics.content, metrics.viewport)
        });
        let pending = self.pending.borrow_mut().take();
        if let Some((target, transaction)) = pending {
            if let Some(offset) = self.resolve(inner, &metrics, target) {
                self.travel_to(inner, offset, transaction);
            }
        } else if self.options.follow_end
            && resized
            && seen.is_none_or(|seen| seen.at_end())
            && !metrics.at_end()
        {
            set_along(inner, self.node, self.options.axis, metrics.maximum());
        }
        let next = self.read(inner);
        self.seen.set(Some(next));
        next != metrics
    }

    fn resolve(&self, inner: &Inner, metrics: &ScrollMetrics, target: ScrollTarget) -> Option<f64> {
        let span = match target.spot {
            Spot::Start => return Some(0.0),
            Spot::End => return Some(metrics.maximum()),
            Spot::Offset(points) => return points.is_finite().then_some(points),
            Spot::View(id) => {
                let node = self.descendant(inner, |node| {
                    let data = inner.nodes.get(&node);
                    data.is_some_and(|data| data.scroll_id == Some(id))
                })?;
                self.span(inner, node)?
            }
            Spot::Item(index) => {
                let track = self.descendant(inner, |node| inner.lazies.contains_key(&node))?;
                let (start, end) = (inner.lazies.get(&track)?.item)(index)?;
                let (lead, _) = self.span(inner, track)?;
                (lead + start, lead + end)
            }
        };
        Some(metrics.aligned(span, target.align))
    }

    fn descendant(&self, inner: &Inner, matches: impl Fn(NodeId) -> bool) -> Option<NodeId> {
        let mut stack = vec![self.content];
        while let Some(node) = stack.pop() {
            if matches(node) {
                return Some(node);
            }
            let children = inner.tree.children(node).unwrap_or_default();
            stack.extend(children.iter().rev());
        }
        None
    }

    fn span(&self, inner: &Inner, node: NodeId) -> Option<(f64, f64)> {
        let (outer, inside) = (inner.tree.bounds(self.content)?, inner.tree.bounds(node)?);
        Some(match self.options.axis {
            Axis::Vertical => (
                inside.min_y() - outer.min_y(),
                inside.max_y() - outer.min_y(),
            ),
            Axis::Horizontal if self.shared.rtl.get() => (
                outer.max_x() - inside.max_x(),
                outer.max_x() - inside.min_x(),
            ),
            Axis::Horizontal => (
                inside.min_x() - outer.min_x(),
                inside.max_x() - outer.min_x(),
            ),
        })
    }

    fn news(&self, due: &mut Vec<Box<dyn FnOnce()>>) {
        let metrics = self.metrics();
        if self.told.replace(Some(metrics)) == Some(metrics) {
            return;
        }
        if let Some(position) = self.options.position {
            due.push(Box::new(move || position.metrics.set(metrics)));
        }
        if let Some(moved) = self.options.moved.clone() {
            due.push(Box::new(move || moved(metrics)));
        }
        if let Some((distance, action)) = &self.options.near_end {
            if metrics.remaining() > *distance {
                self.ended.set(None);
            } else if self.ended.replace(Some(metrics.content)) != Some(metrics.content) {
                let action = action.clone();
                due.push(Box::new(move || action()));
            }
        }
    }
}

impl Ticker for Scroller {
    fn tick(&self, inner: &mut Inner) -> Next {
        let since = match self.still_since.get() {
            Some(since) if !self.shared.held.get() => since,
            _ => {
                self.still_since.set(Some(inner.time));
                inner.time
            }
        };
        if inner.time < since + REST {
            return Next::At(since + REST);
        }
        let spring = || Some(Animation::from(Spring::new(SETTLE, 0.0)).into());
        if self.shared.pull.get() != 0.0 {
            self.recoil.go(inner, single(0.0), spring());
        } else if let Some(offset) =
            (self.options.snap).and_then(|snap| snap.nearest(&self.metrics()))
        {
            self.travel_to(inner, offset, spring());
        }
        Next::Done
    }
}

fn show_pull(inner: &mut Inner, content: NodeId, axis: Axis, shared: &ScrollShared) {
    let pull = -shared.pull.get();
    let mut pose = inner.tree.pose(content);
    let offset = match axis {
        Axis::Vertical => Point::new(0.0, pull),
        Axis::Horizontal if shared.rtl.get() => Point::new(-pull, 0.0),
        Axis::Horizontal => Point::new(pull, 0.0),
    };
    if pose.offset == offset {
        return;
    }
    pose.offset = offset;
    if let Err(error) = inner.tree.set_pose(content, pose) {
        inner.report(super::ViewError::Tree(error));
    }
    inner.touch(content, Dirty::PAINT.with(Dirty::SEMANTICS));
}

pub(crate) struct Watched {
    part: f64,
    action: Rc<dyn Fn(bool)>,
    seen: Cell<bool>,
}

fn set_scroll(inner: &mut Inner, node: NodeId, offset: Point) {
    let bounds = inner.tree.bounds(node).unwrap_or_default();
    let content = inner.engine.content_size(node).unwrap_or(bounds.size);
    let max = Point::new(
        (content.width - bounds.size.width).max(0.0),
        (content.height - bounds.size.height).max(0.0),
    );
    let clamped = Point::new(offset.x.clamp(0.0, max.x), offset.y.clamp(0.0, max.y));
    if clamped != inner.engine.scroll_offset(node) {
        inner.engine.set_scroll_offset(node, clamped);
        if let Some(scroller) = inner.scrolls.get(&node) {
            scroller.shared.offset.set(clamped);
        }
        inner.needs_layout = true;
        inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
    }
}

impl Inner {
    pub(super) fn settle_scrolls(&mut self) -> bool {
        let scrollers: Vec<Rc<Scroller>> = self.scrolls.values().cloned().collect();
        let mut moved = false;
        for scroller in scrollers {
            moved |= scroller.settle(self);
        }
        moved
    }

    pub(super) fn watch(&mut self, node: NodeId, part: f64, action: Rc<dyn Fn(bool)>) {
        let seen = Cell::new(false);
        self.watched.insert(node, Watched { part, action, seen });
    }

    fn shown_part(&self, node: NodeId) -> f64 {
        let Some(bounds) = self.tree.bounds(node) else {
            return 0.0;
        };
        let mut shown = Some(bounds);
        let mut current = self.tree.parent(node);
        while let (Some(rect), Some(id)) = (shown, current) {
            if self.scrolls.contains_key(&id) || id == self.tree.root() {
                let clip = self.tree.bounds(id).unwrap_or_default();
                shown = rect.intersection(clip);
            }
            current = self.tree.parent(id);
        }
        let area = |rect: Rect| rect.size.width * rect.size.height;
        shown.map_or(0.0, |shown| area(shown) / area(bounds))
    }

    pub(super) fn tell_scrolls(&mut self) -> bool {
        let mut due: Vec<Box<dyn FnOnce()>> = Vec::new();
        for scroller in self.scrolls.values() {
            scroller.news(&mut due);
        }
        for (node, watched) in &self.watched {
            let part = self.shown_part(*node);
            let visible = part > 0.0 && part >= watched.part;
            if watched.seen.replace(visible) != visible {
                let action = watched.action.clone();
                due.push(Box::new(move || action(visible)));
            }
        }
        let any = !due.is_empty();
        for tell in due {
            tell();
        }
        any
    }

    pub(super) fn reveal_node(&mut self, node: NodeId, part: Option<Rect>) -> bool {
        let Some(target) = part.or(self.tree.bounds(node)) else {
            return false;
        };
        let mut moved = false;
        let mut current = self.tree.parent(node);
        while let Some(id) = current {
            if let Some(scroller) = self.scrolls.get(&id).cloned()
                && let Some(view) = self.tree.bounds(id)
            {
                let offset = self.engine.scroll_offset(id);
                let mut next = offset;
                if target.min_y() < view.min_y() {
                    next.y -= view.min_y() - target.min_y();
                } else if target.max_y() > view.max_y() {
                    next.y += (target.max_y() - view.max_y()).min(target.min_y() - view.min_y());
                }
                let rtl = scroller.shared.rtl.get();
                let sign = if rtl { -1.0 } else { 1.0 };
                if target.min_x() < view.min_x() {
                    next.x -= sign * (view.min_x() - target.min_x());
                } else if target.max_x() > view.max_x() {
                    next.x +=
                        sign * (target.max_x() - view.max_x()).min(target.min_x() - view.min_x());
                }
                if next != offset {
                    set_scroll(self, id, next);
                    moved = true;
                }
            }
            current = self.tree.parent(id);
        }
        moved
    }
}
