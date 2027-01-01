use crate::ffi::libc::{EventFd, TimerFd};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type PostedTask = Box<dyn FnOnce() + Send + 'static>;

struct PostState {
    tasks: VecDeque<PostedTask>,
    open: bool,
    stop: bool,
    panics: usize,
}

pub(crate) struct PostInner {
    state: Mutex<PostState>,
    wake: EventFd,
}

#[derive(Clone)]
pub struct Poster {
    inner: Arc<PostInner>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PostError {
    Stopped,
}

impl std::fmt::Display for PostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => f.write_str("the application event loop has stopped"),
        }
    }
}

impl std::error::Error for PostError {}

impl Poster {
    pub fn post(&self, task: impl FnOnce() + Send + 'static) -> Result<(), PostError> {
        let mut state = self.inner.state.lock().map_err(|_| PostError::Stopped)?;
        if !state.open {
            return Err(PostError::Stopped);
        }
        state.tasks.push_back(Box::new(task));
        drop(state);
        let _ = self.inner.wake.signal();
        Ok(())
    }

    pub fn wake(&self) -> Result<(), PostError> {
        let state = self.inner.state.lock().map_err(|_| PostError::Stopped)?;
        if !state.open {
            return Err(PostError::Stopped);
        }
        drop(state);
        let _ = self.inner.wake.signal();
        Ok(())
    }

    pub fn request_stop(&self) -> Result<(), PostError> {
        let mut state = self.inner.state.lock().map_err(|_| PostError::Stopped)?;
        if !state.open {
            return Err(PostError::Stopped);
        }
        state.stop = true;
        drop(state);
        let _ = self.inner.wake.signal();
        Ok(())
    }
}

pub(crate) struct Posted {
    inner: Arc<PostInner>,
}

impl Posted {
    pub(crate) fn new() -> std::io::Result<Self> {
        Ok(Self {
            inner: Arc::new(PostInner {
                state: Mutex::new(PostState {
                    tasks: VecDeque::new(),
                    open: true,
                    stop: false,
                    panics: 0,
                }),
                wake: EventFd::new()?,
            }),
        })
    }

    pub(crate) fn poster(&self) -> Poster {
        Poster {
            inner: Arc::clone(&self.inner),
        }
    }

    pub(crate) fn wake(&self) -> &EventFd {
        &self.inner.wake
    }

    pub(crate) fn run(&self) -> bool {
        self.inner.wake.clear();
        let mut ran = false;
        loop {
            let task = match self.inner.state.lock() {
                Ok(mut state) => state.tasks.pop_front(),
                Err(_) => return ran,
            };
            let Some(task) = task else {
                return ran;
            };
            ran = true;
            if catch_unwind(AssertUnwindSafe(task)).is_err()
                && let Ok(mut state) = self.inner.state.lock()
            {
                state.panics += 1;
            }
        }
    }

    pub(crate) fn take_stop(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|mut state| std::mem::replace(&mut state.stop, false))
    }

    pub(crate) fn stop(&self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.stop = true;
        }
        let _ = self.inner.wake.signal();
    }

    pub(crate) fn panics(&self) -> usize {
        self.inner.state.lock().map_or(0, |state| state.panics)
    }
}

impl Drop for Posted {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.open = false;
            state.tasks.clear();
        }
    }
}

enum TimerAction {
    Once(Box<dyn FnOnce()>),
    Repeat(Box<dyn FnMut()>),
}

pub(crate) struct TimerInner {
    deadline: Cell<Instant>,
    interval: Option<Duration>,
    action: RefCell<Option<TimerAction>>,
    active: Cell<bool>,
}

impl TimerInner {
    fn cancel(&self) {
        self.active.set(false);
        self.action.borrow_mut().take();
    }
}

pub struct Timer {
    inner: Rc<TimerInner>,
}

impl Timer {
    pub fn cancel(&self) {
        self.inner.cancel();
    }

    pub fn is_active(&self) -> bool {
        self.inner.active.get()
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.inner.cancel();
    }
}

pub(crate) struct Timers {
    timers: RefCell<Vec<Weak<TimerInner>>>,
    fd: TimerFd,
    panics: Cell<usize>,
}

impl Timers {
    pub(crate) fn new() -> std::io::Result<Self> {
        Ok(Self {
            timers: RefCell::new(Vec::new()),
            fd: TimerFd::new()?,
            panics: Cell::new(0),
        })
    }

    pub(crate) fn fd(&self) -> &TimerFd {
        &self.fd
    }

    pub(crate) fn once(&self, delay: Duration, action: impl FnOnce() + 'static) -> Timer {
        self.add(delay, None, TimerAction::Once(Box::new(action)))
    }

    pub(crate) fn repeating(&self, interval: Duration, action: impl FnMut() + 'static) -> Timer {
        self.add(
            interval,
            Some(interval),
            TimerAction::Repeat(Box::new(action)),
        )
    }

    fn add(&self, delay: Duration, interval: Option<Duration>, action: TimerAction) -> Timer {
        let inner = Rc::new(TimerInner {
            deadline: Cell::new(Instant::now() + delay),
            interval,
            action: RefCell::new(Some(action)),
            active: Cell::new(true),
        });
        let mut timers = self.timers.borrow_mut();
        timers.retain(|timer| timer.upgrade().is_some_and(|timer| timer.active.get()));
        timers.push(Rc::downgrade(&inner));
        drop(timers);
        self.arm();
        Timer { inner }
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.timers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|timer| timer.active.get())
            .map(|timer| timer.deadline.get())
            .min()
    }

    pub(crate) fn arm(&self) {
        let delay = self
            .next_deadline()
            .map(|deadline| deadline.saturating_duration_since(Instant::now()));
        let _ = self.fd.arm(delay);
    }

    pub(crate) fn run_due(&self) -> bool {
        self.fd.clear();
        let now = Instant::now();
        let due: Vec<Rc<TimerInner>> = self
            .timers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|timer| timer.active.get() && timer.deadline.get() <= now)
            .collect();
        for timer in &due {
            self.fire(timer, now);
        }
        self.arm();
        !due.is_empty()
    }

    fn fire(&self, timer: &Rc<TimerInner>, now: Instant) {
        let action = timer.action.borrow_mut().take();
        let Some(action) = action else {
            return;
        };
        match action {
            TimerAction::Once(action) => {
                timer.active.set(false);
                if catch_unwind(AssertUnwindSafe(action)).is_err() {
                    self.panics.set(self.panics.get() + 1);
                }
            }
            TimerAction::Repeat(mut action) => {
                if let Some(interval) = timer.interval {
                    let mut next = timer.deadline.get() + interval;
                    while next <= now {
                        next += interval;
                    }
                    timer.deadline.set(next);
                }
                if catch_unwind(AssertUnwindSafe(&mut action)).is_err() {
                    self.panics.set(self.panics.get() + 1);
                }
                if timer.active.get() {
                    *timer.action.borrow_mut() = Some(TimerAction::Repeat(action));
                }
            }
        }
    }

    pub(crate) fn panics(&self) -> usize {
        self.panics.get()
    }

    pub(crate) fn cancel_all(&self) {
        for timer in self.timers.borrow_mut().drain(..) {
            if let Some(timer) = timer.upgrade() {
                timer.cancel();
            }
        }
    }
}
