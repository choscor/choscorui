use crate::{Rect, Size};
use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone)]
pub struct NativeContent(Rc<dyn Any>);

impl NativeContent {
    pub fn new<T: Any>(content: T) -> Self {
        Self(Rc::new(content))
    }

    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl PartialEq for NativeContent {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for NativeContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeContent")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeFrame {
    pub content: NativeContent,
    pub frame: Rect,
    pub visible: Option<Rect>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum MediaSource {
    File(PathBuf),
    Url(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaStatus {
    pub ready: bool,
    pub playing: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub size: Option<Size>,
    pub ended: bool,
    pub error: Option<String>,
}

pub trait MediaPlayer {
    fn status(&self) -> MediaStatus;
    fn play(&self);
    fn pause(&self);
    fn seek(&self, seconds: f64);
    fn set_volume(&self, volume: f64);
    fn set_muted(&self, muted: bool);
    fn set_rate(&self, rate: f64);
    fn picture(&self, controls: bool) -> Option<NativeContent>;
}
