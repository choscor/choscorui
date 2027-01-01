use super::View;
use super::animate::{Tickers, Transaction, Transactions};
use super::env::{Corner, Elevation, Env, Fill};
use super::find::MarkPlace;
use super::fragment::{FragmentId, Fragments};
use super::lazy::LazyHook;
use super::present::Anchor;
use super::scope::{self, Owned};
use super::scroll::{Scroller, Watched};
use super::state::{Binding, Live, Memo, State};
use super::storage::StorageError;
use super::transition::{Effect, MotionState, Presence};
use crate::reactive::{ReactiveError, Runtime, Subscription};
use choscorui_controls::{
    ControlHost, ControlKind, ControlMessage, CustomControl, EditCommand, HostEnv,
    ShortcutModifiers, Styles, TextMeasure,
};
use choscorui_core::{
    AnnouncementPriority, Axis, CompositionEvent, Constraints, DesignTokens, Dirty, DisplayList,
    EngineError, Feedback, GestureEvent, GridPlacement, InputModality, ItemAlign, Key,
    KeyConvention, KeyEvent, LayoutDirection, LayoutEngine, LayoutKind, LayoutStyle, Length,
    Measured, NodeId, Point, PointerButton, PointerDetails, PointerEvent, RecipeSet, Rect,
    SemanticAction, SemanticChange, SemanticEntry, SemanticError, SemanticNode, SemanticRole,
    SemanticTree, Size, TextInputInfo, ThemeError, ThemeOverride, ThemeResolver, Track, Tree,
    TreeError,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum ViewError {
    Tree(TreeError),
    Layout(EngineError),
    Theme(ThemeError),
    Semantics(SemanticError),
    Reactive(ReactiveError),
    DuplicateKey(String),
    Control(String),
    NoToaster,
    Clamped(String),
    Storage(StorageError),
}

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tree(error) => write!(f, "tree update failed: {error}"),
            Self::Layout(error) => write!(f, "layout failed: {error}"),
            Self::Theme(error) => write!(f, "theme update failed: {error}"),
            Self::Semantics(error) => write!(f, "semantics update failed: {error}"),
            Self::Reactive(error) => write!(f, "state update failed: {error}"),
            Self::DuplicateKey(key) => write!(f, "duplicate key {key} in a list"),
            Self::Control(reason) => write!(f, "control build failed: {reason}"),
            Self::NoToaster => write!(f, "a toast has no toaster above it"),
            Self::Clamped(reason) => write!(f, "invalid view option clamped: {reason}"),
            Self::Storage(error) => write!(f, "storage: {error}"),
        }
    }
}

impl std::error::Error for ViewError {}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct ScopeId(u64);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct ReactionId(u64);

type ReactionFn = Rc<dyn Fn(&mut Inner)>;

struct Reaction {
    scope: ScopeId,
    run: ReactionFn,
    subscription: Option<Subscription>,
}

type Cleanup = Box<dyn FnOnce(&mut Inner)>;

struct ScopeData {
    parent: Option<ScopeId>,
    owned: Rc<RefCell<Owned>>,
    reactions: Vec<ReactionId>,
    children: Vec<ScopeId>,
    cleanups: Vec<Cleanup>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Layer {
    Background(Fill),
    Border(Fill, f64),
    Shadow(Elevation),
    Ring(Fill, f64),
    Gradient(super::effects::Gradient),
    Blur(f64),
}

#[derive(Clone, Debug)]
pub(crate) struct Decor {
    pub layers: Vec<Layer>,
    pub radius: Option<Corner>,
    pub corners: Option<choscorui_controls::Corners>,
    pub opacity: f64,
    pub clip: bool,
    pub shape: Option<super::effects::Shape>,
}

impl Default for Decor {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            radius: None,
            corners: None,
            opacity: 1.0,
            clip: false,
            shape: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Access {
    pub label: Option<String>,
    pub hint: Option<String>,
    pub value: Option<String>,
    pub hidden: bool,
    pub tooltip: Option<String>,
    pub field: Option<String>,
    pub invalid: bool,
    pub relations: Vec<choscorui_core::SemanticRelation>,
    pub role: Option<SemanticRole>,
    pub busy: bool,
    pub named_by_text: bool,
    pub combined: bool,
}

impl Access {
    fn is_set(&self) -> bool {
        self.label.is_some()
            || self.hint.is_some()
            || self.value.is_some()
            || self.hidden
            || self.tooltip.is_some()
            || self.field.is_some()
            || self.invalid
            || !self.relations.is_empty()
            || self.role.is_some()
            || self.busy
            || self.combined
    }
}

impl NodeData {
    fn is_described(&self) -> bool {
        self.access.is_set() || self.show_menu.is_some() || !self.actions.is_empty()
    }
}

const MESSAGE_ROUNDS: usize = 4;

pub(crate) type Handler = Rc<dyn Fn(&ControlMessage)>;

#[derive(Default)]
pub(crate) struct NodeData {
    pub decor: Decor,
    pub access: Access,
    pub handlers: Vec<Handler>,
    pub control: bool,
    pub theme: ThemeOverride,
    pub themed: bool,
    pub instance: Option<RecipeSet>,
    pub text: bool,
    pub kind: Option<ControlKind>,
    pub child_align: Option<(ItemAlign, ItemAlign)>,
    pub grid_columns: Option<usize>,
    pub scroll_id: Option<u64>,
    pub internal: Option<InternalHandler>,
    pub aspect: Option<f64>,
    pub focus_binding: Option<Binding<bool>>,
    pub focus_within: Vec<State<bool>>,
    pub placed: bool,
    pub flex: Flex,
    pub focus_frame: bool,
    pub silent: bool,
    pub tip: Option<Rc<RefCell<String>>>,
    pub bubble: Option<NodeId>,
    pub describes: Option<(NodeId, NodeId)>,
    pub show_menu: Option<MenuOpener>,
    pub actions: Vec<(String, Rc<dyn Fn()>)>,
    pub card: Option<Rc<super::hover_card::Card>>,
    pub motion: Option<Rc<super::motion::Motion>>,
    pub effects: Vec<Rc<Cell<Effect>>>,
    pub presence: Option<Rc<Presence>>,
    pub content: Option<NodeId>,
    pub page: super::printing::PageRule,
    pub span: Option<(usize, usize)>,
    pub edits: Vec<(EditCommand, Rc<dyn Fn() -> bool>)>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Flex {
    pub wide: bool,
    pub tall: bool,
}

impl Flex {
    pub const BOTH: Self = Self {
        wide: true,
        tall: true,
    };

