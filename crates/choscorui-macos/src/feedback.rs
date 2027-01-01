use crate::ffi::appkit::NSBeep;
use choscorui_core::Feedback;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFeedback;

impl Feedback for SystemFeedback {
    fn beep(&self) {
        NSBeep();
    }
}
