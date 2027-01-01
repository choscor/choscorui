use super::menu_popup::{CommandResult, MenuPopup};
use crate::custom::{ControlContext, ControlEvent, ControlMessage, CustomControl, MeasureContext};
use crate::hosted::{self, Parts};
use crate::menu::{MenuItem, MenuResponse};
use crate::popup::gap_anchor;
use crate::style::{ControlKind, PaintContext, Slot, StyleQuery, TextAlign, VisualState};
use crate::{CommandId, CommandState, Shortcut};
use choscorui_core::{
    EventPhase, EventReply, Key, KeyEvent, Localizer, Measured, Path, Point, PointerButton,
    PointerEvent, Rect, SemanticAction, SemanticNode, SemanticParts, SemanticRole, Size,
    StrokeStyle, menu_mnemonic,
};

pub struct ContextMenu {
    name: String,
    hint: String,
    popup: MenuPopup,
    enabled: bool,
    center: Point,
}

impl ContextMenu {
    pub fn new(name: impl Into<String>, hint: impl Into<String>, items: Vec<MenuItem>) -> Self {
        Self {
            name: name.into(),
            hint: hint.into(),
            popup: MenuPopup::new(items),
            enabled: true,
            center: Point::new(0.0, 0.0),
        }
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    pub fn set_command(&mut self, command: CommandId, state: CommandState) -> CommandResult {
        self.popup.set_command(command, state)
    }

    pub fn command(&self, command: CommandId) -> Option<CommandState> {
        self.popup.commands.state(command).ok()
    }

    fn open(&mut self, cx: &mut ControlContext<'_>, at: Point, keyboard: bool) {
        let was_open = self.popup.is_open();
        self.popup
            .open(Rect::new(at, Size::ZERO), cx.time(), keyboard);
        if !was_open {
            cx.emit(ControlMessage::OpenChanged(true));
        }
        cx.request_paint();
        cx.request_semantics();
    }

    fn dismiss(&mut self, cx: &mut ControlContext<'_>) -> EventReply {
        let open = self.popup.is_open();
        if open {
            self.popup.close(cx.time());
            cx.emit(ControlMessage::OpenChanged(false));
            cx.request_paint();
            cx.request_semantics();
        }
        hosted::dismissed(cx, open)
    }

    fn respond(&mut self, cx: &mut ControlContext<'_>, response: MenuResponse) {
        if self.popup.finish(cx, response) {
            cx.emit(ControlMessage::OpenChanged(false));
        }
        cx.request_paint();
        cx.request_semantics();
    }
}

impl CustomControl for ContextMenu {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let area = cx.style(StyleQuery::new(ControlKind::Menu, Slot::Placeholder));
        let text = cx.text.width(&self.hint, &area.text) + area.padding.horizontal();
        Measured {
            size: Size::new(area.min_width.max(text), area.min_height),
            baseline: None,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        let content = cx.style(StyleQuery::new(ControlKind::Menu, Slot::Content));
        self.popup.arrange(cx, content.min_width);
        self.center = bounds.center();
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let bounds = cx.bounds();
        if let ControlEvent::Pointer(pointer) = event
            && self.popup.wheel(pointer)
        {
            cx.request_paint();
            return EventReply::Stop;
        }
        match event {
            ControlEvent::Pointer(PointerEvent::Down { position, button }) => {
                if self.popup.pointer(*position, false).is_some() {
                    return EventReply::Stop;
                }
                let secondary = cx.opens_context_menu(*button);
                if secondary && bounds.contains(*position) {
                    cx.request_focus();
                    self.open(cx, *position, false);
                    return EventReply::Stop;
                }
                self.dismiss(cx)
            }
            ControlEvent::Pointer(PointerEvent::Move { position }) if self.popup.is_open() => {
                self.popup.pointer(*position, false);
                cx.request_paint();
                cx.request_semantics();
                EventReply::Continue
            }
            ControlEvent::Pointer(PointerEvent::Up { position, .. }) if self.popup.is_open() => {
                match self.popup.pointer(*position, true) {
                    Some(response) => {
                        self.respond(cx, response);
                        EventReply::Stop
                    }
                    None => EventReply::Continue,
                }
            }
            ControlEvent::Key(KeyEvent::Down { key, .. }) if !cx.modifiers().is_chord() => {
                if !self.popup.is_open() {
                    let shortcut = Shortcut {
                        key: *key,
                        modifiers: cx.modifiers(),
                    };
                    let opens =
                        matches!(key, Key::Enter | Key::Space) || shortcut.opens_context_menu();
                    if opens {
                        self.open(cx, bounds.center(), true);
                        return EventReply::Stop;
                    }
                    return EventReply::Continue;
                }
                if *key == Key::Tab {
                    self.dismiss(cx);
                    return EventReply::Continue;
                }
                let response = self.popup.key(*key, cx.time());
                self.respond(cx, response);
                EventReply::Stop
            }
            ControlEvent::Dismiss | ControlEvent::FocusChanged(false) => self.dismiss(cx),
            ControlEvent::Hover(false) => {
                if self.popup.menu.leave() {
                    cx.request_paint();
                    cx.request_semantics();
                }
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = cx.state.set(VisualState::OPEN, self.popup.is_open());
        let mut area = cx.style(StyleQuery::new(ControlKind::Menu, Slot::Placeholder).state(state));
        let width = std::mem::take(&mut area.border_width);
        let edge = Path::rounded_rect(cx.bounds.inset(width / 2.0), area.radius.top_start);
        let stroke = StrokeStyle {
            dash: vec![cx.tokens.spacing; 2],
            ..StrokeStyle::new(width)
        };
        let (border, hint) = (area.border, &self.hint);
        cx.slot(cx.bounds, &area, |cx, inner| {
            if width > 0.0 {
                let _ = cx.list.stroke_path(edge, border.into(), stroke);
            }
            cx.label(inner, hint, &area, TextAlign::Center);
        });
    }

    fn overlay(&self) -> Option<Rect> {
        self.popup.frame()
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        self.popup.paint(cx);
    }

    fn animating(&self, time: f64) -> bool {
        self.popup.animating(time)
    }

    fn semantics(&self) -> SemanticNode {
        let actions = if self.enabled {
            vec![SemanticAction::ShowMenu, SemanticAction::Focus]
        } else {
            Vec::new()
        };
        let mut node = hosted::node(SemanticRole::Group, &self.name, actions);
        node.value = Some(self.hint.clone());
        node.state.expanded = Some(self.popup.is_open());
        node.state.disabled = !self.enabled;
        node
    }

    fn semantic_parts(&self, _strings: &Localizer, parts: &mut SemanticParts) {
        self.popup.semantic_parts(None, parts);
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        match action {
            SemanticAction::ShowMenu => {
                let center = cx.bounds().center();
                self.open(cx, center, true);
                true
            }
            SemanticAction::Focus => {
                cx.request_focus();
                true
            }
            _ => false,
        }
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.popup.reveal = Default::default();
        }
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        if !open {
            self.popup.close(time);
        } else if !self.enabled {
            return false;
        } else if !self.popup.is_open() {
            self.popup
                .open(Rect::new(self.center, Size::ZERO), time, true);
        }
        true
    }
}

struct BarMenu {
    title: String,
    popup: MenuPopup,
}

pub struct Menubar {
    name: String,
    menus: Vec<BarMenu>,
    triggers: Vec<Rect>,
    current: usize,
    open: Option<usize>,
    parts: Parts,
    enabled: bool,
    rtl: bool,
    offset: f64,
}

impl Menubar {
    pub fn new(name: impl Into<String>, menus: Vec<(String, Vec<MenuItem>)>) -> Self {
        Self {
            name: name.into(),
            menus: menus
                .into_iter()
                .map(|(title, items)| BarMenu {
                    title,
                    popup: MenuPopup::new(items),
                })
                .collect(),
            triggers: Vec::new(),
            current: 0,
            open: None,
            parts: Parts::default(),
            enabled: true,
            rtl: false,
            offset: 0.0,
        }
    }