    fn any(self) -> bool {
        self.wide || self.tall
    }
}

pub(crate) type MenuOpener = Rc<dyn Fn(&Inner)>;

pub(crate) type MenuPress = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub(crate) type InternalHandler = Rc<dyn Fn(&mut Inner, &ControlMessage)>;

pub(crate) struct ShortcutEntry {
    pub node: NodeId,
    pub key: Key,
    pub modifiers: ShortcutModifiers,
    pub action: Rc<dyn Fn()>,
}

pub(crate) struct PressEntry {
    pub node: NodeId,
    pub action: Rc<dyn Fn(Point)>,
}

pub(crate) struct Inner {
    pub tree: Tree,
    pub engine: LayoutEngine,
    pub controls: ControlHost,
    pub themes: ThemeResolver,
    pub styles: Styles,
    pub runtime: Runtime,
    pub text: Rc<dyn TextMeasure>,
    pub nodes: HashMap<NodeId, NodeData>,
    pub fragments: Fragments,
    scopes: HashMap<ScopeId, ScopeData>,
    reactions: HashMap<ReactionId, Reaction>,
    queue: Rc<RefCell<Vec<ReactionId>>>,
    pub(super) waker: Option<Rc<dyn Fn()>>,
    pub transaction: Option<Transaction>,
    transactions: Transactions,
    pub tickers: Tickers,
    pub motion: MotionState,
    next_scope: u64,
    next_reaction: u64,
    next_recipe: u32,
    pub semantics: SemanticTree,
    semantic_dirty: BTreeSet<NodeId>,
    semantic_all: bool,
    touched: HashSet<NodeId>,
    pub needs_layout: bool,
    pub needs_paint: bool,
    pub direction: LayoutDirection,
    pub time: f64,
    pub shortcuts: Vec<ShortcutEntry>,
    pub key_presses: Vec<ShortcutEntry>,
    pub presses: Vec<PressEntry>,
    pub gestures: super::gesture::Gestures,
    errors: Vec<ViewError>,
    arrange: BTreeSet<NodeId>,
    pub scrolls: BTreeMap<NodeId, Rc<Scroller>>,
    flex_held: Option<NodeId>,
    pub watched: BTreeMap<NodeId, Watched>,
    pub aspects: BTreeSet<NodeId>,
    focus: Option<NodeId>,
    pub focus_path: Vec<NodeId>,
    pub(super) reveal: Option<(NodeId, Option<MarkPlace>)>,
    pub anchors: HashMap<NodeId, Anchor>,
    pub lazies: BTreeMap<NodeId, LazyHook>,
    pub inspector: super::inspector::Inspector,
    pub sizes: BTreeMap<NodeId, Vec<super::adapt::SizeWatch>>,
    pub natives: BTreeMap<NodeId, choscorui_core::NativeContent>,
    pub covers: BTreeMap<NodeId, super::native::Cover>,
    pub tooltips: Rc<RefCell<super::tooltip::Tooltips>>,
    tooltip_node: Option<NodeId>,
    pub menu_press: MenuPress,
}

const INSTANCE_SETS: u32 = 1 << 24;

const LAYOUT_PASSES: usize = 4;

const MAX_ROUNDS: usize = 1_000;

fn place_cells(spans: &[(usize, usize)], columns: usize) -> Vec<GridPlacement> {
    let mut taken: HashSet<(usize, usize)> = HashSet::new();
    let mut next = 0;
    spans
        .iter()
        .map(|(wide, tall)| {
            let wide = (*wide).min(columns);
            loop {
                let (row, column) = (next / columns, next % columns);
                next += 1;
                let cells =
                    || (row..row + tall).flat_map(|r| (column..column + wide).map(move |c| (r, c)));
                if column + wide <= columns && !cells().any(|cell| taken.contains(&cell)) {
                    if (*tall, wide) != (1, 1) {
                        taken.extend(cells());
                        next = row * columns + column + wide;
                    }
                    return GridPlacement {
                        row_span: *tall,
                        column_span: wide,
                        ..GridPlacement::cell(row, column)
                    };
                }
            }
        })
        .collect()
}

impl Inner {
    pub(crate) fn report(&mut self, error: ViewError) {
        self.errors.push(error);
    }

    pub(crate) fn touch(&mut self, node: NodeId, dirty: Dirty) {
        if !self.tree.contains(node) {
            return;
        }
        self.touched.insert(node);
        let _ = self.tree.invalidate(node, dirty);
        if dirty.contains(Dirty::LAYOUT) {
            self.engine.invalidate(&self.tree, node);
            self.needs_layout = true;
        }
        if dirty.contains(Dirty::SEMANTICS) {
            self.semantic_dirty.insert(node);
        }
        self.needs_paint = true;
    }

    pub(crate) fn children_changed(&mut self, parent: NodeId) {
        self.arrange.insert(parent);
        self.needs_layout = true;
    }

    fn arrange_children(&mut self) {
        for parent in std::mem::take(&mut self.arrange) {
            let Some(data) = self.nodes.get(&parent) else {
                continue;
            };
            let (align, columns) = (data.child_align, data.grid_columns);
            if align.is_none() && columns.is_none() {
                continue;
            }
            let children = self.tree.children(parent).map(<[NodeId]>::to_vec);
            let children = children.unwrap_or_default();
            if let Some((vertical, horizontal)) = align {
                for child in &children {
                    let placed = self.nodes.get(child).is_some_and(|data| data.placed);
                    let mut style = self.engine.style(*child).cloned().unwrap_or_default();
                    if placed || (style.align_self.is_none() && style.justify_self.is_none()) {
                        style.align_self = Some(vertical);
                        style.justify_self = Some(horizontal);
                        self.set_style(*child, style);
                        self.data(*child).placed = true;
                        self.apply_flex(*child);
                    }
                }
            }
            if let Some(columns) = columns {
                let spans: Vec<(usize, usize)> = children
                    .iter()
                    .map(|child| self.nodes.get(child).and_then(|data| data.span))
                    .map(|span| span.unwrap_or((1, 1)))
                    .collect();
                let cells = place_cells(&spans, columns.max(1));
                let rows = cells.iter().map(|cell| cell.row + cell.row_span).max();
                let rows = rows.unwrap_or_default();
                let mut style = self.engine.style(parent).cloned().unwrap_or_default();
                if let LayoutKind::Grid { rows: tracks, .. } = &mut style.kind {
                    *tracks = vec![Track::Auto; rows];
                }
                self.set_style(parent, style);
                for (cell, child) in cells.into_iter().zip(&children) {
                    let mut style = self.engine.style(*child).cloned().unwrap_or_default();
                    style.grid = cell;
                    self.set_style(*child, style);
                }
            }
        }
    }

    pub(crate) fn set_style(&mut self, node: NodeId, style: LayoutStyle) {
        if self.engine.style(node) == Some(&style) {
            return;
        }
        if let Err(error) = self.engine.set_style(&self.tree, node, style) {
            self.report(ViewError::Layout(error));
        }
        self.engine.invalidate(&self.tree, node);
        self.needs_layout = true;
    }

    fn after_layout(&mut self) -> bool {
        let mut again = false;
        for node in self.aspects.clone() {
            let Some(ratio) = self.nodes.get(&node).and_then(|data| data.aspect) else {
                continue;
            };
            let width = self
                .tree
                .bounds(node)
                .map_or(0.0, |bounds| bounds.size.width);
            let height = Length::Points((width / ratio).round());
            let mut style = self.engine.style(node).cloned().unwrap_or_default();
            if style.height != height {
                style.height = height;
                self.set_style(node, style);
                again = true;
            }
        }
        for (layer, anchor) in self.anchors.clone() {
            again |= super::present::place_anchored(self, layer, &anchor);
        }
        if let Some((node, mark)) = self.reveal.take() {
            let mark = mark.and_then(|mark| mark());
            again |= self.reveal_node(node, mark);
        }
        again |= self.settle_scrolls();
        let hooks: Vec<LazyHook> = self.lazies.values().cloned().collect();
        for hook in hooks {
            again |= (hook.update)(self);
        }
        again
    }

