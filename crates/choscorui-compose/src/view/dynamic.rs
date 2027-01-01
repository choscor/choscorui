use super::env::Env;
use super::fragment::FragmentId;
use super::host::{Cx, Inner, ScopeId, ViewError};
use super::scope;
use super::state::{IntoLive, Live};
use super::{AnyView, View};
use crate::reactive::Runtime;
use crate::reconcile::plan_keyed;
use choscorui_core::NodeId;
use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::Rc;

pub(super) fn mount_in<V: View>(
    inner: &mut Inner,
    owner: ScopeId,
    parent: NodeId,
    fragment: FragmentId,
    env: Env,
    make: impl FnOnce() -> V,
) -> ScopeId {
    let scope = inner.child_scope(owner);
    let _owner = scope::enter(inner.owned(scope));
    let view = Runtime::untracked(make);
    let mut cx = Cx {
        inner,
        parent,
        fragment,
        scope,
        env,
    };
    cx.inner.motion.mounting += 1;
    cx.mount(view);
    cx.inner.motion.mounting -= 1;
    scope
}

pub struct Dynamic<F> {
    choose: F,
}

impl<F, V> Dynamic<F>
where
    F: Fn() -> V + 'static,
    V: View,
{
    pub fn new(choose: F) -> Self {
        Self { choose }
    }
}

impl<F, V> View for Dynamic<F>
where
    F: Fn() -> V + 'static,
    V: View,
{
    fn mount(self, cx: &mut Cx) {
        let choose = self.choose;
        let runs = Cell::new(0_u64);
        mount_branch(
            cx,
            Box::new(move || {
                let (view, made) = scope::collect(|| AnyView::new(choose()));
                runs.set(runs.get() + 1);
                let make = move || {
                    scope::adopt(made);
                    view
                };
                (runs.get(), Box::new(make) as Make)
            }),
        );
    }
}

pub struct Branch<KF, VF> {
    key: KF,
    view: VF,
}

impl<K, V, KF, VF> Branch<KF, VF>
where
    K: Clone + Eq + Hash + 'static,
    V: View,
    KF: Fn() -> K + 'static,
    VF: Fn(&K) -> V + 'static,
{
    pub fn new(key: KF, view: VF) -> Self {
        Self { key, view }
    }
}

impl<K, V, KF, VF> View for Branch<KF, VF>
where
    K: Clone + Eq + Hash + 'static,
    V: View,
    KF: Fn() -> K + 'static,
    VF: Fn(&K) -> V + 'static,
{
    fn mount(self, cx: &mut Cx) {
        let (key, view) = (self.key, Rc::new(self.view));
        mount_branch(
            cx,
            Box::new(move || {
                let key = key();
                let view = Rc::clone(&view);
                let chosen = key.clone();
                (key, Box::new(move || AnyView::new(view(&chosen))) as Make)
            }),
        );
    }
}

struct Child<K> {
    key: K,
    scope: ScopeId,
}

type Make = Box<dyn FnOnce() -> AnyView>;

fn mount_branch<K>(cx: &mut Cx, next: Box<dyn Fn() -> (K, Make)>)
where
    K: Clone + Eq + Hash + 'static,
{
    let fragment = cx.inner.fragments.child(cx.fragment);
    let owner = cx.scope;
    let env = cx.env.clone();
    let current: Rc<RefCell<Option<Child<K>>>> = Rc::default();
    cx.react(move |inner| {
        let (key, make) = next();
        Runtime::untracked(|| {
            let old = current.borrow_mut().take();
            let old_keys: Vec<K> = old.iter().map(|child| child.key.clone()).collect();
            let plan = plan_keyed(&old_keys, std::slice::from_ref(&key), |_, _| true);
            if plan.removed.is_empty()
                && let Some(child) = old
            {
                *current.borrow_mut() = Some(child);
                return;
            }
            inner.depart(fragment);
            if let Some(child) = old {
                inner.dispose_scope(child.scope);
            }
            let nodes = inner.fragments.clear(fragment);
            inner.remove_nodes(&nodes);
            let Some(parent) = inner.fragments.parent(fragment) else {
                return;
            };
            let scope = mount_in(inner, owner, parent, fragment, env.clone(), make);
            inner.arrive(fragment);
            *current.borrow_mut() = Some(Child { key, scope });
        });
    });
}