    pub fn open_menu(&self) -> Option<usize> {
        self.open
    }

    pub fn set_command(&mut self, command: CommandId, state: CommandState) -> CommandResult {
        let mut result = Err(crate::CommandError::UnknownId);
        for menu in &mut self.menus {
            if menu.popup.set_command(command, state).is_ok() {
                result = Ok(());
            }
        }
        result
    }

    pub fn command(&self, command: CommandId) -> Option<CommandState> {
        self.menus
            .iter()
            .find_map(|menu| menu.popup.commands.state(command).ok())
    }

    fn query(slot: Slot, state: VisualState) -> StyleQuery {
        StyleQuery::new(ControlKind::Menubar, slot).state(state)
    }

    fn anchor(&self, index: usize) -> Rect {
        gap_anchor(self.triggers[index], self.offset, None)
    }

    fn show(&mut self, index: usize, time: f64, keyboard: bool) -> bool {
        if index >= self.menus.len() || index >= self.triggers.len() {
            return false;
        }
        if let Some(old) = self.open.filter(|old| *old != index) {
            self.menus[old].popup.close(f64::NEG_INFINITY);
        }
        let anchor = self.anchor(index);
        self.menus[index].popup.open(anchor, time, keyboard);
        self.open = Some(index);
        self.current = index;
        true
    }

