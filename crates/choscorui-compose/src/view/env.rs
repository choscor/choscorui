use super::actions::{AppActions, WindowActions};
use super::find::TextFind;
use super::state::{IntoLive, Live};
use super::storage::Storage;
use choscorui_controls::{ButtonVariant, ControlSize};
use choscorui_core::{
    Animation, AnnouncementPriority, Catalog, Color, ColorRole, DesignTokens, FontFamily,
    FontWeight, LayoutDirection, Locale, Localizer, Log, RadiusScale, Rect, Services, ShadowLayers,
    ShadowScale, Space, SystemAppearance, TextPreset, Tracking,
};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Announcer(Rc<RefCell<Vec<(String, AnnouncementPriority)>>>);

impl Announcer {
    pub fn announce(&self, text: impl Into<String>, priority: AnnouncementPriority) {
        let text = text.into();
        if !text.trim().is_empty() {
            self.0.borrow_mut().push((text, priority));
        }
    }

    pub(crate) fn take(&self) -> Vec<(String, AnnouncementPriority)> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Role(ColorRole),
    Color(Color),
}

impl Fill {
    pub fn resolve(self, tokens: &DesignTokens) -> Color {
        match self {
            Self::Role(role) => tokens.color(role),
            Self::Color(color) => color,
        }
    }
}

impl From<ColorRole> for Fill {
    fn from(role: ColorRole) -> Self {
        Self::Role(role)
    }
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Self::Color(color)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    Space(Space),
    Points(f64),
}

impl Metric {
    pub fn resolve(self, tokens: &DesignTokens) -> f64 {
        match self {
            Self::Space(step) => tokens.gap(step),
            Self::Points(points) => points,
        }
    }
}

impl From<Space> for Metric {
    fn from(step: Space) -> Self {
        Self::Space(step)
    }
}

impl From<f64> for Metric {
    fn from(points: f64) -> Self {
        Self::Points(points)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    Scale(RadiusScale),
    Points(f64),
}

impl Corner {
    pub fn resolve(self, tokens: &DesignTokens, bounds: Rect) -> f64 {
        match self {
            Self::Scale(step) => tokens.radius_for(step, bounds),
            Self::Points(points) => {
                let half = bounds.size.width.min(bounds.size.height).max(0.0) / 2.0;
                points.min(half)
            }
        }
    }
}

impl From<RadiusScale> for Corner {
    fn from(step: RadiusScale) -> Self {
        Self::Scale(step)
    }
}

impl From<f64> for Corner {
    fn from(points: f64) -> Self {
        Self::Points(points)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Elevation {
    Scale(ShadowScale),
    Layers(ShadowLayers),
}

impl Elevation {
    pub fn resolve(self, tokens: &DesignTokens) -> ShadowLayers {
        match self {
            Self::Scale(step) => tokens.shadow(step),
            Self::Layers(layers) => layers,
        }
    }
}

impl From<ShadowScale> for Elevation {
    fn from(step: ShadowScale) -> Self {
        Self::Scale(step)
    }
}

impl From<ShadowLayers> for Elevation {
    fn from(layers: ShadowLayers) -> Self {
        Self::Layers(layers)
    }
}

#[derive(Clone, Default)]
pub struct TextEnv {
    pub preset: Option<Live<TextPreset>>,
    pub family: Option<Live<FontFamily>>,
    pub weight: Option<Live<FontWeight>>,
    pub tracking: Option<Live<Tracking>>,
    pub foreground: Option<Live<Fill>>,
    pub italic: Option<Live<bool>>,
    pub underline: Option<Live<bool>>,
    pub strikethrough: Option<Live<bool>>,
    pub line_limit: Option<usize>,
    pub line_spacing: f64,
    pub selectable: bool,
    pub(crate) find: Option<TextFind>,
}

#[derive(Clone)]
pub struct Env {
    pub(crate) catalog: Rc<Catalog>,
    pub(crate) locale: Live<Locale>,
    pub(crate) direction: Option<Live<LayoutDirection>>,
    pub(crate) disabled: Live<bool>,
    pub(crate) button_variant: Option<Live<ButtonVariant>>,
    pub(crate) control_size: Option<Live<ControlSize>>,
    pub(crate) text: TextEnv,
    pub(crate) animation: Option<Animation>,
    services: Services,
    storage: Option<Storage>,
    announcer: Announcer,
    log: Log,
    system_appearance: Live<SystemAppearance>,
    app: AppActions,
    window: WindowActions,
    values: HashMap<TypeId, Rc<dyn Any>>,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            catalog: Rc::new(Catalog::new()),
            locale: Live::Value(Locale::root()),
            direction: None,
            disabled: Live::Value(false),
            button_variant: None,
            control_size: None,
            text: TextEnv::default(),
            animation: None,
            services: Services::none(),
            storage: None,
            announcer: Announcer::default(),
            log: Log::none(),
            system_appearance: Live::Value(SystemAppearance::default()),
            app: AppActions::default(),
            window: WindowActions::default(),
            values: HashMap::new(),
        }
    }
}

impl Env {
    pub fn new<M>(catalog: Rc<Catalog>, locale: impl IntoLive<Locale, M>) -> Self {
        Self {
            catalog,
            locale: locale.into_live(),
            ..Self::default()
        }
    }

