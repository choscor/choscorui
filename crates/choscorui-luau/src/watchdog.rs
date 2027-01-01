use mlua::luau::InterruptHandle;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default)]
struct State {
    deadline: Option<Instant>,
    expired: bool,
    parked: bool,
    stopped: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct Watchdog {
    shared: Arc<Shared>,
    interrupt: InterruptHandle,
    limit: Duration,
}

impl Watchdog {
    pub(crate) fn start(interrupt: InterruptHandle, limit: Duration) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        let (watched, armed) = (shared.clone(), interrupt.clone());
        thread::Builder::new()
            .name("choscorui-luau-watchdog".to_owned())
            .spawn(move || watch(&watched, &armed))?;
        Ok(Self {
            shared,
            interrupt,
            limit,
        })
    }

    pub(crate) fn begin(&self) {
        let mut state = self.shared.lock();
        state.deadline = Some(Instant::now() + self.limit);
        state.expired = false;
        if state.parked {
            self.shared.changed.notify_one();
        }
    }

    pub(crate) fn end(&self) -> bool {
        let mut state = self.shared.lock();
        state.deadline = None;
        self.interrupt.disarm();
        std::mem::take(&mut state.expired)
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.changed.notify_one();
    }
}

fn watch(shared: &Shared, interrupt: &InterruptHandle) {
    let mut state = shared.lock();
    while !state.stopped {
        let now = Instant::now();
        state = match state.deadline {
            Some(deadline) if deadline <= now => {
                state.deadline = None;
                state.expired = true;
                interrupt.arm();
                state
            }
            Some(deadline) => {
                shared
                    .changed
                    .wait_timeout(state, deadline - now)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => {
                state.parked = true;
                let mut woken = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                woken.parked = false;
                woken
            }
        };
    }
}
