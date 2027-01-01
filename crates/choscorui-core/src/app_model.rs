use crate::{MenuRole, Size};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct WindowOptions {
    title: String,
    width: f64,
    height: f64,
    minimum: Size,
}

impl WindowOptions {
    pub fn new(title: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            minimum: Size::ZERO,
        }
    }

    #[must_use]
    pub fn minimum_size(mut self, minimum: Size) -> Self {
        self.minimum = minimum;
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn minimum(&self) -> Size {
        self.minimum
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MenuCommandId(pub u64);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MenuShortcutModifiers {
    pub shift: bool,
    pub control: bool,
    pub option: bool,
    pub command: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuShortcut {
    pub key: String,
    pub modifiers: MenuShortcutModifiers,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuItemState {
    pub title: String,
    pub enabled: bool,
    pub checked: bool,
    pub shortcut: Option<MenuShortcut>,
}

impl MenuItemState {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            enabled: true,
            checked: false,
            shortcut: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MenuEntry {
    Command {
        command: MenuCommandId,
        state: MenuItemState,
    },
    Submenu {
        title: String,
        entries: Vec<MenuEntry>,
    },
    Role {
        role: MenuRole,
        title: String,
    },
    Separator,
}

impl MenuEntry {
    pub fn command(command: MenuCommandId, state: MenuItemState) -> Self {
        Self::Command { command, state }
    }

    pub fn submenu(title: impl Into<String>, entries: Vec<MenuEntry>) -> Self {
        Self::Submenu {
            title: title.into(),
            entries,
        }
    }

    pub fn role(role: MenuRole, title: impl Into<String>) -> Self {
        Self::Role {
            role,
            title: title.into(),
        }
    }

    pub const fn separator() -> Self {
        Self::Separator
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuSpec {
    pub title: String,
    pub entries: Vec<MenuEntry>,
}

impl MenuSpec {
    pub fn new(title: impl Into<String>, entries: Vec<MenuEntry>) -> Self {
        Self {
            title: title.into(),
            entries,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuError {
    DuplicateCommand(MenuCommandId),
    UnknownCommand(MenuCommandId),
    InvalidText,
    Unavailable,
}

impl std::fmt::Display for MenuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateCommand(command) => write!(f, "menu command {command:?} appears twice"),
            Self::UnknownCommand(command) => {
                write!(f, "menu command {command:?} is not in the menu bar")
            }
            Self::InvalidText => f.write_str("menu text contains an interior NUL character"),
            Self::Unavailable => f.write_str("the native menu system is unavailable"),
        }
    }
}

impl std::error::Error for MenuError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuBarModel {
    menus: Vec<MenuSpec>,
    locations: HashMap<MenuCommandId, Vec<usize>>,
}

impl MenuBarModel {
    pub fn new(menus: Vec<MenuSpec>) -> Result<Self, MenuError> {
        let mut locations = HashMap::new();
        for (menu_index, menu) in menus.iter().enumerate() {
            validate_text(&menu.title)?;
            index_entries(&menu.entries, &mut vec![menu_index], &mut locations)?;
        }
        Ok(Self { menus, locations })
    }

    pub fn menus(&self) -> &[MenuSpec] {
        &self.menus
    }

    pub fn state(&self, command: MenuCommandId) -> Result<&MenuItemState, MenuError> {
        let path = self
            .locations
            .get(&command)
            .ok_or(MenuError::UnknownCommand(command))?;
        match entry_at(&self.menus[path[0]].entries, &path[1..]) {
            Some(MenuEntry::Command { state, .. }) => Ok(state),
            _ => Err(MenuError::UnknownCommand(command)),
        }
    }

    pub fn set_state(
        &mut self,
        command: MenuCommandId,
        state: MenuItemState,
    ) -> Result<(), MenuError> {
        validate_state(&state)?;
        let path = self
            .locations
            .get(&command)
            .ok_or(MenuError::UnknownCommand(command))?;
        match entry_at_mut(&mut self.menus[path[0]].entries, &path[1..]) {
            Some(MenuEntry::Command { state: current, .. }) => {
                *current = state;
                Ok(())
            }
            _ => Err(MenuError::UnknownCommand(command)),
        }
    }

    pub fn command_for_shortcut(&self, shortcut: &MenuShortcut) -> Option<MenuCommandId> {
        self.menus
            .iter()
            .find_map(|menu| shortcut_in(&menu.entries, shortcut))
    }

    pub fn menu_for_mnemonic(&self, key: char) -> Option<usize> {
        let key = key.to_lowercase().next()?;
        self.menus
            .iter()
            .position(|menu| menu_mnemonic(&menu.title) == Some(key))
    }

    pub fn find(&self, title: &str) -> Option<MenuCommandId> {
        let mut found = None;
        for menu in &self.menus {
            found = found.or_else(|| find_in(&menu.entries, title));
        }
        found
    }
}

fn index_entries(
    entries: &[MenuEntry],
    path: &mut Vec<usize>,
    locations: &mut HashMap<MenuCommandId, Vec<usize>>,
) -> Result<(), MenuError> {
    for (index, entry) in entries.iter().enumerate() {
        path.push(index);
        match entry {
            MenuEntry::Command { command, state } => {
                validate_state(state)?;
                if locations.insert(*command, path.clone()).is_some() {
                    return Err(MenuError::DuplicateCommand(*command));
                }
            }
            MenuEntry::Submenu { title, entries } => {
                validate_text(title)?;
                index_entries(entries, path, locations)?;
            }
            MenuEntry::Role { title, .. } => validate_text(title)?,
            MenuEntry::Separator => {}
        }
        path.pop();
    }
    Ok(())
}

fn entry_at<'a>(entries: &'a [MenuEntry], path: &[usize]) -> Option<&'a MenuEntry> {
    let (first, rest) = path.split_first()?;
    let entry = entries.get(*first)?;
    match (rest.is_empty(), entry) {
        (true, _) => Some(entry),
        (false, MenuEntry::Submenu { entries, .. }) => entry_at(entries, rest),
        (false, _) => None,
    }
}

fn entry_at_mut<'a>(entries: &'a mut [MenuEntry], path: &[usize]) -> Option<&'a mut MenuEntry> {
    let (first, rest) = path.split_first()?;
    let entry = entries.get_mut(*first)?;
    if rest.is_empty() {
        return Some(entry);
    }
    match entry {
        MenuEntry::Submenu { entries, .. } => entry_at_mut(entries, rest),
        _ => None,
    }
}

fn find_in(entries: &[MenuEntry], title: &str) -> Option<MenuCommandId> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Command { command, state } if state.title == title => Some(*command),
        MenuEntry::Submenu { entries, .. } => find_in(entries, title),
        _ => None,
    })
}

pub fn menu_mnemonic(title: &str) -> Option<char> {
    title
        .chars()
        .find(|c| c.is_alphanumeric())
        .and_then(|c| c.to_lowercase().next())
}

fn shortcut_in(entries: &[MenuEntry], wanted: &MenuShortcut) -> Option<MenuCommandId> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Command { command, state } => state
            .shortcut
            .as_ref()
            .filter(|shortcut| {
                shortcut.modifiers == wanted.modifiers
                    && shortcut.key.to_lowercase() == wanted.key.to_lowercase()
            })
            .map(|_| *command),
        MenuEntry::Submenu { entries, .. } => shortcut_in(entries, wanted),
        MenuEntry::Role { .. } | MenuEntry::Separator => None,
    })
}

fn validate_state(state: &MenuItemState) -> Result<(), MenuError> {
    validate_text(&state.title)?;
    if let Some(shortcut) = &state.shortcut {
        validate_text(&shortcut.key)?;
    }
    Ok(())
}

fn validate_text(text: &str) -> Result<(), MenuError> {
    if text.contains('\0') {
        Err(MenuError::InvalidText)
    } else {
        Ok(())
    }
}
