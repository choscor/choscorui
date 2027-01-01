use super::standard;
use crate::backend::system::MainMenu;
use choscorui_compose::view::{
    Alignment, AnyView, AppActions, Binding, Env, Frame, Localized, Menubar, View, ViewExt,
    ViewHost,
};
use choscorui_compose::{Property, Runtime};
use choscorui_controls::{
    CommandId, CommandState, MenuCheck, MenuItem, MenuItemVariant, Shortcut, ShortcutModifiers,
    shortcut_label,
};
use choscorui_core::{
    Key, KeyConvention, KeyEvent, MenuBarModel, MenuCommandId, MenuEntry, MenuShortcut,
    MenuShortcutModifiers,
};
use std::cell::RefCell;
use std::rc::Rc;

const MENU_BAR_NAME: &str = "choscorui.menubar.name";

#[derive(Default)]
pub(crate) struct Menus {
    installed: Rc<RefCell<Option<MainMenu>>>,
    model: RefCell<Option<Property<Option<MenuBarModel>>>>,
    actions: RefCell<AppActions>,
}

impl Menus {
    pub(crate) fn attach(&self, actions: &AppActions) {
        *self.actions.borrow_mut() = actions.clone();
    }

    pub(crate) fn install(&self, menu: MainMenu) {
        let model = menu.model();
        *self.installed.borrow_mut() = Some(menu);
        if let Some(property) = &*self.model.borrow() {
            property.set(Some(model));
        }
    }

    pub(super) fn bar(&self, runtime: &Runtime) -> (MenuBar, Option<AnyView>) {
        let shown = self
            .installed
            .borrow()
            .as_ref()
            .is_some_and(|menu| standard::has_own_items(&menu.model()))
            .then(|| (runtime.property(false), self.model(runtime)));
        let view = shown
            .clone()
            .map(|(focus, model)| AnyView::new(menu_bar_view(focus, model, self)));
        let bar = MenuBar {
            shown,
            installed: self.installed.clone(),
            actions: self.actions.borrow().clone(),
        };
        (bar, view)
    }

    fn model(&self, runtime: &Runtime) -> Property<Option<MenuBarModel>> {
        let installed = self.installed.borrow().as_ref().map(MainMenu::model);
        self.model
            .borrow_mut()
            .get_or_insert_with(|| runtime.property(installed))
            .clone()
    }
}

pub(super) struct MenuBar {
    shown: Option<(Property<bool>, Property<Option<MenuBarModel>>)>,
    installed: Rc<RefCell<Option<MainMenu>>>,
    actions: AppActions,
}

impl MenuBar {
    pub(super) fn key(
        &self,
        host: &mut ViewHost,
        event: KeyEvent,
        modifiers: ShortcutModifiers,
    ) -> bool {
        let KeyEvent::Down { key, repeat } = event else {
            return false;
        };
        let logical = modifiers.logical(KeyConvention::Pc);
        if let Key::Character(character) = key
            && logical.is_chord()
            && !repeat
            && !host.captures_keys()
            && self.shortcut(character, logical)
        {
            return true;
        }
        let Some((focus, model)) = &self.shown else {
            return false;
        };
        let alt = ShortcutModifiers {
            option: true,
            ..ShortcutModifiers::default()
        };
        let opens = match key {
            Key::F(10) => modifiers == ShortcutModifiers::default(),
            Key::Character(character) => {
                modifiers == alt
                    && model.with(|model| {
                        model
                            .as_ref()
                            .and_then(|model| model.menu_for_mnemonic(character))
                            .is_some()
                    })
            }
            _ => false,
        };
        if !opens {
            return false;
        }
        focus.set(true);
        host.flush();
        if key != Key::F(10) {
            host.key(event, modifiers);
        }
        true
    }

    fn shortcut(&self, character: char, modifiers: ShortcutModifiers) -> bool {
        let installed = self.installed.borrow();
        let Some(menu) = &*installed else {
            return false;
        };
        let wanted = MenuShortcut {
            key: character.to_string(),
            modifiers: MenuShortcutModifiers {
                shift: modifiers.shift,
                control: modifiers.control,
                option: modifiers.option,
                command: modifiers.command,
            },
        };
        if menu
            .perform_key_equivalent(&wanted.key, wanted.modifiers)
            .unwrap_or(false)
        {
            return true;
        }
        let role = standard::role_for_shortcut(&menu.model(), &wanted);
        if let Some(role) = role {
            self.actions.perform(role);
        }
        role.is_some()
    }
}

