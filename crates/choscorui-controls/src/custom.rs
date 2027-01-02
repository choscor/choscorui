use crate::style::{
    ControlKind, Cursor, PaintContext, ResolvedStyle, Slot, StyleQuery, Styles, TextMeasure,
    TransitionStats, Transitions, VisualState,
};
use crate::{DialogId, DialogStack, EditCommand, Modality, Shortcut, ShortcutModifiers};
use choscorui_core::{
    AnnouncementPriority, CivilDate, CompositionEvent, Constraints, DesignTokens, Dirty,
    DisplayList, EngineError, EventPhase, EventReply, Feedback, GestureEvent, InputModality, Key,
    KeyConvention, KeyEvent, LayoutDirection, LayoutEngine, LeafMeasure, Localizer, Measured,
    NoFeedback, NodeId, Point, PointerButton, PointerDetails, PointerEvent, Rect, SemanticAction,
    SemanticChange, SemanticError, SemanticNode, SemanticParts, SemanticTree, Services,
    TextInputInfo, ThemeResolver, Tree, TreeError,
};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum ControlEvent {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Text(String),
    Gesture(GestureEvent),
    Compose(CompositionEvent),
    Edit(EditCommand),
    FocusChanged(bool),
    Hover(bool),
    Dismiss,
    Timer,
    WindowVisible(bool),
    Shortcut(Shortcut),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ControlValue {
    Bool(bool),
    Mixed(Option<bool>),
    Number(f64),
    Range(f64, f64),
    Text(String),
    Channels(Vec<f64>),
    Index(Option<usize>),
    Indices(Vec<usize>),
    Date(Option<CivilDate>),
    Dates(Vec<CivilDate>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ControlMessage {
    Activated,
    ItemActivated(usize),
    ItemAction { item: usize, action: usize },
    Changed(ControlValue),
    OpenChanged(bool),
    Dismissed,
    ItemDismissed(usize),
    Command(crate::CommandId),
}

#[derive(Clone, Copy)]
pub struct HostEnv<'a> {
    pub themes: &'a ThemeResolver,
    pub styles: &'a Styles,
    pub text: &'a dyn TextMeasure,
    pub direction: LayoutDirection,
    pub time: f64,
    pub framed: bool,
}

impl<'a> HostEnv<'a> {
    pub fn new(themes: &'a ThemeResolver, styles: &'a Styles, text: &'a dyn TextMeasure) -> Self {
        Self {
            themes,
            styles,
            text,
            direction: LayoutDirection::Ltr,
            time: 0.0,
            framed: false,
        }
    }

    #[must_use]
    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    #[must_use]
    pub fn direction(mut self, direction: LayoutDirection) -> Self {
        self.direction = direction;
        self
    }

    #[must_use]
    pub fn time(mut self, time: f64) -> Self {
        self.time = time;
        self
    }

    fn tokens(&self, tree: &Tree, node: NodeId) -> DesignTokens {
        self.themes
            .resolve(tree, node)
            .unwrap_or_else(|_| self.themes.application())
    }
}

pub struct MeasureContext<'a> {
    pub constraints: Constraints,
    pub viewport: Rect,
    pub direction: LayoutDirection,
    pub tokens: &'a DesignTokens,
    pub styles: &'a Styles,
    pub text: &'a dyn TextMeasure,
    pub key_convention: KeyConvention,
}

impl MeasureContext<'_> {
    pub fn rtl(&self) -> bool {
        self.direction == LayoutDirection::Rtl
    }

    pub fn style(&self, query: StyleQuery) -> ResolvedStyle {
        self.styles.resolve(self.tokens, query)
    }

    pub fn popup_bounds(&self) -> Rect {
        crate::popup_bounds(self.viewport, self.tokens)
    }
}

pub struct ControlContext<'a> {
    node: NodeId,
    tree: &'a mut Tree,
    phase: EventPhase,
    time: f64,
    modifiers: ShortcutModifiers,
    key_convention: KeyConvention,
    pointer: PointerDetails,
    services: &'a Services,
    messages: &'a mut Vec<(NodeId, ControlMessage)>,
    announcements: &'a mut Vec<(String, AnnouncementPriority)>,
    feedback: &'a dyn Feedback,
    strings: &'a Localizer,
    focus_from: Option<NodeId>,
}

impl ControlContext<'_> {
    pub fn node(&self) -> NodeId {
        self.node
    }
    pub fn phase(&self) -> EventPhase {
        self.phase
    }
    pub fn bounds(&self) -> Rect {
        self.tree.bounds(self.node).unwrap_or_default()
    }
    pub fn is_focused(&self) -> bool {
        self.tree.focus() == Some(self.node)
    }
    pub fn focus_bounds(&self) -> Option<Rect> {
        self.tree.focus().and_then(|focus| self.tree.bounds(focus))
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn modifiers(&self) -> ShortcutModifiers {
        self.modifiers
    }
    pub fn key_convention(&self) -> KeyConvention {
        self.key_convention
    }
    pub fn opens_context_menu(&self, button: PointerButton) -> bool {
        button == PointerButton::Secondary
            || button == PointerButton::Primary
                && self.key_convention == KeyConvention::Mac
                && self.modifiers.control
    }
    pub fn input_modality(&self) -> InputModality {
        self.tree.input_modality()
    }
    pub fn click_count(&self) -> u32 {
        self.pointer.click_count
    }
    pub fn services(&self) -> &Services {
        self.services
    }
    pub fn clipboard_text(&self) -> Option<String> {
        self.services.clipboard_text().ok().flatten()
    }
    pub fn write_clipboard(&mut self, text: &str) -> bool {
        self.services.set_clipboard_text(text).is_ok()
    }
    pub(crate) fn focus_from(&self) -> Option<NodeId> {
        self.focus_from
    }
    pub(crate) fn tree_mut(&mut self) -> &mut Tree {
        self.tree
    }
    pub fn request_paint(&mut self) {
        let _ = self.tree.invalidate(self.node, Dirty::PAINT);
    }
    pub fn request_layout(&mut self) {
        let _ = self.tree.invalidate(self.node, Dirty::LAYOUT);
    }
    pub fn request_semantics(&mut self) {
        let _ = self.tree.invalidate(self.node, Dirty::SEMANTICS);
    }
    pub fn request_focus(&mut self) {
        let _ = self.tree.set_focus(Some(self.node));
    }
    pub fn capture_pointer(&mut self, capture: bool) {
        let _ = self.tree.set_pointer_capture(capture.then_some(self.node));
    }
    pub fn emit(&mut self, message: ControlMessage) {
        self.messages.push((self.node, message));
    }
    pub fn strings(&self) -> &Localizer {
        self.strings
    }
    pub fn beep(&self) {
        self.feedback.beep();
    }
    pub fn announce(&mut self, text: impl Into<String>, priority: AnnouncementPriority) {
        let text = text.into();
        if !text.trim().is_empty() {
            self.announcements.push((text, priority));
        }
    }
}

