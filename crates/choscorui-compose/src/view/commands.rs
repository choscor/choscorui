use super::env::Env;
use super::menus::{MenuChoice, Row};
use super::state::{IntoLive, Live};
use super::text::TextContent;
use super::widgets::Items;
use choscorui_core::{
    MenuBarModel, MenuCommandId, MenuEntry, MenuError, MenuItemState, MenuShortcut,
    MenuShortcutModifiers, MenuSpec,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct CommandMenu {
    title: Live<TextContent>,
    items: Rc<dyn Items<MenuChoice>>,
}

impl CommandMenu {
    pub fn new<M>(title: impl IntoLive<TextContent, M>, items: impl Items<MenuChoice>) -> Self {
        Self {
            title: title.into_live(),
            items: Rc::new(items),
        }
    }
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
                MenuSpec::new(menu.title.get().resolve(env), entries)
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
