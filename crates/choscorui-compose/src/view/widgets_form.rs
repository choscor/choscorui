use super::builtins::{as_whole, percent, to_number};
use super::configured::Configured;
use super::state::{Binding, IntoLive};
use super::text::TextContent;
use super::widgets::{Items, as_text, label, text};
use crate::reactive::Runtime;
use choscorui_controls as controls;
use choscorui_controls::{
    ControlKind, ControlMessage, ControlValue, DateTimeKind, InputGroupAddon, InputMask,
    NumberBase, RangeError,
};
use choscorui_core::{CivilDate, CivilDateTime, CivilTime, Color};

pub(super) fn as_number(value: &ControlValue) -> Option<f64> {
    match value {
        ControlValue::Number(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

pub type Label = Configured<controls::Label>;

impl Configured<controls::Label> {
    pub fn new<M>(content: impl IntoLive<TextContent, M>) -> Self {
        let content = label(content);
        Configured::custom(ControlKind::Label, move |env| {
            controls::Label::hosted(text(&content, env))
        })
    }
}

pub type InputGroup = Configured<controls::InputGroup>;

impl Configured<controls::InputGroup> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        addons: impl Items<InputGroupAddon>,
        value: Binding<String>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::InputGroup, move |env| {
            let field = controls::TextField::new(text(&name, env), "");
            controls::InputGroup::new(field, addons.items(env))
        })
        .bind(value, ControlValue::Text, as_text)
    }
}

impl Configured<controls::Input> {
    pub fn masked<M>(
        name: impl IntoLive<TextContent, M>,
        mask: InputMask,
        value: Binding<String>,
    ) -> Self {
        let name = label(name);
        let placeholder = mask.placeholder('_');
        Configured::custom(ControlKind::Input, move |env| {
            controls::Input::new(text(&name, env), "")
                .with_placeholder(placeholder.clone())
                .masked(mask.clone())
        })
        .bind(value, ControlValue::Text, as_text)
    }
}

pub type DecimalSpinBox = Configured<controls::DecimalSpinBox>;

impl Configured<controls::DecimalSpinBox> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        bounds: std::ops::RangeInclusive<f64>,
        step: f64,
        fraction_digits: usize,
        value: Binding<f64>,
    ) -> Self {
        let name = label(name);
        let limits = (*bounds.start(), *bounds.end());
        Configured::try_custom(ControlKind::Input, move |env| {
            let start = limits.0;
            controls::DecimalSpinBox::new(
                text(&name, env),
                env.locale(),
                limits,
                step,
                fraction_digits,
                start,
            )
        })
        .bind(value, ControlValue::Number, as_number)
    }
}

fn to_date_time(kind: DateTimeKind, value: CivilDateTime) -> ControlValue {
    let time = format!(
        "{:02}:{:02}:{:02}",
        value.time.hour(),
        value.time.minute(),
        value.time.second()
    );
    match kind {
        DateTimeKind::Date => ControlValue::Date(Some(value.date)),
        DateTimeKind::Time => ControlValue::Text(time),
        DateTimeKind::DateTime => ControlValue::Text(format!("{}T{time}", value.date.iso())),
    }
}

fn from_date_time(
    kind: DateTimeKind,
    current: CivilDateTime,
    value: &ControlValue,
) -> Option<CivilDateTime> {
    match (kind, value) {
        (DateTimeKind::Date, ControlValue::Date(Some(date))) => Some(CivilDateTime {
            date: *date,
            time: current.time,
        }),
        (DateTimeKind::Time, ControlValue::Text(text)) => Some(CivilDateTime {
            date: current.date,
            time: CivilTime::parse(text).ok()?,
        }),
        (DateTimeKind::DateTime, ControlValue::Text(text)) => {
            let (date, time) = text.split_once('T')?;
            Some(CivilDateTime {
                date: CivilDate::parse_iso(date).ok()?,
                time: CivilTime::parse(time).ok()?,
            })
        }
        _ => None,
    }
}

pub type DateTimeEdit = Configured<controls::DateTimeEdit>;