pub trait CustomControl {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured;

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        let _ = (cx, bounds);
    }

    fn event(&mut self, context: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply;

    fn paint(&self, cx: &mut PaintContext<'_>);

    fn overlay(&self) -> Option<Rect> {
        None
    }

    fn overlay_takes_input(&self) -> bool {
        true
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        let _ = cx;
    }

    fn modal(&self) -> bool {
        false
    }

    fn semantics(&self) -> SemanticNode;

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        let _ = strings;
        self.semantics()
    }

    fn semantic_parts(&self, strings: &Localizer, parts: &mut SemanticParts) {
        let _ = (strings, parts);
    }

    fn text_input(&self) -> Option<TextInputInfo> {
        None
    }

    fn perform(
        &mut self,
        context: &mut ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        let _ = (context, action, value);
        false
    }

    fn perform_item(
        &mut self,
        context: &mut ControlContext<'_>,
        index: usize,
        action: SemanticAction,
    ) -> bool {
        let _ = (context, index, action);
        false
    }

    fn hit(&self, point: Point) -> bool {
        let _ = point;
        true
    }

    fn focusable(&self) -> bool {
        true
    }

    fn tab_stop(&self) -> bool {
        true
    }

    fn window_shortcuts(&self) -> &[Shortcut] {
        &[]
    }

    fn set_enabled(&mut self, enabled: bool) {
        let _ = enabled;
    }

    fn animating(&self, time: f64) -> bool {
        let _ = time;
        false
    }

    fn deadline(&self) -> Option<f64> {
        None
    }

    fn captures_keys(&self) -> bool {
        false
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        let _ = value;
        false
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        let _ = (open, time);
        false
    }
}

#[derive(Default)]
pub struct ControlHost {
    controls: HashMap<NodeId, Box<dyn CustomControl>>,
    disabled: HashSet<NodeId>,
    invalid: HashSet<NodeId>,
    hovered: Vec<NodeId>,
    messages: Vec<(NodeId, ControlMessage)>,
    announcements: Vec<(String, AnnouncementPriority)>,
    time: f64,
    modifiers: ShortcutModifiers,
    keys: HostKeys,
    pointer: PointerDetails,
    services: Services,
    viewport: Option<Rect>,
    unarranged: HashSet<NodeId>,
    transitions: Transitions,
    feedback: HostFeedback,
    strings: HostStrings,
    pointer_at: Option<Point>,
    cursor: Cell<Cursor>,
    modal_focus: Vec<(NodeId, DialogId)>,
    dialogs: DialogStack,
    framed_ring: Cell<Option<crate::style::FramedRing>>,
    focus_from: Option<NodeId>,
}

struct HostStrings(Rc<Localizer>);

impl Default for HostStrings {
    fn default() -> Self {
        Self(Rc::new(Localizer::new(
            choscorui_core::Locale::root(),
            choscorui_core::Catalog::new(),
        )))
    }
}

struct HostKeys(KeyConvention);

impl Default for HostKeys {
    fn default() -> Self {
        Self(KeyConvention::Mac)
    }
}

struct HostFeedback(Rc<dyn Feedback>);

impl Default for HostFeedback {
    fn default() -> Self {
        Self(Rc::new(NoFeedback))
    }
}

