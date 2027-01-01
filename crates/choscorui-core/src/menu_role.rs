use crate::{MenuShortcut, MenuShortcutModifiers};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum MenuRole {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    CloseWindow,
    Minimize,
    Zoom,
    FullScreen,
    BringAllToFront,
}

impl MenuRole {
    pub const ALL: [Self; 17] = [
        Self::About,
        Self::Services,
        Self::Hide,
        Self::HideOthers,
        Self::ShowAll,
        Self::Quit,
        Self::Undo,
        Self::Redo,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::CloseWindow,
        Self::Minimize,
        Self::Zoom,
        Self::FullScreen,
        Self::BringAllToFront,
    ];

    pub const fn message(self) -> &'static str {
        match self {
            Self::About => "choscorui.menu.about",
            Self::Services => "choscorui.menu.services",
            Self::Hide => "choscorui.menu.hide",
            Self::HideOthers => "choscorui.menu.hide_others",
            Self::ShowAll => "choscorui.menu.show_all",
            Self::Quit => "choscorui.menu.quit",
            Self::Undo => "choscorui.menu.undo",
            Self::Redo => "choscorui.menu.redo",
            Self::Cut => "choscorui.menu.cut",
            Self::Copy => "choscorui.menu.copy",
            Self::Paste => "choscorui.menu.paste",
            Self::SelectAll => "choscorui.menu.select_all",
            Self::CloseWindow => "choscorui.menu.close_window",
            Self::Minimize => "choscorui.menu.minimize",
            Self::Zoom => "choscorui.menu.zoom",
            Self::FullScreen => "choscorui.menu.full_screen",
            Self::BringAllToFront => "choscorui.menu.bring_all_to_front",
        }
    }

    pub fn shortcut(self) -> Option<MenuShortcut> {
        let command = MenuShortcutModifiers {
            command: true,
            ..MenuShortcutModifiers::default()
        };
        let (key, modifiers) = match self {
            Self::Hide => ("h", command),
            Self::HideOthers => (
                "h",
                MenuShortcutModifiers {
                    option: true,
                    ..command
                },
            ),
            Self::Quit => ("q", command),
            Self::Undo => ("z", command),
            Self::Redo => (
                "z",
                MenuShortcutModifiers {
                    shift: true,
                    ..command
                },
            ),
            Self::Cut => ("x", command),
            Self::Copy => ("c", command),
            Self::Paste => ("v", command),
            Self::SelectAll => ("a", command),
            Self::CloseWindow => ("w", command),
            Self::Minimize => ("m", command),
            Self::FullScreen => (
                "f",
                MenuShortcutModifiers {
                    control: true,
                    ..command
                },
            ),
            Self::About | Self::Services | Self::ShowAll | Self::Zoom | Self::BringAllToFront => {
                return None;
            }
        };
        Some(MenuShortcut {
            key: key.to_owned(),
            modifiers,
        })
    }
}
