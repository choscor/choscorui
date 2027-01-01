use crate::custom::{ControlContext, ControlEvent, ControlMessage, CustomControl, MeasureContext};
use crate::hosted::{self, Parts, Reveal};
use crate::menu::MenuResponse;
use crate::overlay::menu_popup::{CommandResult, MenuPopup};
use crate::popup::Placement;
use crate::style::fill_area;
use crate::style::{ControlKind, PaintContext, Sides, Slot, StyleQuery, TextAlign, VisualState};
use crate::{CommandId, CommandRegistry, CommandState, MenuItem};
use choscorui_core::{
    AnnouncementPriority, EventPhase, EventReply, Icon, Key, KeyEvent, LayoutDirection, Localizer,
    Measured, NodeId, Point, PointerButton, PointerEvent, Rect, SemanticNode, SemanticParts,
    SemanticRole, SemanticState, Size,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolbarArea {
    Top,
    Bottom,
    Left,
    Right,
}

impl ToolbarArea {
    pub fn start(direction: LayoutDirection) -> Self {
        match direction {
            LayoutDirection::Ltr => Self::Left,
            LayoutDirection::Rtl => Self::Right,
        }
    }
    pub fn end(direction: LayoutDirection) -> Self {
        match direction {
            LayoutDirection::Ltr => Self::Right,
            LayoutDirection::Rtl => Self::Left,
        }
    }
    fn horizontal(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolbarItemKind {
    Command {
        command: CommandId,
        label: String,
    },
    Control {
        node: NodeId,
        label: String,
        length: f64,
    },
    Separator,
    FlexibleSpace,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolbarItem {
    pub key: String,
    pub kind: ToolbarItemKind,
    pub visible: bool,
    pub icon: Option<Icon>,
}

impl ToolbarItem {
    pub fn command(key: impl Into<String>, label: impl Into<String>, command: CommandId) -> Self {
        Self::of(
            key,
            ToolbarItemKind::Command {
                command,
                label: label.into(),
            },
        )
    }
    fn of(key: impl Into<String>, kind: ToolbarItemKind) -> Self {
        Self {
            key: key.into(),
            kind,
            visible: true,
            icon: None,
        }
    }
    #[must_use]
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn control(
        key: impl Into<String>,
        label: impl Into<String>,
        node: NodeId,
        length: f64,
    ) -> Self {
        Self::of(
            key,
            ToolbarItemKind::Control {
                node,
                label: label.into(),
                length,
            },
        )
    }
    pub fn separator(key: impl Into<String>) -> Self {
        Self::of(key, ToolbarItemKind::Separator)
    }
    pub fn flexible_space(key: impl Into<String>) -> Self {
        Self::of(key, ToolbarItemKind::FlexibleSpace)
    }
    fn focusable(&self, commands: &CommandRegistry) -> bool {
        match &self.kind {
            ToolbarItemKind::Command { command, .. } => {
                commands.state(*command).is_ok_and(|state| state.enabled)
            }
            ToolbarItemKind::Control { .. } => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolbarLayout {
    pub rect: Rect,
    pub items: Vec<(usize, Rect)>,
    pub overflow: Vec<usize>,
    pub overflow_button: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct Toolbar {
    pub name: String,
    items: Vec<ToolbarItem>,
    area: ToolbarArea,
    pub thickness: f64,
    pub button_length: f64,
    pub spacing: f64,
    separator: f64,
    focused: Option<usize>,
    chevron: bool,
    parts: Parts,
}

const CHEVRON: usize = usize::MAX;

impl Toolbar {
    pub fn new(name: impl Into<String>, items: Vec<ToolbarItem>) -> Self {
        Self {
            name: name.into(),
            items,
            area: ToolbarArea::Top,
            thickness: 40.0,
            button_length: 32.0,
            spacing: 4.0,
            separator: 9.0,
            focused: None,
            chevron: false,
            parts: Parts::default(),
        }
    }
    pub fn items(&self) -> &[ToolbarItem] {
        &self.items
    }
    pub fn area(&self) -> ToolbarArea {
        self.area
    }
    pub fn move_to(&mut self, area: ToolbarArea) {
        self.area = area;
    }
    pub fn set_item_visible(&mut self, key: &str, visible: bool) -> bool {
        match self.items.iter_mut().find(|item| item.key == key) {
            Some(item) => {
                item.visible = visible;
                if !visible && self.focused.is_some_and(|f| self.items[f].key == key) {
                    self.focused = None;
                }
                true
            }
            None => false,
        }
    }
    pub fn set_order(&mut self, keys: &[&str]) {
        let mut ordered = Vec::with_capacity(self.items.len());
        for key in keys {
            if let Some(index) = self.items.iter().position(|item| item.key == *key) {
                ordered.push(self.items.remove(index));
            }
        }
        ordered.append(&mut self.items);
        self.items = ordered;
        self.focused = None;
    }

    fn item_length(&self, item: &ToolbarItem) -> f64 {
        match &item.kind {
            ToolbarItemKind::Command { .. } => self.button_length,
            ToolbarItemKind::Control { length, .. } => *length,
            ToolbarItemKind::Separator => self.separator,
            ToolbarItemKind::FlexibleSpace => 0.0,
        }
    }

    pub fn layout(&self, rect: Rect, direction: LayoutDirection) -> ToolbarLayout {
        let horizontal = self.area.horizontal();
        let total = if horizontal {
            rect.size.width
        } else {
            rect.size.height
        } - 2.0 * self.spacing;
        let visible: Vec<usize> = (0..self.items.len())
            .filter(|index| self.items[*index].visible)
            .collect();
        let needed: f64 = visible
            .iter()
            .map(|index| self.item_length(&self.items[*index]) + self.spacing)
            .sum::<f64>()
            - self.spacing;
        let mut placed = Vec::new();
        let mut overflow = Vec::new();
        let chevron = self.button_length * 0.6;
        let mut budget = if needed > total {
            total - chevron - self.spacing
        } else {
            total
        };
        for index in &visible {
            let length = self.item_length(&self.items[*index]);
            if overflow.is_empty() && length <= budget {
                placed.push((*index, length));
                budget -= length + self.spacing;
            } else if !matches!(
                self.items[*index].kind,
                ToolbarItemKind::Separator | ToolbarItemKind::FlexibleSpace
            ) {
                overflow.push(*index);
            }
        }
        if !overflow.is_empty() {
            while placed.last().is_some_and(|(index, _)| {
                matches!(
                    self.items[*index].kind,
                    ToolbarItemKind::Separator | ToolbarItemKind::FlexibleSpace
                )
            }) {
                placed.pop();
            }
        }
        let spaces = placed
            .iter()
            .filter(|(index, _)| self.items[*index].kind == ToolbarItemKind::FlexibleSpace)
            .count();
        let extra = if overflow.is_empty() && spaces > 0 && horizontal {
            (budget + self.spacing).max(0.0) / spaces as f64
        } else {
            0.0
        };
        let mut offset = self.spacing;
        let mut items = Vec::new();
        for (index, mut length) in placed {
            if self.items[index].kind == ToolbarItemKind::FlexibleSpace {
                length += extra;
            }
            let item_rect = if horizontal {
                Rect::new(
                    Point::new(rect.origin.x + offset, rect.origin.y),
                    Size::new(length, rect.size.height),
                )
            } else {
                Rect::new(
                    Point::new(rect.origin.x, rect.origin.y + offset),
                    Size::new(rect.size.width, length),
                )
            };
            items.push((index, item_rect));
            offset += length + self.spacing;
        }
        let mut overflow_button = (!overflow.is_empty()).then(|| {
            if horizontal {
                Rect::new(
                    Point::new(rect.max_x() - self.spacing - chevron, rect.origin.y),
                    Size::new(chevron, rect.size.height),
                )
            } else {
                Rect::new(
                    Point::new(rect.origin.x, rect.max_y() - self.spacing - chevron),
                    Size::new(rect.size.width, chevron),
                )
            }
        });
        if horizontal && direction == LayoutDirection::Rtl {
            let mirror = |r: Rect| {
                Rect::new(
                    Point::new(rect.min_x() + rect.max_x() - r.max_x(), r.origin.y),
                    r.size,
                )
            };
            for (_, item_rect) in &mut items {
                *item_rect = mirror(*item_rect);
            }
            overflow_button = overflow_button.map(mirror);
        }
        ToolbarLayout {
            rect,
            items,
            overflow,
            overflow_button,
        }
    }

    pub fn overflow_menu(
        &self,
        layout: &ToolbarLayout,
        control_command: CommandId,
    ) -> Vec<MenuItem> {
        layout
            .overflow
            .iter()
            .filter_map(|index| match &self.items[*index].kind {
                ToolbarItemKind::Command { command, label } => {
                    Some(MenuItem::action(label.clone(), *command))
                }
                ToolbarItemKind::Control { label, .. } => {
                    Some(MenuItem::action(label.clone(), control_command))
                }
                _ => None,
            })
            .collect()
    }

    pub fn focused(&self) -> Option<usize> {
        self.focused
    }

    pub fn handle_key(
        &mut self,
        key: Key,
        layout: &ToolbarLayout,
        commands: &CommandRegistry,
        direction: LayoutDirection,
    ) -> Option<CommandId> {
        let order: Vec<usize> = layout
            .items
            .iter()
            .map(|(index, _)| *index)
            .filter(|index| self.items[*index].focusable(commands))
            .collect();
        if order.is_empty() {
            self.focused = None;
            return None;
        }
        let current = self
            .focused
            .and_then(|focused| order.iter().position(|index| *index == focused));
        let rtl = direction == LayoutDirection::Rtl && self.area.horizontal();
        let key = key.in_reading_order(rtl);
        let (next, previous) = if self.area.horizontal() {
            (Key::ArrowRight, Key::ArrowLeft)
        } else {
            (Key::ArrowDown, Key::ArrowUp)
        };
        let position = match key {
            Key::Home => 0,
            Key::End => order.len() - 1,
            k if k == next => current.map_or(0, |c| (c + 1) % order.len()),
            k if k == previous => {
                current.map_or(order.len() - 1, |c| (c + order.len() - 1) % order.len())
            }
            Key::Enter | Key::Space => {
                let index = order[current?];
                return match &self.items[index].kind {
                    ToolbarItemKind::Command { command, .. } => {
                        commands.activate(*command).ok().flatten()
                    }
                    _ => None,
                };
            }
            _ => return None,
        };
        self.focused = Some(order[position]);
        self.chevron = false;
        None
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        layout: &ToolbarLayout,
        commands: &CommandRegistry,
        focus_visible: bool,
    ) {
        let query = |slot| StyleQuery::new(ControlKind::Toolbar, slot);
        let mut bar = cx.style(query(Slot::Root));
        bar.border_sides = match self.area {
            ToolbarArea::Top => Sides::BOTTOM,
            ToolbarArea::Bottom => Sides::TOP,
            ToolbarArea::Left if cx.rtl => Sides::START,
            ToolbarArea::Left => Sides::END,
            ToolbarArea::Right if cx.rtl => Sides::END,
            ToolbarArea::Right => Sides::START,
        };
        cx.slot(layout.rect, &bar, |_, _| {});
        let horizontal = self.area.horizontal();
        let host = cx.state;
        for (index, rect) in &layout.items {
            match &self.items[*index].kind {
                ToolbarItemKind::Command { command, label } => {
                    let own = commands.state(*command).unwrap_or(CommandState {
                        enabled: false,
                        checked: false,
                    });
                    let state = self
                        .parts
                        .state(*index, host)
                        .set(VisualState::DISABLED, host.disabled() || !own.enabled)
                        .set(VisualState::CHECKED, own.checked)
                        .set(
                            VisualState::FOCUS_VISIBLE,
                            focus_visible && self.focused == Some(*index),
                        );
                    let style = cx.style(query(Slot::Item).state(state));
                    let icon = self.items[*index].icon;
                    cx.slot(*rect, &style, |cx, inner| match icon {
                        Some(icon) => cx.icon(inner, icon, &style),
                        None => {
                            cx.label(inner, label, &style, TextAlign::Center);
                        }
                    });
                }
                ToolbarItemKind::Separator => {
                    let rule = cx.style(query(Slot::Separator));
                    let center = rect.center();
                    let line = if horizontal {
                        Rect::from_xywh(
                            center.x - rule.min_width / 2.0,
                            rect.origin.y + rule.padding.block_start,
                            rule.min_width,
                            (rect.size.height - rule.padding.vertical()).max(0.0),
                        )
                    } else {
                        Rect::from_xywh(
                            rect.origin.x + rule.padding.block_start,
                            center.y - rule.min_height / 2.0,
                            (rect.size.width - rule.padding.vertical()).max(0.0),
                            rule.min_height,
                        )
                    };
                    fill_area(cx.list, line, cx.rtl, &rule.background);
                }
                ToolbarItemKind::Control { .. }
                    if focus_visible && self.focused == Some(*index) =>
                {
                    let state = VisualState::FOCUS_VISIBLE;
                    let style = cx.style(query(Slot::Item).state(state));
                    if let Some(ring) = style.ring {
                        cx.ring_around(*rect, style.radius.top_start, ring);
                    }
                }
                ToolbarItemKind::Control { .. } | ToolbarItemKind::FlexibleSpace => {}
            }
        }
        if let Some(rect) = layout.overflow_button {
            let state = self
                .parts
                .state(CHEVRON, host)
                .set(VisualState::FOCUS_VISIBLE, focus_visible && self.chevron);
            let style = cx.style(query(Slot::Action).state(state));
            let icon = match (horizontal, cx.rtl) {
                (false, _) => Icon::ChevronDown,
                (true, false) => Icon::ChevronsRight,
                (true, true) => Icon::ChevronsLeft,
            };
            cx.slot(rect, &style, |cx, inner| cx.icon(inner, icon, &style));
        }
    }

    pub fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Toolbar,
            name: self.name.clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    pub fn save(&self) -> String {
        let keys: Vec<String> = self
            .items
            .iter()
            .map(|item| {
                if item.visible {
                    item.key.clone()
                } else {
                    format!("!{}", item.key)
                }
            })
            .collect();
        format!("{};{}", self.area.name(), keys.join(","))
    }

    pub fn restore(&mut self, text: &str) -> bool {
        let Some((area, keys)) = text.split_once(';') else {
            return false;
        };
        let Some(area) = [
            ToolbarArea::Top,
            ToolbarArea::Bottom,
            ToolbarArea::Left,
            ToolbarArea::Right,
        ]
        .into_iter()
        .find(|candidate| candidate.name() == area) else {
            return false;
        };
        self.area = area;
        let entries: Vec<&str> = keys.split(',').filter(|key| !key.is_empty()).collect();
        let order: Vec<&str> = entries
            .iter()
            .map(|key| key.trim_start_matches('!'))
            .collect();
        self.set_order(&order);
        for entry in entries {
            let key = entry.trim_start_matches('!');
            self.set_item_visible(key, !entry.starts_with('!'));
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusSection {
    pub key: String,
    pub text: String,
    pub width: f64,
}

#[derive(Clone, Debug, Default)]
pub struct StatusBar {
    pub height: f64,
    sections: Vec<StatusSection>,
    default_text: String,
    message: Option<(String, Option<Duration>)>,
    requested: Option<(String, Duration)>,
    announcement: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusBarLayout {
    pub message: Rect,
    pub sections: Vec<(usize, Rect)>,
}

impl StatusBar {
    pub fn new() -> Self {
        Self {
            height: 24.0,
            ..Self::default()
        }
    }
    pub fn set_section(&mut self, key: &str, text: impl Into<String>, width: f64) {
        let text = text.into();
        match self.sections.iter_mut().find(|section| section.key == key) {
            Some(section) => {
                section.text = text;
                section.width = width;
            }
            None => self.sections.push(StatusSection {
                key: key.to_owned(),
                text,
                width,
            }),
        }
    }
    pub fn remove_section(&mut self, key: &str) -> bool {
        let before = self.sections.len();
        self.sections.retain(|section| section.key != key);
        before != self.sections.len()
    }
    pub fn sections(&self) -> &[StatusSection] {
        &self.sections
    }
    pub fn set_default_text(&mut self, text: impl Into<String>) {
        self.default_text = text.into();
    }

    pub fn show_message(
        &mut self,
        text: impl Into<String>,
        timeout: Option<Duration>,
        now: Duration,
    ) {
        let text = text.into();
        self.announcement = Some(text.clone());
        self.message = Some((text, timeout.map(|timeout| now + timeout)));
    }
    pub fn request_message(&mut self, text: impl Into<String>, timeout: Duration) {
        self.requested = Some((text.into(), timeout));
    }

    pub fn clear_message(&mut self) {
        self.message = None;
        self.requested = None;
    }
    pub fn poll(&mut self, now: Duration) -> Option<Duration> {
        match &self.message {
            Some((_, Some(deadline))) if *deadline <= now => {
                self.message = None;
                None
            }
            Some((_, Some(deadline))) => Some(*deadline - now),
            _ => None,
        }
    }
    pub fn text(&self) -> &str {
        self.message
            .as_ref()
            .map_or(self.default_text.as_str(), |(text, _)| text.as_str())
    }
    pub fn take_announcement(&mut self) -> Option<String> {
        self.announcement.take()
    }

    pub fn announce(&mut self, cx: &mut ControlContext<'_>) {
        if let Some(text) = self.take_announcement() {
            cx.announce(text, AnnouncementPriority::Low);
        }
    }

    pub fn layout(&self, rect: Rect, direction: LayoutDirection) -> StatusBarLayout {
        let mut trailing = rect.max_x();
        let mut sections = Vec::new();
        for (index, section) in self.sections.iter().enumerate().rev() {
            let width = section.width.min(trailing - rect.min_x()).max(0.0);
            trailing -= width;
            sections.push((
                index,
                Rect::new(
                    Point::new(trailing, rect.origin.y),
                    Size::new(width, rect.size.height),
                ),
            ));
        }
        sections.reverse();
        let mut message = Rect::new(
            rect.origin,
            Size::new(trailing - rect.min_x(), rect.size.height),
        );
        if direction == LayoutDirection::Rtl {
            let mirror = |r: Rect| {
                Rect::new(
                    Point::new(rect.min_x() + rect.max_x() - r.max_x(), r.origin.y),
                    r.size,
                )
            };
            message = mirror(message);
            for (_, section) in &mut sections {
                *section = mirror(*section);
            }
        }
        StatusBarLayout { message, sections }
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, layout: &StatusBarLayout) {
        let style = cx.style(StyleQuery::new(ControlKind::StatusBar, Slot::Root));
        let rule = cx.style(StyleQuery::new(ControlKind::StatusBar, Slot::Separator));
        let bounds = cx.bounds;
        cx.slot(bounds, &style, |_, _| {});
        let inset = |rect: Rect| {
            Rect::from_xywh(
                rect.origin.x + style.padding.inline_start,
                rect.origin.y,
                (rect.size.width - style.padding.horizontal()).max(0.0),
                rect.size.height,
            )
        };
        cx.label(inset(layout.message), self.text(), &style, TextAlign::Start);
        for (index, section) in &layout.sections {
            let x = if cx.rtl {
                section.max_x() - rule.min_width
            } else {
                section.origin.x
            };
            let line = Rect::from_xywh(
                x,
                section.origin.y + rule.padding.block_start,
                rule.min_width,
                (section.size.height - rule.padding.vertical()).max(0.0),
            );
            fill_area(cx.list, line, cx.rtl, &rule.background);
            let text = Rect::from_xywh(
                section.origin.x + if cx.rtl { 0.0 } else { style.gap },
                section.origin.y,
                (section.size.width - style.gap).max(0.0),
                section.size.height,
            );
            cx.label(text, &self.sections[*index].text, &style, TextAlign::Start);
        }
    }

    pub fn semantics(&self, strings: &Localizer) -> SemanticNode {
        let mut parts = vec![self.text().to_owned()];
        parts.extend(self.sections.iter().map(|section| section.text.clone()));
        parts.retain(|part| !part.is_empty());
        SemanticNode {
            role: SemanticRole::StatusBar,
            name: strings.message("choscorui.status", &[]),
            description: String::new(),
            value: Some(parts.join(", ")),
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MainWindowFrames {
    pub toolbars: Vec<Rect>,
    pub status_bar: Option<Rect>,
    pub content: Rect,
}

pub fn compose_main_window(
    bounds: Rect,
    toolbars: &[(ToolbarArea, f64)],
    status_height: Option<f64>,
) -> MainWindowFrames {
    let mut rest = bounds;
    let status_bar = status_height.map(|height| {
        let height = height.min(rest.size.height).max(0.0);
        rest.size.height -= height;
        Rect::new(
            Point::new(rest.origin.x, rest.max_y()),
            Size::new(rest.size.width, height),
        )
    });
    let mut frames = vec![Rect::new(bounds.origin, Size::new(0.0, 0.0)); toolbars.len()];
    for pass in [true, false] {
        for (index, (area, thickness)) in toolbars.iter().enumerate() {
            if area.horizontal() != pass {
                continue;
            }
            let length = if pass {
                rest.size.height
            } else {
                rest.size.width
            };
            let thickness = thickness.min(length).max(0.0);
            frames[index] = match area {
                ToolbarArea::Top => {
                    let frame = Rect::new(rest.origin, Size::new(rest.size.width, thickness));
                    rest.origin.y += thickness;
                    rest.size.height -= thickness;
                    frame
                }
                ToolbarArea::Bottom => {
                    rest.size.height -= thickness;
                    Rect::new(
                        Point::new(rest.origin.x, rest.max_y()),
                        Size::new(rest.size.width, thickness),
                    )
                }
                ToolbarArea::Left => {
                    let frame = Rect::new(rest.origin, Size::new(thickness, rest.size.height));
                    rest.origin.x += thickness;
                    rest.size.width -= thickness;
                    frame
                }
                ToolbarArea::Right => {
                    rest.size.width -= thickness;
                    Rect::new(
                        Point::new(rest.max_x(), rest.origin.y),
                        Size::new(thickness, rest.size.height),
                    )
                }
            };
        }
    }
    MainWindowFrames {
        toolbars: frames,
        status_bar,
        content: rest,
    }
}

impl Toolbar {
    pub fn hosted(self) -> HostedToolbar {
        let mut commands = CommandRegistry::new();
        for item in &self.items {
            if let ToolbarItemKind::Command { command, .. } = item.kind {
                let _ = commands.insert(command, CommandState::default());
            }
        }
        HostedToolbar {
            toolbar: self,
            commands,
            layout: ToolbarLayout {
                rect: Rect::default(),
                items: Vec::new(),
                overflow: Vec::new(),
                overflow_button: None,
            },
            direction: LayoutDirection::Ltr,
            menu: MenuPopup::new(Vec::new()),
            menu_items: Vec::new(),
        }
    }

    fn natural_length(&self) -> f64 {
        let visible: Vec<&ToolbarItem> = self.items.iter().filter(|item| item.visible).collect();
        let items: f64 = visible.iter().map(|item| self.item_length(item)).sum();
        items + (visible.len() + 1) as f64 * self.spacing
    }
}

pub struct HostedToolbar {
    toolbar: Toolbar,
    commands: CommandRegistry,
    layout: ToolbarLayout,
    direction: LayoutDirection,
    menu: MenuPopup,
    menu_items: Vec<CommandId>,
}

impl HostedToolbar {
    pub fn toolbar(&self) -> &Toolbar {
        &self.toolbar
    }

    pub fn move_to(&mut self, area: ToolbarArea) {
        self.toolbar.move_to(area);
    }

    pub fn set_command(&mut self, command: CommandId, state: CommandState) -> CommandResult {
        self.commands.set_enabled(command, state.enabled)?;
        self.commands.set_checked(command, state.checked)?;
        let _ = self.menu.set_command(command, state);
        Ok(())
    }

    pub fn command(&self, command: CommandId) -> Option<CommandState> {
        self.commands.state(command).ok()
    }

    pub fn layout(&self) -> &ToolbarLayout {
        &self.layout
    }

    fn item_at(&self, point: Point) -> Option<usize> {
        self.layout
            .items
            .iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(index, _)| *index)
    }

    fn command_at(&self, point: Point) -> Option<usize> {
        if self.menu.is_open() {
            return None;
        }
        if self
            .layout
            .overflow_button
            .is_some_and(|button| button.contains(point))
        {
            return Some(CHEVRON);
        }
        let index = self.item_at(point)?;
        match self.toolbar.items[index].kind {
            ToolbarItemKind::Command { command, .. } => self
                .commands
                .state(command)
                .is_ok_and(|state| state.enabled)
                .then_some(index),
            _ => None,
        }
    }

    fn stops(&self) -> Vec<Option<usize>> {
        let mut stops: Vec<Option<usize>> = self
            .layout
            .items
            .iter()
            .map(|(index, _)| *index)
            .filter(|index| self.toolbar.items[*index].focusable(&self.commands))
            .map(Some)
            .collect();
        if self.layout.overflow_button.is_some() {
            stops.push(None);
        }
        stops
    }

    fn focus_stop(&mut self, cx: &mut ControlContext<'_>, stop: Option<usize>) {
        self.toolbar.focused = stop;
        self.toolbar.chevron = stop.is_none();
        if let Some(index) = stop
            && let ToolbarItemKind::Control { node, .. } = self.toolbar.items[index].kind
        {
            let _ = cx.tree_mut().set_focus(Some(node));
        }
        cx.request_paint();
    }

    fn control_item(&self, id: CommandId) -> Option<usize> {
        self.layout.overflow.iter().copied().find(|index| {
            matches!(
                self.toolbar.items[*index].kind,
                ToolbarItemKind::Control { .. }
            ) && control_command(*index) == id
        })
    }

    fn activate(&mut self, cx: &mut ControlContext<'_>, index: usize) {
        if let ToolbarItemKind::Command { command, .. } = self.toolbar.items[index].kind
            && let Ok(Some(command)) = self.commands.activate(command)
        {
            cx.emit(ControlMessage::Command(command));
        }
    }

    fn open_menu(&mut self, time: f64, keyboard: bool) -> bool {
        let Some(button) = self.layout.overflow_button else {
            return false;
        };
        if !self.menu.is_open() {
            let rtl = self.direction == LayoutDirection::Rtl;
            let side = match (self.toolbar.area, rtl) {
                (ToolbarArea::Top, _) => Placement::Below,
                (ToolbarArea::Bottom, _) => Placement::Above,
                (ToolbarArea::Left, false) | (ToolbarArea::Right, true) => Placement::After,
                (ToolbarArea::Left, true) | (ToolbarArea::Right, false) => Placement::Before,
            };
            self.menu.open_beside(button, side, time, keyboard);
        }
        true
    }

    fn dismiss_menu(&mut self, cx: &mut ControlContext<'_>) -> EventReply {
        let open = self.menu.is_open();
        if open {
            self.menu.close(cx.time());
            cx.emit(ControlMessage::OpenChanged(false));
            cx.request_paint();
            cx.request_semantics();
        }
        hosted::dismissed(cx, open)
    }

    fn respond(&mut self, cx: &mut ControlContext<'_>, response: MenuResponse) {
        if let MenuResponse::Activated(id) = response
            && let Some(index) = self.control_item(id)
        {
            self.menu.close(cx.time());
            cx.emit(ControlMessage::OpenChanged(false));
            cx.emit(ControlMessage::ItemActivated(index));
            cx.request_semantics();
            cx.request_paint();
            return;
        }
        if self.menu.finish(cx, response) {
            cx.emit(ControlMessage::OpenChanged(false));
            cx.request_semantics();
        }
        cx.request_paint();
    }

    fn pointer(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: PointerEvent,
        pressed: Option<usize>,
    ) -> EventReply {
        if self.menu.wheel(&event) {
            cx.request_paint();
            return EventReply::Stop;
        }
        if self.menu.is_open() {
            let released = matches!(event, PointerEvent::Up { .. });
            if let Some(response) = self.menu.pointer(event.position(), released) {
                if released {
                    self.respond(cx, response);
                }
                cx.request_paint();
                return EventReply::Stop;
            }
        }
        match event {
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } => {
                if self
                    .layout
                    .overflow_button
                    .is_some_and(|button| button.contains(position))
                {
                    self.toolbar.focused = None;
                    self.toolbar.chevron = true;
                    if self.menu.is_open() {
                        self.dismiss_menu(cx);
                    } else if self.open_menu(cx.time(), false) {
                        cx.emit(ControlMessage::OpenChanged(true));
                        cx.request_paint();
                        cx.request_semantics();
                    }
                    return EventReply::Stop;
                }
                if self.menu.is_open() {
                    return self.dismiss_menu(cx);
                }
                let Some(index) = self.item_at(position) else {
                    return EventReply::Continue;
                };
                if self.toolbar.items[index].focusable(&self.commands) {
                    self.toolbar.focused = Some(index);
                    self.toolbar.chevron = false;
                }
                cx.request_paint();
                EventReply::Stop
            }
            PointerEvent::Up { .. } => {
                let Some(index) = pressed else {
                    return EventReply::Continue;
                };
                if index != CHEVRON && self.toolbar.parts.hovered == Some(index) {
                    self.activate(cx, index);
                }
                EventReply::Stop
            }
            _ => EventReply::Continue,
        }
    }

    fn key(&mut self, cx: &mut ControlContext<'_>, key: Key) -> EventReply {
        if self.menu.is_open() {
            if key == Key::Tab {
                self.dismiss_menu(cx);
                return EventReply::Continue;
            }
            if cx.modifiers().is_chord() {
                return EventReply::Continue;
            }
            let response = self.menu.key(key, cx.time());
            self.respond(cx, response);
            return EventReply::Stop;
        }
        let horizontal = self.toolbar.area.horizontal();
        let opens = matches!(key, Key::Enter | Key::Space) || (horizontal && key == Key::ArrowDown);
        if self.toolbar.chevron && opens {
            if self.open_menu(cx.time(), true) {
                cx.emit(ControlMessage::OpenChanged(true));
                cx.request_paint();
                cx.request_semantics();
            }
            return EventReply::Stop;
        }
        let stops = self.stops();
        let current = if self.toolbar.chevron {
            stops.iter().position(Option::is_none)
        } else {
            let focused = self.toolbar.focused;
            stops
                .iter()
                .position(|stop| stop.is_some() && *stop == focused)
        };
        let rtl = self.direction == LayoutDirection::Rtl;
        if let Some(next) = hosted::rove(key, current.unwrap_or(0), stops.len(), horizontal, rtl) {
            self.focus_stop(cx, stops[next]);
            return EventReply::Stop;
        }
        let before = self.toolbar.focused;
        let command = self
            .toolbar
            .handle_key(key, &self.layout, &self.commands, self.direction);
        if let Some(command) = command {
            cx.emit(ControlMessage::Command(command));
        }
        if self.toolbar.focused != before {
            cx.request_paint();
        }
        match key {
            Key::Home
            | Key::End
            | Key::Enter
            | Key::Space
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown => EventReply::Stop,
            _ => EventReply::Continue,
        }
    }
}

impl HostedToolbar {
    fn geometry(&mut self, cx: &MeasureContext<'_>) {
        let query = |slot| StyleQuery::new(ControlKind::Toolbar, slot);
        let root = cx.style(query(Slot::Root));
        let item = cx.style(query(Slot::Item));
        let rule = cx.style(query(Slot::Separator));
        self.toolbar.thickness = root.min_height;
        self.toolbar.spacing = root.gap;
        self.toolbar.button_length = item.min_width.max(item.min_height);
        self.toolbar.separator = rule.min_width + rule.padding.horizontal();
    }

    fn enter(&mut self, cx: &mut ControlContext<'_>) {
        let control = |index: usize| match self.toolbar.items[index].kind {
            ToolbarItemKind::Control { node, .. } => Some(node),
            _ => None,
        };
        let stops = self.stops();
        let from = cx.focus_from();
        let last = if self.toolbar.chevron {
            Some(None)
        } else {
            self.toolbar
                .focused
                .filter(|index| from.is_none() || control(*index) != from)
                .map(Some)
        };
        let entry = last.filter(|stop| stops.contains(stop)).or_else(|| {
            stops
                .iter()
                .copied()
                .find(|stop| stop.is_none_or(|index| control(index).is_none()))
        });
        if let Some(stop) = entry {
            self.focus_stop(cx, stop);
        }
    }
}

fn control_command(index: usize) -> CommandId {
    CommandId(u64::MAX - index as u64)
}

impl CustomControl for HostedToolbar {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        self.geometry(cx);
        let length = self.toolbar.natural_length();
        let thickness = self.toolbar.thickness;
        let size = if self.toolbar.area.horizontal() {
            Size::new(length, thickness)
        } else {
            Size::new(thickness, length)
        };
        Measured::new(cx.constraints.constrain(size))
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.geometry(cx);
        self.direction = cx.direction;
        self.layout = self.toolbar.layout(bounds, cx.direction);
        let mut commands = Vec::new();
        let mut items = Vec::new();
        for index in &self.layout.overflow {
            let (id, label) = match &self.toolbar.items[*index].kind {
                ToolbarItemKind::Command { command, label } => (*command, label),
                ToolbarItemKind::Control { label, .. } => (control_command(*index), label),
                _ => continue,
            };
            commands.push(id);
            items.push(MenuItem::action(label.clone(), id));
        }
        if commands != self.menu_items {
            self.menu = MenuPopup::new(items);
            for command in &commands {
                if let Ok(state) = self.commands.state(*command) {
                    let _ = self.menu.set_command(*command, state);
                }
            }
            self.menu_items = commands;
        }
        self.menu.arrange(cx, 0.0);
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let pressed = self.toolbar.parts.pressed;
        let mut parts = self.toolbar.parts;
        parts.track(cx, event, |point| self.command_at(point));
        self.toolbar.parts = parts;
        match event {
            ControlEvent::Pointer(pointer) => self.pointer(cx, *pointer, pressed),
            ControlEvent::Key(KeyEvent::Down { key, .. }) => self.key(cx, *key),
            ControlEvent::FocusChanged(true) => {
                self.enter(cx);
                cx.request_paint();
                EventReply::Continue
            }
            ControlEvent::FocusChanged(false) | ControlEvent::Dismiss => {
                cx.request_paint();
                self.dismiss_menu(cx)
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let focus_visible = cx.state.focus_visible();
        self.toolbar
            .paint(cx, &self.layout, &self.commands, focus_visible);
    }

    fn overlay(&self) -> Option<Rect> {
        self.menu.frame()
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        self.menu.paint(cx);
    }

    fn animating(&self, time: f64) -> bool {
        self.menu.animating(time)
    }

    fn semantics(&self) -> SemanticNode {
        let mut node = self.toolbar.semantics();
        if self.layout.overflow_button.is_some() {
            node.state.expanded = Some(self.menu.is_open());
        }
        node
    }

    fn semantic_parts(&self, strings: &Localizer, parts: &mut SemanticParts) {
        let toolbar = &self.toolbar;
        for (index, rect) in &self.layout.items {
            let ToolbarItemKind::Command { command, label } = &toolbar.items[*index].kind else {
                continue;
            };
            let state = self.commands.state(*command).unwrap_or_default();
            let role = SemanticRole::Button;
            let part = hosted::pressable(parts, None, role, label, *rect, state.enabled);
            part.node.state.checked = state.checked.then_some(true);
            if toolbar.focused == Some(*index) && !toolbar.chevron {
                parts.set_focused(Some(parts.len() - 1));
            }
        }
        let Some(rect) = self.layout.overflow_button else {
            return;
        };
        let name = strings.message("choscorui.toolbar.more", &[]);
        let chevron = hosted::pressable(parts, None, SemanticRole::PopUpButton, &name, rect, true);
        chevron.node.state.expanded = Some(self.menu.is_open());
        let position = parts.len() - 1;
        if toolbar.chevron {
            parts.set_focused(Some(position));
        }
        self.menu.semantic_parts(Some(position), parts);
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.toolbar.parts.clear();
            self.menu.reveal = Reveal::default();
        }
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        if !open {
            self.menu.close(time);
            return self.layout.overflow_button.is_some();
        }
        self.open_menu(time, false)
    }

    fn focusable(&self) -> bool {
        (self.toolbar.items.iter()).any(|item| item.visible && item.focusable(&self.commands))
    }
}

impl CustomControl for StatusBar {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let style = cx.style(StyleQuery::new(ControlKind::StatusBar, Slot::Root));
        let message = cx.text.width(self.text(), &style.text) + style.padding.horizontal();
        let sections: f64 = self.sections.iter().map(|section| section.width).sum();
        Measured::new(
            cx.constraints
                .constrain(Size::new(message + sections, style.min_height)),
        )
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if *event != ControlEvent::Timer {
            return EventReply::Continue;
        }
        let now = Duration::from_secs_f64(cx.time().max(0.0));
        if let Some((text, timeout)) = self.requested.take() {
            self.show_message(text, Some(timeout), now);
        }
        self.announce(cx);
        let shown = self.message.is_some();
        self.poll(now);
        if shown && self.message.is_none() {
            cx.emit(ControlMessage::Dismissed);
        }
        cx.request_paint();
        cx.request_semantics();
        EventReply::Stop
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let direction = if cx.rtl {
            LayoutDirection::Rtl
        } else {
            LayoutDirection::Ltr
        };
        let layout = self.layout(cx.bounds, direction);
        StatusBar::paint(self, cx, &layout);
    }

    fn semantics(&self) -> SemanticNode {
        self.semantics_in(Localizer::builtin())
    }

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        StatusBar::semantics(self, strings)
    }

    fn focusable(&self) -> bool {
        false
    }

    fn deadline(&self) -> Option<f64> {
        if self.announcement.is_some() || self.requested.is_some() {
            return Some(f64::NEG_INFINITY);
        }
        match &self.message {
            Some((_, Some(deadline))) => Some(deadline.as_secs_f64()),
            _ => None,
        }
    }
}
