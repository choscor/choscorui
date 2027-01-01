use super::View;
use super::effects::Attach;
use super::host::{Cx, Flex, Inner};
use super::layout::Alignment;
use super::lazy::LazyHook;
use super::state::State;
use choscorui_core::{
    Axis, ChildMeasure, Constraints, CustomLayout, Dirty, LayoutDirection, LayoutKind, LayoutStyle,
    NodeId, Point, Rect, SharedLayout, Size,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct SizeWatch {
    seen: Cell<Option<Rect>>,
    place: bool,
    tell: Rc<dyn Fn(Rect)>,
}

impl Inner {
    pub(super) fn tell_sizes(&self) -> bool {
        let changed: Vec<_> = self
            .sizes
            .iter()
            .flat_map(|(node, watches)| watches.iter().map(move |watch| (node, watch)))
            .filter_map(|(node, watch)| {
                let frame = if watch.place {
                    self.tree.window_bounds(*node)?
                } else {
                    Rect::new(Point::default(), self.tree.bounds(*node)?.size)
                };
                let before = watch.seen.replace(Some(frame));
                (before != Some(frame)).then(|| (watch.tell.clone(), frame))
            })
            .collect();
        for (tell, frame) in &changed {
            tell(*frame);
        }
        !changed.is_empty()
    }
}

pub(super) fn watch_size(tell: impl Fn(Size) + 'static) -> Attach {
    watch(false, move |frame| tell(frame.size))
}

pub(super) fn watch_frame(tell: impl Fn(Rect) + 'static) -> Attach {
    watch(true, tell)
}

fn watch(place: bool, tell: impl Fn(Rect) + 'static) -> Attach {
    Box::new(move |cx, node| add_watch(cx, node, place, tell))
}

pub(super) fn watch_node(cx: &mut Cx, node: NodeId, tell: impl Fn(Rect) + 'static) {
    add_watch(cx, node, false, tell);
}

fn add_watch(cx: &mut Cx, node: NodeId, place: bool, tell: impl Fn(Rect) + 'static) {
    let watch = SizeWatch {
        seen: Cell::new(None),
        place,
        tell: Rc::new(tell),
    };
    cx.inner.sizes.entry(node).or_default().push(watch);
    cx.inner.needs_layout = true;
}

pub struct SizeReader<F>(F);

impl<V: View, F: FnOnce(State<Size>) -> V + 'static> SizeReader<F> {
    pub fn new(content: F) -> Self {
        Self(content)
    }
}

impl<V: View, F: FnOnce(State<Size>) -> V + 'static> View for SizeReader<F> {
    fn mount(self, cx: &mut Cx) {
        let size = cx.state(Size::ZERO);
        let node = cx.node(LayoutStyle {
            kind: LayoutKind::Overlay,
            shrink: true,
            ..LayoutStyle::default()
        });
        cx.inner.data(node).child_align = Some(Alignment::TOP_LEADING.items());
        cx.inner.make_flexible(node, Flex::BOTH);
        watch_size(move |now| size.set(now))(cx, node);
        let env = cx.env().clone();
        cx.within(node, env).mount((self.0)(size));
    }
}

pub struct Layout<L, C> {
    layout: L,
    children: C,
}

impl<L: CustomLayout + 'static, C: View> Layout<L, C> {
    pub fn new(layout: L, children: C) -> Self {
        Self { layout, children }
    }
}

fn arranged(cx: &mut Cx, layout: impl CustomLayout + 'static) -> NodeId {
    cx.node(LayoutStyle {
        kind: LayoutKind::Custom(SharedLayout::new(layout)),
        shrink: true,
        ..LayoutStyle::default()
    })
}

impl<L: CustomLayout + 'static, C: View> View for Layout<L, C> {
    fn mount(self, cx: &mut Cx) {
        let node = arranged(cx, self.layout);
        let env = cx.env().clone();
        cx.within(node, env).mount(self.children);
    }
}

pub struct FirstThatFits<C> {
    axis: Option<Axis>,
    choices: C,
}

impl<C: View> FirstThatFits<C> {
    pub fn new(choices: C) -> Self {
        Self {
            axis: None,
            choices,
        }
    }

    #[must_use]
    pub fn along(mut self, axis: Axis) -> Self {
        self.axis = Some(axis);
        self
    }
}

struct Fitting {
    axis: Option<Axis>,
    chosen: Rc<Cell<usize>>,
}

impl CustomLayout for Fitting {
    fn layout(
        &self,
        space: Constraints,
        _direction: LayoutDirection,
        children: &mut dyn ChildMeasure,
    ) -> (Size, Vec<Rect>) {
        let count = children.len();
        let fits = |size: Size| {
            (self.axis == Some(Axis::Vertical) || size.width <= space.max.width)
                && (self.axis == Some(Axis::Horizontal) || size.height <= space.max.height)
        };
        let chosen = (0..count)
            .find(|index| fits(children.measure(*index, Constraints::UNBOUNDED).size))
            .unwrap_or(count.saturating_sub(1));
        self.chosen.set(chosen);
        let mut size = Size::ZERO;
        let mut places: Vec<Rect> = (0..count)
            .map(|index| children.measure(index, Constraints::UNBOUNDED).size)
            .map(|natural| Rect::new(Point::default(), natural))
            .collect();
        if let Some(place) = places.get_mut(chosen) {
            size = children.measure(chosen, Constraints::loose(space.max)).size;
            *place = Rect::new(Point::new(0.0, 0.0), size);
        }
        (space.constrain(size), places)
    }
}

impl<C: View> View for FirstThatFits<C> {
    fn mount(self, cx: &mut Cx) {
        let chosen = Rc::new(Cell::new(0));
        let node = arranged(
            cx,
            Fitting {
                axis: self.axis,
                chosen: chosen.clone(),
            },
        );
        let env = cx.env().clone();
        cx.within(node, env).mount(self.choices);
        cx.inner.lazies.insert(
            node,
            LazyHook {
                update: Rc::new(move |inner| {
                    let children = inner.tree.children(node).unwrap_or_default().to_vec();
                    for (index, child) in children.into_iter().enumerate() {
                        let hidden = index != chosen.get();
                        if inner.tree.visible(child) == Some(hidden) {
                            let _ = inner.tree.set_concealed(child, hidden);
                            inner.data(child).access.hidden = hidden;
                            inner.touch(child, Dirty::PAINT.with(Dirty::SEMANTICS));
                        }
                    }
                    false
                }),
                item: Rc::new(|_| None),
            },
        );
    }
}