    fn sync_focus(&mut self) {
        let focus = self.tree.focus();
        if focus == self.focus {
            return;
        }
        let old = std::mem::replace(&mut self.focus, focus);
        for (node, value) in [(old, false), (focus, true)] {
            if let Some(binding) = node
                .and_then(|node| self.nodes.get(&node))
                .and_then(|data| data.focus_binding)
                && binding.try_get().is_ok_and(|current| current != value)
            {
                binding.set(value);
            }
        }
        self.follow_focus_within(focus);
        super::tooltip::follow_focus(self, old, focus);
        super::hover_card::follow_focus(self, old, focus);
        if focus.is_some() {
            self.reveal = focus.map(|focus| (focus, None));
            self.needs_layout = true;
        }
    }

    fn sync_control_dirt(&mut self) {
        let root = self.tree.root();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            let dirty = self.tree.take_dirty(node).unwrap_or(Dirty::NONE);
            if dirty == Dirty::NONE {
                continue;
            }
            if dirty.contains(Dirty::LAYOUT) {
                self.needs_layout = true;
                if self.controls.contains(node) {
                    self.engine.invalidate(&self.tree, node);
                }
            }
            if dirty.contains(Dirty::SEMANTICS) && self.nodes.contains_key(&node) {
                self.semantic_dirty.insert(node);
            }
            self.needs_paint = true;
            if let Some(children) = self.tree.children(node) {
                stack.extend_from_slice(children);
            }
        }
    }

    pub(crate) fn data(&mut self, node: NodeId) -> &mut NodeData {
        self.nodes.entry(node).or_default()
    }

    pub(crate) fn make_flexible(&mut self, node: NodeId, flex: Flex) {
        let root = self.tree.root();
        let mut next = Some((node, flex));
        while let Some((node, flex)) = next
            && node != root
        {
            let have = self.data(node).flex;
            let added = Flex {
                wide: flex.wide && !have.wide,
                tall: flex.tall && !have.tall,
            };
            if !added.any() {
                return;
            }
            self.data(node).flex = Flex {
                wide: have.wide || added.wide,
                tall: have.tall || added.tall,
            };
            self.apply_flex(node);
            next = self.parent_flex(node, added);
        }
    }

    pub(crate) fn hold_flex(&mut self, below: Option<NodeId>) -> Option<NodeId> {
        std::mem::replace(&mut self.flex_held, below)
    }

    pub(crate) fn spread_flex(&mut self, node: NodeId) {
        let flex = self.data(node).flex;
        if let Some((parent, flex)) = self.parent_flex(node, flex) {
            self.make_flexible(parent, flex);
        }
    }

    fn parent_flex(&self, node: NodeId, flex: Flex) -> Option<(NodeId, Flex)> {
        let parent = self
            .tree
            .parent(node)
            .filter(|parent| self.flex_held != Some(*parent))?;
        let style = self.engine.style(parent).cloned().unwrap_or_default();
        let passes = matches!(style.kind, LayoutKind::Stack { .. } | LayoutKind::Overlay);
        passes.then_some((
            parent,
            Flex {
                wide: flex.wide && style.width == Length::Auto,
                tall: flex.tall && style.height == Length::Auto,
            },
        ))
    }

    pub(crate) fn apply_flex(&mut self, node: NodeId) {
        let flex = self
            .nodes
            .get(&node)
            .map(|data| data.flex)
            .unwrap_or_default();
        if !flex.any() {
            return;
        }
        let Some(parent) = self.tree.parent(node) else {
            return;
        };
        let kind = self.engine.style(parent).map(|style| style.kind.clone());
        let mut style = self.engine.style(node).cloned().unwrap_or_default();
        match kind {
            Some(LayoutKind::Stack { axis, .. }) => {
                let (along, across) = match axis {
                    Axis::Horizontal => (flex.wide, flex.tall),
                    Axis::Vertical => (flex.tall, flex.wide),
                };
                if along {
                    style.grow = style.grow.max(1.0);
                }
                if across {
                    style.align_self = Some(ItemAlign::Stretch);
                }
            }
            Some(LayoutKind::Overlay) => {
                let (vertical, horizontal) = self
                    .nodes
                    .get(&parent)
                    .and_then(|data| data.child_align)
                    .unwrap_or((ItemAlign::Center, ItemAlign::Center));
                let vertical = style.align_self.unwrap_or(vertical);
                let horizontal = style.justify_self.unwrap_or(horizontal);
                style.align_self = Some(if flex.tall {
                    ItemAlign::Stretch
                } else {
                    vertical
                });
                style.justify_self = Some(if flex.wide {
                    ItemAlign::Stretch
                } else {
                    horizontal
                });
            }
            _ => return,
        }
        self.set_style(node, style);
    }

    pub(crate) fn new_recipe_set(&mut self) -> RecipeSet {
        let set = RecipeSet(INSTANCE_SETS + self.next_recipe);
        self.next_recipe += 1;
        set
    }

    pub(crate) fn sync_theme(&mut self, node: NodeId) {
        let Some(data) = self.nodes.get(&node) else {
            return;
        };
        let mut overrides = data.theme;
        if let Some(set) = data.instance {
            overrides.recipes = Some(set);
        }
        let result = if data.themed || data.instance.is_some() {
            self.themes.set_scope(&mut self.tree, node, overrides)
        } else {
            self.themes.remove_scope(&mut self.tree, node)
        };
        match result {
            Ok(change) => {
                if change == choscorui_core::ThemeInvalidation::Layout {
                    self.engine.invalidate_all();
                    self.needs_layout = true;
                }
                self.touched.insert(node);
                self.needs_paint = true;
            }
            Err(error) => self.report(ViewError::Theme(error)),
        }
    }

    fn new_scope(&mut self, parent: Option<ScopeId>) -> ScopeId {
        let id = ScopeId(self.next_scope);
        self.next_scope += 1;
        self.scopes.insert(
            id,
            ScopeData {
                parent,
                owned: Rc::default(),
                reactions: Vec::new(),
                children: Vec::new(),
                cleanups: Vec::new(),
            },
        );
        if let Some(parent) = parent.and_then(|parent| self.scopes.get_mut(&parent)) {
            parent.children.push(id);
        }
        id
    }

    pub(crate) fn child_scope(&mut self, parent: ScopeId) -> ScopeId {
        self.new_scope(Some(parent))
    }

    pub(crate) fn owned(&self, scope: ScopeId) -> Rc<RefCell<Owned>> {
        self.scopes
            .get(&scope)
            .map(|scope| scope.owned.clone())
            .unwrap_or_default()
    }

    pub(crate) fn on_dispose(&mut self, scope: ScopeId, cleanup: Cleanup) {
        if let Some(scope) = self.scopes.get_mut(&scope) {
            scope.cleanups.push(cleanup);
        }
    }

    pub(crate) fn dispose_scope(&mut self, id: ScopeId) {
        let Some(mut data) = self.scopes.remove(&id) else {
            return;
        };
        for child in std::mem::take(&mut data.children) {
            self.dispose_scope(child);
        }
        for reaction in data.reactions {
            if let Some(reaction) = self.reactions.remove(&reaction)
                && let Some(subscription) = reaction.subscription
            {
                self.runtime.unsubscribe(subscription);
            }
        }
        for cleanup in data.cleanups {
            cleanup(self);
        }
        data.owned.borrow_mut().dispose();
        if let Some(parent) = data.parent.and_then(|parent| self.scopes.get_mut(&parent)) {
            parent.children.retain(|child| *child != id);
        }
    }

