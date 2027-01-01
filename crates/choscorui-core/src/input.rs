use crate::{NodeId, Point, Rect, Tree};
use std::collections::BTreeSet;
use std::ops::Range;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HoverChange {
    pub left: Vec<NodeId>,
    pub entered: Vec<NodeId>,
}

impl HoverChange {
    pub fn is_empty(&self) -> bool {
        self.left.is_empty() && self.entered.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct HoverTracker {
    path: Vec<NodeId>,
}

impl HoverTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn path(&self) -> &[NodeId] {
        &self.path
    }

    pub fn is_hovered(&self, id: NodeId) -> bool {
        self.path.contains(&id)
    }

    pub fn update(&mut self, tree: &Tree, position: Option<Point>) -> HoverChange {
        self.path.retain(|id| tree.contains(*id));
        if tree.pointer_capture().is_some() {
            return HoverChange::default();
        }
        let target = position.and_then(|position| tree.hit_test(position));
        let mut next = Vec::new();
        let mut current = target;
        while let Some(id) = current {
            next.push(id);
            current = tree.parent(id);
        }
        next.reverse();
        let shared = self
            .path
            .iter()
            .zip(&next)
            .take_while(|(a, b)| a == b)
            .count();
        let change = HoverChange {
            left: self.path[shared..].iter().rev().copied().collect(),
            entered: next[shared..].to_vec(),
        };
        self.path = next;
        change
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PointerKind {
    Mouse,
    Trackpad,
    Touch,
    Pen,
    Eraser,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerDetails {
    pub kind: PointerKind,
    pub pressure: f64,
    pub tilt: Point,
    pub click_count: u32,
}

impl Default for PointerDetails {
    fn default() -> Self {
        Self {
            kind: PointerKind::Mouse,
            pressure: 1.0,
            tilt: Point::new(0.0, 0.0),
            click_count: 1,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CompositionEvent {
    Mark {
        text: String,
        selected_utf16: Range<usize>,
        replacement_utf16: Option<Range<usize>>,
    },
    Commit {
        text: String,
        replacement_utf16: Option<Range<usize>>,
    },
    Unmark,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInputInfo {
    pub text: String,
    pub selected_utf16: Range<usize>,
    pub marked_utf16: Option<Range<usize>>,
    pub caret: Rect,
    pub secure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GestureEvent {
    Magnify { position: Point, scale: f64 },
    Rotate { position: Point, radians: f64 },
    SmartMagnify { position: Point },
    ScrollEnded,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InputCapabilities {
    pub precise_scrolling: bool,
    pub momentum_scrolling: bool,
    pub gestures: bool,
    pub pen_pressure: bool,
    pub touch: bool,
    pub drag_and_drop: BTreeSet<DragFormat>,
    pub ime: bool,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum DragFormat {
    Text,
    Files,
    Image,
    Url,
    Html,
    Custom(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DragItem {
    Text(String),
    Files(Vec<std::path::PathBuf>),
    Image(Vec<u8>),
    Url(String),
    Html(String),
    Custom { format: String, bytes: Vec<u8> },
}

impl DragItem {
    pub fn format(&self) -> DragFormat {
        match self {
            Self::Text(_) => DragFormat::Text,
            Self::Files(_) => DragFormat::Files,
            Self::Image(_) => DragFormat::Image,
            Self::Url(_) => DragFormat::Url,
            Self::Html(_) => DragFormat::Html,
            Self::Custom { format, .. } => DragFormat::Custom(format.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DragOperations {
    pub copy: bool,
    pub move_: bool,
    pub link: bool,
}

impl DragOperations {
    pub const NONE: Self = Self {
        copy: false,
        move_: false,
        link: false,
    };
    pub const ALL: Self = Self {
        copy: true,
        move_: true,
        link: true,
    };

    pub fn contains(self, op: DragOperation) -> bool {
        match op {
            DragOperation::None => true,
            DragOperation::Copy => self.copy,
            DragOperation::Move => self.move_,
            DragOperation::Link => self.link,
        }
    }

    pub fn is_empty(self) -> bool {
        !(self.copy || self.move_ || self.link)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DragOperation {
    None,
    Copy,
    Move,
    Link,
}

pub fn negotiate_drag(
    allowed: DragOperations,
    option: bool,
    command: bool,
    same_application: bool,
) -> DragOperation {
    let preferred = match (option, command) {
        (true, true) => DragOperation::Link,
        (true, false) => DragOperation::Copy,
        (false, true) => DragOperation::Move,
        (false, false) if same_application => DragOperation::Move,
        (false, false) => DragOperation::Copy,
    };
    if preferred != DragOperation::None && allowed.contains(preferred) {
        return preferred;
    }
    [
        DragOperation::Move,
        DragOperation::Copy,
        DragOperation::Link,
    ]
    .into_iter()
    .find(|op| allowed.contains(*op))
    .unwrap_or(DragOperation::None)
}

#[derive(Clone, Debug, PartialEq)]
pub enum DragEvent {
    Enter {
        position: Point,
        formats: Vec<DragFormat>,
        allowed: DragOperations,
    },
    Over {
        position: Point,
        allowed: DragOperations,
    },
    Leave,
    Drop {
        position: Point,
        items: Vec<DragItem>,
        operation: DragOperation,
    },
}

#[derive(Clone, Debug, Default)]
pub struct DropRouter {
    target: Option<NodeId>,
    formats: Vec<DragFormat>,
}

impl DropRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn target(&self) -> Option<NodeId> {
        self.target
    }

    pub fn route(&mut self, tree: &Tree, event: DragEvent) -> Vec<(NodeId, DragEvent)> {
        let mut out = Vec::new();
        if self.target.is_some_and(|id| !tree.contains(id)) {
            self.target = None;
        }
        if let DragEvent::Enter { formats, .. } = &event {
            self.formats = formats.clone();
        }
        match event {
            DragEvent::Enter { position, .. } | DragEvent::Over { position, .. } => {
                let hit = tree.hit_test(position);
                if hit != self.target {
                    if let Some(old) = self.target {
                        out.push((old, DragEvent::Leave));
                    }
                    self.target = hit;
                    if let Some(new) = hit {
                        let (DragEvent::Enter { allowed, .. } | DragEvent::Over { allowed, .. }) =
                            event
                        else {
                            unreachable!("matched above");
                        };
                        out.push((
                            new,
                            DragEvent::Enter {
                                position,
                                formats: self.formats.clone(),
                                allowed,
                            },
                        ));
                        return out;
                    }
                }
                if let Some(target) = self.target {
                    out.push((target, event));
                }
            }
            DragEvent::Leave => {
                self.formats.clear();
                if let Some(old) = self.target.take() {
                    out.push((old, DragEvent::Leave));
                }
            }
            DragEvent::Drop { .. } => {
                self.formats.clear();
                if let Some(target) = self.target.take() {
                    out.push((target, event));
                }
            }
        }
        out
    }
}
