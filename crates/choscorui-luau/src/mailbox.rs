use crate::failure::Failure;
use crate::fault::Fault;
use crate::libraries::Record;
use mlua::{Lua, MultiValue};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

pub(crate) type Wake = Box<dyn Fn() + Send + Sync>;
pub(crate) type Deliver = Box<dyn FnOnce(&Lua) -> Result<MultiValue, Fault> + Send>;

pub(crate) struct Completion {
    pub(crate) wait: u64,
    pub(crate) deliver: Deliver,
}

pub(crate) enum Mail {
    Done(Completion),
    Log(Record),
    Failed(Box<dyn FnOnce() -> Option<Failure> + Send>),
}

pub(crate) struct Mailbox {
    mail: Mutex<Vec<Mail>>,
    signalled: AtomicBool,
    wake: Wake,
}

impl Mailbox {
    pub(crate) fn new(wake: Wake) -> Self {
        Self {
            mail: Mutex::default(),
            signalled: AtomicBool::new(false),
            wake,
        }
    }

    pub(crate) fn post(&self, mail: Mail) {
        self.mail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(mail);
        self.signal();
    }

    pub(crate) fn signal(&self) {
        if !self.signalled.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }

    pub(crate) fn take(&self) -> Vec<Mail> {
        self.signalled.store(false, Ordering::Release);
        std::mem::take(&mut self.mail.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
