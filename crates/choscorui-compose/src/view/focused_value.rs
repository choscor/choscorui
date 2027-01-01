use super::effects::Attach;
use super::host::Inner;
use super::state::Live;
use crate::{Property, Runtime};
use choscorui_core::{NodeId, SemanticRole};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reach {
    Focus,
    Window,
}

pub trait FocusContent: Clone + PartialEq + 'static {}

impl<T: Clone + PartialEq + 'static> FocusContent for T {}

struct Offer<T> {
    source: u64,
    depth: usize,
    value: T,
}

pub struct FocusedValue<T> {
    offers: Rc<RefCell<Vec<Offer<T>>>>,
    sources: Rc<Cell<u64>>,
    current: Property<Option<T>>,
}

impl<T> Clone for FocusedValue<T> {
    fn clone(&self) -> Self {
        Self {
            offers: self.offers.clone(),
            sources: self.sources.clone(),
            current: self.current.clone(),
        }
    }
}

impl<T: FocusContent> FocusedValue<T> {
    pub fn new(runtime: &Runtime) -> Self {
        Self {
            offers: Rc::default(),
            sources: Rc::default(),
            current: runtime.property(None),
        }
    }

    pub fn identity(&self) -> u64 {
        self.current.identity()
    }

    pub fn get(&self) -> Option<T> {
        self.current.get()
    }

    pub fn get_untracked(&self) -> Option<T> {
        self.current.get_untracked()
    }

    pub fn is_some(&self) -> bool {
        self.current.with(Option::is_some)
    }

    fn offer(&self, source: u64, offer: Option<(usize, T)>) {
        let mut offers = self.offers.borrow_mut();
        offers.retain(|old| old.source != source);
        if let Some((depth, value)) = offer {
            offers.push(Offer {
                source,
                depth,
                value,
            });
        }
        let best = offers.iter().max_by_key(|offer| offer.depth);
        let best = best.map(|offer| offer.value.clone());
        drop(offers);
        if self.current.get_untracked() != best {
            self.current.set(best);
        }
    }
}

pub(super) fn offer<T: FocusContent>(
    target: FocusedValue<T>,
    value: Live<T>,
    reach: Reach,
) -> Attach {
    Box::new(move |cx, node| {
        let source = target.sources.get();
        target.sources.set(source + 1);
        let scope = cx.scope;
        let leaving = target.clone();
        cx.inner
            .on_dispose(scope, Box::new(move |_| leaving.offer(source, None)));
        let window = cx.env.window().clone();
        let within = (reach == Reach::Focus).then(|| {
            let within = cx.state(cx.inner.focus_path.contains(&node));
            cx.inner.data(node).focus_within.push(within);
            within
        });
        cx.react(move |inner| {
            let active = window.state().focused && within.is_none_or(|within| within.get());
            let depth = match reach {
                Reach::Focus => inner.path_to(Some(node)).len(),
                Reach::Window => 0,
            };
            target.offer(source, active.then(|| (depth, value.get())));
        });
    })
}

fn is_menu(role: SemanticRole) -> bool {
    matches!(
        role,
        SemanticRole::MenuBar | SemanticRole::Menu | SemanticRole::MenuItem
    )
}

impl Inner {
    pub(super) fn path_to(&self, node: Option<NodeId>) -> Vec<NodeId> {
        std::iter::successors(node, |node| self.tree.parent(*node)).collect()
    }

    pub(super) fn follow_focus_within(&mut self, focus: Option<NodeId>) {
        let control = focus.and_then(|focus| self.controls.get(focus));
        if control.is_some_and(|control| is_menu(control.semantics().role)) {
            return;
        }
        let path = self.path_to(focus);
        let old = std::mem::replace(&mut self.focus_path, path);
        for node in old.iter().chain(&self.focus_path) {
            let inside = self.focus_path.contains(node);
            let data = self.nodes.get(node);
            for within in data.iter().flat_map(|data| &data.focus_within) {
                if within.try_get().is_ok_and(|was| was != inside) {
                    within.set(inside);
                }
            }
        }
    }
}
