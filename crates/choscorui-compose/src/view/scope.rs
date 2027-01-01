use super::state::{self, SlotId};
use crate::reactive::{Runtime, Subscription};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Owned {
    slots: Vec<SlotId>,
    effects: Vec<(Runtime, Subscription)>,
    properties: Vec<(Runtime, u64)>,
}

impl Owned {
    pub(crate) fn add_property(&mut self, runtime: &Runtime, property: u64, slot: SlotId) {
        self.properties.push((runtime.clone(), property));
        self.slots.push(slot);
    }

    pub(crate) fn add_effect(&mut self, runtime: &Runtime, effect: Subscription) {
        self.effects.push((runtime.clone(), effect));
    }

    pub(crate) fn dispose(&mut self) {
        for (runtime, effect) in self.effects.drain(..) {
            runtime.unsubscribe(effect);
        }
        for (runtime, property) in self.properties.drain(..) {
            runtime.dispose(property);
        }
        for slot in self.slots.drain(..) {
            state::free(slot);
        }
    }
}

thread_local! {
    static OWNERS: RefCell<Vec<Rc<RefCell<Owned>>>> = const { RefCell::new(Vec::new()) };
    static DETACHED: RefCell<Owned> = RefCell::new(Owned::default());
}

pub(crate) fn enter(owned: Rc<RefCell<Owned>>) -> OwnerGuard {
    OWNERS.with(|owners| owners.borrow_mut().push(owned));
    OwnerGuard
}

pub(crate) struct OwnerGuard;

impl Drop for OwnerGuard {
    fn drop(&mut self) {
        OWNERS.with(|owners| owners.borrow_mut().pop());
    }
}

pub(crate) fn collect<R>(build: impl FnOnce() -> R) -> (R, Owned) {
    let owned: Rc<RefCell<Owned>> = Rc::default();
    let result = {
        let _owner = enter(owned.clone());
        build()
    };
    (result, owned.take())
}

pub(crate) fn adopt(mut made: Owned) {
    OWNERS.with(|owners| {
        if let Some(owner) = owners.borrow().last() {
            let mut owner = owner.borrow_mut();
            owner.slots.append(&mut made.slots);
            owner.effects.append(&mut made.effects);
            owner.properties.append(&mut made.properties);
        }
    });
}

pub(crate) fn own_slot(slot: SlotId) {
    let owner = OWNERS.with(|owners| owners.borrow().last().cloned());
    match owner {
        Some(owner) => owner.borrow_mut().slots.push(slot),
        None => DETACHED.with(|detached| detached.borrow_mut().slots.push(slot)),
    }
}
