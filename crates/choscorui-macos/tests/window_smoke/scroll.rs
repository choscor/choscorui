use crate::native::{Id, class, send};

#[allow(
    unsafe_code,
    reason = "the scroll test creates a Core Graphics event with deltas that the NSEvent factories cannot make"
)]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: Id,
        units: u32,
        count: u32,
        y: i32,
        x: i32,
        z: i32,
    ) -> Id;
}

#[allow(
    unsafe_code,
    reason = "the scroll test releases the event that it creates"
)]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Id);
}

#[allow(
    unsafe_code,
    reason = "the test creates and releases a Core Graphics event"
)]
pub(crate) fn event(units: u32, y: i32) -> Id {
    // SAFETY: a null source is allowed, and one wheel with these deltas is
    // a valid scroll event.
    let cg = unsafe { CGEventCreateScrollWheelEvent2(std::ptr::null_mut(), units, 1, y, 0, 0) };
    assert!(!cg.is_null());
    let event: Id = send(class(c"NSEvent"), c"eventWithCGEvent:", (cg,));
    // SAFETY: the create function returned a +1 event, and the autoreleased
    // NSEvent holds its own reference.
    unsafe { CFRelease(cg) };
    assert!(!event.is_null());
    event
}
