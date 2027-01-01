use crate::custom::{ControlContext, ControlEvent, MeasureContext};
use crate::menu::{MenuItem, MenuResponse};
use crate::overlay::MenuPopup;
use crate::style::{ControlKind, PaintContext, Slot, StyleQuery};
use crate::{CommandId, CommandState, EditCommand, Shortcut};
use choscorui_core::{
    KeyEvent, MenuRole, Point, PointerButton, PointerEvent, Rect, SemanticParts, Size,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TextMenuAction {
    Edit(EditCommand),
    Replace(String),
    Learn(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextMenuReply {
    Ignored,
    Handled,
    Opens { at: Point, keyboard: bool },
    Chosen(TextMenuAction),
}

pub(crate) struct Misspelling {
    pub word: String,
    pub suggestions: Vec<String>,
}

#[derive(Default)]
pub(crate) struct TextMenuContent {
    pub misspelling: Option<Misspelling>,
    pub selected: bool,
    pub editable: bool,
}

#[derive(Default)]
pub(crate) struct TextMenu {
    popup: Option<Box<MenuPopup>>,
    actions: Vec<TextMenuAction>,
}

struct Rows {
    items: Vec<MenuItem>,
    actions: Vec<TextMenuAction>,
    disabled: Vec<CommandId>,
}

impl Rows {
    fn action(&mut self, label: String, action: TextMenuAction, enabled: bool) {
        self.actions.push(action);
        let command = CommandId(self.actions.len() as u64);
        self.items.push(MenuItem::action(label, command));
        if !enabled {
            self.disabled.push(command);
        }
    }

    fn spelling(&mut self, cx: &ControlContext<'_>, misspelling: Misspelling) {
        let strings = cx.strings();
        if misspelling.suggestions.is_empty() {
            let none = strings.message("choscorui.menu.no_suggestions", &[]);
            self.items.push(MenuItem::label_row(none));
        }
        for suggestion in misspelling.suggestions {
            let replace = TextMenuAction::Replace(suggestion.clone());
            self.action(suggestion, replace, true);
        }
        self.items.push(MenuItem::Separator);
        let learn = strings.message("choscorui.menu.learn_spelling", &[]);
        self.action(learn, TextMenuAction::Learn(misspelling.word), true);
        self.items.push(MenuItem::Separator);
    }

    fn edit(&mut self, cx: &ControlContext<'_>, role: MenuRole, enabled: bool) {
        let Some(command) = EditCommand::from_role(role) else {
            return;
        };
        let label = cx.strings().message(role.message(), &[]);
        self.action(label, TextMenuAction::Edit(command), enabled);
    }
}

impl TextMenu {
    pub fn open(
        &mut self,
        cx: &mut ControlContext<'_>,
        (at, keyboard): (Point, bool),
        content: TextMenuContent,
    ) {
        let mut rows = Rows {
            items: Vec::new(),
            actions: Vec::new(),
            disabled: Vec::new(),
        };
        if let Some(misspelling) = content.misspelling {
            rows.spelling(cx, misspelling);
        }
        if content.editable {
            rows.edit(cx, MenuRole::Cut, content.selected);
        }
        rows.edit(cx, MenuRole::Copy, content.selected);
        if content.editable {
            let filled = cx.clipboard_text().is_some_and(|text| !text.is_empty());
            rows.edit(cx, MenuRole::Paste, filled);
        }
        rows.items.push(MenuItem::Separator);
        rows.edit(cx, MenuRole::SelectAll, true);
        let mut popup = Box::new(MenuPopup::new(rows.items));
        for command in rows.disabled {
            let state = CommandState {
                enabled: false,
                checked: false,
            };
            let _ = popup.set_command(command, state);
        }
        popup.open(Rect::new(at, Size::ZERO), cx.time(), keyboard);
        self.popup = Some(popup);
        self.actions = rows.actions;
        cx.request_layout();
        refresh(cx);
    }

    pub fn arrange(&mut self, cx: &MeasureContext<'_>) {
        if let Some(popup) = &mut self.popup {
            let content = cx.style(StyleQuery::new(ControlKind::Menu, Slot::Content));
            popup.arrange(cx, content.min_width);
        }
    }

    fn open_popup(&mut self) -> Option<&mut MenuPopup> {
        self.popup.as_deref_mut().filter(|popup| popup.is_open())
    }

    fn close(&mut self, cx: &mut ControlContext<'_>) -> TextMenuReply {
        let time = cx.time();
        let Some(popup) = self.open_popup() else {
            return TextMenuReply::Ignored;
        };
        popup.close(time);
        refresh(cx);
        TextMenuReply::Handled
    }

    fn respond(&mut self, cx: &mut ControlContext<'_>, response: MenuResponse) -> TextMenuReply {
        match response {
            MenuResponse::None => {
                refresh(cx);
                TextMenuReply::Handled
            }
            MenuResponse::Closed => self.close(cx),
            MenuResponse::Activated(CommandId(id)) => {
                self.close(cx);
                let index = usize::try_from(id).unwrap_or(0).wrapping_sub(1);
                match self.actions.get(index) {
                    Some(action) => TextMenuReply::Chosen(action.clone()),
                    None => TextMenuReply::Handled,
                }
            }
        }
    }

    pub fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> TextMenuReply {
        if self.open_popup().is_some() {
            return self.open_event(cx, event);
        }
        match event {
            ControlEvent::Pointer(PointerEvent::Down { position, button })
                if cx.bounds().contains(*position) =>
            {
                let secondary = *button == PointerButton::Secondary
                    || *button == PointerButton::Primary && cx.modifiers().control;
                if !secondary {
                    return TextMenuReply::Ignored;
                }
                cx.request_focus();
                TextMenuReply::Opens {
                    at: *position,
                    keyboard: false,
                }
            }
            ControlEvent::Key(KeyEvent::Down { key, .. }) if cx.is_focused() => {
                let shortcut = Shortcut {
                    key: *key,
                    modifiers: cx.modifiers(),
                };
                if !shortcut.opens_context_menu() {
                    return TextMenuReply::Ignored;
                }
                TextMenuReply::Opens {
                    at: cx.bounds().center(),
                    keyboard: true,
                }
            }
            _ => TextMenuReply::Ignored,
        }
    }

    fn open_event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> TextMenuReply {
        let Some(popup) = self.open_popup() else {
            return TextMenuReply::Ignored;
        };
        match event {
            ControlEvent::Pointer(pointer @ PointerEvent::Wheel { .. }) => {
                popup.wheel(pointer);
                refresh(cx);
                TextMenuReply::Handled
            }
            ControlEvent::Pointer(PointerEvent::Down { position, .. }) => {
                if popup.pointer(*position, false).is_some() {
                    return TextMenuReply::Handled;
                }
                self.close(cx)
            }
            ControlEvent::Pointer(PointerEvent::Move { position }) => {
                popup.pointer(*position, false);
                refresh(cx);
                TextMenuReply::Handled
            }
            ControlEvent::Pointer(PointerEvent::Up { position, .. }) => {
                let response = popup.pointer(*position, true);
                self.respond(cx, response.unwrap_or(MenuResponse::None))
            }
            ControlEvent::Key(KeyEvent::Down { key, .. }) => {
                let response = popup.key(*key, cx.time());
                self.respond(cx, response)
            }
            ControlEvent::Text(_) => TextMenuReply::Handled,
            ControlEvent::Dismiss => self.close(cx),
            ControlEvent::FocusChanged(false) => {
                self.close(cx);
                TextMenuReply::Ignored
            }
            _ => TextMenuReply::Ignored,
        }
    }

    pub fn overlay(&self) -> Option<Rect> {
        self.popup.as_ref()?.frame()
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>) {
        if let Some(popup) = &self.popup {
            popup.paint(cx);
        }
    }

    pub fn animating(&self, time: f64) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|popup| popup.animating(time))
    }

    pub fn semantic_parts(&self, parts: &mut SemanticParts) {
        if let Some(popup) = &self.popup {
            popup.semantic_parts(None, parts);
        }
    }
}

fn refresh(cx: &mut ControlContext<'_>) {
    cx.request_paint();
    cx.request_semantics();
}
