use super::configured::Configured;
use super::control_ref::ControlRef;
use super::env::Env;
use super::state::{Binding, IntoLive};
use super::text::TextContent;
use super::widgets::{Items, label, text};
use choscorui_controls as controls;
use choscorui_controls::{
    ControlKind, ControlMessage, ControlValue, DockLayout, FileDialogOutcome, StatusSection,
    TitleBarHandle, ToolbarArea, ToolbarItem,
};
use choscorui_core::{FileDialogRequest, Size};
use std::path::PathBuf;

pub type Toolbar = Configured<controls::HostedToolbar>;

impl Configured<controls::HostedToolbar> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        area: ToolbarArea,
        items: impl Items<ToolbarItem>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Toolbar, move |env| {
            let mut toolbar = controls::Toolbar::new(text(&name, env), items.items(env));
            toolbar.move_to(area);
            toolbar.hosted()
        })
    }
}

pub type StatusBar = Configured<controls::StatusBar>;

impl Configured<controls::StatusBar> {
    pub fn new<M>(
        message: impl IntoLive<TextContent, M>,
        sections: impl Items<StatusSection>,
    ) -> Self {
        let message = label(message);
        Configured::custom(ControlKind::StatusBar, move |env| {
            let mut bar = controls::StatusBar::new();
            bar.set_default_text(text(&message, env));
            for section in sections.items(env) {
                bar.set_section(&section.key, section.text, section.width);
            }
            bar
        })
    }
}

pub type Dock = Configured<DockLayout>;

impl Configured<DockLayout> {
    pub fn new(layout: impl Fn(&Env) -> DockLayout + 'static) -> Self {
        Configured::custom(ControlKind::Dock, layout)
    }

    #[must_use]
    pub fn arrangement(self, saved: Binding<String>) -> Self {
        let dock = ControlRef::new();
        let read = dock.clone();
        self.control_ref(&dock)
            .value(move || ControlValue::Text(saved.get()))
            .on_message(move |_| {
                if let Some(text) = read.with(DockLayout::save) {
                    saved.set(text);
                }
            })
    }
}

pub type SizeGrip = Configured<controls::SizeGrip>;

impl Configured<controls::SizeGrip> {
    pub fn new(minimum: Size, maximum: Size, on_resize: impl Fn(Size) + 'static) -> Self {
        Configured::custom(ControlKind::SizeGrip, move |_| {
            controls::SizeGrip::new(minimum, maximum, false)
        })
        .on_message(move |message| {
            if let ControlMessage::Changed(ControlValue::Range(width, height)) = message {
                on_resize(Size::new(*width, *height));
            }
        })
    }
}

pub type TitleBar = Configured<controls::TitleBar>;

impl Configured<controls::TitleBar> {
    pub fn new<M>(title: impl IntoLive<TextContent, M>, handle: TitleBarHandle) -> Self {
        let title = label(title);
        Configured::custom(ControlKind::TitleBar, move |env| {
            controls::TitleBar::new(text(&title, env), handle.clone())
        })
    }
}

pub type FileDialog = Configured<controls::FileDialog>;

impl Configured<controls::FileDialog> {
    pub fn new(
        request: FileDialogRequest,
        directory: impl Into<PathBuf>,
        outcome: Binding<Option<FileDialogOutcome>>,
    ) -> Self {
        let directory = directory.into();
        let dialog = ControlRef::new();
        let read = dialog.clone();
        Configured::custom(ControlKind::Dialog, move |env| {
            controls::FileDialog::from_request(&request, directory.clone(), &env.localizer())
        })
        .control_ref(&dialog)
        .on_message(move |message| {
            if matches!(
                message,
                ControlMessage::Activated | ControlMessage::Dismissed
            ) && let Some(result) = read.with(|dialog| dialog.result().take()).flatten()
            {
                outcome.set(Some(result));
            }
        })
    }
}
