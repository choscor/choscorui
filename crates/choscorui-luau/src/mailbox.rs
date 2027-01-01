use crate::fault::Fault;
use mlua::{Lua, MultiValue};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

pub(crate) type Wake = Box<dyn Fn() + Send + Sync>;
pub(crate) type Deliver = Box<dyn FnOnce(&Lua) -> Result<MultiValue, Fault> + Send>;

pub(crate) struct Completion {
    pub(crate) wait: u64,
    pub(crate) deliver: Deliver,
}

pub(crate) struct Mailbox {
    completions: Mutex<Vec<Completion>>,
    signalled: AtomicBool,
    wake: Wake,
}

impl Mailbox {
    pub(crate) fn new(wake: Wake) -> Self {
        Self {
            completions: Mutex::default(),
            signalled: AtomicBool::new(false),
            wake,
        }
    }

    pub(crate) fn post(&self, completion: Completion) {
        self.completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(completion);
        self.signal();
    }

    pub(crate) fn signal(&self) {
        if !self.signalled.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }

    pub(crate) fn take(&self) -> Vec<Completion> {
        self.signalled.store(false, Ordering::Release);
        std::mem::take(
            &mut self
                .completions
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}