    pub(crate) fn react(&mut self, scope: ScopeId, run: impl Fn(&mut Inner) + 'static) {
        let id = ReactionId(self.next_reaction);
        self.next_reaction += 1;
        self.reactions.insert(
            id,
            Reaction {
                scope,
                run: Rc::new(run),
                subscription: None,
            },
        );
        if let Some(scope) = self.scopes.get_mut(&scope) {
            scope.reactions.push(id);
        }
        self.run_reaction(id);
    }

    fn run_reaction(&mut self, id: ReactionId) {
        let Some(reaction) = self.reactions.get(&id) else {
            return;
        };
        let run = reaction.run.clone();
        let owned = self.owned(reaction.scope);
        let runtime = self.runtime.clone();
        let ((), reads) = runtime.track(|| {
            let _owner = scope::enter(owned);
            run(self)
        });
        let queue = self.queue.clone();
        let waker = self.waker.clone();
        let transactions = self.transactions.clone();
        if let Some(reaction) = self.reactions.get_mut(&id) {
            if let Some(old) = reaction.subscription.take() {
                runtime.unsubscribe(old);
            }
            if !reads.is_empty() {
                reaction.subscription = Some(runtime.observe(&reads, move || {
                    queue.borrow_mut().push(id);
                    transactions.note(id);
                    if let Some(waker) = &waker {
                        waker();
                    }
                }));
            }
        }
    }

    pub(crate) fn remove_nodes(&mut self, nodes: &[NodeId]) {
        let mut removed = Vec::new();
        for node in nodes {
            if !self.tree.contains(*node) {
                continue;
            }
            let mut stack = vec![*node];
            while let Some(current) = stack.pop() {
                removed.push(current);
                self.forget_motion(current);
                if let Some(children) = self.tree.children(current) {
                    stack.extend_from_slice(children);
                }
            }
            if let Some(parent) = self.tree.parent(*node) {
                self.touch(parent, Dirty::LAYOUT);
                self.children_changed(parent);
                self.semantic_all = true;
            }
            if let Err(error) = self.tree.detach(*node) {
                self.report(ViewError::Tree(error));
            }
        }
        for node in &removed {
            if let Some(set) = self.nodes.remove(node).and_then(|data| data.instance) {
                self.styles.remove_set(set);
            }
            self.touched.remove(node);
            self.semantic_dirty.remove(node);
            self.scrolls.remove(node);
            self.watched.remove(node);
            self.aspects.remove(node);
            self.arrange.remove(node);
            self.anchors.remove(node);
            self.lazies.remove(node);
            self.sizes.remove(node);
            self.natives.remove(node);
            self.covers.remove(node);
        }
        let tree = &self.tree;
        self.anchors
            .retain(|layer, anchor| tree.contains(*layer) && anchor.exists(tree));
        if self.focus.is_some_and(|focus| !self.tree.contains(focus)) {
            self.focus = None;
            self.follow_focus_within(None);
        }
        self.shortcuts
            .retain(|entry| self.tree.contains(entry.node));
        self.key_presses
            .retain(|entry| self.tree.contains(entry.node));
        self.presses.retain(|entry| self.tree.contains(entry.node));
        self.gestures.prune(&self.tree);
        self.controls.prune(&self.tree);
        self.engine.prune(&self.tree);
        self.themes.prune(&self.tree);
        self.fragments.prune(&self.tree);
        self.needs_layout = true;
        self.needs_paint = true;
    }
}

pub struct Cx<'a> {
    pub(crate) inner: &'a mut Inner,
    pub(crate) parent: NodeId,
    pub(crate) fragment: FragmentId,
    pub(crate) scope: ScopeId,
    pub(crate) env: Env,
}

impl Cx<'_> {
    pub fn state<T: Clone + PartialEq + 'static>(&mut self, initial: T) -> State<T> {
        let property = self.inner.runtime.property(initial);
        let id = property.identity();
        let state = State::new(property);
        self.inner.owned(self.scope).borrow_mut().add_property(
            &self.inner.runtime,
            id,
            state.slot(),
        );
        state
    }

    pub fn memo<T: Clone + PartialEq + 'static>(
        &mut self,
        compute: impl Fn() -> T + 'static,
    ) -> Memo<T> {
        let property = self.inner.runtime.computed(compute);
        let id = property.identity();
        let memo = Memo::new(property);
        self.inner.owned(self.scope).borrow_mut().add_property(
            &self.inner.runtime,
            id,
            memo.slot(),
        );
        memo
    }

    pub fn effect(&mut self, effect: impl Fn() + 'static) {
        let subscription = self.inner.runtime.effect(effect);
        self.inner
            .owned(self.scope)
            .borrow_mut()
            .add_effect(&self.inner.runtime, subscription);
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    pub fn runtime(&self) -> &Runtime {
        &self.inner.runtime
    }

    pub(crate) fn within(&mut self, node: NodeId, env: Env) -> Cx<'_> {
        let fragment = self.inner.fragments.root_of(node);
        Cx {
            inner: &mut *self.inner,
            parent: node,
            fragment,
            scope: self.scope,
            env,
        }
    }

    fn place(&mut self, node: NodeId) {
        let index = self
            .inner
            .fragments
            .append_index(&self.inner.tree, self.fragment);
        if self
            .inner
            .tree
            .children(self.parent)
            .and_then(|c| c.get(index))
            != Some(&node)
            && let Err(error) = self.inner.tree.place_child(self.parent, node, index)
        {
            self.inner.report(ViewError::Tree(error));
        }
        self.inner.fragments.push_node(self.fragment, node);
        self.inner.nodes.entry(node).or_default();
        self.inner.children_changed(self.parent);
        self.inner.touch(node, Dirty::LAYOUT);
        self.inner.semantic_all = true;
    }

    pub(crate) fn node(&mut self, style: LayoutStyle) -> NodeId {
        let node = match self.inner.tree.attach(self.parent, Rect::default()) {
            Ok(node) => node,
            Err(error) => {
                self.inner.report(ViewError::Tree(error));
                return self.parent;
            }
        };
        self.place(node);
        if let Err(error) = self.inner.engine.set_style(&self.inner.tree, node, style) {
            self.inner.report(ViewError::Layout(error));
        }
        node
    }

    pub(crate) fn control(&mut self, control: Box<dyn CustomControl>) -> NodeId {
        let node = match self
            .inner
            .controls
            .mount(&mut self.inner.tree, self.parent, control)
        {
            Ok(node) => node,
            Err(error) => {
                self.inner.report(ViewError::Tree(error));
                return self.parent;
            }
        };
        self.place(node);
        self.inner.data(node).control = true;
        node
    }

    pub(crate) fn bind<T: Clone + 'static>(
        &mut self,
        live: Live<T>,
        apply: impl Fn(&mut Inner, T) + 'static,
    ) {
        match live {
            Live::Value(value) => apply(self.inner, value),
            Live::Computed(compute) => {
                self.inner
                    .react(self.scope, move |inner| apply(inner, compute()));
            }
        }
    }

    pub(crate) fn react(&mut self, run: impl Fn(&mut Inner) + 'static) {
        self.inner.react(self.scope, run);
    }

    pub(crate) fn mount<V: View>(&mut self, view: V) {
        Runtime::untracked(|| view.mount(self));
    }
}

