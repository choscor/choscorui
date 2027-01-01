use choscorui_controls::{CommandId, EditCommand};
use choscorui_core::{MenuBarModel, MenuEntry, MenuRole, MenuShortcut};

fn index(role: MenuRole) -> Option<u64> {
    let index = MenuRole::ALL.iter().position(|known| *known == role)?;
    u64::try_from(index).ok()
}

pub(super) fn command(role: MenuRole) -> Option<CommandId> {
    let supported = EditCommand::from_role(role).is_some()
        || matches!(
            role,
            MenuRole::Quit
                | MenuRole::CloseWindow
                | MenuRole::Minimize
                | MenuRole::Zoom
                | MenuRole::FullScreen
        );
    supported
        .then(|| index(role))
        .flatten()
        .map(|index| CommandId(u64::MAX - index))
}

pub(super) fn role(id: CommandId) -> Option<MenuRole> {
    MenuRole::ALL
        .into_iter()
        .find(|role| command(*role) == Some(id))
}

pub(super) fn shortcut(role: MenuRole) -> Option<MenuShortcut> {
    match role {
        MenuRole::Minimize | MenuRole::FullScreen => None,
        _ => role.shortcut(),
    }
}

pub(super) fn role_for_shortcut(model: &MenuBarModel, wanted: &MenuShortcut) -> Option<MenuRole> {
    fn search(entries: &[MenuEntry], wanted: &MenuShortcut) -> Option<MenuRole> {
        entries.iter().find_map(|entry| match entry {
            MenuEntry::Role { role, .. } => {
                let takes_key = EditCommand::from_role(*role).is_none() && command(*role).is_some();
                let same = shortcut(*role).is_some_and(|own| {
                    own.modifiers == wanted.modifiers && own.key.eq_ignore_ascii_case(&wanted.key)
                });
                (takes_key && same).then_some(*role)
            }
            MenuEntry::Submenu { entries, .. } => search(entries, wanted),
            MenuEntry::Command { .. } | MenuEntry::Separator => None,
        })
    }
    model
        .menus()
        .iter()
        .find_map(|menu| search(&menu.entries, wanted))
}

pub(super) fn has_own_items(model: &MenuBarModel) -> bool {
    model
        .menus()
        .iter()
        .flat_map(|menu| &menu.entries)
        .any(|entry| matches!(entry, MenuEntry::Command { .. } | MenuEntry::Submenu { .. }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use choscorui_core::{MenuShortcutModifiers, MenuSpec};

    #[test]
    fn supported_items_map_to_a_command_and_back() {
        for known in MenuRole::ALL {
            if let Some(id) = command(known) {
                assert_eq!(role(id), Some(known));
            }
        }
        assert_eq!(command(MenuRole::Hide), None);
        assert_eq!(role(CommandId(1)), None);
    }

    #[test]
    fn a_shortcut_finds_the_items_that_no_control_handles() {
        let model = MenuBarModel::new(vec![MenuSpec::new(
            "App",
            MenuRole::ALL
                .into_iter()
                .map(|role| MenuEntry::role(role, "Item"))
                .collect(),
        )])
        .unwrap();
        let find = |key: &str| {
            let modifiers = MenuShortcutModifiers {
                command: true,
                ..MenuShortcutModifiers::default()
            };
            let key = key.to_owned();
            role_for_shortcut(&model, &MenuShortcut { key, modifiers })
        };
        assert_eq!(find("Q"), Some(MenuRole::Quit));
        assert_eq!(find("w"), Some(MenuRole::CloseWindow));
        assert_eq!(find("c"), None, "the focused control copies");
        assert_eq!(find("h"), None, "Linux does not hide apps");
        assert_eq!(find("m"), None);
        assert!(!has_own_items(&model));
    }
}
