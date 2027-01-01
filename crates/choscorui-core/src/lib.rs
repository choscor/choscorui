mod exif;
mod files;
pub use exif::{exif_orientation, orient};
pub use files::replace_file;
mod launch;
pub use launch::{file_uri_path, launch_events, open_events, url_scheme};
mod geometry;
pub use geometry::{PixelRect, ScaleFactor, Transform};
mod pose;
pub use pose::Pose;
mod input;
pub use input::{
    CompositionEvent, DragEvent, DragFormat, DragItem, DragOperation, DragOperations, DropRouter,
    GestureEvent, HoverChange, HoverTracker, InputCapabilities, PointerDetails, PointerKind,
    TextInputInfo, negotiate_drag,
};
mod clicks;
pub use clicks::{ClickCounter, PinchScale, touch_details};
mod touch;
pub use touch::TouchPointer;
mod window_events;
pub use window_events::{DropTarget, ImeEvent, Modifiers, TextInputState, WindowEvent};
mod window_paint;
pub use window_paint::{PaintTiming, WindowPaint};
mod tasks;
pub use tasks::{PostError, Poster, TaskQueue, Timer, Timers};
mod path;
pub use path::{
    FillRule, GradientStop, Image, ImageDecoder, ImageError, ImageSampling, LineCap, LineJoin,
    Paint, Path, PathElement, StrokeStyle, lerp_color,
};
mod blur;
mod stroke;
pub use blur::{blur_box_radii, blur_pixels};
pub use stroke::{MITER_LIMIT, dash_polylines, stroke_polygons};
mod display;
pub use display::{
    Color, CursorShape, DisplayCommand, DisplayList, DisplayListError, DrawRegions, Shadow,
    TextRun, damage,
};
mod icons;
mod media;
pub use media::{MediaPlayer, MediaSource, MediaStatus, NativeContent, NativeFrame};
mod printing;
pub use printing::{PageRules, PageSetup, PrintJob};
mod oklch;
mod svg;
pub use icons::Icon;
pub use svg::{SvgDocument, SvgError, SvgShape, parse_path_data};
mod layout;
pub use layout::{
    Axis, CrossAlign, FormLayout, GridLayout, Insets, LayoutDirection, LayoutError, LinearLayout,
};
mod layout_engine;
pub use layout_engine::{
    ChildMeasure, Constraints, CustomLayout, EngineError, GridPlacement, ItemAlign, LayoutEngine,
    LayoutKind, LayoutStats, LayoutStyle, LeafMeasure, Length, MainAlign, Measured, SharedLayout,
    Track,
};
mod scroll;
pub use scroll::ScrollViewport;
mod stack_window;
pub use stack_window::UniformStack;
mod accessible_tree;
pub use accessible_tree::{
    AccessibleChange, AccessibleNode, AccessibleRequest, AccessibleTable, AccessibleTree,
};
mod semantic_parts;
pub use semantic_parts::{SemanticPart, SemanticParts};
pub mod semantic_text;
mod semantics;
pub use semantics::{
    AnnouncementPriority, SemanticAction, SemanticChange, SemanticCollection, SemanticEntry,
    SemanticError, SemanticNode, SemanticRange, SemanticRelation, SemanticRole, SemanticState,
    SemanticText, SemanticTree,
};
mod alert;
pub use alert::{AlertButton, AlertResponse, AlertSpec, AlertStyle, DialogError};
mod capabilities;
pub use capabilities::{BackendCapabilities, Condition, KeyConvention, Support};
mod app_model;
pub use app_model::{
    MenuBarModel, MenuCommandId, MenuEntry, MenuError, MenuItemState, MenuShortcut,
    MenuShortcutModifiers, MenuSpec, menu_mnemonic,
};
mod window;
pub use window::{
    Screen, TitleBar, WindowBackdrop, WindowCommand, WindowLevel, WindowMaterial, WindowOptions,
    WindowPlacement, WindowState, WindowStyle, place_popup_window,
};
mod system_notification;
pub use system_notification::{NotificationAction, NotificationSound, SystemNotification};
mod menu_role;
pub use menu_role::MenuRole;
mod folders;
pub use folders::{AppFolder, UserFolder, app_folder, user_folder};
mod system;
pub use system::{AlertKind, AlertRequest, AppInfo, AppUsage, Awake, KeepAwake, PowerState};
mod services;
pub use services::{
    Attention, DesktopEvent, DesktopListener, FileDialogKind, FileDialogRequest,
    NotificationDelivery, NotificationPermission, Service, ServiceBackend, ServiceError, Services,
    StatusItemSpec, SystemAppearance,
};
mod text;
pub use text::{TextBuffer, TextError, TextMotion, UNDO_LIMIT, grapheme_boundaries};
mod text_search;
pub use text_search::find_text;
mod text_layout;
pub use text_layout::{
    CaretStop, FontSlant, FontWeight, GlyphRun, LayoutLine, TextCacheStats, TextDirection,
    TextLayout, TextLayoutCache, TextLayoutError, TextShaper, TextStyle, first_strong_is_rtl,
};
mod undo;
pub use undo::{UndoGroup, UndoStack};
mod theme;
pub use theme::{
    AccessibilityPreferences, BaseColor, ColorRole, ColorScheme, Contrast, DesignTokens,
    FULL_RADIUS, FontFamily, MotionTokens, Oklch, Palette, RadiusScale, RecipeSet, RoleOverrides,
    ShadowLayers, ShadowScale, ShadowTable, Space, TextPreset, TextSize, ThemeError,
    ThemeInvalidation, ThemeOverride, ThemeResolver, Tracking, TypeScale, TypeSpec, Typeset,
    palette_source,
};
mod locale;
pub use locale::{
    BasicCollator, Catalog, CatalogIssue, Collator, DateOrder, Locale, LocaleData, LocaleError,
    Localizer, Message, PluralCategory, fold_for_search,
};
mod datetime;
pub use datetime::{
    CivilDate, CivilDateTime, CivilTime, Weekday, days_in_month, is_leap_year, month_grid,
    month_name, weekday_short_name,
};
mod resource;
pub use resource::{ResourceBundle, ResourceError, ResourceKind, ResourceRef};
mod model;
pub use model::{
    ChangeLog, CheckState, EditableModel, ItemData, ItemKey, ItemModel, ListStore, ModelChange,
    ModelError, Role, Selection, SelectionCommand, SelectionMode, StringListModel, TreeStore,
    Value, visible_keys,
};
mod fs_model;
mod order;
pub use fs_model::{
    DirectoryState, FS_COLUMN_KIND, FS_COLUMN_MODIFIED, FS_COLUMN_NAME, FS_COLUMN_SIZE, FileEntry,
    FileSystemModel, format_size,
};
mod proxy;
pub use proxy::{
    ConcatModel, MappedModel, MatchMode, ProxyView, SliceModel, SortFilterProxy, SortOrder,
    TextFilter,
};
mod markdown;
pub use markdown::{MarkdownPart, MarkdownTable, read_markdown};
mod rich_text;
pub use rich_text::{
    BlockAlignment, BlockKind, FormatFlag, ListNumbers, MAX_LIST_LEVEL, RichBlock, RichDocument,
    RichPosition, RichRun, RichTextError, SpanFormat,
};
mod rich_layout;
pub use rich_layout::{RichLayout, RichLine, RichPiece, RichTheme};
mod scene;
pub use scene::{ItemShape, ItemStyle, Scene, SceneChange, SceneError, SceneItem, SceneItemId};
mod log;
pub use log::{
    CrashReport, Log, LogBuffer, LogFile, LogFileOptions, LogLevel, LogRecord, LogSink, LogValue,
    StderrLog, user_log_path,
};
mod shaping;
pub use shaping::{LineMetrics, ShapeRequest, ShapedGlyph, ShapingFonts, shape_text};