pub struct ViewHost {
    pub(crate) inner: Inner,
    root_scope: Option<ScopeId>,
    env: Env,
    modifiers: ShortcutModifiers,
}

impl Drop for ViewHost {
    fn drop(&mut self) {
        if let Some(scope) = self.root_scope.take() {
            self.inner.dispose_scope(scope);
        }
    }
}

impl ViewHost {
    pub fn new(
        size: Size,
        tokens: DesignTokens,
        env: Env,
        runtime: Runtime,
        text: Rc<dyn TextMeasure>,
    ) -> Self {
        let bounds = Rect::new(Point::new(0.0, 0.0), size);
        let tree = Tree::new(bounds);
        let inner = Inner {
            tree,
            engine: LayoutEngine::new(),
            controls: ControlHost::new(),
            themes: ThemeResolver::new(tokens),
            styles: Styles::new(),
            runtime,
            text,
            nodes: HashMap::new(),
            fragments: Fragments::default(),
            scopes: HashMap::new(),
            reactions: HashMap::new(),
            queue: Rc::default(),
            waker: None,
            transaction: None,
            transactions: Transactions::default(),
            tickers: Tickers::default(),
            motion: MotionState::default(),
            next_scope: 0,
            next_reaction: 0,
            next_recipe: 0,
            semantics: SemanticTree::new(),
            semantic_dirty: BTreeSet::new(),
            semantic_all: true,
            touched: HashSet::new(),
            needs_layout: true,
            needs_paint: true,
            direction: LayoutDirection::Ltr,
            time: 0.0,
            shortcuts: Vec::new(),
            key_presses: Vec::new(),
            presses: Vec::new(),
            gestures: super::gesture::Gestures::default(),
            errors: Vec::new(),
            arrange: BTreeSet::new(),
            scrolls: BTreeMap::new(),
            flex_held: None,
            watched: BTreeMap::new(),
            aspects: BTreeSet::new(),
            focus: None,
            focus_path: Vec::new(),
            reveal: None,
            anchors: HashMap::new(),
            lazies: BTreeMap::new(),
            inspector: super::inspector::Inspector::default(),
            sizes: BTreeMap::new(),
            natives: BTreeMap::new(),
            covers: BTreeMap::new(),
            tooltips: Rc::default(),
            tooltip_node: None,
            menu_press: Rc::default(),
        };
        let mut inner = inner;
        inner.controls.set_services(env.services().clone());
        let mut host = Self {
            inner,
            root_scope: None,
            env,
            modifiers: ShortcutModifiers::default(),
        };
        let root = host.inner.tree.root();
        let style = LayoutStyle {
            kind: choscorui_core::LayoutKind::Overlay,
            ..LayoutStyle::default()
        };
        if let Err(error) = host.inner.engine.set_style(&host.inner.tree, root, style) {
            host.inner.report(ViewError::Layout(error));
        }
        host.inner.data(root).child_align = Some((ItemAlign::Center, ItemAlign::Center));
        host
    }

    pub fn set_waker(&mut self, waker: impl Fn() + 'static) {
        self.inner.waker = Some(Rc::new(waker));
    }

    pub fn set_key_convention(&mut self, key_convention: KeyConvention) {
        self.inner
            .controls
            .set_key_convention(&mut self.inner.tree, key_convention);
        self.inner.needs_layout = true;
        self.inner.needs_paint = true;
        self.inner.semantic_all = true;
    }

    pub fn key_convention(&self) -> KeyConvention {
        self.inner.controls.key_convention()
    }

    pub fn set_feedback(&mut self, feedback: Rc<dyn Feedback>) {
        self.inner.controls.set_feedback(feedback);
    }

    pub fn take_announcements(&mut self) -> Vec<(String, AnnouncementPriority)> {
        let mut all = self.inner.controls.take_announcements();
        all.extend(self.env.announcer().take());
        all
    }