struct Entry<K, T> {
    key: K,
    item: T,
    fragment: FragmentId,
    scope: ScopeId,
}

pub struct ForEach<T, K, V> {
    items: Live<Vec<T>>,
    key: Rc<dyn Fn(&T) -> K>,
    view: Rc<dyn Fn(&T) -> V>,
}

impl<T, K, V> ForEach<T, K, V>
where
    T: Clone + PartialEq + 'static,
    K: Clone + Eq + Hash + std::fmt::Debug + 'static,
    V: View,
{
    pub fn new<M>(
        items: impl IntoLive<Vec<T>, M>,
        key: impl Fn(&T) -> K + 'static,
        view: impl Fn(&T) -> V + 'static,
    ) -> Self {
        Self {
            items: items.into_live(),
            key: Rc::new(key),
            view: Rc::new(view),
        }
    }
}

impl<T, K, V> View for ForEach<T, K, V>
where
    T: Clone + PartialEq + 'static,
    K: Clone + Eq + Hash + std::fmt::Debug + 'static,
    V: View,
{
    fn mount(self, cx: &mut Cx) {
        let fragment = cx.inner.fragments.child(cx.fragment);
        let owner = cx.scope;
        let env = cx.env.clone();
        let entries: Rc<RefCell<Vec<Entry<K, T>>>> = Rc::default();
        let (items, key, view) = (self.items, self.key, self.view);
        cx.react(move |inner| {
            let items = items.get();
            let Some(parent) = inner.fragments.parent(fragment) else {
                return;
            };
            Runtime::untracked(|| {
                let old = std::mem::take(&mut *entries.borrow_mut());
                let old_keys: Vec<K> = old.iter().map(|entry| entry.key.clone()).collect();
                let new_keys: Vec<K> = items.iter().map(|item| key(item)).collect();
                let plan = plan_keyed(&old_keys, &new_keys, |old_index, new_index| {
                    old[old_index].item == items[new_index]
                });
                for duplicate in &plan.duplicates {
                    inner.report(ViewError::DuplicateKey(format!("{duplicate:?}")));
                }
                let mut old: Vec<Option<Entry<K, T>>> = old.into_iter().map(Some).collect();
                for index in &plan.removed {
                    if let Some(entry) = old[*index].take() {
                        inner.depart(entry.fragment);
                        inner.dispose_scope(entry.scope);
                        let nodes = inner.fragments.remove(entry.fragment);
                        inner.remove_nodes(&nodes);
                    }
                }
                let mut items: Vec<Option<T>> = items.into_iter().map(Some).collect();
                let mut next = Vec::with_capacity(plan.children.len());
                for child in plan.children {
                    if let Some(entry) = child.reuse.and_then(|index| old[index].take()) {
                        next.push(entry);
                        continue;
                    }
                    let Some(item) = items[child.index].take() else {
                        continue;
                    };
                    let item_fragment = inner.fragments.child(fragment);
                    let scope = mount_in(inner, owner, parent, item_fragment, env.clone(), || {
                        view(&item)
                    });
                    inner.arrive(item_fragment);
                    next.push(Entry {
                        key: child.key,
                        item,
                        fragment: item_fragment,
                        scope,
                    });
                }
                let order: Vec<FragmentId> = next.iter().map(|entry| entry.fragment).collect();
                inner.fragments.reorder(fragment, &order);
                reorder_nodes(inner, parent, fragment);
                *entries.borrow_mut() = next;
            });
        });
    }
}

pub(super) fn reorder_nodes(inner: &mut Inner, parent: NodeId, fragment: FragmentId) {
    let base = inner.fragments.offset(fragment);
    let nodes = inner.fragments.nodes(fragment);
    for (index, node) in nodes.into_iter().enumerate() {
        let at = base + index;
        let placed = inner
            .tree
            .children(parent)
            .and_then(|children| children.get(at))
            == Some(&node);
        if !placed {
            match inner.tree.place_child(parent, node, at) {
                Ok(()) => {
                    inner.touch(parent, choscorui_core::Dirty::LAYOUT);
                    inner.children_changed(parent);
                }
                Err(error) => inner.report(ViewError::Tree(error)),
            }
        }
    }
}
