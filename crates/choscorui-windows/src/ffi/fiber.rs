use super::macros::functions;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

functions! {
    link "kernel32" {
        fn ConvertThreadToFiberEx(lpParameter: *mut c_void, dwFlags: u32) -> *mut c_void;
        fn ConvertFiberToThread() -> i32;
        fn CreateFiberEx(
            dwStackCommitSize: usize,
            dwStackReserveSize: usize,
            dwFlags: u32,
            lpStartAddress: Option<unsafe extern "system" fn(*mut c_void)>,
            lpParameter: *mut c_void,
        ) -> *mut c_void;
        fn DeleteFiber(lpFiber: *mut c_void);
        fn IsThreadAFiber() -> i32;
        fn SwitchToFiber(lpFiber: *mut c_void);
    }
}

const KEEP_FLOATING_POINT: u32 = 1;
const STACK_COMMIT: usize = 64 * 1024;
const STACK_RESERVE: usize = 2 * 1024 * 1024;

thread_local! {
    static THREAD: RefCell<std::rc::Weak<ThreadFiber>> = const { RefCell::new(std::rc::Weak::new()) };
    static CURRENT: RefCell<Option<Rc<Switch>>> = const { RefCell::new(None) };
}

struct ThreadFiber {
    fiber: *mut c_void,
}

impl ThreadFiber {
    fn current() -> Option<Rc<Self>> {
        THREAD.with(|thread| {
            if let Some(fiber) = thread.borrow().upgrade() {
                return Some(fiber);
            }
            // SAFETY: the call has no conditions.
            if unsafe { IsThreadAFiber() } != 0 {
                return None;
            }
            // SAFETY: the thread is not a fiber yet.
            let fiber =
                unsafe { ConvertThreadToFiberEx(std::ptr::null_mut(), KEEP_FLOATING_POINT) };
            if fiber.is_null() {
                return None;
            }
            let fiber = Rc::new(Self { fiber });
            *thread.borrow_mut() = Rc::downgrade(&fiber);
            Some(fiber)
        })
    }
}

impl Drop for ThreadFiber {
    fn drop(&mut self) {
        // SAFETY: each other fiber of this thread holds this value, so
        // this is the last one, and it is the fiber of the thread.
        unsafe { ConvertFiberToThread() };
    }
}

struct Switch {
    thread: Rc<ThreadFiber>,
    fiber: Cell<*mut c_void>,
    body: RefCell<Option<Box<dyn FnOnce()>>>,
    finished: Cell<bool>,
}

pub(crate) struct Coroutine {
    switch: Rc<Switch>,
}

impl Coroutine {
    pub(crate) fn new(body: impl FnOnce() + 'static) -> Option<Self> {
        let switch = Rc::new(Switch {
            thread: ThreadFiber::current()?,
            fiber: Cell::new(std::ptr::null_mut()),
            body: RefCell::new(Some(Box::new(body))),
            finished: Cell::new(false),
        });
        // SAFETY: the parameter lives as long as the fiber, because `Drop`
        // deletes the fiber before it releases the switch.
        let fiber = unsafe {
            CreateFiberEx(
                STACK_COMMIT,
                STACK_RESERVE,
                KEEP_FLOATING_POINT,
                Some(start),
                Rc::as_ptr(&switch).cast_mut().cast(),
            )
        };
        if fiber.is_null() {
            return None;
        }
        switch.fiber.set(fiber);
        Some(Self { switch })
    }

    pub(crate) fn resume(&self) {
        if self.switch.finished.get() || is_inside() {
            return;
        }
        CURRENT.with(|current| *current.borrow_mut() = Some(Rc::clone(&self.switch)));
        // SAFETY: the fiber is live and suspended, because this code runs on
        // the fiber of the thread.
        unsafe { SwitchToFiber(self.switch.fiber.get()) };
        CURRENT.with(|current| *current.borrow_mut() = None);
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.switch.finished.get()
    }
}

impl Drop for Coroutine {
    fn drop(&mut self) {
        // SAFETY: the fiber is live and does not run. What a suspended body
        // still owns leaks, and nothing points into its stack.
        unsafe { DeleteFiber(self.switch.fiber.get()) };
    }
}

pub(crate) fn is_inside() -> bool {
    CURRENT.with(|current| current.borrow().is_some())
}

pub(crate) fn suspend() -> bool {
    let thread =
        CURRENT.with(|current| current.borrow().as_ref().map(|switch| switch.thread.fiber));
    let Some(thread) = thread else {
        return false;
    };
    // SAFETY: the fiber of the thread is live and waits in `resume`.
    unsafe { SwitchToFiber(thread) };
    true
}

unsafe extern "system" fn start(parameter: *mut c_void) {
    let switch = parameter.cast::<Switch>();
    // SAFETY: `Coroutine::new` passes the switch, which outlives the fiber.
    let switch = unsafe { &*switch };
    let body = switch.body.borrow_mut().take();
    if let Some(body) = body
        && catch_unwind(AssertUnwindSafe(body)).is_err()
    {
        super::report_callback_panic("event loop");
    }
    switch.finished.set(true);
    loop {
        suspend();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coroutine_runs_in_turns_and_finishes() {
        let steps: Rc<RefCell<Vec<u32>>> = Rc::default();
        let inner = steps.clone();
        let coroutine = Coroutine::new(move || {
            for step in 0..3 {
                inner.borrow_mut().push(step);
                assert!(suspend());
            }
        })
        .unwrap();
        assert!(!is_inside());
        for turn in 1..=3 {
            coroutine.resume();
            assert_eq!(steps.borrow().len(), turn);
            assert!(!coroutine.is_finished());
        }
        coroutine.resume();
        assert!(coroutine.is_finished());
        coroutine.resume();
        assert_eq!(*steps.borrow(), [0, 1, 2]);
        assert!(!suspend(), "the fiber of the thread has no caller");
    }

    #[test]
    fn a_panic_ends_the_coroutine_and_not_the_caller() {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let coroutine = Coroutine::new(|| panic!("inside")).unwrap();
        coroutine.resume();
        std::panic::set_hook(hook);
        assert!(coroutine.is_finished());
    }

    #[test]
    fn two_coroutines_share_the_thread() {
        let first = Coroutine::new(|| {
            suspend();
        })
        .unwrap();
        let second = Coroutine::new(|| {
            suspend();
        })
        .unwrap();
        first.resume();
        drop(first);
        second.resume();
        second.resume();
        assert!(second.is_finished());
    }
}