impl Configured<controls::DateTimeEdit> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        kind: DateTimeKind,
        value: Binding<CivilDateTime>,
    ) -> Self {
        let name = label(name);
        Configured::try_custom(ControlKind::Input, move |env| {
            let start = Runtime::untracked(|| value.try_get())?;
            Ok::<_, crate::ReactiveError>(controls::DateTimeEdit::new(
                text(&name, env),
                env.locale(),
                kind,
                start,
            ))
        })
        .value(move || {
            value
                .try_get()
                .map_or(ControlValue::Text(String::new()), |current| {
                    to_date_time(kind, current)
                })
        })
        .on_message(move |message| {
            if let ControlMessage::Changed(changed) = message
                && let Ok(current) = value.try_get()
                && let Some(next) = from_date_time(kind, current, changed)
            {
                value.set(next);
            }
        })
    }
}

pub type KeySequenceEdit = Configured<controls::KeySequenceEdit>;

impl Configured<controls::KeySequenceEdit> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        max_chords: usize,
        sequence: Binding<String>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Input, move |env| {
            controls::KeySequenceEdit::new(max_chords).with_name(text(&name, env))
        })
        .bind(sequence, ControlValue::Text, as_text)
    }

    #[must_use]
    pub fn placeholder<M>(self, placeholder: impl IntoLive<TextContent, M>) -> Self {
        let placeholder = label(placeholder);
        self.with_env(move |edit, env| edit.with_placeholder(text(&placeholder, env)))
    }

    #[must_use]
    pub fn clear_button(self) -> Self {
        self.with(|edit| edit.with_clear_button(true))
    }
}

pub type ColorPicker = Configured<controls::ColorPicker>;

impl Configured<controls::ColorPicker> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, hex: Binding<String>) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::ColorPicker, move |env| {
            controls::ColorPicker::new(Color::BLACK).with_name(text(&name, env))
        })
        .bind(hex, ControlValue::Text, as_text)
    }

    #[must_use]
    pub fn on_channels(self, action: impl Fn([f64; 4]) + 'static) -> Self {
        self.on_message(move |message| {
            if let ControlMessage::Changed(ControlValue::Channels(channels)) = message
                && let [hue, saturation, value, alpha] = channels[..]
            {
                action([hue, saturation, value, alpha]);
            }
        })
    }
}

pub type Dial = Configured<controls::HostedDial>;

impl Configured<controls::HostedDial> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, value: Binding<i32>) -> Self {
        let name = label(name);
        let limits = percent();
        let read = limits.clone();
        Configured::try_custom(ControlKind::Dial, move |env| {
            let limits = read.get();
            let range = limits.integers(0)?;
            Ok::<_, RangeError>(
                controls::Dial::new(range, limits.wrapping).hosted(text(&name, env)),
            )
        })
        .limited(limits)
        .bind(value, to_number, as_whole)
    }

    #[must_use]
    pub fn wrapping(self, wrapping: bool) -> Self {
        self.set_wrapping(wrapping)
    }
}

pub type NumericDisplay = Configured<controls::HostedNumericDisplay>;

impl Configured<controls::HostedNumericDisplay> {
    pub fn new<M, N, O>(
        name: impl IntoLive<TextContent, M>,
        digits: usize,
        base: impl IntoLive<NumberBase, N>,
        value: impl IntoLive<i64, O>,
    ) -> Self {
        let name = label(name);
        let base = base.into_live();
        Configured::custom(ControlKind::NumericDisplay, move |env| {
            controls::NumericDisplay::new(digits, base.get()).hosted(text(&name, env))
        })
        .value(value.into_live().map(exact))
    }

    pub fn counter<M, N>(
        name: impl IntoLive<TextContent, M>,
        digits: usize,
        base: impl IntoLive<NumberBase, N>,
        value: Binding<i64>,
    ) -> Self {
        let name = label(name);
        let base = base.into_live();
        Configured::custom(ControlKind::NumericDisplay, move |env| {
            controls::NumericDisplay::new(digits, base.get())
                .hosted(text(&name, env))
                .counter()
        })
        .bind(value, exact, |value| match value {
            ControlValue::Text(text) => text.parse().ok(),
            _ => None,
        })
    }
}

fn exact(value: i64) -> ControlValue {
    ControlValue::Text(value.to_string())
}
