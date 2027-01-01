use crate::Localizer;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Support {
    Supported,
    Unsupported,
    Conditional(Condition),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Condition {
    AppBundle,
    StatusNotifierHost,
    Starting,
}

impl Condition {
    pub fn message_id(self) -> &'static str {
        match self {
            Self::AppBundle => "choscorui.condition.app_bundle",
            Self::StatusNotifierHost => "choscorui.condition.status_notifier_host",
            Self::Starting => "choscorui.condition.starting",
        }
    }

    pub fn message(self, strings: &Localizer) -> String {
        strings.message(self.message_id(), &[])
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Localizer::builtin()))
    }
}

impl Support {
    pub fn is_supported(self) -> bool {
        self == Self::Supported
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum KeyConvention {
    Mac,
    Pc,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct BackendCapabilities {
    pub backend: &'static str,
    pub multiple_windows: Support,
    pub native_menus: Support,
    pub context_menus: Support,
    pub native_dialogs: Support,
    pub clipboard: Support,
    pub drag_and_drop: Support,
    pub input_methods: Support,
    pub accessibility: Support,
    pub status_items: Support,
    pub notifications: Support,
    pub open_urls: Support,
    pub system_appearance: Support,
    pub text_shaping: Support,
    pub image_codecs: Support,
    pub gpu_painting: Support,
    pub keyboard: KeyConvention,
    pub app_icon: Support,
    pub spelling: Support,
    pub printing: Support,
    pub native_views: Support,
    pub media: Support,
    pub alerts: Support,
    pub trash: Support,
    pub sharing: Support,
    pub recent_files: Support,
    pub power: Support,
    pub authentication: Support,
    pub window_styles: Support,
    pub font_files: Support,
}

impl BackendCapabilities {
    pub fn none(backend: &'static str) -> Self {
        Self {
            backend,
            multiple_windows: Support::Unsupported,
            native_menus: Support::Unsupported,
            context_menus: Support::Unsupported,
            native_dialogs: Support::Unsupported,
            clipboard: Support::Unsupported,
            drag_and_drop: Support::Unsupported,
            input_methods: Support::Unsupported,
            accessibility: Support::Unsupported,
            status_items: Support::Unsupported,
            notifications: Support::Unsupported,
            open_urls: Support::Unsupported,
            system_appearance: Support::Unsupported,
            text_shaping: Support::Unsupported,
            image_codecs: Support::Unsupported,
            gpu_painting: Support::Unsupported,
            keyboard: KeyConvention::Pc,
            app_icon: Support::Unsupported,
            spelling: Support::Unsupported,
            printing: Support::Unsupported,
            native_views: Support::Unsupported,
            media: Support::Unsupported,
            alerts: Support::Unsupported,
            trash: Support::Unsupported,
            sharing: Support::Unsupported,
            recent_files: Support::Unsupported,
            power: Support::Unsupported,
            authentication: Support::Unsupported,
            window_styles: Support::Unsupported,
            font_files: Support::Unsupported,
        }
    }
}
