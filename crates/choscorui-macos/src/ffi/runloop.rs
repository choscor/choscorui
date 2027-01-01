use super::cf::{CFString, CfRetained, cf_type};
use super::sdk::{c_functions, ffi_struct};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::rc::Weak;
use std::sync::Arc;

cf_type!(CFRunLoop, CFRunLoopSource, CFRunLoopTimer);

ffi_struct! {
    struct CFRunLoopSourceContext = CFRunLoopSourceContext {
        version: isize,
        info: *const c_void,
        retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
        release: Option<unsafe extern "C" fn(*const c_void)>,
        copy_description as copyDescription:
            Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
        equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>,
        hash: Option<unsafe extern "C" fn(*const c_void) -> usize>,
        schedule: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void)>,
        cancel: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void)>,
        perform: Option<unsafe extern "C" fn(*const c_void)>,
    }

    struct CFRunLoopTimerContext = CFRunLoopTimerContext {
        version: isize,
        info: *const c_void,
        retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
        release: Option<unsafe extern "C" fn(*const c_void)>,
        copy_description as copyDescription:
            Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    }
}

c_functions! {
    #[link(name = "CoreFoundation", kind = "framework")]
    statics {
        safe static kCFRunLoopDefaultMode: &'static CFString;
        safe static kCFRunLoopCommonModes: &'static CFString;
    }
    functions {
        safe fn CFRunLoopGetMain() -> Option<&'static CFRunLoop>;
        safe fn CFRunLoopWakeUp(runloop: &CFRunLoop);
        safe fn CFRunLoopRunInMode(mode: &CFString, seconds: f64, return_after_source: u8) -> i32;
        unsafe fn CFRunLoopSourceCreate(
            allocator: *const c_void,
            order: isize,
            context: *mut CFRunLoopSourceContext,
        ) -> Option<CfRetained<CFRunLoopSource>>;
        safe fn CFRunLoopAddSource(runloop: &CFRunLoop, source: &CFRunLoopSource, mode: &CFString);
        safe fn CFRunLoopRemoveSource(runloop: &CFRunLoop, source: &CFRunLoopSource, mode: &CFString);
        safe fn CFRunLoopSourceSignal(source: &CFRunLoopSource);
        safe fn CFRunLoopSourceInvalidate(source: &CFRunLoopSource);
        unsafe fn CFRunLoopTimerCreate(
            allocator: *const c_void,
            fire_date: f64,
            interval: f64,
            flags: usize,
            order: isize,
            callback: unsafe extern "C" fn(*mut c_void, *const c_void),
            context: *mut CFRunLoopTimerContext,
        ) -> Option<CfRetained<CFRunLoopTimer>>;
        safe fn CFRunLoopAddTimer(runloop: &CFRunLoop, timer: &CFRunLoopTimer, mode: &CFString);
        safe fn CFRunLoopRemoveTimer(runloop: &CFRunLoop, timer: &CFRunLoopTimer, mode: &CFString);
        safe fn CFRunLoopTimerInvalidate(timer: &CFRunLoopTimer);
        safe fn CFAbsoluteTimeGetCurrent() -> f64;
    }
}

#[derive(Clone, Copy)]
pub(crate) struct MainRunLoop(&'static CFRunLoop);

unsafe impl Send for MainRunLoop {}
unsafe impl Sync for MainRunLoop {}

impl MainRunLoop {
    pub(crate) fn get() -> Option<Self> {
        CFRunLoopGetMain().map(Self)
    }

    pub(crate) fn wake_up(&self) {
        CFRunLoopWakeUp(self.0);
    }

    pub(crate) fn run_once(seconds: f64) {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 1);
    }
}

pub(crate) trait Perform: Send + Sync + 'static {
    fn perform(&self);
}

unsafe extern "C" fn perform<T: Perform>(info: *const c_void) {
    let info = info.cast::<T>();
    unsafe { Arc::increment_strong_count(info) };
    let info = unsafe { Arc::from_raw(info) };
    let _ = catch_unwind(AssertUnwindSafe(|| info.perform()));
}