    fn hide(&mut self, time: f64) -> bool {
        let Some(index) = self.open.take() else {
            return false;
        };
        self.menus[index].popup.close(time);
        true
    }

    fn open_at(&mut self, cx: &mut ControlContext<'_>, index: usize, keyboard: bool) {
        let was_open = self.open.is_some();
        if !self.show(index, cx.time(), keyboard) {
            return;
        }
        if !was_open {
            cx.emit(ControlMessage::OpenChanged(true));
        }
        cx.request_paint();
        cx.request_semantics();
    }

    fn dismiss(&mut self, cx: &mut ControlContext<'_>) -> EventReply {
        let closed = self.hide(cx.time());
        if closed {
            cx.emit(ControlMessage::OpenChanged(false));
            cx.request_paint();
            cx.request_semantics();
        }
        hosted::dismissed(cx, closed)
    }

    fn respond(&mut self, cx: &mut ControlContext<'_>, index: usize, response: MenuResponse) {
        if self.menus[index].popup.finish(cx, response) {
            self.open = None;
            cx.emit(ControlMessage::OpenChanged(false));
        }
        cx.request_paint();
        cx.request_semantics();
    }

    fn key(&mut self, cx: &mut ControlContext<'_>, key: Key) -> EventReply {
        if cx.modifiers().is_chord() {
            return EventReply::Continue;
        }
        let count = self.menus.len();
        let Some(index) = self.open else {
            if let Some(next) = hosted::rove(key, self.current, count, true, self.rtl) {
                self.current = next;
                cx.request_paint();
                cx.request_semantics();
                return EventReply::Stop;
            }
            return match key {
                Key::Enter | Key::Space | Key::ArrowDown => {
                    self.open_at(cx, self.current, true);
                    EventReply::Stop
                }
                Key::Character(character) => {
                    let wanted = character.to_lowercase().next();
                    match self
                        .menus
                        .iter()
                        .position(|menu| menu_mnemonic(&menu.title) == wanted)
                    {
                        Some(index) => {
                            self.open_at(cx, index, true);
                            EventReply::Stop
                        }
                        None => EventReply::Continue,
                    }
                }
                _ => EventReply::Continue,
            };
        };
        let popup = &mut self.menus[index].popup;
        let on_submenu = popup.menu.highlighted().is_some_and(|at| {
            matches!(
                popup.menu.level_items(popup.menu.depth() - 1).get(at),
                Some(MenuItem::Submenu { .. })
            )
        });
        let nested = popup.menu.depth() > 1;
        match key.in_reading_order(self.rtl) {
            Key::Tab => {
                self.dismiss(cx);
                EventReply::Continue
            }
            Key::Escape if !nested => {
                self.dismiss(cx);
                EventReply::Stop
            }
            Key::ArrowRight if on_submenu => self.forward(cx, index, key),
            Key::ArrowLeft if nested => self.forward(cx, index, key),
            Key::ArrowLeft | Key::ArrowRight => {
                if let Some(next) = hosted::rove(key, index, count, true, self.rtl) {
                    self.open_at(cx, next, true);
                }
                EventReply::Stop
            }
            _ => self.forward(cx, index, key),
        }
    }