pub(crate) fn bar() -> Frame {
    Frame::new()
        .max_width(f64::INFINITY)
        .alignment(Alignment::FILL)
}

fn menu_bar_view(
    focus: Property<bool>,
    model: Property<Option<MenuBarModel>>,
    menus: &Menus,
) -> impl View + use<> {
    let installed = menus.installed.clone();
    let actions = menus.actions.borrow().clone();
    let read = model.clone();
    let states = model.clone();
    let focused = focus.clone();
    Menubar::new(Localized::new(MENU_BAR_NAME), move |_: &Env| {
        read.with(|model| {
            model.as_ref().map_or_else(Vec::new, |model| {
                model
                    .menus()
                    .iter()
                    .map(|menu| (menu.title.clone(), menu_items(&menu.entries)))
                    .filter(|(_, items)| !items.is_empty())
                    .collect()
            })
        })
    })
    .with(move |mut bar| {
        states.with(|model| {
            let menus = model.as_ref().map_or(&[][..], MenuBarModel::menus);
            for (command, state) in menus.iter().flat_map(|menu| command_states(&menu.entries)) {
                let _ = bar.set_command(command, state);
            }
        });
        bar
    })
    .on_command(move |command| {
        if let Some(role) = standard::role(command) {
            actions.perform(role);
        } else if let Some(menu) = &*installed.borrow() {
            let _ = menu.perform_action(MenuCommandId(command.0));
        }
    })
    .focused(Binding::new(
        move || focused.get(),
        move |value| focus.set(value),
    ))
    .frame(bar())
}

pub(super) fn menu_items(entries: &[MenuEntry]) -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = Vec::new();
    for entry in entries {
        let item = match entry {
            MenuEntry::Command { command, state } => MenuItem::Action {
                label: state.title.clone(),
                command: CommandId(command.0),
                shortcut: state.shortcut.as_ref().and_then(shortcut),
                variant: MenuItemVariant::Default,
                check: if state.checked {
                    MenuCheck::Checkbox
                } else {
                    MenuCheck::None
                },
                icon: None,
            },
            MenuEntry::Submenu { title, entries } => MenuItem::Submenu {
                label: title.clone(),
                items: menu_items(entries),
            },
            MenuEntry::Role { role, title } => {
                let Some(command) = standard::command(*role) else {
                    continue;
                };
                MenuItem::Action {
                    label: title.clone(),
                    command,
                    shortcut: standard::shortcut(*role).as_ref().and_then(shortcut),
                    variant: MenuItemVariant::Default,
                    check: MenuCheck::None,
                    icon: None,
                }
            }
            MenuEntry::Separator if matches!(items.last(), None | Some(MenuItem::Separator)) => {
                continue;
            }
            MenuEntry::Separator => MenuItem::Separator,
        };
        items.push(item);
    }
    if matches!(items.last(), Some(MenuItem::Separator)) {
        items.pop();
    }
    items
}

pub(super) fn command_states(entries: &[MenuEntry]) -> Vec<(CommandId, CommandState)> {
    fn collect(entries: &[MenuEntry], states: &mut Vec<(CommandId, CommandState)>) {
        for entry in entries {
            match entry {
                MenuEntry::Command { command, state } => states.push((
                    CommandId(command.0),
                    CommandState {
                        enabled: state.enabled,
                        checked: state.checked,
                    },
                )),
                MenuEntry::Submenu { entries, .. } => collect(entries, states),
                MenuEntry::Role { .. } | MenuEntry::Separator => {}
            }
        }
    }
    let mut states = Vec::new();
    collect(entries, &mut states);
    states
}

fn shortcut(shortcut: &MenuShortcut) -> Option<String> {
    let mut characters = shortcut.key.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    let modifiers = shortcut.modifiers;
    Some(shortcut_label(
        Shortcut {
            key: Key::Character(character),
            modifiers: ShortcutModifiers {
                shift: modifiers.shift,
                control: modifiers.control,
                option: modifiers.option,
                command: modifiers.command,
            },
        },
        KeyConvention::Pc,
    ))
}