    pub fn mount(&mut self, view: impl View) {
        self.inner.motion.live = false;
        if let Some(scope) = self.root_scope.take() {
            self.inner.dispose_scope(scope);
            let root = self.inner.tree.root();
            let fragment = self.inner.fragments.root_of(root);
            let nodes = self.inner.fragments.clear(fragment);
            self.inner.remove_nodes(&nodes);
        }
        let scope = self.inner.new_scope(None);
        self.root_scope = Some(scope);
        let env = self.env.clone();
        let root = self.inner.tree.root();
        let direction_env = env.clone();
        self.inner.react(scope, move |inner| {
            let direction = direction_env.direction();
            if direction != inner.direction {
                inner.direction = direction;
                inner.engine.invalidate_all();
                inner.needs_layout = true;
                inner.needs_paint = true;
                inner.semantic_all = true;
            }
            let root = inner.tree.root();
            let mut style = inner.engine.style(root).cloned().unwrap_or_default();
            style.direction = Some(direction);
            let _ = inner.engine.set_style(&inner.tree, root, style);
        });
        let strings_env = env.clone();
        self.inner.react(scope, move |inner| {
            let strings = Rc::new(strings_env.localizer());
            inner.controls.set_strings(&mut inner.tree, strings);
            inner.needs_paint = true;
            inner.semantic_all = true;
        });
        let fragment = self.inner.fragments.root_of(root);
        let owned = self.inner.owned(scope);
        let _owner = scope::enter(owned);
        let mut cx = Cx {
            inner: &mut self.inner,
            parent: root,
            fragment,
            scope,
            env,
        };
        cx.mount(view);
        drop(_owner);
        self.flush();
        self.inner.motion.live = true;
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    pub fn flush(&mut self) -> bool {
        let mut ran = false;
        for _ in 0..MAX_ROUNDS {
            self.inner.sync_focus();
            let mut due = std::mem::take(&mut *self.inner.queue.borrow_mut());
            if due.is_empty() {
                break;
            }
            due.sort_unstable();
            due.dedup();
            for id in due {
                self.inner.transaction = self.inner.transactions.take(id);
                self.inner.run_reaction(id);
                self.inner.transaction = None;
            }
            ran = true;
        }
        if !self.inner.queue.borrow().is_empty() {
            self.inner.queue.borrow_mut().clear();
            self.inner.report(ViewError::Reactive(ReactiveError::Cycle));
        }
        for error in self.inner.runtime.take_errors() {
            self.inner.report(ViewError::Reactive(error));
        }
        for error in super::state::take_handle_errors() {
            self.inner.report(ViewError::Reactive(error));
        }
        ran
    }

    pub fn take_dirty_count(&mut self) -> usize {
        std::mem::take(&mut self.inner.touched).len()
    }

    pub fn take_errors(&mut self) -> Vec<ViewError> {
        std::mem::take(&mut self.inner.errors)
    }

    pub fn tree(&self) -> &Tree {
        &self.inner.tree
    }

    pub fn size(&self) -> Size {
        self.inner
            .tree
            .bounds(self.inner.tree.root())
            .map_or(Size::ZERO, |bounds| bounds.size)
    }

    pub fn controls(&self) -> &ControlHost {
        &self.inner.controls
    }

    pub fn layout_engine(&self) -> &LayoutEngine {
        &self.inner.engine
    }

    pub fn themes(&self) -> &ThemeResolver {
        &self.inner.themes
    }

    pub fn set_tokens(&mut self, tokens: DesignTokens) {
        match self
            .inner
            .themes
            .set_application(&mut self.inner.tree, tokens)
        {
            Ok(change) => {
                if change == choscorui_core::ThemeInvalidation::Layout {
                    self.inner.engine.invalidate_all();
                    self.inner.needs_layout = true;
                }
                self.inner.needs_paint = true;
            }
            Err(error) => self.inner.report(ViewError::Theme(error)),
        }
    }

    pub fn set_accessibility(&mut self, preferences: choscorui_core::AccessibilityPreferences) {
        match self
            .inner
            .themes
            .set_accessibility_preferences(&mut self.inner.tree, preferences)
        {
            Ok(_) => {
                self.inner.engine.invalidate_all();
                self.inner.needs_layout = true;
                self.inner.needs_paint = true;
            }
            Err(error) => self.inner.report(ViewError::Theme(error)),
        }
    }

    pub fn styles(&self) -> &Styles {
        &self.inner.styles
    }

    pub fn styles_mut(&mut self) -> &mut Styles {
        self.inner.needs_paint = true;
        &mut self.inner.styles
    }

    pub fn restyle(&mut self) {
        self.inner.styles.clear_cache();
        self.inner.engine.invalidate_all();
        self.inner.needs_layout = true;
        self.inner.needs_paint = true;
    }

    pub fn tokens(&self, node: NodeId) -> DesignTokens {
        self.inner
            .themes
            .resolve(&self.inner.tree, node)
            .unwrap_or_else(|_| self.inner.themes.application())
    }

    pub fn resize(&mut self, size: Size) {
        let root = self.inner.tree.root();
        let bounds = Rect::new(Point::new(0.0, 0.0), size);
        if self.inner.tree.bounds(root) == Some(bounds) {
            return;
        }
        if let Err(error) = self.inner.tree.set_bounds(root, bounds) {
            self.inner.report(ViewError::Tree(error));
        }
        self.inner.engine.invalidate(&self.inner.tree, root);
        self.inner.needs_layout = true;
        self.inner.needs_paint = true;
    }

    pub fn layout(&mut self) {
        if !self.inner.needs_layout {
            return;
        }
        self.settle_layout();
        for _ in 0..LAYOUT_PASSES {
            let told = self.inner.tell_sizes() | self.inner.tell_scrolls();
            if !told {
                break;
            }
            self.flush();
            if !self.inner.needs_layout {
                break;
            }
            self.settle_layout();
        }
    }

    fn settle_layout(&mut self) {
        for _ in 0..LAYOUT_PASSES {
            self.layout_pass();
            let inner = &mut self.inner;
            inner
                .semantic_dirty
                .extend(inner.engine.placed().iter().copied());
            if !self.inner.after_layout() {
                break;
            }
        }
        self.inner.glide();
        self.inner.needs_layout = false;
        self.inner.needs_paint = true;
    }

    fn layout_pass(&mut self) {
        self.inner.needs_layout = false;
        self.inner.arrange_children();
        let inner = &mut self.inner;
        let root = inner.tree.root();
        let bounds = inner.tree.bounds(root).unwrap_or_default();
        let env = HostEnv::new(&inner.themes, &inner.styles, &*inner.text)
            .direction(inner.direction)
            .time(inner.time);
        let mut leaves = |_: NodeId, constraints: Constraints, _| Measured {
            size: constraints.min,
            baseline: None,
        };
        if let Err(error) = inner.controls.layout(
            &mut inner.engine,
            &mut inner.tree,
            root,
            bounds,
            &env,
            &mut leaves,
        ) {
            inner.errors.push(ViewError::Layout(error));
        }
    }

    pub fn paint(&mut self) -> DisplayList {
        let mut list = DisplayList::new();
        self.paint_into(&mut list);
        list
    }

    pub fn paint_into(&mut self, list: &mut DisplayList) {
        self.layout();
        self.inner.needs_paint = false;
        super::paint::paint(&self.inner, list);
        self.paint_inspector(list);
    }

    pub fn cursor(&self) -> choscorui_core::CursorShape {
        self.gesture_cursor().unwrap_or_else(|| {
            self.inner
                .controls
                .cursor()
                .shape(self.inner.direction == LayoutDirection::Rtl)
        })
    }

    pub fn needs_frame(&self) -> bool {
        self.inner.needs_layout
            || self.inner.needs_paint
            || !self.inner.queue.borrow().is_empty()
            || self.inner.tickers.needs_frame()
            || self
                .inner
                .controls
                .animating(&self.inner.tree, self.inner.time)
    }

    pub fn next_deadline(&self) -> Option<f64> {
        let control = self.inner.controls.next_deadline(&self.inner.tree);
        let gesture = self.inner.gestures.deadline();
        let ticker = self.inner.tickers.deadline();
        control
            .into_iter()
            .chain(gesture)
            .chain(ticker)
            .reduce(f64::min)
    }

    pub fn set_window_visible(&mut self, visible: bool) {
        self.inner
            .controls
            .set_window_visible(&mut self.inner.tree, visible);
        self.inner.needs_paint = true;
        self.after_input();
    }

    pub fn advance(&mut self, time: f64) -> bool {
        self.inner.time = time;
        self.inner.controls.set_time(time);
        let fired =
            self.inner.controls.advance(&mut self.inner.tree, time) | self.advance_gestures(time);
        self.inner.motion.ticking = true;
        self.inner.run_tickers();
        if fired || self.inner.controls.animating(&self.inner.tree, time) {
            self.inner.needs_paint = true;
        }
        self.after_input();
        self.inner.motion.ticking = false;
        fired
    }

    pub(crate) fn after_input(&mut self) {
        for _ in 0..MESSAGE_ROUNDS {
            let messages = self.inner.controls.take_messages();
            if messages.is_empty() {
                break;
            }
            for (node, message) in messages {
                let (handlers, internal) = self
                    .inner
                    .nodes
                    .get(&node)
                    .map(|data| (data.handlers.clone(), data.internal.clone()))
                    .unwrap_or_default();
                if let Some(internal) = internal {
                    internal(&mut self.inner, &message);
                }
                for handler in handlers {
                    handler(&message);
                }
            }
        }
        let open = self.inner.menu_press.borrow_mut().take();
        if let Some(open) = open {
            open();
        }
        self.inner.sync_control_dirt();
        self.flush();
    }

    pub fn pointer(&mut self, event: PointerEvent, modifiers: ShortcutModifiers) {
        self.pointer_with(event, modifiers, PointerDetails::default());
    }

    pub fn pointer_with(
        &mut self,
        event: PointerEvent,
        modifiers: ShortcutModifiers,
        details: PointerDetails,
    ) {
        if self.inspector_pointer(event) {
            return;
        }
        self.inner.controls.set_modifiers(modifiers);
        self.modifiers = self.inner.controls.modifiers();
        if let PointerEvent::Down {
            position,
            button: PointerButton::Primary,
        } = event
        {
            self.observe_press(position);
        }
        let used = self.wheel_gesture(event, self.modifiers)
            || self
                .inner
                .controls
                .dispatch_pointer_with(&mut self.inner.tree, event, details);
        self.pointer_gestures(event, self.modifiers, details.click_count, used);
        self.inner.needs_paint = true;
        self.after_input();
    }

    fn observe_press(&mut self, position: Point) {
        if self.inner.presses.is_empty() {
            return;
        }
        let tree = &self.inner.tree;
        let Some(target) = self.inner.controls.pointer_target(tree, position) else {
            return;
        };
        let actions: Vec<_> = (self.inner.presses.iter())
            .filter(|entry| tree.is_within(target, entry.node))
            .filter_map(|entry| {
                let origin = tree.bounds(entry.node)?.origin;
                let local = Point::new(position.x - origin.x, position.y - origin.y);
                Some((entry.action.clone(), local))
            })
            .collect();
        for (action, local) in actions {
            action(local);
        }
    }

    pub fn gesture(&mut self, event: GestureEvent, modifiers: ShortcutModifiers) -> bool {
        self.inner.controls.set_modifiers(modifiers);
        self.modifiers = self.inner.controls.modifiers();
        let used = self
            .inner
            .controls
            .dispatch_gesture(&mut self.inner.tree, event)
            || self.touch_gesture(event);
        self.inner.needs_paint |= used;
        self.after_input();
        used
    }

    pub fn key(&mut self, event: KeyEvent, modifiers: ShortcutModifiers) -> bool {
        self.inner.controls.set_modifiers(modifiers);
        let modifiers = self.inner.controls.modifiers();
        self.modifiers = modifiers;
        if self.inspector_key(event, modifiers) {
            return true;
        }
        if let KeyEvent::Down { key, .. } = event
            && modifiers == ShortcutModifiers::default()
            && !self.inner.controls.captures_keys(&self.inner.tree)
            && let Some(action) = self.key_press(key)
        {
            action();
            self.inner.needs_paint = true;
            self.after_input();
            return true;
        }
        let mut handled = self
            .inner
            .controls
            .dispatch_key(&mut self.inner.tree, event);
        if !handled
            && let KeyEvent::Down { key, repeat } = event
            && let Some(action) = self.shortcut(key, modifiers)
        {
            if !repeat {
                action();
            }
            self.inner.needs_paint = true;
            self.after_input();
            return true;
        }
        if !handled
            && let KeyEvent::Down { key, .. } = event
            && cancels(key, modifiers)
            && let Some(modal) = self.inner.controls.modal(&self.inner.tree)
        {
            handled = self.inner.controls.perform(
                &mut self.inner.tree,
                modal,
                SemanticAction::Dismiss,
                None,
            );
        }
        if !handled && let KeyEvent::Down { key: Key::Tab, .. } = event {
            self.inner.tree.set_input_modality(InputModality::Keyboard);
            self.inner
                .controls
                .focus_next(&mut self.inner.tree, modifiers.shift);
            self.inner.semantic_all = true;
            handled = true;
        }
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    fn shortcut(&self, key: Key, modifiers: ShortcutModifiers) -> Option<Rc<dyn Fn()>> {
        let focus = self.inner.tree.focus();
        let matching = self
            .inner
            .shortcuts
            .iter()
            .filter(|entry| entry.key == key && entry.modifiers == modifiers)
            .filter(|entry| self.inner.tree.visible(entry.node) == Some(true));
        let mut best: Option<(&ShortcutEntry, usize)> = None;
        for entry in matching {
            let depth = focus
                .filter(|focus| self.inner.tree.is_within(*focus, entry.node))
                .map_or(usize::MAX, |focus| self.depth_between(focus, entry.node));
            if best.is_none_or(|(_, best_depth)| depth < best_depth) {
                best = Some((entry, depth));
            }
        }
        best.map(|(entry, _)| entry.action.clone())
    }

    fn key_press(&self, key: Key) -> Option<Rc<dyn Fn()>> {
        let focus = self.inner.tree.focus()?;
        (self.inner.key_presses.iter())
            .filter(|entry| entry.key == key && self.inner.tree.is_within(focus, entry.node))
            .min_by_key(|entry| self.depth_between(focus, entry.node))
            .map(|entry| entry.action.clone())
    }

    fn depth_between(&self, node: NodeId, ancestor: NodeId) -> usize {
        let mut depth = 0;
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return depth;
            }
            depth += 1;
            current = self.inner.tree.parent(id);
        }
        usize::MAX - 1
    }

