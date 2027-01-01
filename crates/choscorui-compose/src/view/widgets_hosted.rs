use super::configured::Configured;
use super::menus::{Actions, MenuChoice};
use super::state::{Binding, IntoLive};
use super::text::TextContent;
use super::widgets::{Items, as_index, as_position, label, text, to_position};
use crate::reactive::Runtime;
use choscorui_controls as controls;
use choscorui_controls::{
    CommandId, ControlKind, ControlValue, DialogButton, MenuItem, ScrollOrientation, ToastPosition,
    Toasts, ToolButtonMenu,
};
use std::rc::Rc;

const NO_COMMAND: CommandId = CommandId(0);

fn as_number(value: &ControlValue) -> Option<f64> {
    match value {
        ControlValue::Number(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

fn as_bool(value: &ControlValue) -> Option<bool> {
    match value {
        ControlValue::Bool(value) => Some(*value),
        _ => None,
    }
}

pub type AvatarGroup = Configured<controls::AvatarGroup>;

impl Configured<controls::AvatarGroup> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        avatars: impl Items<controls::Avatar>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Avatar, move |env| {
            controls::AvatarGroup::new(text(&name, env), avatars.items(env))
        })
    }
}

pub type ToolBox = Configured<controls::ToolBox>;

impl Configured<controls::ToolBox> {
    pub fn new(titles: impl Items<String>, open: Binding<usize>) -> Self {
        Configured::custom(ControlKind::Accordion, move |env| {
            controls::ToolBox::new(titles.items(env))
        })
        .bind(open, to_position, as_position)
    }
}

pub type ScrollBar = Configured<controls::ScrollBar>;

impl Configured<controls::ScrollBar> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        orientation: ScrollOrientation,
        content: f64,
        viewport: f64,
        offset: Binding<f64>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::ScrollArea, move |env| {
            let mut bar = controls::ScrollBar::new(text(&name, env), orientation);
            bar.set_range(content, viewport, viewport);
            bar
        })
        .bind(offset, ControlValue::Number, as_number)
    }

    #[must_use]
    pub fn line_step(self, step: f64) -> Self {
        self.with(move |mut bar| {
            bar.set_line_step(step);
            bar
        })
    }
}

pub type Toaster = Configured<controls::Toaster>;

impl Configured<controls::Toaster> {
    pub fn new<M, N>(
        name: impl IntoLive<TextContent, M>,
        toasts: Toasts,
        close: impl IntoLive<TextContent, N>,
    ) -> Self {
        let (name, close) = (label(name), label(close));
        Configured::custom(ControlKind::Toast, move |env| {
            controls::Toaster::new(text(&name, env), toasts.clone(), text(&close, env))
        })
    }

    #[must_use]
    pub fn position(self, position: ToastPosition) -> Self {
        self.with(move |toaster| toaster.with_position(position))
    }
}

pub type ToolButton = Configured<controls::HostedToolButton>;

impl Configured<controls::HostedToolButton> {
    pub fn new<M>(label: impl IntoLive<TextContent, M>, action: impl Fn() + 'static) -> Self {
        let label = self::label(label);
        Configured::custom(ControlKind::Toggle, move |env| {
            controls::ToolButton::new(text(&label, env), NO_COMMAND).hosted()
        })
        .on_command(move |command| {
            if command == NO_COMMAND {
                action();
            }
        })
    }

    #[must_use]
    pub fn checked(self, checked: Binding<bool>) -> Self {
        self.with(|button| button.with_checkable(true))
            .bind(checked, ControlValue::Bool, as_bool)
    }

    #[must_use]
    pub fn menu(self, menu: ToolButtonMenu, items: impl Items<MenuChoice>) -> Self {
        let actions: Actions = Rc::default();
        let built = actions.clone();
        self.with_env(move |button, env| {
            let (mut list, mut states) = (Vec::new(), Vec::new());
            let rows = super::menus::build(&items.items(env), env, &mut list, &mut states);
            *built.borrow_mut() = list;
            let mut button = button.with_menu(menu).with_items(rows);
            for (command, state) in states {
                let _ = button.set_command(command, state);
            }
            button
        })
        .on_command(move |CommandId(id)| {
            let index = usize::try_from(id).ok().and_then(|id| id.checked_sub(1));
            let action = index.and_then(|index| actions.borrow().get(index).cloned());
            if let Some(action) = action {
                action();
            }
        })
    }
}

pub type CommandLink = Configured<controls::HostedCommandLink>;

impl Configured<controls::HostedCommandLink> {
    pub fn new<M, N>(
        title: impl IntoLive<TextContent, M>,
        description: impl IntoLive<TextContent, N>,
        action: impl Fn() + 'static,
    ) -> Self {
        let (title, description) = (label(title), label(description));
        Configured::custom(ControlKind::Item, move |env| {
            controls::CommandLink::new(text(&title, env), text(&description, env))
                .hosted(NO_COMMAND)
        })
        .on_activate(action)
    }
}

pub type AlertDialog = Configured<controls::HostedAlertDialog>;

impl Configured<controls::HostedAlertDialog> {
    pub fn new<M, N>(
        title: impl IntoLive<TextContent, M>,
        message: impl IntoLive<TextContent, N>,
        buttons: impl Items<DialogButton>,
        presented: Binding<bool>,
    ) -> Self {
        let (title, message) = (label(title), label(message));
        Configured::custom(ControlKind::AlertDialog, move |env| {
            controls::AlertDialog::new(text(&title, env), text(&message, env), buttons.items(env))
                .hosted()
        })
        .open(presented)
    }

    pub fn window<M, N>(
        title: impl IntoLive<TextContent, M>,
        message: impl IntoLive<TextContent, N>,
        buttons: impl Items<DialogButton>,
    ) -> Self {
        let (title, message) = (label(title), label(message));
        Configured::custom(ControlKind::AlertDialog, move |env| {
            controls::AlertDialog::new(text(&title, env), text(&message, env), buttons.items(env))
                .window()
        })
    }

    #[must_use]
    pub fn detail<M>(self, detail: impl IntoLive<TextContent, M>) -> Self {
        let detail = label(detail);
        self.with_env(move |alert, env| alert.with_detail(text(&detail, env)))
    }
}

pub type DropdownMenu = Configured<controls::HostedDropdownMenu>;

impl Configured<controls::HostedDropdownMenu> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, items: impl Items<MenuItem>) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Menu, move |env| {
            controls::DropdownMenu::new(items.items(env)).hosted(text(&name, env))
        })
    }
}

pub type FontChooser = Configured<controls::FontChooser>;

impl Configured<controls::FontChooser> {
    pub fn new(
        families: impl Items<String>,
        fallback: impl Into<String>,
        selected: Binding<Option<usize>>,
    ) -> Self {
        let fallback = fallback.into();
        Configured::custom(ControlKind::Combobox, move |env| {
            let families = families.items(env);
            let chosen = Runtime::untracked(|| selected.try_get()).ok().flatten();
            let current = chosen
                .and_then(|index| families.get(index))
                .cloned()
                .unwrap_or_default();
            controls::FontChooser::new(families, &current, fallback.clone())
        })
        .bind(selected, ControlValue::Index, as_index)
    }
}
