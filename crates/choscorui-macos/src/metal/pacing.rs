use crate::address_map::AddressMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub(super) const IN_FLIGHT: usize = 2;
pub(super) const DRAWABLES: usize = 3;
pub(super) const STALLED: Duration = Duration::from_millis(200);

pub(super) struct FrameTable<F> {
    frames: Mutex<AddressMap<(usize, F)>>,
}

impl<F> Default for FrameTable<F> {
    fn default() -> Self {
        Self {
            frames: Mutex::new(AddressMap::default()),
        }
    }
}

impl<F> FrameTable<F> {
    fn lock(&self) -> MutexGuard<'_, AddressMap<(usize, F)>> {
        self.frames.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn insert(&self, address: usize, owner: usize, frame: F) {
        let replaced = self.lock().insert(address, (owner, frame));
        drop(replaced);
    }

    pub(super) fn take(&self, address: usize) -> Option<F> {
        self.lock().remove(&address).map(|(_, frame)| frame)
    }

    pub(super) fn count(&self, matches: impl Fn(&F) -> bool) -> usize {
        self.lock()
            .values()
            .filter(|(_, frame)| matches(frame))
            .count()
    }

    fn owned_by(&self, owner: usize) -> usize {
        self.lock()
            .values()
            .filter(|(current, _)| *current == owner)
            .count()
    }

    fn forget(&self, owner: usize) {
        self.lock().retain(|_, (current, _)| *current != owner);
    }
}

pub(super) enum Frame {
    Presented,
    NoDrawable,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisplayLink {
    Running,
    Paused,
}

pub(super) struct WindowFrames<'a, S, P> {
    pub(super) owner: usize,
    pub(super) submitted: &'a FrameTable<S>,
    pub(super) unpresented: &'a FrameTable<P>,
}

impl<S, P> WindowFrames<'_, S, P> {
    pub(super) fn holds_every_drawable(&self) -> bool {
        self.unpresented.owned_by(self.owner) >= DRAWABLES
    }

    pub(super) fn forget_unpresented(&self) {
        self.unpresented.forget(self.owner);
    }

    fn is_stalled(&self, since_commit: Option<Duration>) -> bool {
        self.submitted.owned_by(self.owner) == 0
            && self.unpresented.owned_by(self.owner) > 0
            && since_commit.is_some_and(|elapsed| elapsed >= STALLED)
    }

    pub(super) fn drive(
        &self,
        pending: &mut bool,
        visible: bool,
        since_commit: Option<Duration>,
        render: impl FnOnce() -> Frame,
    ) -> Option<DisplayLink> {
        let mut waits = false;
        if visible && self.is_stalled(since_commit) {
            self.forget_unpresented();
            *pending = true;
        }
        if *pending && visible {
            if self.submitted.owned_by(self.owner) >= IN_FLIGHT {
                waits = true;
            } else {
                match render() {
                    Frame::Presented => *pending = false,
                    Frame::NoDrawable => waits = true,
                    Frame::Failed => return None,
                }
            }
        }
        if waits || self.unpresented.owned_by(self.owner) > 0 {
            Some(DisplayLink::Running)
        } else {
            Some(DisplayLink::Paused)
        }
    }
}