    pub fn text(&mut self, text: &str) -> bool {
        let handled = self
            .inner
            .controls
            .dispatch_text(&mut self.inner.tree, text);
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    pub fn edit(&mut self, command: EditCommand) -> bool {
        let handled = self
            .inner
            .controls
            .dispatch_edit(&mut self.inner.tree, command)
            || self.inner.run_edit(command);
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    pub fn composition(&mut self, event: CompositionEvent) -> bool {
        let handled = self
            .inner
            .controls
            .dispatch_composition(&mut self.inner.tree, event);
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    pub fn text_input(&self) -> Option<TextInputInfo> {
        self.inner.controls.text_input(&self.inner.tree)
    }

    pub fn captures_keys(&self) -> bool {
        self.inner.controls.captures_keys(&self.inner.tree)
    }

    pub fn perform(&mut self, node: NodeId, action: SemanticAction, value: Option<&str>) -> bool {
        let opener = self
            .inner
            .nodes
            .get(&node)
            .and_then(|data| data.show_menu.clone());
        let handled = if action == SemanticAction::Focus && !self.inner.controls.contains(node) {
            self.focus(Some(node));
            true
        } else if let Some(open) = opener
            .filter(|_| action == SemanticAction::ShowMenu && self.inner.controls.is_enabled(node))
        {
            open(&self.inner);
            true
        } else if let SemanticAction::Custom(index) = action {
            self.perform_custom(node, index)
        } else {
            self.inner
                .controls
                .perform(&mut self.inner.tree, node, action, value)
        };
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    fn perform_custom(&self, node: NodeId, index: usize) -> bool {
        let data = self.inner.nodes.get(&node);
        let action = data
            .filter(|_| self.acts(node))
            .and_then(|data| data.actions.get(index))
            .map(|(_, action)| action.clone());
        if let Some(action) = &action {
            action();
        }
        action.is_some()
    }

    fn acts(&self, node: NodeId) -> bool {
        !self.inner.controls.contains(node) || self.inner.controls.is_enabled(node)
    }

    fn custom_actions(&self, node: NodeId) -> Vec<String> {
        match self.inner.nodes.get(&node) {
            Some(data) if self.acts(node) => {
                data.actions.iter().map(|(name, _)| name.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn perform_part(&mut self, node: NodeId, part: u64, action: SemanticAction) -> bool {
        let handled = self
            .inner
            .controls
            .perform_part(&mut self.inner.tree, node, part, action);
        self.inner.needs_paint = true;
        self.after_input();
        handled
    }

    pub fn focus(&mut self, node: Option<NodeId>) {
        self.inner.controls.move_focus(&mut self.inner.tree, node);
        self.inner.needs_paint = true;
        self.inner.semantic_all = true;
        self.after_input();
    }

    pub fn focus_next(&mut self, reverse: bool) -> Option<NodeId> {
        self.inner.tree.set_input_modality(InputModality::Keyboard);
        let next = self
            .inner
            .controls
            .focus_next(&mut self.inner.tree, reverse);
        self.inner.needs_paint = true;
        self.inner.semantic_all = true;
        self.after_input();
        next
    }

    pub fn semantics(&mut self) -> (Vec<SemanticEntry>, Vec<SemanticChange>) {
        self.layout();
        let mut changes = Vec::new();
        let removed = self.inner.semantics.prune(&self.inner.tree);
        if !removed.is_empty() {
            changes.push(SemanticChange::Tree);
        }
        self.sync_tooltip_node();
        let all = std::mem::take(&mut self.inner.semantic_all);
        let mut candidates: Vec<NodeId> = if all {
            let mut nodes: Vec<NodeId> = self.inner.nodes.keys().copied().collect();
            nodes.sort_unstable();
            nodes
        } else {
            std::mem::take(&mut self.inner.semantic_dirty)
                .into_iter()
                .collect()
        };
        if all {
            self.inner.semantic_dirty.clear();
        } else {
            self.add_nodes_named_by(&mut candidates);
        }
        candidates.retain(|node| self.inner.tree.contains(*node));
        for node in candidates {
            let _ = self.inner.tree.take_dirty(node);
            match self.semantic_node(node) {
                Some(semantic) => {
                    match self.inner.semantics.set(node, semantic, &self.inner.tree) {
                        Ok(SemanticChange::None) => {}
                        Ok(change) => changes.push(change),
                        Err(error) => self.inner.report(ViewError::Semantics(error)),
                    }
                    let actions = self.custom_actions(node);
                    match self.inner.semantics.set_custom_actions(node, actions) {
                        Ok(SemanticChange::None) => {}
                        Ok(change) => changes.push(change),
                        Err(error) => self.inner.report(ViewError::Semantics(error)),
                    }
                    let parts = self.inner.controls.parts(node);
                    match self.inner.semantics.set_parts(node, parts) {
                        Ok(part_changes) => changes.extend(part_changes),
                        Err(error) => self.inner.report(ViewError::Semantics(error)),
                    }
                }
                None => {
                    if self.inner.semantics.remove(node) {
                        changes.push(SemanticChange::Tree);
                    }
                }
            }
        }
        if let Some(change) = self.inner.semantics.sync_focus(&self.inner.tree) {
            changes.push(change);
        }
        (self.inner.semantics.snapshot(&self.inner.tree), changes)
    }

    fn add_nodes_named_by(&self, changed: &mut Vec<NodeId>) {
        let inner = &self.inner;
        let named = |id: &NodeId| {
            let data = inner.nodes.get(id);
            data.is_some_and(|data| data.access.named_by_text || data.access.combined)
        };
        let owners: Vec<NodeId> = changed
            .iter()
            .filter_map(|node| {
                std::iter::successors(inner.tree.parent(*node), |node| inner.tree.parent(*node))
                    .find(named)
            })
            .collect();
        for owner in owners {
            if !changed.contains(&owner) {
                changed.push(owner);
            }
        }
    }

    fn text_inside(&self, node: NodeId) -> String {
        let inner = &self.inner;
        let every = inner
            .nodes
            .get(&node)
            .is_some_and(|data| data.access.combined);
        let mut texts = Vec::new();
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            let data = inner.nodes.get(&node);
            if data.is_some_and(|data| data.access.hidden) {
                continue;
            }
            if (data.is_some_and(|data| data.text) || (every && inner.controls.contains(node)))
                && let Some(text) = self.own_semantics(node)
                && !text.name.is_empty()
            {
                texts.push(text.name);
            }
            let children = inner.tree.children(node).unwrap_or_default();
            waiting.extend(children.iter().rev());
        }
        texts.join(", ")
    }

    fn sync_tooltip_node(&mut self) {
        let inner = &mut self.inner;
        let shown = inner
            .tooltips
            .borrow()
            .showing()
            .and_then(|wrapper| inner.nodes.get(&wrapper))
            .and_then(|data| data.bubble);
        if shown == inner.tooltip_node {
            return;
        }
        let before = std::mem::replace(&mut inner.tooltip_node, shown);
        inner.semantic_dirty.extend(before.into_iter().chain(shown));
    }

    fn semantic_node(&self, node: NodeId) -> Option<SemanticNode> {
        if self.hidden_by_ancestor(node) {
            return None;
        }
        self.own_semantics(node)
    }

    pub(super) fn own_semantics(&self, node: NodeId) -> Option<SemanticNode> {
        let data = self.inner.nodes.get(&node)?;
        if data.silent || data.access.hidden {
            return None;
        }
        if let Some((wrapper, view)) = data.describes {
            return self.inner.tooltips.borrow().semantics(wrapper, view);
        }
        let mut semantic = match self.inner.controls.get(node) {
            Some(control) => {
                let mut semantic = control.semantics_in(self.inner.controls.strings());
                if !self.inner.controls.is_enabled(node) {
                    semantic.state.disabled = true;
                    semantic.actions.clear();
                }
                semantic
            }
            None if data.is_described() => SemanticNode {
                role: SemanticRole::Group,
                name: String::new(),
                description: String::new(),
                value: None,
                state: choscorui_core::SemanticState::default(),
                relations: Vec::new(),
                actions: Vec::new(),
                text: None,
            },
            None => return None,
        };
        if let Some(label) = &data.access.label {
            semantic.name.clone_from(label);
        } else if data.access.named_by_text || data.access.combined {
            semantic.name = self.text_inside(node);
        }
        if let Some(role) = data.access.role {
            semantic.role = role;
        }
        let access = &data.access;
        if let Some(hint) = access
            .hint
            .as_ref()
            .or(access.tooltip.as_ref())
            .or(access.field.as_ref())
        {
            semantic.description.clone_from(hint);
        }
        semantic.state.invalid |= access.invalid;
        semantic.state.busy |= access.busy;
        for relation in &access.relations {
            if !semantic.relations.contains(relation) {
                semantic.relations.push(*relation);
            }
        }
        if data.show_menu.is_some()
            && !semantic.state.disabled
            && !semantic.actions.contains(&SemanticAction::ShowMenu)
        {
            semantic.actions.push(SemanticAction::ShowMenu);
        }
        if let Some(value) = &data.access.value {
            semantic.value = Some(value.clone());
        }
        Some(semantic)
    }

    fn hidden_by_ancestor(&self, node: NodeId) -> bool {
        let mut current = self.inner.tree.parent(node);
        while let Some(id) = current {
            if self
                .inner
                .nodes
                .get(&id)
                .is_some_and(|data| data.access.hidden || data.access.combined)
            {
                return true;
            }
            current = self.inner.tree.parent(id);
        }
        false
    }

    pub fn find(&mut self, name: &str) -> Option<NodeId> {
        let (snapshot, _) = self.semantics();
        snapshot
            .into_iter()
            .find(|entry| entry.node.name == name)
            .map(|entry| entry.id)
    }

    pub fn control_kind(&self, node: NodeId) -> Option<ControlKind> {
        self.inner.nodes.get(&node).and_then(|data| data.kind)
    }

    pub fn semantic(&mut self, node: NodeId) -> Option<SemanticNode> {
        let (snapshot, _) = self.semantics();
        snapshot
            .into_iter()
            .find(|entry| entry.id == node)
            .map(|entry| entry.node)
    }

    pub fn cancel_interaction(&mut self) {
        self.cancel_gestures();
        self.inner.controls.cancel_pointer(&mut self.inner.tree);
        self.inner.needs_paint = true;
        self.after_input();
    }
}

fn cancels(key: Key, modifiers: ShortcutModifiers) -> bool {
    match key {
        Key::Escape => !modifiers.command && !modifiers.control && !modifiers.option,
        Key::Character('.') => modifiers.command && !modifiers.control,
        _ => false,
    }
}
