use std::future::{Future, poll_fn};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Poll, Waker};

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

pub(crate) struct Reply<T>(Weak<Mutex<Slot<T>>>);

pub(crate) fn reply<T: Send + 'static>() -> (Reply<T>, impl Future<Output = T> + Send + 'static) {
    let slot = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
    }));
    let reply = Reply(Arc::downgrade(&slot));
    let answer = poll_fn(move |context| {
        let mut slot = lock(&slot);
        match slot.value.take() {
            Some(value) => Poll::Ready(value),
            None => {
                slot.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    });
    (reply, answer)
}

impl<T> Reply<T> {
    pub fn wanted(&self) -> bool {
        self.0.strong_count() > 0
    }

    pub fn send(self, value: T) {
        if let Some(slot) = self.0.upgrade() {
            let waker = {
                let mut slot = lock(&slot);
                slot.value = Some(value);
                slot.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }
}

fn lock<T>(slot: &Mutex<Slot<T>>) -> MutexGuard<'_, Slot<T>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}