    fn forward(&mut self, cx: &mut ControlContext<'_>, index: usize, key: Key) -> EventReply {
        let popup = &mut self.menus[index].popup;
        let response = popup.key(key, cx.time());
        self.respond(cx, index, response);
        EventReply::Stop
    }

    fn pointer(&mut self, cx: &mut ControlContext<'_>, event: &PointerEvent) -> EventReply {
        let position = event.position();
        if let Some(index) = self.open
            && self.menus[index].popup.wheel(event)
        {
            cx.request_paint();
            return EventReply::Stop;
        }
        if let Some(index) = self.open
            && let Some(response) = self.menus[index]
                .popup
                .pointer(position, matches!(event, PointerEvent::Up { .. }))
        {
            if matches!(event, PointerEvent::Up { .. }) {
                self.respond(cx, index, response);
            } else {
                cx.request_paint();
                cx.request_semantics();
            }
            return EventReply::Stop;
        }
        let trigger = hosted::hit(&self.triggers, position);
        match *event {
            PointerEvent::Down {
                button: PointerButton::Primary,
                ..
            } => match trigger {
                Some(index) if self.open == Some(index) => {
                    self.dismiss(cx);
                    EventReply::Stop
                }
                Some(index) => {
                    cx.request_focus();
                    self.open_at(cx, index, false);
                    EventReply::Stop
                }
                None => self.dismiss(cx),
            },
            PointerEvent::Move { .. } => {
                if let (Some(open), Some(index)) = (self.open, trigger)
                    && open != index
                {
                    self.open_at(cx, index, false);
                }
                if self.open.is_some() {
                    cx.request_paint();
                    cx.request_semantics();
                }
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }
}

impl CustomControl for Menubar {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let root = cx.style(Self::query(Slot::Root, VisualState::NONE));
        let trigger = cx.style(Self::query(Slot::Trigger, VisualState::NONE));
        let titles: f64 = self
            .menus
            .iter()
            .map(|menu| cx.text.width(&menu.title, &trigger.text) + trigger.padding.horizontal())
            .sum();
        let gaps = root.gap * self.menus.len().saturating_sub(1) as f64;
        let height = (trigger.text.line_height + trigger.padding.vertical())
            .max(root.min_height - root.padding.vertical())
            + root.padding.vertical();
        Measured {
            size: Size::new(titles + gaps + root.padding.horizontal(), height),
            baseline: None,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        let root = cx.style(Self::query(Slot::Root, VisualState::NONE));
        let trigger = cx.style(Self::query(Slot::Trigger, VisualState::NONE));
        let content = cx.style(Self::query(Slot::Content, VisualState::NONE));
        self.rtl = cx.rtl();
        self.offset = cx.tokens.spacing;
        let top = bounds.origin.y + root.padding.block_start;
        let height = bounds.size.height - root.padding.vertical();
        let mut x = if self.rtl {
            bounds.max_x() - root.padding.inline_start
        } else {
            bounds.origin.x + root.padding.inline_start
        };
        self.triggers = self
            .menus
            .iter()
            .map(|menu| {
                let width =
                    cx.text.width(&menu.title, &trigger.text) + trigger.padding.horizontal();
                if self.rtl {
                    x -= width;
                    let rect = Rect::from_xywh(x, top, width, height);
                    x -= root.gap;
                    rect
                } else {
                    let rect = Rect::from_xywh(x, top, width, height);
                    x += width + root.gap;
                    rect
                }
            })
            .collect();
        for menu in &mut self.menus {
            menu.popup.arrange(cx, content.min_width);
        }
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let triggers = &self.triggers;
        self.parts
            .track(cx, event, |point| hosted::hit(triggers, point));
        match event {
            ControlEvent::Pointer(pointer) => self.pointer(cx, pointer),
            ControlEvent::Key(KeyEvent::Down { key, .. }) => self.key(cx, *key),
            ControlEvent::Dismiss | ControlEvent::FocusChanged(false) => self.dismiss(cx),
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let host = cx.state;
        let root = cx.style(Self::query(
            Slot::Root,
            host.set(VisualState::HOVERED, false),
        ));
        cx.slot(cx.bounds, &root, |_, _| {});
        for (index, (menu, rect)) in self.menus.iter().zip(&self.triggers).enumerate() {
            let current = index == self.current;
            let state = self
                .parts
                .state(index, host)
                .set(VisualState::OPEN, self.open == Some(index))
                .set(
                    VisualState::HIGHLIGHTED,
                    current && host.focused() && self.open.is_none(),
                )
                .set(VisualState::FOCUS_VISIBLE, current && host.focus_visible());
            let style = cx.style(Self::query(Slot::Trigger, state));
            cx.slot(*rect, &style, |cx, inner| {
                cx.label(inner, &menu.title, &style, TextAlign::Center);
            });
        }
    }

    fn overlay(&self) -> Option<Rect> {
        self.open.and_then(|index| self.menus[index].popup.frame())
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        for menu in &self.menus {
            menu.popup.paint(cx);
        }
    }

    fn animating(&self, time: f64) -> bool {
        self.menus.iter().any(|menu| menu.popup.animating(time))
    }

    fn semantics(&self) -> SemanticNode {
        let actions = if self.enabled {
            vec![
                SemanticAction::ShowMenu,
                if self.open.is_some() {
                    SemanticAction::Collapse
                } else {
                    SemanticAction::Expand
                },
                SemanticAction::Focus,
            ]
        } else {
            Vec::new()
        };
        let mut node = hosted::node(SemanticRole::MenuBar, &self.name, actions);
        node.state.expanded = Some(self.open.is_some());
        node.state.disabled = !self.enabled;
        node
    }

    fn semantic_parts(&self, _strings: &Localizer, parts: &mut SemanticParts) {
        for (index, (menu, bounds)) in self.menus.iter().zip(&self.triggers).enumerate() {
            let open = self.open == Some(index);
            let title = parts.push(None, SemanticRole::MenuBarItem, &menu.title, *bounds);
            title.node.state.expanded = Some(open);
            title.node.state.selected = Some(index == self.current);
            title.node.actions.push(SemanticAction::Activate);
            let position = parts.len() - 1;
            if index == self.current {
                parts.set_focused(Some(position));
            }
            if open {
                menu.popup.semantic_parts(Some(position), parts);
            }
        }
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        match action {
            SemanticAction::ShowMenu | SemanticAction::Expand => {
                self.open_at(cx, self.current, true);
                true
            }
            SemanticAction::Collapse => {
                self.dismiss(cx);
                true
            }
            SemanticAction::Focus => {
                cx.request_focus();
                true
            }
            _ => false,
        }
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.open = None;
            self.parts.clear();
            for menu in &mut self.menus {
                menu.popup.reveal = Default::default();
            }
        }
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        if !open {
            self.hide(time);
            return true;
        }
        if !self.enabled {
            return false;
        }
        self.open.is_some() || self.show(self.current, time, true)
    }
}
