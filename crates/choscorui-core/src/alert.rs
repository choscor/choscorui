use crate::{AlertKind, AlertRequest};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DialogError {
    EmptyMessage,
    NoButtons,
    InvalidText,
    InvalidExtension,
    WrongThread,
    AppKitUnavailable,
    InvalidResult,
    Unavailable,
}

impl std::fmt::Display for DialogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyMessage => f.write_str("the alert message is empty"),
            Self::NoButtons => f.write_str("the alert has no buttons"),
            Self::InvalidText => f.write_str("text contains an interior NUL character"),
            Self::InvalidExtension => {
                f.write_str("a file extension is empty or contains a dot or slash")
            }
            Self::WrongThread => f.write_str("dialogs must run on the main thread"),
            Self::AppKitUnavailable => f.write_str("AppKit is unavailable"),
            Self::InvalidResult => f.write_str("AppKit returned an unexpected dialog result"),
            Self::Unavailable => f.write_str("the display server cannot show the dialog"),
        }
    }
}

impl std::error::Error for DialogError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlertButton {
    title: String,
}

impl AlertButton {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AlertStyle {
    Warning,
    #[default]
    Informational,
    Critical,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlertSpec {
    message: String,
    detail: Option<String>,
    buttons: Vec<AlertButton>,
    style: AlertStyle,
}

impl TryFrom<&AlertRequest> for AlertSpec {
    type Error = DialogError;

    fn try_from(request: &AlertRequest) -> Result<Self, DialogError> {
        let buttons = request.buttons.iter().map(AlertButton::new);
        let spec = Self::new(&request.message, buttons)?.with_style(match request.kind {
            AlertKind::Information => AlertStyle::Informational,
            AlertKind::Warning => AlertStyle::Warning,
            AlertKind::Critical => AlertStyle::Critical,
        });
        match &request.detail {
            Some(detail) => spec.with_detail(detail),
            None => Ok(spec),
        }
    }
}

impl AlertSpec {
    pub fn new(
        message: impl Into<String>,
        buttons: impl IntoIterator<Item = AlertButton>,
    ) -> Result<Self, DialogError> {
        let message = message.into();
        if message.is_empty() {
            return Err(DialogError::EmptyMessage);
        }
        validate_text(&message)?;
        let buttons: Vec<_> = buttons.into_iter().collect();
        if buttons.is_empty() {
            return Err(DialogError::NoButtons);
        }
        for button in &buttons {
            if button.title.is_empty() {
                return Err(DialogError::InvalidText);
            }
            validate_text(&button.title)?;
        }
        Ok(Self {
            message,
            detail: None,
            buttons,
            style: AlertStyle::default(),
        })
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Result<Self, DialogError> {
        let detail = detail.into();
        validate_text(&detail)?;
        self.detail = Some(detail);
        Ok(self)
    }

    pub fn with_style(mut self, style: AlertStyle) -> Self {
        self.style = style;
        self
    }

    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
    pub fn buttons(&self) -> &[AlertButton] {
        &self.buttons
    }
    pub fn style(&self) -> AlertStyle {
        self.style
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlertResponse {
    Button(usize),
    Cancelled,
}

impl AlertResponse {
    pub const FIRST_BUTTON_CODE: isize = 1000;

    pub fn from_native_code(code: isize, button_count: usize) -> Option<Self> {
        if code < Self::FIRST_BUTTON_CODE {
            return Some(Self::Cancelled);
        }
        let index = usize::try_from(code - Self::FIRST_BUTTON_CODE).ok()?;
        (index < button_count).then_some(Self::Button(index))
    }
}

fn validate_text(value: &str) -> Result<(), DialogError> {
    if value.contains('\0') {
        Err(DialogError::InvalidText)
    } else {
        Ok(())
    }
}
