use crate::ShortcutModifiers;
use crate::custom::ControlContext;
use choscorui_core::{Key, KeyConvention, MenuRole};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditCommand {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
}

impl EditCommand {
    pub fn from_role(role: MenuRole) -> Option<Self> {
        Some(match role {
            MenuRole::Cut => Self::Cut,
            MenuRole::Copy => Self::Copy,
            MenuRole::Paste => Self::Paste,
            MenuRole::SelectAll => Self::SelectAll,
            MenuRole::Undo => Self::Undo,
            MenuRole::Redo => Self::Redo,
            _ => return None,
        })
    }

    pub fn from_shortcut(
        key: Key,
        modifiers: ShortcutModifiers,
        convention: KeyConvention,
    ) -> Option<Self> {
        if !modifiers.command || modifiers.control || modifiers.option {
            return None;
        }
        Some(match (key, modifiers.shift) {
            (Key::Character('x'), false) => Self::Cut,
            (Key::Character('c'), false) => Self::Copy,
            (Key::Character('v'), false) => Self::Paste,
            (Key::Character('a'), false) => Self::SelectAll,
            (Key::Character('z'), false) => Self::Undo,
            (Key::Character('z'), true) => Self::Redo,
            (Key::Character('y'), false) if convention == KeyConvention::Pc => Self::Redo,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CaretMotion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Up,
    Down,
    PageUp,
    PageDown,
    DocumentStart,
    DocumentEnd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EditingKey {
    Move { motion: CaretMotion, extend: bool },
    Delete(CaretMotion),
    Enter,
    Tab,
}

pub(crate) fn editing_key(
    key: Key,
    modifiers: ShortcutModifiers,
    convention: KeyConvention,
) -> Option<EditingKey> {
    if modifiers.control {
        return None;
    }
    match convention {
        KeyConvention::Mac => mac_editing_key(key, modifiers),
        KeyConvention::Pc => pc_editing_key(key, modifiers),
    }
}

fn mac_editing_key(key: Key, modifiers: ShortcutModifiers) -> Option<EditingKey> {
    let (command, option) = (modifiers.command, modifiers.option);
    let horizontal = |plain, word, line| match (command, option) {
        (true, _) => line,
        (false, true) => word,
        (false, false) => plain,
    };
    let motion = match key {
        Key::ArrowLeft => horizontal(
            CaretMotion::Left,
            CaretMotion::WordLeft,
            CaretMotion::LineStart,
        ),
        Key::ArrowRight => horizontal(
            CaretMotion::Right,
            CaretMotion::WordRight,
            CaretMotion::LineEnd,
        ),
        Key::ArrowUp if command => CaretMotion::DocumentStart,
        Key::ArrowDown if command => CaretMotion::DocumentEnd,
        Key::ArrowUp => CaretMotion::Up,
        Key::ArrowDown => CaretMotion::Down,
        Key::Home if option => CaretMotion::DocumentStart,
        Key::End if option => CaretMotion::DocumentEnd,
        Key::Home if !command => CaretMotion::LineStart,
        Key::End if !command => CaretMotion::LineEnd,
        Key::PageUp if !command => CaretMotion::PageUp,
        Key::PageDown if !command => CaretMotion::PageDown,
        Key::Backspace => {
            return Some(EditingKey::Delete(horizontal(
                CaretMotion::Left,
                CaretMotion::WordLeft,
                CaretMotion::LineStart,
            )));
        }
        Key::Delete => {
            return Some(EditingKey::Delete(horizontal(
                CaretMotion::Right,
                CaretMotion::WordRight,
                CaretMotion::LineEnd,
            )));
        }
        Key::Enter if !command => return Some(EditingKey::Enter),
        Key::Tab if !command && !option => return Some(EditingKey::Tab),
        _ => return None,
    };
    Some(EditingKey::Move {
        motion,
        extend: modifiers.shift,
    })
}

fn pc_editing_key(key: Key, modifiers: ShortcutModifiers) -> Option<EditingKey> {
    if modifiers.option {
        return None;
    }
    let ctrl = modifiers.command;
    let by_word = |plain, word| if ctrl { word } else { plain };
    let motion = match key {
        Key::ArrowLeft => by_word(CaretMotion::Left, CaretMotion::WordLeft),
        Key::ArrowRight => by_word(CaretMotion::Right, CaretMotion::WordRight),
        Key::ArrowUp if !ctrl => CaretMotion::Up,
        Key::ArrowDown if !ctrl => CaretMotion::Down,
        Key::Home => by_word(CaretMotion::LineStart, CaretMotion::DocumentStart),
        Key::End => by_word(CaretMotion::LineEnd, CaretMotion::DocumentEnd),
        Key::PageUp if !ctrl => CaretMotion::PageUp,
        Key::PageDown if !ctrl => CaretMotion::PageDown,
        Key::Backspace => {
            return Some(EditingKey::Delete(by_word(
                CaretMotion::Left,
                CaretMotion::WordLeft,
            )));
        }
        Key::Delete => {
            return Some(EditingKey::Delete(by_word(
                CaretMotion::Right,
                CaretMotion::WordRight,
            )));
        }
        Key::Enter if !ctrl => return Some(EditingKey::Enter),
        Key::Tab if !ctrl => return Some(EditingKey::Tab),
        _ => return None,
    };
    Some(EditingKey::Move {
        motion,
        extend: modifiers.shift,
    })
}

pub(crate) fn is_typing_key(key: Key, modifiers: ShortcutModifiers) -> bool {
    !modifiers.command
        && !modifiers.control
        && matches!(key, Key::Character(_) | Key::Space | Key::Other(_))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TextEdit {
    Cut,
    Paste(String),
    SelectAll,
    Undo,
    Redo,
}

pub(crate) fn text_edit(
    cx: &mut ControlContext<'_>,
    command: EditCommand,
    selected: Option<&str>,
) -> Option<TextEdit> {
    match command {
        EditCommand::Copy => {
            let text = selected.filter(|text| !text.is_empty())?;
            cx.write_clipboard(text);
            None
        }
        EditCommand::Cut => {
            let text = selected.filter(|text| !text.is_empty())?;
            cx.write_clipboard(text).then_some(TextEdit::Cut)
        }
        EditCommand::Paste => cx
            .clipboard_text()
            .filter(|text| !text.is_empty())
            .map(TextEdit::Paste),
        EditCommand::SelectAll => Some(TextEdit::SelectAll),
        EditCommand::Undo => Some(TextEdit::Undo),
        EditCommand::Redo => Some(TextEdit::Redo),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ValueEdit {
    Cut,
    Paste(String),
}

pub(crate) fn value_edit(
    cx: &mut ControlContext<'_>,
    command: EditCommand,
    value: &str,
    clearable: bool,
) -> Option<ValueEdit> {
    match command {
        EditCommand::Copy | EditCommand::Cut if !value.is_empty() => {
            let copied = cx.write_clipboard(value);
            (copied && clearable && command == EditCommand::Cut).then_some(ValueEdit::Cut)
        }
        EditCommand::Paste => cx
            .clipboard_text()
            .filter(|text| !text.is_empty())
            .map(ValueEdit::Paste),
        _ => None,
    }
}