impl ControlHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_feedback(&mut self, feedback: Rc<dyn Feedback>) {
        self.feedback = HostFeedback(feedback);
    }

    pub fn set_strings(&mut self, tree: &mut Tree, strings: Rc<Localizer>) {
        self.strings = HostStrings(strings);
        for node in self.controls.keys() {
            let _ = tree.invalidate(*node, Dirty::PAINT);
            let _ = tree.invalidate(*node, Dirty::SEMANTICS);
        }
    }

    pub fn strings(&self) -> &Localizer {
        &self.strings.0
    }

    pub fn mount(
        &mut self,
        tree: &mut Tree,
        parent: NodeId,
        control: Box<dyn CustomControl>,
    ) -> Result<NodeId, TreeError> {
        let node = tree.attach(parent, Rect::default())?;
        tree.set_focusable(node, control.focusable())?;
        tree.set_tab_stop(node, control.tab_stop())?;
        tree.invalidate(node, Dirty::LAYOUT)?;
        tree.invalidate(node, Dirty::SEMANTICS)?;
        self.controls.insert(node, control);
        self.unarranged.insert(node);
        Ok(node)
    }

    pub fn unmount(&mut self, tree: &mut Tree, node: NodeId) -> Option<Box<dyn CustomControl>> {
        let control = self.controls.remove(&node)?;
        self.disabled.remove(&node);
        self.invalid.remove(&node);
        self.hovered.retain(|id| *id != node);
        self.unarranged.remove(&node);
        self.transitions.remove(node);
        let _ = tree.detach(node);
        Some(control)
    }

    pub fn replace(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        mut control: Box<dyn CustomControl>,
    ) -> Result<(), TreeError> {
        if !tree.contains(node) || !self.controls.contains_key(&node) {
            return Err(TreeError::MissingNode);
        }
        let enabled = !self.disabled.contains(&node);
        control.set_enabled(enabled);
        tree.set_focusable(node, enabled && control.focusable())?;
        tree.set_tab_stop(node, control.tab_stop())?;
        self.controls.insert(node, control);
        self.unarranged.insert(node);
        Self::mark(tree, node);
        Ok(())
    }

    pub fn prune(&mut self, tree: &Tree) -> usize {
        let before = self.controls.len();
        self.controls.retain(|node, _| tree.contains(*node));
        self.disabled.retain(|node| tree.contains(*node));
        self.invalid.retain(|node| tree.contains(*node));
        self.hovered.retain(|node| tree.contains(*node));
        self.unarranged.retain(|node| tree.contains(*node));
        self.transitions.retain(|node| tree.contains(node));
        before - self.controls.len()
    }

    pub fn get(&self, node: NodeId) -> Option<&dyn CustomControl> {
        self.controls.get(&node).map(|control| control.as_ref())
    }
    pub fn get_mut(&mut self, node: NodeId) -> Option<&mut (dyn CustomControl + 'static)> {
        let control = self.controls.get_mut(&node)?;
        self.unarranged.insert(node);
        Some(control.as_mut())
    }
    pub fn contains(&self, node: NodeId) -> bool {
        self.controls.contains_key(&node)
    }

    pub fn set_time(&mut self, time: f64) {
        self.time = time;
    }

    pub fn set_modifiers(&mut self, modifiers: ShortcutModifiers) {
        self.modifiers = modifiers.logical(self.keys.0);
    }

    pub fn modifiers(&self) -> ShortcutModifiers {
        self.modifiers
    }

    pub fn set_key_convention(&mut self, tree: &mut Tree, key_convention: KeyConvention) {
        self.keys = HostKeys(key_convention);
        for node in self.controls.keys() {
            let _ = tree.invalidate(*node, Dirty::LAYOUT);
            let _ = tree.invalidate(*node, Dirty::PAINT);
            let _ = tree.invalidate(*node, Dirty::SEMANTICS);
        }
        self.unarranged.extend(self.controls.keys().copied());
    }

    pub fn key_convention(&self) -> KeyConvention {
        self.keys.0
    }

    pub fn set_enabled(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        enabled: bool,
    ) -> Result<(), TreeError> {
        let control = self.controls.get(&node).ok_or(TreeError::MissingNode)?;
        let open = control.overlay().is_some() || control.modal();
        if !enabled && open && !self.disabled.contains(&node) {
            self.deliver(tree, node, EventPhase::Target, &ControlEvent::Dismiss);
        }
        let control = self.controls.get_mut(&node).ok_or(TreeError::MissingNode)?;
        control.set_enabled(enabled);
        let focusable = enabled && control.focusable();
        if enabled {
            self.disabled.remove(&node);
        } else {
            self.disabled.insert(node);
            if tree.pointer_capture() == Some(node) {
                tree.set_pointer_capture(None)?;
            }
        }
        tree.set_focusable(node, focusable)?;
        tree.invalidate(node, Dirty::PAINT)?;
        tree.invalidate(node, Dirty::SEMANTICS)?;
        self.sync_modal(tree);
        Ok(())
    }

    pub fn is_enabled(&self, node: NodeId) -> bool {
        !self.disabled.contains(&node)
    }

    pub fn set_invalid(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        invalid: bool,
    ) -> Result<(), TreeError> {
        if !self.controls.contains_key(&node) {
            return Err(TreeError::MissingNode);
        }
        let changed = if invalid {
            self.invalid.insert(node)
        } else {
            self.invalid.remove(&node)
        };
        if changed {
            tree.invalidate(node, Dirty::PAINT)?;
            tree.invalidate(node, Dirty::SEMANTICS)?;
        }
        Ok(())
    }

    pub fn is_invalid(&self, node: NodeId) -> bool {
        self.invalid.contains(&node)
    }

    pub fn measure(
        &mut self,
        tree: &Tree,
        node: NodeId,
        constraints: Constraints,
        env: &HostEnv<'_>,
    ) -> Option<Measured> {
        let tokens = env.tokens(tree, node);
        let viewport = tree.bounds(tree.root()).unwrap_or_default();
        self.measure_with(node, constraints, env.direction, &tokens, viewport, env)
    }

    fn measure_with(
        &mut self,
        node: NodeId,
        constraints: Constraints,
        direction: LayoutDirection,
        tokens: &DesignTokens,
        viewport: Rect,
        env: &HostEnv<'_>,
    ) -> Option<Measured> {
        let control = self.controls.get_mut(&node)?;
        let cx = MeasureContext {
            constraints,
            viewport,
            direction,
            tokens,
            styles: env.styles,
            text: env.text,
            key_convention: self.keys.0,
        };
        let measured = control.measure(&cx);
        Some(Measured {
            size: constraints.constrain(measured.size),
            baseline: measured.baseline,
        })
    }

    pub fn layout(
        &mut self,
        engine: &mut LayoutEngine,
        tree: &mut Tree,
        root: NodeId,
        bounds: Rect,
        env: &HostEnv<'_>,
        leaves: &mut dyn LeafMeasure,
    ) -> Result<(), EngineError> {
        let viewport = tree.bounds(tree.root()).unwrap_or_default();
        let placements = {
            let tree: &Tree = tree;
            let mut measure = |node: NodeId, constraints: Constraints, direction| {
                let hosted = self.controls.contains_key(&node)
                    && tree.is_within(node, root)
                    && tree.visible(node) == Some(true);
                let measured = hosted.then(|| env.tokens(tree, node)).and_then(|tokens| {
                    self.measure_with(node, constraints, direction, &tokens, viewport, env)
                });
                measured.unwrap_or_else(|| leaves.measure(node, constraints, direction))
            };
            engine.plan(tree, root, bounds, &mut measure)?
        };
        engine.place(tree, placements)?;
        let unarranged = std::mem::take(&mut self.unarranged);
        if self.viewport == Some(viewport) {
            let placed = engine
                .placed()
                .iter()
                .filter(|node| !unarranged.contains(node));
            for node in placed.chain(&unarranged) {
                self.arrange_one(tree, *node, viewport, env);
            }
        } else {
            self.viewport = Some(viewport);
            self.arrange(tree, env);
        }
        Ok(())
    }

    pub fn arrange(&mut self, tree: &Tree, env: &HostEnv<'_>) {
        let viewport = tree.bounds(tree.root()).unwrap_or_default();
        let nodes: Vec<NodeId> = self.controls.keys().copied().collect();
        for node in nodes {
            self.arrange_one(tree, node, viewport, env);
        }
    }

    fn arrange_one(&mut self, tree: &Tree, node: NodeId, viewport: Rect, env: &HostEnv<'_>) {
        let Some(bounds) = tree.bounds(node) else {
            return;
        };
        if tree.visible(node) != Some(true) {
            return;
        }
        let Some(control) = self.controls.get_mut(&node) else {
            return;
        };
        let tokens = env.tokens(tree, node);
        let cx = MeasureContext {
            constraints: Constraints::tight(bounds.size),
            viewport,
            direction: env.direction,
            tokens: &tokens,
            styles: env.styles,
            text: env.text,
            key_convention: self.keys.0,
        };
        control.arrange(&cx, bounds);
    }

    fn deliver(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        phase: EventPhase,
        event: &ControlEvent,
    ) -> EventReply {
        if self.disabled.contains(&node)
            && !matches!(
                event,
                ControlEvent::FocusChanged(_)
                    | ControlEvent::Hover(_)
                    | ControlEvent::Dismiss
                    | ControlEvent::WindowVisible(_)
            )
        {
            return EventReply::Continue;
        }
        match self.controls.get_mut(&node) {
            Some(control) => {
                let mut context = ControlContext {
                    node,
                    tree,
                    phase,
                    time: self.time,
                    modifiers: self.modifiers,
                    key_convention: self.keys.0,
                    pointer: self.pointer,
                    services: &self.services,
                    messages: &mut self.messages,
                    announcements: &mut self.announcements,
                    feedback: &*self.feedback.0,
                    strings: &self.strings.0,
                    focus_from: self.focus_from,
                };
                control.event(&mut context, event)
            }
            None => EventReply::Continue,
        }
    }

    pub fn modal(&self, tree: &Tree) -> Option<NodeId> {
        self.layered(tree)
            .into_iter()
            .rev()
            .find(|node| self.controls.get(node).is_some_and(|c| c.modal()))
    }

    pub fn overlays(&self) -> impl Iterator<Item = Rect> + '_ {
        self.controls
            .values()
            .filter_map(|control| control.overlay())
    }

    fn overlay_at(&self, tree: &Tree, point: Point) -> Option<NodeId> {
        self.layered(tree).into_iter().rev().find(|node| {
            self.controls
                .get(node)
                .filter(|control| control.overlay_takes_input())
                .and_then(|control| control.overlay())
                .is_some_and(|rect| rect.contains(point))
        })
    }

    pub fn pointer_target(&self, tree: &Tree, point: Point) -> Option<NodeId> {
        self.route(tree, point)
    }

    fn route(&self, tree: &Tree, point: Point) -> Option<NodeId> {
        if let Some(capture) = tree.pointer_capture() {
            return Some(capture);
        }
        let mut target = self
            .overlay_at(tree, point)
            .or_else(|| tree.hit_test(point));
        while let Some(node) = target
            && self
                .controls
                .get(&node)
                .is_some_and(|c| !c.hit(tree.local_point(node, point)))
        {
            target = tree.parent(node);
        }
        match (self.modal(tree), target) {
            (Some(modal), Some(target)) if !tree.is_within(target, modal) => Some(modal),
            (Some(modal), None) => Some(modal),
            (_, target) => target,
        }
    }

    fn update_hover(&mut self, tree: &mut Tree, target: Option<NodeId>) {
        let mut path = Vec::new();
        let mut current = target;
        while let Some(node) = current {
            if self.controls.contains_key(&node) {
                path.push(node);
            }
            current = tree.parent(node);
        }
        let left: Vec<NodeId> = self
            .hovered
            .iter()
            .copied()
            .filter(|node| !path.contains(node))
            .collect();
        let entered: Vec<NodeId> = path
            .iter()
            .copied()
            .filter(|node| !self.hovered.contains(node))
            .collect();
        let before: Vec<(NodeId, VisualState)> = [self.hovered.first(), path.first()]
            .into_iter()
            .flatten()
            .map(|node| (*node, self.visual_state(tree, *node)))
            .collect();
        self.hovered = path;
        self.note_changes(tree, &before);
        for node in left {
            self.deliver(tree, node, EventPhase::Target, &ControlEvent::Hover(false));
            let _ = tree.invalidate(node, Dirty::PAINT);
        }
        for node in entered.into_iter().rev() {
            self.deliver(tree, node, EventPhase::Target, &ControlEvent::Hover(true));
            let _ = tree.invalidate(node, Dirty::PAINT);
        }
    }

    fn note_changes(&self, tree: &Tree, before: &[(NodeId, VisualState)]) {
        for (node, was) in before {
            if self.visual_state(tree, *node) != *was {
                self.transitions.note(*node, *was);
            }
        }
        self.transitions.retain(|node| self.is_hot(tree, node));
    }

    fn is_hot(&self, tree: &Tree, node: NodeId) -> bool {
        self.hovered.first() == Some(&node)
            || tree.focus() == Some(node)
            || tree.pointer_capture() == Some(node)
    }

    pub fn framed_ring(&self) -> Option<crate::style::FramedRing> {
        self.framed_ring.get()
    }

    pub fn transition_stats(&self) -> TransitionStats {
        self.transitions.stats()
    }

    pub fn is_hovered(&self, node: NodeId) -> bool {
        self.hovered.contains(&node)
    }

    pub fn dispatch_pointer(&mut self, tree: &mut Tree, event: PointerEvent) {
        self.dispatch_pointer_with(tree, event, PointerDetails::default());
    }

    pub fn dispatch_pointer_with(
        &mut self,
        tree: &mut Tree,
        event: PointerEvent,
        details: PointerDetails,
    ) -> bool {
        self.pointer = details;
        self.pointer_at = Some(event.position());
        let used = self.route_pointer(tree, event);
        self.sync_modal(tree);
        used
    }

    pub fn cancel_pointer(&mut self, tree: &mut Tree) {
        let captured = tree.pointer_capture();
        let _ = tree.set_pointer_capture(None);
        let Some(node) = captured else {
            return;
        };
        let modal = self.controls.get(&node).is_some_and(|c| c.modal());
        let event = if modal {
            ControlEvent::Pointer(PointerEvent::Up {
                position: Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
                button: PointerButton::Primary,
            })
        } else {
            ControlEvent::Dismiss
        };
        self.deliver(tree, node, EventPhase::Target, &event);
    }

    fn route_pointer(&mut self, tree: &mut Tree, event: PointerEvent) -> bool {
        let target = self.route(tree, event.position());
        if matches!(event, PointerEvent::Move { .. } | PointerEvent::Down { .. }) {
            self.update_hover(tree, target);
        }
        if let PointerEvent::Down { .. } = event {
            tree.set_input_modality(choscorui_core::InputModality::Pointer);
            if self.dismiss_overlays(tree, target).1 {
                return true;
            }
            if let Some(target) = target
                && tree.contains(target)
                && self.controls.get(&target).is_some_and(|c| c.focusable())
                && !self.disabled.contains(&target)
            {
                self.move_focus(tree, Some(target));
            }
        }
        let Some(target) = target.filter(|target| tree.contains(*target)) else {
            return false;
        };
        let overlay = self
            .controls
            .get(&target)
            .and_then(|control| control.overlay())
            .is_some_and(|rect| rect.contains(event.position()));
        if overlay || tree.pointer_capture() == Some(target) {
            let reply = self.deliver(
                tree,
                target,
                EventPhase::Target,
                &ControlEvent::Pointer(if overlay {
                    event
                } else {
                    event.at(tree.local_point(target, event.position()))
                }),
            );
            return reply == EventReply::Stop;
        }
        let mut used = false;
        tree.dispatch_pointer_to(target, event, |tree, node, phase, event| {
            let event = event.at(tree.local_point(node, event.position()));
            let reply = self.deliver(tree, node, phase, &ControlEvent::Pointer(event));
            used |= reply == EventReply::Stop;
            reply
        });
        used
    }

    pub fn dispatch_gesture(&mut self, tree: &mut Tree, event: GestureEvent) -> bool {
        let position = match event {
            GestureEvent::Magnify { position, .. }
            | GestureEvent::Rotate { position, .. }
            | GestureEvent::SmartMagnify { position } => position,
            GestureEvent::ScrollEnded => return false,
        };
        let mut node = self.route(tree, position);
        let mut phase = EventPhase::Target;
        while let Some(current) = node.filter(|node| tree.contains(*node)) {
            let reply = self.deliver(tree, current, phase, &ControlEvent::Gesture(event));
            if reply == EventReply::Stop {
                return true;
            }
            phase = EventPhase::Bubble;
            node = tree.parent(current);
        }
        false
    }

    pub fn dispatch_key(&mut self, tree: &mut Tree, event: KeyEvent) -> bool {
        self.sync_modal(tree);
        let mut stopped = false;
        tree.dispatch_key(event, |tree, node, phase, event| {
            let reply = self.deliver(tree, node, phase, &ControlEvent::Key(event));
            stopped |= reply == EventReply::Stop;
            reply
        });
        if let KeyEvent::Down { key, repeat } = event
            && !stopped
        {
            stopped = EditCommand::from_shortcut(key, self.modifiers, self.keys.0)
                .is_some_and(|command| self.dispatch_edit(tree, command))
                || (!repeat && self.dispatch_shortcut(tree, key))
                || (key == Key::Escape && self.dismiss_overlays(tree, None).0);
        }
        self.sync_modal(tree);
        stopped
    }

    fn dismiss_overlays(&mut self, tree: &mut Tree, keep: Option<NodeId>) -> (bool, bool) {
        let open: Vec<NodeId> = self
            .layered(tree)
            .into_iter()
            .filter(|node| {
                self.controls
                    .get(node)
                    .is_some_and(|control| control.overlay().is_some() && !control.modal())
            })
            .filter(|node| keep.is_none_or(|keep| !tree.is_within(keep, *node)))
            .collect();
        let mut stopped = false;
        for node in &open {
            stopped |= self.deliver(tree, *node, EventPhase::Target, &ControlEvent::Dismiss)
                == EventReply::Stop;
        }
        (!open.is_empty(), stopped)
    }

    fn sync_modal(&mut self, tree: &mut Tree) {
        let before = tree.focus();
        while let Some(&(node, id)) = self.modal_focus.last() {
            if tree.contains(node) && self.controls.get(&node).is_some_and(|c| c.modal()) {
                break;
            }
            self.modal_focus.pop();
            self.dialogs.close(tree, id);
        }
        if let Some(modal) = self.modal(tree)
            && !self.modal_focus.iter().any(|(node, _)| *node == modal)
        {
            let inside = tree.focus().filter(|focus| tree.is_within(*focus, modal));
            let Ok(id) = self.dialogs.open(tree, modal, Modality::Modal, inside) else {
                return;
            };
            self.modal_focus.push((modal, id));
        }
        let modal = self.modal(tree);
        if let Some(modal) = modal
            && !tree
                .focus()
                .is_some_and(|focus| tree.is_within(focus, modal))
        {
            let _ = tree.set_focus(Some(modal));
        }
        let after = tree.focus();
        if before != after {
            self.notify_focus(tree, before, after);
        }
    }

    pub fn dispatch_edit(&mut self, tree: &mut Tree, command: EditCommand) -> bool {
        let Some(focus) = tree.focus() else {
            return false;
        };
        self.deliver(
            tree,
            focus,
            EventPhase::Target,
            &ControlEvent::Edit(command),
        ) == EventReply::Stop
    }

    pub fn dispatch_composition(&mut self, tree: &mut Tree, event: CompositionEvent) -> bool {
        let Some(focus) = tree.focus() else {
            return false;
        };
        let reply = self.deliver(
            tree,
            focus,
            EventPhase::Target,
            &ControlEvent::Compose(event.clone()),
        );
        match event {
            _ if reply == EventReply::Stop => true,
            CompositionEvent::Commit { text, .. } => self.dispatch_text(tree, &text),
            _ => false,
        }
    }

    pub fn text_input(&self, tree: &Tree) -> Option<TextInputInfo> {
        let focus = tree.focus()?;
        if self.disabled.contains(&focus) {
            return None;
        }
        let mut info = self.controls.get(&focus)?.text_input()?;
        info.caret = tree.window_transform(focus).apply_rect(info.caret);
        Some(info)
    }

    pub fn captures_keys(&self, tree: &Tree) -> bool {
        tree.focus()
            .and_then(|focus| self.controls.get(&focus))
            .is_some_and(|control| control.captures_keys())
    }

    pub fn set_services(&mut self, services: Services) {
        self.services = services;
    }

    fn dispatch_shortcut(&mut self, tree: &mut Tree, key: Key) -> bool {
        let shortcut = Shortcut {
            key,
            modifiers: self.modifiers,
        };
        let modal = self.modal(tree);
        let mut owners: Vec<(Vec<usize>, NodeId)> = self
            .controls
            .iter()
            .filter(|(_, control)| control.window_shortcuts().contains(&shortcut))
            .map(|(node, _)| *node)
            .filter(|node| !self.disabled.contains(node) && tree.visible(*node) == Some(true))
            .filter(|node| modal.is_none_or(|modal| tree.is_within(*node, modal)))
            .filter_map(|node| Some((tree_path(tree, node)?, node)))
            .collect();
        crate::order::sort_by(&mut owners, Ord::cmp);
        owners.into_iter().any(|(_, node)| {
            self.deliver(
                tree,
                node,
                EventPhase::Target,
                &ControlEvent::Shortcut(shortcut),
            ) == EventReply::Stop
        })
    }

    pub fn focus_next(&mut self, tree: &mut Tree, reverse: bool) -> Option<NodeId> {
        let previous = tree.focus();
        let scope = self.modal(tree).unwrap_or(tree.root());
        let next = tree.focus_next_within(scope, reverse);
        if previous != next {
            self.notify_focus(tree, previous, next);
        }
        next
    }

    pub fn dispatch_text(&mut self, tree: &mut Tree, text: &str) -> bool {
        let Some(focus) = tree.focus() else {
            return false;
        };
        self.deliver(
            tree,
            focus,
            EventPhase::Target,
            &ControlEvent::Text(text.to_owned()),
        ) == EventReply::Stop
    }

    pub fn move_focus(&mut self, tree: &mut Tree, next: Option<NodeId>) {
        let previous = tree.focus();
        if previous == next || tree.set_focus(next).is_err() {
            return;
        }
        self.notify_focus(tree, previous, next);
    }

    fn notify_focus(&mut self, tree: &mut Tree, previous: Option<NodeId>, next: Option<NodeId>) {
        let focus = VisualState::FOCUSED.with(VisualState::FOCUS_VISIBLE);
        let before: Vec<(NodeId, VisualState)> = next
            .map(|node| (node, self.visual_state(tree, node).without(focus)))
            .into_iter()
            .collect();
        self.note_changes(tree, &before);
        if let Some(previous) = previous {
            self.deliver(
                tree,
                previous,
                EventPhase::Target,
                &ControlEvent::FocusChanged(false),
            );
            let _ = tree.invalidate(previous, Dirty::PAINT);
        }
        if let Some(next) = next {
            self.focus_from = previous;
            self.deliver(
                tree,
                next,
                EventPhase::Target,
                &ControlEvent::FocusChanged(true),
            );
            self.focus_from = None;
            let _ = tree.invalidate(next, Dirty::PAINT);
        }
    }

    fn layered(&self, tree: &Tree) -> Vec<NodeId> {
        let time = self.time;
        let mut layered: Vec<(Vec<usize>, NodeId)> = self
            .controls
            .iter()
            .filter(|(_, control)| is_active(control.as_ref(), time))
            .filter_map(|(node, _)| Some((tree_path(tree, *node)?, *node)))
            .collect();
        crate::order::sort_by(&mut layered, Ord::cmp);
        layered.into_iter().map(|(_, node)| node).collect()
    }

    fn paint_order(&self, tree: &Tree) -> Vec<NodeId> {
        let mut order = Vec::new();
        let mut stack = vec![tree.root()];
        while let Some(node) = stack.pop() {
            if tree.visible(node) == Some(false) {
                continue;
            }
            if self.controls.contains_key(&node) {
                order.push(node);
            }
            if let Some(children) = tree.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        order
    }

    pub fn visual_state(&self, tree: &Tree, node: NodeId) -> VisualState {
        VisualState::NONE
            .set(VisualState::HOVERED, self.hovered.first() == Some(&node))
            .set(VisualState::FOCUSED, tree.focus() == Some(node))
            .set(VisualState::FOCUS_VISIBLE, tree.focus_visible(node))
            .set(VisualState::DISABLED, self.disabled.contains(&node))
            .set(VisualState::INVALID, self.invalid.contains(&node))
    }

    pub fn paint(&self, tree: &Tree, list: &mut DisplayList, env: &HostEnv<'_>) {
        let order = self.paint_order(tree);
        for node in &order {
            let tokens = env.tokens(tree, *node);
            self.paint_node(tree, *node, list, env, &tokens);
        }
        self.paint_overlays(tree, list, env);
    }

    pub fn paint_node(
        &self,
        tree: &Tree,
        node: NodeId,
        list: &mut DisplayList,
        env: &HostEnv<'_>,
        tokens: &DesignTokens,
    ) -> bool {
        let (Some(control), Some(bounds)) = (self.controls.get(&node), tree.bounds(node)) else {
            return false;
        };
        list.push_clip(bounds);
        let state = self.visual_state(tree, node);
        let hot = self.is_hot(tree, node);
        let pointer = self.hover_pointer(tree, node);
        let earlier = self.cursor.replace(Cursor::Auto);
        let mut cx = PaintContext::new(list, bounds, tokens, env.styles, env.text)
            .rtl(env.direction == LayoutDirection::Rtl)
            .state(state)
            .time(env.time)
            .strings(&self.strings.0)
            .key_convention(self.keys.0);
        if let Some(point) = pointer {
            cx = cx.pointer(point, &self.cursor);
        } else {
            self.cursor.set(earlier);
        }
        let eased = self.transitions.begin(node, hot, state, env.time);
        if eased {
            cx = cx.transitions(&self.transitions);
        }
        if env.framed && state.focus_visible() && tree.focus() == Some(node) {
            self.framed_ring.set(None);
            cx = cx.framed(&self.framed_ring);
        }
        let group = cx
            .style(
                StyleQuery::new(ControlKind::Button, Slot::Root)
                    .state(VisualState::NONE.set(VisualState::DISABLED, state.disabled())),
            )
            .opacity;
        let faded = group < 1.0 && cx.list.push_opacity(group.clamp(0.0, 1.0)).is_ok();
        let mut cx = cx.dimmed(state.disabled());
        control.paint(&mut cx);
        if eased {
            self.transitions.end(hot);
        }
        if pointer.is_some()
            && self.cursor.get() == Cursor::Auto
            && tree.pointer_capture() == Some(node)
        {
            self.cursor.set(earlier);
        }
        if faded {
            let _ = list.pop_opacity();
        }
        let _ = list.pop_clip();
        true
    }

    fn hover_pointer(&self, tree: &Tree, node: NodeId) -> Option<Point> {
        let hovered = self.hovered.first() == Some(&node) || tree.pointer_capture() == Some(node);
        self.pointer_at
            .filter(|_| hovered)
            .map(|point| tree.local_point(node, point))
    }

    pub fn cursor(&self) -> Cursor {
        if self.hovered.is_empty() {
            Cursor::Auto
        } else {
            self.cursor.get()
        }
    }

    pub fn paint_overlays(&self, tree: &Tree, list: &mut DisplayList, env: &HostEnv<'_>) {
        let rtl = env.direction == LayoutDirection::Rtl;
        for node in self.layered(tree) {
            let (Some(control), Some(bounds)) = (self.controls.get(&node), tree.bounds(node))
            else {
                continue;
            };
            if control.overlay().is_none() && !control.animating(env.time) {
                continue;
            }
            let tokens = env.tokens(tree, node);
            let mut cx = PaintContext::new(list, bounds, &tokens, env.styles, env.text)
                .rtl(rtl)
                .state(self.visual_state(tree, node))
                .time(env.time)
                .strings(&self.strings.0)
                .key_convention(self.keys.0);
            let over = self
                .hover_pointer(tree, node)
                .filter(|point| control.overlay().is_some_and(|rect| rect.contains(*point)));
            if let Some(point) = over {
                self.cursor.set(Cursor::Auto);
                cx = cx.pointer(point, &self.cursor);
            }
            control.paint_overlay(&mut cx);
        }
    }

    pub fn set_value(&mut self, tree: &mut Tree, node: NodeId, value: &ControlValue) -> bool {
        let taken = self
            .controls
            .get_mut(&node)
            .is_some_and(|control| control.set_value(value));
        if taken {
            Self::mark(tree, node);
        }
        taken
    }

    pub fn set_open(&mut self, tree: &mut Tree, node: NodeId, open: bool) -> bool {
        let time = self.time;
        let taken = self
            .controls
            .get_mut(&node)
            .is_some_and(|control| control.set_open(open, time));
        if taken {
            Self::mark(tree, node);
            self.sync_modal(tree);
        }
        taken
    }

    fn mark(tree: &mut Tree, node: NodeId) {
        for flag in [Dirty::LAYOUT, Dirty::PAINT, Dirty::SEMANTICS] {
            let _ = tree.invalidate(node, flag);
        }
    }

    pub fn advance(&mut self, tree: &mut Tree, time: f64) -> bool {
        self.time = time;
        let ended = self
            .transitions
            .finish(time, |node| self.is_hot(tree, node));
        for node in &ended {
            let _ = tree.invalidate(*node, Dirty::PAINT);
        }
        let due: Vec<NodeId> = self
            .layered(tree)
            .into_iter()
            .filter(|node| {
                self.controls
                    .get(node)
                    .and_then(|control| control.deadline())
                    .is_some_and(|deadline| deadline <= time)
            })
            .collect();
        for node in &due {
            self.deliver(tree, *node, EventPhase::Target, &ControlEvent::Timer);
        }
        !due.is_empty() || !ended.is_empty()
    }

    pub fn set_window_visible(&mut self, tree: &mut Tree, visible: bool) {
        let mut nodes: Vec<NodeId> = self.controls.keys().copied().collect();
        nodes.sort_unstable();
        let event = ControlEvent::WindowVisible(visible);
        for node in nodes {
            self.deliver(tree, node, EventPhase::Target, &event);
        }
    }

    pub fn next_deadline(&self, tree: &Tree) -> Option<f64> {
        self.layered(tree)
            .into_iter()
            .filter_map(|node| self.controls.get(&node)?.deadline())
            .reduce(f64::min)
    }

    pub fn animating(&self, tree: &Tree, time: f64) -> bool {
        self.controls
            .iter()
            .any(|(node, control)| tree.visible(*node) == Some(true) && control.animating(time))
            || self
                .transitions
                .running(time, |node| tree.visible(node) == Some(true))
    }

    pub fn take_messages(&mut self) -> Vec<(NodeId, ControlMessage)> {
        std::mem::take(&mut self.messages)
    }

    pub fn take_announcements(&mut self) -> Vec<(String, AnnouncementPriority)> {
        std::mem::take(&mut self.announcements)
    }

    pub fn sync_semantics(
        &self,
        tree: &mut Tree,
        semantics: &mut SemanticTree,
        force: bool,
    ) -> Result<Vec<SemanticChange>, SemanticError> {
        let mut changes = Vec::new();
        for (node, control) in &self.controls {
            let dirty = tree.take_dirty(*node).unwrap_or(Dirty::NONE);
            if force || dirty.contains(Dirty::SEMANTICS) {
                let mut semantic = control.semantics_in(&self.strings.0);
                if self.disabled.contains(node) {
                    semantic.state.disabled = true;
                    semantic.actions.clear();
                }
                semantic.state.invalid |= self.invalid.contains(node);
                let change = semantics.set(*node, semantic, tree)?;
                if change != SemanticChange::None {
                    changes.push(change);
                }
                changes.extend(semantics.set_parts(*node, self.parts(*node))?);
            }
            let rest = [Dirty::LAYOUT, Dirty::PAINT]
                .into_iter()
                .filter(|flag| dirty.contains(*flag));
            for flag in rest {
                let _ = tree.invalidate(*node, flag);
            }
        }
        Ok(changes)
    }

    pub fn parts(&self, node: NodeId) -> SemanticParts {
        let mut parts = SemanticParts::new();
        if let Some(control) = self.controls.get(&node) {
            control.semantic_parts(&self.strings.0, &mut parts);
            if self.disabled.contains(&node) {
                parts.disable();
            }
        }
        parts
    }

    pub fn perform_part(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        part: u64,
        action: SemanticAction,
    ) -> bool {
        let parts = self.parts(node);
        let focused = parts.focused().map(|position| parts.parts()[position].key);
        let Some(part) = parts
            .get(part)
            .filter(|part| part.node.actions.contains(&action))
        else {
            return false;
        };
        if action != SemanticAction::Activate {
            let item = part.item_index;
            if item.is_some_and(|index| {
                self.act(tree, node, |control, context| {
                    control.perform_item(context, index, action)
                })
            }) {
                return true;
            }
            return focused == Some(part.key) && self.perform(tree, node, action, None);
        }
        let position = part.bounds.center();
        let button = PointerButton::Primary;
        self.dispatch_pointer(tree, PointerEvent::Down { position, button });
        self.dispatch_pointer(tree, PointerEvent::Up { position, button });
        true
    }

    pub fn perform(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        self.act(tree, node, |control, context| {
            control.semantics().actions.contains(&action) && control.perform(context, action, value)
        })
    }

    fn act(
        &mut self,
        tree: &mut Tree,
        node: NodeId,
        act: impl FnOnce(&mut dyn CustomControl, &mut ControlContext<'_>) -> bool,
    ) -> bool {
        if self.disabled.contains(&node) {
            return false;
        }
        let Some(control) = self.controls.get_mut(&node) else {
            return false;
        };
        let mut context = ControlContext {
            node,
            tree,
            phase: EventPhase::Target,
            time: self.time,
            modifiers: self.modifiers,
            key_convention: self.keys.0,
            pointer: self.pointer,
            services: &self.services,
            messages: &mut self.messages,
            announcements: &mut self.announcements,
            feedback: &*self.feedback.0,
            strings: &self.strings.0,
            focus_from: None,
        };
        let done = act(control.as_mut(), &mut context);
        self.sync_modal(tree);
        done
    }
}

fn is_active(control: &dyn CustomControl, time: f64) -> bool {
    control.overlay().is_some()
        || control.modal()
        || control.deadline().is_some()
        || control.animating(time)
}

fn tree_path(tree: &Tree, node: NodeId) -> Option<Vec<usize>> {
    let mut path = Vec::new();
    let mut current = node;
    while let Some(parent) = tree.parent(current) {
        if tree.visible(current) != Some(true) {
            return None;
        }
        let index = tree
            .children(parent)?
            .iter()
            .position(|child| *child == current)?;
        path.push(index);
        current = parent;
    }
    if current != tree.root() || tree.visible(current) == Some(false) {
        return None;
    }
    path.reverse();
    Some(path)
}