mod menu_queue;
pub use menu_queue::{ContextMenu, MainMenu};

mod settings;
pub use settings::{
    LoadReport, SettingValue, Settings, SettingsError, SettingsMigration, SettingsSchema,
    WindowGeometry, is_valid_setting_key, user_settings_path,
};
mod notify;
pub use notify::{
    Notification, NotificationQueue, NotifyError, TimerId, WorkError, WorkQueue, WorkSender,
};
mod feedback;
pub use feedback::{Feedback, NoFeedback};
mod animate;
pub use animate::{Animatable, Animation, Components, Flight, FlightSample, Spring};
mod animation;
pub use animation::{
    AnimationClock, AnimationError, AnimationFrame, AnimationId, AnimationKey, AnimationSpec,
    AnimationStart, AnimationUpdate, AnimationValues, CubicBezier, Easing,
};

use std::borrow::Cow;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    pub const fn new(origin: Point, size: Size) -> Self {
        Self { origin, size }
    }

    pub fn contains(self, point: Point) -> bool {
        self.size.width > 0.0
            && self.size.height > 0.0
            && point.x >= self.origin.x
            && point.y >= self.origin.y
            && point.x - self.origin.x < self.size.width
            && point.y - self.origin.y < self.size.height
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NodeId(u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeError {
    MissingParent,
    CannotDetachRoot,
    MissingNode,
    InvalidGeometry,
    HiddenNode,
    InvalidChildIndex,
    Cycle,
}

impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingParent => f.write_str("the parent node is not in the tree"),
            Self::CannotDetachRoot => f.write_str("the root node cannot be detached"),
            Self::MissingNode => f.write_str("the node is not in the tree"),
            Self::InvalidGeometry => f.write_str("bounds are not finite or have a negative size"),
            Self::HiddenNode => f.write_str("a hidden node cannot take focus or pointer capture"),
            Self::InvalidChildIndex => f.write_str("the child index is out of range"),
            Self::Cycle => f.write_str("the move would make a node its own ancestor"),
        }
    }
}

