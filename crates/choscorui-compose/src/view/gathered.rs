use super::adapt::watch_frame;
use super::effects::Attach;
use super::focused_value::FocusContent;
use super::state::Live;
use crate::{Property, Runtime};
use choscorui_core::NodeId;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

type Place = (Vec<usize>, u64);

pub struct Gathered<T> {
    values: Rc<RefCell<BTreeMap<Place, T>>>,
    sources: Rc<Cell<u64>>,
    version: Property<u64>,
}

impl<T> Clone for Gathered<T> {
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            sources: self.sources.clone(),
            version: self.version.clone(),
        }
    }
}

impl<T: FocusContent> Gathered<T> {
    pub fn new(runtime: &Runtime) -> Self {
        Self {
            values: Rc::default(),
            sources: Rc::default(),
            version: runtime.property(0),
        }
    }

    pub fn identity(&self) -> u64 {
        self.version.identity()
    }

    pub fn track(&self) {
        self.version.with(|_| ());
    }

    pub fn get(&self) -> Vec<T> {
        self.track();
        self.get_untracked()
    }

    pub fn get_untracked(&self) -> Vec<T> {
        self.values.borrow().values().cloned().collect()
    }

    fn put(&self, held: &RefCell<Option<Place>>, next: Option<(Place, T)>) {
        let mut values = self.values.borrow_mut();
        let mut held = held.borrow_mut();
        if let (Some(old), Some((place, value))) = (&*held, &next)
            && old == place
            && values.get(old) == Some(value)
        {
            return;
        }
        if let Some(old) = held.take() {
            values.remove(&old);
        }
        if let Some((place, value)) = next {
            *held = Some(place.clone());
            values.insert(place, value);
        }
        drop((values, held));
        self.version.update(|version| *version += 1);
    }
}

pub(super) fn give<T: FocusContent>(target: Gathered<T>, value: Live<T>) -> Attach {
    Box::new(move |cx, node| {
        let source = target.sources.get();
        target.sources.set(source + 1);
        let held: Rc<RefCell<Option<Place>>> = Rc::default();
        let scope = cx.scope;
        let (leaving, left) = (target.clone(), held.clone());
        cx.inner
            .on_dispose(scope, Box::new(move |_| leaving.put(&left, None)));
        let moved = cx.state(0_u64);
        watch_frame(move |_| moved.update(|moves| *moves += 1))(cx, node);
        cx.react(move |inner| {
            let _ = moved.get();
            let place = (inner.place_of(node), source);
            target.put(&held, Some((place, value.get())));
        });
    })
}

impl super::host::Inner {
    fn place_of(&self, node: NodeId) -> Vec<usize> {
        let path = self.path_to(Some(node));
        let mut place: Vec<usize> = path
            .windows(2)
            .map(|pair| {
                let siblings = self.tree.children(pair[1]).unwrap_or_default();
                let index = siblings.iter().position(|child| *child == pair[0]);
                index.unwrap_or(siblings.len())
            })
            .collect();
        place.reverse();
        place
    }
}