pub(crate) struct RunLoopSource<T: Perform> {
    source: CfRetained<CFRunLoopSource>,
    runloop: MainRunLoop,
    info: NonNull<T>,
}

impl<T: Perform> RunLoopSource<T> {
    pub(crate) fn new(runloop: MainRunLoop, info: Arc<T>) -> Option<Self> {
        let info = NonNull::new(Arc::into_raw(info).cast_mut())?;
        let mut context = CFRunLoopSourceContext {
            version: 0,
            info: info.as_ptr().cast_const().cast(),
            retain: None,
            release: None,
            copy_description: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(perform::<T>),
        };
        let Some(source) = (unsafe { CFRunLoopSourceCreate(std::ptr::null(), 0, &mut context) })
        else {
            drop(unsafe { Arc::from_raw(info.as_ptr()) });
            return None;
        };
        CFRunLoopAddSource(runloop.0, &source, kCFRunLoopCommonModes);
        Some(Self {
            source,
            runloop,
            info,
        })
    }

    pub(crate) fn signal(&self) -> SourceSignal {
        SourceSignal(CfRetained::retain(&self.source))
    }
}

impl<T: Perform> Drop for RunLoopSource<T> {
    fn drop(&mut self) {
        CFRunLoopRemoveSource(self.runloop.0, &self.source, kCFRunLoopCommonModes);
        CFRunLoopSourceInvalidate(&self.source);
        drop(unsafe { Arc::from_raw(self.info.as_ptr()) });
    }
}

pub(crate) struct SourceSignal(CfRetained<CFRunLoopSource>);

unsafe impl Send for SourceSignal {}
unsafe impl Sync for SourceSignal {}

impl SourceSignal {
    pub(crate) fn signal(&self) {
        CFRunLoopSourceSignal(&self.0);
    }
}

pub(crate) trait Fire: 'static {
    fn fire(&self);
}

unsafe extern "C" fn fire<T: Fire>(_: *mut c_void, info: *const c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let owner = unsafe { &*info.cast::<Weak<T>>() }.upgrade();
        if let Some(owner) = owner {
            owner.fire();
        }
    }));
}

pub(crate) struct RunLoopTimer<T: Fire> {
    timer: CfRetained<CFRunLoopTimer>,
    runloop: MainRunLoop,
    owner: NonNull<Weak<T>>,
}

impl<T: Fire> RunLoopTimer<T> {
    pub(crate) fn new(
        runloop: MainRunLoop,
        delay: f64,
        interval: f64,
        owner: Weak<T>,
    ) -> Option<Self> {
        let owner = NonNull::from(Box::leak(Box::new(owner)));
        let mut context = CFRunLoopTimerContext {
            version: 0,
            info: owner.as_ptr().cast_const().cast(),
            retain: None,
            release: None,
            copy_description: None,
        };
        let created = unsafe {
            CFRunLoopTimerCreate(
                std::ptr::null(),
                CFAbsoluteTimeGetCurrent() + delay,
                interval,
                0,
                0,
                fire::<T>,
                &mut context,
            )
        };
        let Some(timer) = created else {
            drop(unsafe { Box::from_raw(owner.as_ptr()) });
            return None;
        };
        CFRunLoopAddTimer(runloop.0, &timer, kCFRunLoopCommonModes);
        Some(Self {
            timer,
            runloop,
            owner,
        })
    }

    pub(crate) fn invalidate(&self) {
        CFRunLoopTimerInvalidate(&self.timer);
    }
}

impl<T: Fire> Drop for RunLoopTimer<T> {
    fn drop(&mut self) {
        CFRunLoopTimerInvalidate(&self.timer);
        CFRunLoopRemoveTimer(self.runloop.0, &self.timer, kCFRunLoopCommonModes);
        drop(unsafe { Box::from_raw(self.owner.as_ptr()) });
    }
}
