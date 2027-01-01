use super::*;
use crate::ffi::appkit::{
    EVENT_APPLICATION_DEFINED, NSApplication, OTHER_EVENT, POST_EVENT_AT_START, SHARED_APPLICATION,
    STOP,
};
use crate::ffi::runloop::{Fire, MainRunLoop, Perform, RunLoopTimer, SourceSignal};

pub(crate) type PostedTask = Box<dyn FnOnce() + Send + 'static>;

pub(crate) struct PostState {
    pub(crate) source: Option<SourceSignal>,
    pub(crate) tasks: VecDeque<PostedTask>,
    pub(crate) panics: usize,
}

pub(crate) struct PostInner {
    pub(crate) runloop: MainRunLoop,
    pub(crate) state: Mutex<PostState>,
}

#[derive(Clone)]
pub struct Poster {
    pub(crate) inner: Arc<PostInner>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PostError {
    Stopped,
}

impl std::fmt::Display for PostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => f.write_str("the application run loop has stopped"),
        }
    }
}

impl std::error::Error for PostError {}

impl Poster {
    pub fn post(&self, task: impl FnOnce() + Send + 'static) -> Result<(), PostError> {
        let mut state = self.inner.state.lock().map_err(|_| PostError::Stopped)?;
        if state.source.is_none() {
            return Err(PostError::Stopped);
        }
        state.tasks.push_back(Box::new(task));
        if let Some(source) = &state.source {
            source.signal();
        }
        self.inner.runloop.wake_up();
        Ok(())
    }

    pub fn wake(&self) -> Result<(), PostError> {
        self.post(|| {
            let _pool = Pool::new();
            if let Some(application) = SHARED_APPLICATION.class_send(()).ok().flatten() {
                post_empty_event(application);
            }
        })
    }

    pub fn request_stop(&self) -> Result<(), PostError> {
        self.post(stop_application)
    }
}

impl Perform for PostInner {
    fn perform(&self) {
        loop {
            let task = match self.state.lock() {
                Ok(mut state) => state.tasks.pop_front(),
                Err(_) => return,
            };
            let Some(task) = task else {
                return;
            };
            if catch_unwind(AssertUnwindSafe(task)).is_err()
                && let Ok(mut state) = self.state.lock()
            {
                state.panics += 1;
            }
        }
    }
}

pub(crate) fn stop_application() {
    let _pool = Pool::new();
    let Some(application) = SHARED_APPLICATION.class_send(()).ok().flatten() else {
        return;
    };
    STOP.send(application, (None,));
    post_empty_event(application);
}

fn post_empty_event(application: &Obj<NSApplication>) {
    let origin = NSPoint { x: 0.0, y: 0.0 };
    let event = OTHER_EVENT
        .class_send((EVENT_APPLICATION_DEFINED, origin, 0, 0.0, 0, None, 0, 0, 0))
        .ok()
        .flatten();
    if let Some(event) = event {
        POST_EVENT_AT_START.send(application, (&event, true));
    }
}

pub(crate) enum TimerAction {
    Once(Box<dyn FnOnce()>),
    Repeat(Box<dyn FnMut()>),
}

pub(crate) struct TimerInner {
    pub(crate) timer: Option<RunLoopTimer<TimerInner>>,
    pub(crate) action: RefCell<Option<TimerAction>>,
    pub(crate) panics: Rc<Cell<usize>>,
    pub(crate) active: Cell<bool>,
}

impl TimerInner {
    pub(crate) fn cancel(&self) {
        if self.active.replace(false)
            && let Some(timer) = &self.timer
        {
            timer.invalidate();
        }
        self.action.borrow_mut().take();
    }
}

impl Fire for TimerInner {
    fn fire(&self) {
        let action = self.action.borrow_mut().take();
        match action {
            Some(TimerAction::Once(action)) => {
                self.active.set(false);
                if let Some(timer) = &self.timer {
                    timer.invalidate();
                }
                if catch_unwind(AssertUnwindSafe(action)).is_err() {
                    self.panics.set(self.panics.get() + 1);
                }
            }
            Some(TimerAction::Repeat(mut action)) => {
                if catch_unwind(AssertUnwindSafe(&mut action)).is_err() {
                    self.panics.set(self.panics.get() + 1);
                }
                if self.active.get() {
                    *self.action.borrow_mut() = Some(TimerAction::Repeat(action));
                }
            }
            None => {}
        }
    }
}

pub struct Timer {
    pub(crate) inner: Rc<TimerInner>,
}

impl Timer {
    pub fn cancel(&self) {
        self.inner.cancel();
    }
    pub fn is_active(&self) -> bool {
        self.inner.active.get()
    }
}