    pub fn locale(&self) -> Locale {
        self.locale.get()
    }

    pub fn set_locale<M>(&mut self, locale: impl IntoLive<Locale, M>) {
        self.locale = locale.into_live();
    }

    pub fn set_catalog(&mut self, catalog: Rc<Catalog>) {
        self.catalog = catalog;
    }

    pub fn direction(&self) -> LayoutDirection {
        match &self.direction {
            Some(direction) => direction.get(),
            None => self.locale.get().direction(),
        }
    }

    pub fn disabled(&self) -> bool {
        self.disabled.get()
    }

    pub fn button_variant(&self) -> Option<ButtonVariant> {
        self.button_variant.as_ref().map(Live::get)
    }

    pub fn control_size(&self) -> Option<ControlSize> {
        self.control_size.as_ref().map(Live::get)
    }

    pub fn text_env(&self) -> &TextEnv {
        &self.text
    }

    pub fn localizer(&self) -> Localizer {
        Localizer::new(self.locale.get(), Catalog::clone(&self.catalog))
    }

    pub fn text(&self, id: &str, args: &[(&str, &str)]) -> String {
        self.localizer().message(id, args)
    }

    pub fn plural(&self, id: &str, count: u64, args: &[(&str, &str)]) -> String {
        self.localizer()
            .plural(id, count, args)
            .unwrap_or_else(|_| id.to_owned())
    }

    pub fn services(&self) -> &Services {
        &self.services
    }

    pub fn set_services(&mut self, services: Services) {
        self.services = services;
    }

    pub fn system_appearance(&self) -> SystemAppearance {
        self.system_appearance.get()
    }

    pub fn set_system_appearance<M>(&mut self, appearance: impl IntoLive<SystemAppearance, M>) {
        self.system_appearance = appearance.into_live();
    }

    pub fn app(&self) -> &AppActions {
        &self.app
    }

    pub fn set_app(&mut self, app: AppActions) {
        self.app = app;
    }

    pub fn window(&self) -> &WindowActions {
        &self.window
    }

    pub fn set_window(&mut self, window: WindowActions) {
        self.window = window;
    }

    pub fn log(&self) -> &Log {
        &self.log
    }

    pub fn set_log(&mut self, log: Log) {
        self.log = log;
    }

    pub fn announcer(&self) -> &Announcer {
        &self.announcer
    }

    pub fn storage(&self) -> Option<&Storage> {
        self.storage.as_ref()
    }

    pub fn set_storage(&mut self, storage: Storage) {
        self.storage = Some(storage);
    }

    pub fn value<T: Any>(&self) -> Option<&T> {
        self.values
            .get(&TypeId::of::<T>())
            .and_then(|value| value.downcast_ref::<T>())
    }

    pub fn set_value<T: Any>(&mut self, value: T) {
        self.values.insert(TypeId::of::<T>(), Rc::new(value));
    }
}