impl std::error::Error for TreeError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Other(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelUnit {
    Points,
    Lines,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerEvent {
    Down {
        position: Point,
        button: PointerButton,
    },
    Up {
        position: Point,
        button: PointerButton,
    },
    Move {
        position: Point,
    },
    Wheel {
        position: Point,
        delta: Point,
        unit: WheelUnit,
    },
}

impl PointerEvent {
    pub const fn position(self) -> Point {
        match self {
            Self::Down { position, .. }
            | Self::Up { position, .. }
            | Self::Move { position }
            | Self::Wheel { position, .. } => position,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    F(u8),
    ContextMenu,
    Character(char),
    Other(u32),
}

impl Key {
    #[must_use]
    pub const fn in_reading_order(self, rtl: bool) -> Self {
        match self {
            Self::ArrowLeft if rtl => Self::ArrowRight,
            Self::ArrowRight if rtl => Self::ArrowLeft,
            key => key,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyEvent {
    Down { key: Key, repeat: bool },
    Up { key: Key },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventPhase {
    Capture,
    Target,
    Bubble,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventReply {
    Continue,
    Stop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dirty(u8);

impl Dirty {
    pub const NONE: Self = Self(0);
    pub const LAYOUT: Self = Self(1);
    pub const PAINT: Self = Self(2);
    pub const SEMANTICS: Self = Self(4);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

struct Node {
    bounds: Rect,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    dirty: Dirty,
    focusable: bool,
    tab_stop: bool,
    visible: bool,
    concealed: bool,
    hit_testable: bool,
    clips: bool,
    revision: u64,
}

pub struct Tree {
    root: NodeId,
    next_id: u64,
    revisions: u64,
    nodes: HashMap<NodeId, Node>,
    focus: Option<NodeId>,
    modality: InputModality,
    pointer_capture: Option<NodeId>,
    orders: HashMap<NodeId, i32>,
    poses: HashMap<NodeId, Pose>,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum InputModality {
    #[default]
    Keyboard,
    Pointer,
}

impl Tree {
    pub fn new(bounds: Rect) -> Self {
        let root = NodeId(0);
        let nodes = HashMap::from([(
            root,
            Node {
                bounds,
                parent: None,
                children: Vec::new(),
                dirty: Dirty(Dirty::LAYOUT.0 | Dirty::PAINT.0 | Dirty::SEMANTICS.0),
                focusable: false,
                tab_stop: true,
                visible: true,
                concealed: false,
                hit_testable: true,
                clips: false,
                revision: 0,
            },
        )]);
        Self {
            root,
            next_id: 1,
            revisions: 0,
            nodes,
            focus: None,
            modality: InputModality::Keyboard,
            pointer_capture: None,
            orders: HashMap::new(),
            poses: HashMap::new(),
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(&id).and_then(|node| node.parent)
    }

    pub fn is_within(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(node) = current {
            if node == ancestor {
                return true;
            }
            current = self.parent(node);
        }
        false
    }

    pub fn set_order(&mut self, id: NodeId, order: i32) -> Result<(), TreeError> {
        if !self.contains(id) {
            return Err(TreeError::MissingNode);
        }
        if order == 0 {
            self.orders.remove(&id);
        } else {
            self.orders.insert(id, order);
        }
        Ok(())
    }

    pub fn ordered<'a>(&self, children: &'a [NodeId]) -> Cow<'a, [NodeId]> {
        let order = |id: &NodeId| self.orders.get(id).copied().unwrap_or_default();
        if self.orders.is_empty() || children.iter().all(|child| order(child) == 0) {
            return Cow::Borrowed(children);
        }
        let mut sorted = children.to_vec();
        sorted.sort_by_key(order);
        Cow::Owned(sorted)
    }

    pub fn children(&self, id: NodeId) -> Option<&[NodeId]> {
        self.nodes.get(&id).map(|node| node.children.as_slice())
    }

    pub fn place_child(
        &mut self,
        parent: NodeId,
        child: NodeId,
        index: usize,
    ) -> Result<(), TreeError> {
        if child == self.root {
            return Err(TreeError::CannotDetachRoot);
        }
        if !self.contains(child) {
            return Err(TreeError::MissingNode);
        }
        let parent_node = self.nodes.get(&parent).ok_or(TreeError::MissingParent)?;
        let old_parent = self.nodes[&child]
            .parent
            .expect("non-root node must have a parent");
        let mut ancestor = Some(parent);
        while let Some(id) = ancestor {
            if id == child {
                return Err(TreeError::Cycle);
            }
            ancestor = self.nodes[&id].parent;
        }
        let current_index = parent_node.children.iter().position(|id| *id == child);
        let maximum = parent_node.children.len() - usize::from(current_index.is_some());
        if index > maximum {
            return Err(TreeError::InvalidChildIndex);
        }
        if old_parent == parent && current_index == Some(index) {
            return Ok(());
        }
        self.nodes
            .get_mut(&old_parent)
            .expect("parent must exist")
            .children
            .retain(|id| *id != child);
        self.nodes
            .get_mut(&parent)
            .expect("validated parent must exist")
            .children
            .insert(index, child);
        self.nodes.get_mut(&child).expect("child must exist").parent = Some(parent);
        self.revise(old_parent);
        self.revise(parent);
        let dirty = Dirty(Dirty::LAYOUT.0 | Dirty::PAINT.0 | Dirty::SEMANTICS.0);
        self.mark_ancestors(old_parent, dirty);
        self.mark_ancestors(parent, dirty);
        Ok(())
    }

    pub fn attach(&mut self, parent: NodeId, bounds: Rect) -> Result<NodeId, TreeError> {
        let parent_node = self
            .nodes
            .get_mut(&parent)
            .ok_or(TreeError::MissingParent)?;
        let id = NodeId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("node identity exhausted");
        parent_node.children.push(id);
        self.nodes.insert(
            id,
            Node {
                bounds,
                parent: Some(parent),
                children: Vec::new(),
                dirty: Dirty(Dirty::LAYOUT.0 | Dirty::PAINT.0 | Dirty::SEMANTICS.0),
                focusable: false,
                tab_stop: true,
                visible: true,
                concealed: false,
                hit_testable: true,
                clips: false,
                revision: 0,
            },
        );
        self.revise(parent);
        self.mark_ancestors(parent, Dirty::LAYOUT);
        self.mark_ancestors(parent, Dirty::PAINT);
        self.mark_ancestors(parent, Dirty::SEMANTICS);
        Ok(id)
    }

    pub fn detach(&mut self, id: NodeId) -> Result<(), TreeError> {
        if id == self.root {
            return Err(TreeError::CannotDetachRoot);
        }
        let parent = self
            .nodes
            .get(&id)
            .ok_or(TreeError::MissingNode)?
            .parent
            .unwrap();
        self.nodes
            .get_mut(&parent)
            .unwrap()
            .children
            .retain(|child| *child != id);
        self.revise(parent);
        let mut pending = vec![id];
        while let Some(current) = pending.pop() {
            if let Some(node) = self.nodes.remove(&current) {
                self.poses.remove(&current);
                self.orders.remove(&current);
                if self.focus == Some(current) {
                    self.focus = None;
                }
                if self.pointer_capture == Some(current) {
                    self.pointer_capture = None;
                }
                pending.extend(node.children);
            }
        }
        self.mark_ancestors(parent, Dirty::LAYOUT);
        self.mark_ancestors(parent, Dirty::PAINT);
        self.mark_ancestors(parent, Dirty::SEMANTICS);
        Ok(())
    }

    pub fn bounds(&self, id: NodeId) -> Option<Rect> {
        self.nodes.get(&id).map(|node| node.bounds)
    }

    pub fn set_bounds(&mut self, id: NodeId, bounds: Rect) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        if node.bounds != bounds {
            node.bounds = bounds;
            self.mark_ancestors(id, Dirty::LAYOUT);
            self.mark_ancestors(id, Dirty::PAINT);
            self.mark_ancestors(id, Dirty::SEMANTICS);
        }
        Ok(())
    }

    pub fn set_layout_bounds(&mut self, id: NodeId, bounds: Rect) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        if node.bounds != bounds {
            node.bounds = bounds;
            self.mark_ancestors(id, Dirty(Dirty::PAINT.0 | Dirty::SEMANTICS.0));
        }
        Ok(())
    }

    pub fn translate_subtree(&mut self, id: NodeId, delta: Point) -> Result<(), TreeError> {
        if !self.contains(id) {
            return Err(TreeError::MissingNode);
        }
        if !delta.x.is_finite() || !delta.y.is_finite() {
            return Err(TreeError::InvalidGeometry);
        }
        if delta == Point::new(0.0, 0.0) {
            return Ok(());
        }
        let mut pending = vec![id];
        let mut translated = Vec::new();
        while let Some(current) = pending.pop() {
            let node = self
                .nodes
                .get(&current)
                .expect("attached descendant must exist");
            let origin = Point::new(
                node.bounds.origin.x + delta.x,
                node.bounds.origin.y + delta.y,
            );
            if !origin.x.is_finite()
                || !origin.y.is_finite()
                || !(origin.x + node.bounds.size.width).is_finite()
                || !(origin.y + node.bounds.size.height).is_finite()
            {
                return Err(TreeError::InvalidGeometry);
            }
            translated.push((current, origin));
            pending.extend(node.children.iter().copied());
        }
        let geometry = Dirty(Dirty::PAINT.0 | Dirty::SEMANTICS.0);
        for (current, origin) in translated {
            let node = self
                .nodes
                .get_mut(&current)
                .expect("attached descendant must exist");
            node.bounds.origin = origin;
            node.dirty.insert(geometry);
        }
        self.mark_ancestors(id, geometry);
        Ok(())
    }

    pub fn take_dirty(&mut self, id: NodeId) -> Result<Dirty, TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        Ok(std::mem::replace(&mut node.dirty, Dirty::NONE))
    }

    pub fn invalidate(&mut self, id: NodeId, dirty: Dirty) -> Result<(), TreeError> {
        if !self.contains(id) {
            return Err(TreeError::MissingNode);
        }
        self.mark_ancestors(id, dirty);
        Ok(())
    }

    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }

    pub fn focus_visible(&self, id: NodeId) -> bool {
        self.focus == Some(id) && self.modality == InputModality::Keyboard
    }

    pub fn input_modality(&self) -> InputModality {
        self.modality
    }

    pub fn set_input_modality(&mut self, modality: InputModality) {
        if self.modality != modality {
            self.modality = modality;
            if let Some(focus) = self.focus {
                self.mark_ancestors(focus, Dirty::PAINT);
            }
        }
    }

    pub fn focus_by_pointer(&mut self, id: NodeId) -> Result<(), TreeError> {
        self.set_focus(Some(id))?;
        self.set_input_modality(InputModality::Pointer);
        Ok(())
    }

    pub fn visible(&self, id: NodeId) -> Option<bool> {
        self.along_parents(id, |node| node.visible && !node.concealed)
    }

    pub(crate) fn laid_out(&self, id: NodeId) -> Option<bool> {
        self.along_parents(id, |node| node.visible)
    }

    fn along_parents(&self, id: NodeId, holds: impl Fn(&Node) -> bool) -> Option<bool> {
        let mut node = self.nodes.get(&id)?;
        loop {
            if !holds(node) {
                return Some(false);
            }
            match node.parent {
                Some(parent) => node = &self.nodes[&parent],
                None => return Some(true),
            }
        }
    }

    pub fn set_concealed(&mut self, id: NodeId, concealed: bool) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        if node.concealed != concealed {
            node.concealed = concealed;
            self.visibility_changed(id, !concealed);
        }
        Ok(())
    }

    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        if node.visible == visible {
            return Ok(());
        }
        node.visible = visible;
        if let Some(parent) = node.parent {
            self.revise(parent);
        }
        self.visibility_changed(id, visible);
        Ok(())
    }

    fn visibility_changed(&mut self, id: NodeId, visible: bool) {
        if !visible {
            if self
                .focus
                .is_some_and(|focused| self.is_descendant_or_self(focused, id))
            {
                self.focus = None;
            }
            if self
                .pointer_capture
                .is_some_and(|captured| self.is_descendant_or_self(captured, id))
            {
                self.pointer_capture = None;
            }
        }
        self.mark_ancestors(id, Dirty(Dirty::PAINT.0 | Dirty::SEMANTICS.0));
    }

    pub fn set_hit_testable(&mut self, id: NodeId, hit_testable: bool) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        node.hit_testable = hit_testable;
        if !hit_testable
            && self
                .pointer_capture
                .is_some_and(|captured| self.is_descendant_or_self(captured, id))
        {
            self.pointer_capture = None;
        }
        Ok(())
    }

    pub fn set_focusable(&mut self, id: NodeId, focusable: bool) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?;
        if node.focusable != focusable {
            node.focusable = focusable;
            self.mark_ancestors(id, Dirty::SEMANTICS);
            if !focusable && self.focus == Some(id) {
                self.set_focus(None)?;
            }
        }
        Ok(())
    }

    pub fn set_clips(&mut self, id: NodeId, clips: bool) -> Result<(), TreeError> {
        self.nodes.get_mut(&id).ok_or(TreeError::MissingNode)?.clips = clips;
        Ok(())
    }

    pub fn set_tab_stop(&mut self, id: NodeId, tab_stop: bool) -> Result<(), TreeError> {
        self.nodes
            .get_mut(&id)
            .ok_or(TreeError::MissingNode)?
            .tab_stop = tab_stop;
        Ok(())
    }

    pub fn focus_next(&mut self, reverse: bool) -> Option<NodeId> {
        self.focus_next_within(self.root, reverse)
    }

    pub fn focus_next_within(&mut self, scope: NodeId, reverse: bool) -> Option<NodeId> {
        if !self.contains(scope) {
            return None;
        }
        self.set_input_modality(InputModality::Keyboard);
        let mut order = Vec::new();
        let mut pending = vec![scope];
        while let Some(id) = pending.pop() {
            let node = self.nodes.get(&id).expect("attached child must exist");
            if !node.visible || node.concealed {
                continue;
            }
            if node.focusable && (node.tab_stop || self.focus == Some(id)) {
                order.push(id);
            }
            pending.extend(node.children.iter().rev().copied());
        }
        let next = if order.is_empty() {
            None
        } else if let Some(index) = self
            .focus
            .and_then(|id| order.iter().position(|candidate| *candidate == id))
        {
            Some(order[(index + if reverse { order.len() - 1 } else { 1 }) % order.len()])
        } else if reverse {
            order.last().copied()
        } else {
            order.first().copied()
        };
        self.set_focus(next).expect("focus target is attached");
        next
    }

    pub fn set_focus(&mut self, id: Option<NodeId>) -> Result<(), TreeError> {
        if id.is_some_and(|id| !self.contains(id)) {
            return Err(TreeError::MissingNode);
        }
        if id.is_some_and(|id| self.visible(id) != Some(true)) {
            return Err(TreeError::HiddenNode);
        }
        if self.focus != id {
            if let Some(old) = self.focus {
                self.mark_ancestors(old, Dirty::PAINT);
                self.mark_ancestors(old, Dirty::SEMANTICS);
            }
            self.focus = id;
            if let Some(new) = id {
                self.mark_ancestors(new, Dirty::PAINT);
                self.mark_ancestors(new, Dirty::SEMANTICS);
            }
        }
        Ok(())
    }

    pub fn pointer_capture(&self) -> Option<NodeId> {
        self.pointer_capture
    }

    pub fn set_pointer_capture(&mut self, id: Option<NodeId>) -> Result<(), TreeError> {
        if id.is_some_and(|id| !self.contains(id)) {
            return Err(TreeError::MissingNode);
        }
        if id.is_some_and(|id| self.visible(id) != Some(true)) {
            return Err(TreeError::HiddenNode);
        }
        self.pointer_capture = id;
        Ok(())
    }

    fn revise(&mut self, id: NodeId) {
        self.revisions += 1;
        if let Some(node) = self.nodes.get_mut(&id) {
            node.revision = self.revisions;
        }
    }

    pub(crate) fn children_revision(&self, id: NodeId) -> Option<u64> {
        self.nodes.get(&id).map(|node| node.revision)
    }

    pub(crate) fn own_visible(&self, id: NodeId) -> Option<bool> {
        self.nodes.get(&id).map(|node| node.visible)
    }

    fn mark_ancestors(&mut self, start: NodeId, dirty: Dirty) {
        let mut current = Some(start);
        while let Some(id) = current {
            let node = self.nodes.get_mut(&id).expect("tree parent must exist");
            node.dirty.insert(dirty);
            current = node.parent;
        }
    }

    pub fn hit_test(&self, point: Point) -> Option<NodeId> {
        self.hit_node(self.root, point, true)
    }

    pub fn dispatch_pointer(
        &mut self,
        event: PointerEvent,
        mut handler: impl FnMut(&mut Self, NodeId, EventPhase, PointerEvent) -> EventReply,
    ) {
        if let PointerEvent::Down { .. } = event {
            self.set_input_modality(InputModality::Pointer);
        }
        let Some(target) = self
            .pointer_capture
            .or_else(|| self.hit_test(event.position()))
        else {
            return;
        };
        self.dispatch_path(target, event, &mut handler);
    }

    pub fn dispatch_pointer_to(
        &mut self,
        target: NodeId,
        event: PointerEvent,
        mut handler: impl FnMut(&mut Self, NodeId, EventPhase, PointerEvent) -> EventReply,
    ) {
        if self.contains(target) {
            self.dispatch_path(target, event, &mut handler);
        }
    }

    pub fn dispatch_key(
        &mut self,
        event: KeyEvent,
        mut handler: impl FnMut(&mut Self, NodeId, EventPhase, KeyEvent) -> EventReply,
    ) {
        if let KeyEvent::Down { .. } = event {
            self.set_input_modality(InputModality::Keyboard);
        }
        if let Some(target) = self.focus {
            self.dispatch_path(target, event, &mut handler);
        }
    }

    fn dispatch_path<E: Copy>(
        &mut self,
        target: NodeId,
        event: E,
        handler: &mut impl FnMut(&mut Self, NodeId, EventPhase, E) -> EventReply,
    ) {
        let mut path = Vec::new();
        let mut current = Some(target);
        while let Some(id) = current {
            let node = self.nodes.get(&id).expect("dispatch target must exist");
            path.push(id);
            current = node.parent;
        }
        path.reverse();

        for id in path.iter().copied().take(path.len() - 1) {
            if !self.contains(target) || !self.contains(id) {
                return;
            }
            if handler(self, id, EventPhase::Capture, event) == EventReply::Stop {
                return;
            }
        }
        if !self.contains(target)
            || handler(self, target, EventPhase::Target, event) == EventReply::Stop
        {
            return;
        }
        for id in path.iter().rev().copied().skip(1) {
            if !self.contains(target) || !self.contains(id) {
                return;
            }
            if handler(self, id, EventPhase::Bubble, event) == EventReply::Stop {
                return;
            }
        }
    }

    fn hit_node(&self, id: NodeId, point: Point, reached: bool) -> Option<NodeId> {
        let node = self.nodes.get(&id)?;
        if !node.visible || node.concealed || !node.hit_testable {
            return None;
        }
        let point = self.unposed(id, point)?;
        let inside = node.bounds.contains(point) && (reached || self.poses.contains_key(&id));
        if !inside && (node.clips || self.poses.is_empty()) {
            return None;
        }
        self.ordered(&node.children)
            .iter()
            .rev()
            .find_map(|child| self.hit_node(*child, point, inside))
            .or(inside.then_some(id))
    }

    fn is_descendant_or_self(&self, node: NodeId, ancestor: NodeId) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.parent(id);
        }
        false
    }
}
