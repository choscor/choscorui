use choscorui_core::{Locale, Localizer};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumberError {
    NotANumber,
    NotWhole,
    TooManyDecimals(usize),
    BelowMinimum(f64),
    AboveMaximum(f64),
    OutOfRange { min: f64, max: f64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DateError {
    NotADate,
    OutOfRange,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ValidationError {
    Number(NumberError),
    Date(DateError),
    Format,
    Choice,
    Color,
    YesNo,
    Email,
    Url,
    Tel,
    ReadOnly,
    MissingRow,
    Rejected,
    Message(String),
}

impl ValidationError {
    pub fn message(&self, strings: &Localizer) -> String {
        let locale = strings.locale();
        let text = |id: &str, args: &[(&str, &str)]| strings.message(id, args);
        match self {
            Self::Number(error) => match *error {
                NumberError::NotANumber => text("choscorui.validation.number", &[]),
                NumberError::NotWhole => text("choscorui.validation.whole_number", &[]),
                NumberError::TooManyDecimals(digits) => strings
                    .plural("choscorui.validation.decimals", digits as u64, &[])
                    .unwrap_or_else(|_| "choscorui.validation.decimals".to_owned()),
                NumberError::BelowMinimum(min) => text(
                    "choscorui.validation.minimum",
                    &[("min", &format_number(locale, min))],
                ),
                NumberError::AboveMaximum(max) => text(
                    "choscorui.validation.maximum",
                    &[("max", &format_number(locale, max))],
                ),
                NumberError::OutOfRange { min, max } => text(
                    "choscorui.validation.range",
                    &[
                        ("min", &format_number(locale, min)),
                        ("max", &format_number(locale, max)),
                    ],
                ),
            },
            Self::Date(DateError::NotADate) => text("choscorui.validation.date", &[]),
            Self::Date(DateError::OutOfRange) => text("choscorui.validation.date_range", &[]),
            Self::Format => text("choscorui.validation.format", &[]),
            Self::Choice => text("choscorui.validation.choice", &[]),
            Self::Color => text("choscorui.validation.color", &[("example", "#1E90FF")]),
            Self::YesNo => text("choscorui.validation.yes_no", &[]),
            Self::Email => text(
                "choscorui.validation.email",
                &[("example", "name@example.com")],
            ),
            Self::Url => text(
                "choscorui.validation.url",
                &[("example", "https://example.com")],
            ),
            Self::Tel => text("choscorui.validation.tel", &[]),
            Self::ReadOnly => text("choscorui.validation.read_only", &[]),
            Self::MissingRow => text("choscorui.validation.missing_row", &[]),
            Self::Rejected => text("choscorui.validation.rejected", &[]),
            Self::Message(message) => message.clone(),
        }
    }
}

impl From<NumberError> for ValidationError {
    fn from(error: NumberError) -> Self {
        Self::Number(error)
    }
}

impl From<DateError> for ValidationError {
    fn from(error: DateError) -> Self {
        Self::Date(error)
    }
}

impl From<String> for ValidationError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for ValidationError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

pub(crate) fn format_number(locale: &Locale, value: f64) -> String {
    let digits = (0..6)
        .find(|digits| {
            let scale = 10f64.powi(*digits as i32);
            ((value * scale).round() / scale - value).abs() <= f64::EPSILON * value.abs().max(1.0)
        })
        .unwrap_or(6);
    locale
        .format_decimal(value, digits)
        .unwrap_or_else(|_| value.to_string())
}
