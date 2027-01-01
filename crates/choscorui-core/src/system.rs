use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerState {
    pub on_battery: bool,
    pub charge: Option<f64>,
    pub charging: bool,
    pub low_power: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AppUsage {
    pub cpu: Duration,
    pub memory: u64,
    pub peak_memory: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Awake {
    System,
    Display,
}

#[must_use = "the computer can sleep again when this value is dropped"]
pub struct KeepAwake(Option<Box<dyn FnOnce()>>);

impl KeepAwake {
    pub fn new(release: impl FnOnce() + 'static) -> Self {
        Self(Some(Box::new(release)))
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

impl std::fmt::Debug for KeepAwake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeepAwake").finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AlertKind {
    #[default]
    Information,
    Warning,
    Critical,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlertRequest {
    pub kind: AlertKind,
    pub message: String,
    pub detail: Option<String>,
    pub buttons: Vec<String>,
}

impl AlertRequest {
    pub fn new(
        message: impl Into<String>,
        buttons: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            kind: AlertKind::Information,
            message: message.into(),
            detail: None,
            buttons: buttons.into_iter().map(Into::into).collect(),
        }
    }

    #[must_use]
    pub fn kind(mut self, kind: AlertKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AppInfo {
    pub name: Option<String>,
    pub identifier: Option<String>,
    pub version: Option<String>,
    pub build: Option<String>,
}
