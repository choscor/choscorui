use super::env::Env;
use super::menus::{MenuChoice, Row, role_title};
use super::state::{IntoLive, Live};
use super::text::{Localized, TextContent};
use super::widgets::Items;
use choscorui_core::{
    MenuBarModel, MenuCommandId, MenuEntry, MenuError, MenuItemState, MenuRole, MenuShortcut,
    MenuShortcutModifiers, MenuSpec,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct CommandMenu {
    title: Option<Live<TextContent>>,
    items: Rc<dyn Items<MenuChoice>>,
}

impl CommandMenu {
    pub fn new<M>(title: impl IntoLive<TextContent, M>, items: impl Items<MenuChoice>) -> Self {
        Self {
            title: Some(title.into_live()),
            items: Rc::new(items),
        }
    }

    pub fn standard() -> [Self; 3] {
        [Self::app(), Self::edit(), Self::window()]
    }

    pub fn app() -> Self {
        Self {
            title: None,
            items: groups(&[
                &[MenuRole::About],
                &[MenuRole::Services],
                &[MenuRole::Hide, MenuRole::HideOthers, MenuRole::ShowAll],
                &[MenuRole::Quit],
            ]),
        }
    }

    pub fn edit() -> Self {
        Self {
            title: Some(Live::Value(Localized::new("choscorui.menu.edit").into())),
            items: groups(&[
                &[MenuRole::Undo, MenuRole::Redo],
                &[
                    MenuRole::Cut,
                    MenuRole::Copy,
                    MenuRole::Paste,
                    MenuRole::SelectAll,
                ],
            ]),
        }
    }

    pub fn window() -> Self {
        Self {
            title: Some(Live::Value(Localized::new("choscorui.menu.window").into())),
            items: groups(&[
                &[MenuRole::CloseWindow],
                &[MenuRole::Minimize, MenuRole::Zoom, MenuRole::FullScreen],
                &[MenuRole::BringAllToFront],
            ]),
        }
    }
}

fn groups(groups: &[&[MenuRole]]) -> Rc<dyn Items<MenuChoice>> {
    let mut items = Vec::new();
    for group in groups {
        if !items.is_empty() {
            items.push(MenuChoice::separator());
        }
        items.extend(group.iter().copied().map(MenuChoice::role));
    }
    Rc::new(items)
}

pub struct LoweredMenus {
    model: MenuBarModel,
    actions: Vec<Rc<dyn Fn()>>,
}

impl LoweredMenus {
    pub fn lower(menus: &[CommandMenu], env: &Env) -> Result<Self, MenuError> {
        let mut actions = Vec::new();
        let specs = menus
            .iter()
            .map(|menu| {
                let entries = lower_rows(&menu.items.items(env), env, &mut actions);
                let title = menu.title.as_ref().map_or_else(
                    || env.app().name().to_owned(),
                    |title| title.get().resolve(env),
                );
                MenuSpec::new(title, entries)
            })
            .collect();
        Ok(Self {
            model: MenuBarModel::new(specs)?,
            actions,
        })
    }

    pub fn model(&self) -> &MenuBarModel {
        &self.model
    }

    pub fn action(&self, id: MenuCommandId) -> Option<Rc<dyn Fn()>> {
        let index = usize::try_from(id.0).ok()?.checked_sub(1)?;
        self.actions.get(index).cloned()
    }
}

fn lower_rows(rows: &[MenuChoice], env: &Env, actions: &mut Vec<Rc<dyn Fn()>>) -> Vec<MenuEntry> {
    rows.iter()
        .map(|choice| {
            let (label, checked, action) = match &choice.row {
                Row::Action(label, action) => (label, false, action),
                Row::Check(label, _, checked, action) => (label, checked(), action),
                Row::Submenu(label, items) => {
                    return MenuEntry::submenu(
                        label.get().resolve(env),
                        lower_rows(items, env, actions),
                    );
                }
                Row::Role(role) => return MenuEntry::role(*role, role_title(*role, env)),
                Row::Separator => return MenuEntry::Separator,
                Row::Label(label) => {
                    actions.push(Rc::new(|| {}));
                    let state = MenuItemState {
                        title: label.get().resolve(env),
                        enabled: false,
                        checked: false,
                        shortcut: None,
                    };
                    return MenuEntry::command(MenuCommandId(actions.len() as u64), state);
                }
            };
            actions.push(action.clone());
            let shortcut = choice.keys.map(|(key, modifiers)| MenuShortcut {
                key: key.to_string(),
                modifiers: MenuShortcutModifiers {
                    shift: modifiers.shift,
                    control: modifiers.control,
                    option: modifiers.option,
                    command: modifiers.command,
                },
            });
            MenuEntry::command(
                MenuCommandId(actions.len() as u64),
                MenuItemState {
                    title: label.get().resolve(env),
                    enabled: !choice.disabled.get(),
                    checked,
                    shortcut,
                },
            )
        })
        .collect()
}
