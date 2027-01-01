pub trait Feedback {
    fn beep(&self) {}
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoFeedback;

impl Feedback for NoFeedback {}
