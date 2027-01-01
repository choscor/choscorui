use crate::{
    DragEvent, DragFormat, DragOperation, DragOperations, GestureEvent, KeyEvent, Point,
    PointerDetails, PointerEvent, Rect, Size,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub option: bool,
    pub command: bool,
    pub caps_lock: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImeEvent {
    SetMarkedText {
        text: String,
        selected_utf16: Range<usize>,
        replacement_utf16: Option<Range<usize>>,
    },
    CommitText {
        text: String,
        replacement_utf16: Option<Range<usize>>,
    },
    Unmark,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInputState {
    pub active: bool,
    pub text: String,
    pub selected_utf16: Range<usize>,
    pub marked_utf16: Option<Range<usize>>,
    pub caret: Rect,
    pub secure: bool,
    pub captures_keys: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowEvent {
    Resized {
        size: Size,
        scale: f64,
    },
    ScaleChanged {
        scale: f64,
    },
    Focused(bool),
    CloseRequested,
    Closing,
    Pointer {
        event: PointerEvent,
        modifiers: Modifiers,
        details: PointerDetails,
    },
    Key {
        event: KeyEvent,
        modifiers: Modifiers,
    },
    Gesture {
        event: GestureEvent,
        modifiers: Modifiers,
    },
    Text {
        text: String,
    },
    Ime(ImeEvent),
    Occluded(bool),
    Drag(DragEvent),
    DragEnded(DragOperation),
}

#[derive(Clone, Debug, Default)]
pub struct DropTarget {
    pub formats: Vec<DragFormat>,
    pub operations: DragOperations,
    pub regions: Option<Vec<Rect>>,
}

impl DropTarget {
    pub fn covers(&self, position: Point) -> bool {
        self.regions
            .as_ref()
            .is_none_or(|regions| regions.iter().any(|region| region.contains(position)))
    }
}
