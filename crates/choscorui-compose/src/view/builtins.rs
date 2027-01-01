use super::configured::Configured;
use super::limits::{Limits, SharedLimits};
use super::state::{Binding, IntoLive};
use super::text::TextContent;
use super::widgets::{Items, as_dates, as_index, as_position, as_text, label, text, to_position};
use crate::reactive::Runtime;
use choscorui_controls as controls;
use choscorui_controls::{
    CalendarMode, ComboItem, ControlKind, ControlMessage, ControlValue, RangeError,
    SliderOrientation,
};
use choscorui_core::{CivilDate, ItemKey};
use std::cell::Cell;
use std::rc::Rc;

pub(super) fn as_whole(value: &ControlValue) -> Option<i32> {
    match value {
        ControlValue::Number(number) if number.is_finite() => Some(
            number
                .round()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
        ),
        _ => None,
    }
}

pub(super) fn to_number(value: i32) -> ControlValue {
    ControlValue::Number(f64::from(value))
}

pub(super) fn percent() -> SharedLimits {
    Rc::new(Cell::new(Limits::new(0.0, 100.0)))
}

pub type Slider = Configured<controls::Slider>;

impl Configured<controls::Slider> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, value: Binding<i32>) -> Self {
        Self::oriented(name, value, SliderOrientation::Horizontal)
    }

    pub fn vertical<M>(name: impl IntoLive<TextContent, M>, value: Binding<i32>) -> Self {
        Self::oriented(name, value, SliderOrientation::Vertical)
    }

    fn oriented<M>(
        name: impl IntoLive<TextContent, M>,
        value: Binding<i32>,
        orientation: SliderOrientation,
    ) -> Self {
        let name = label(name);
        let limits = percent();
        let read = limits.clone();
        Configured::try_custom(ControlKind::Slider, move |env| {
            let range = read.get().integers(0)?;
            Ok::<_, RangeError>(controls::Slider::new(text(&name, env), range, orientation))
        })
        .limited(limits)
        .bind(value, to_number, as_whole)
    }
}

pub type SpinBox = Configured<controls::SpinBox>;

impl Configured<controls::SpinBox> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, value: Binding<i32>) -> Self {
        let name = label(name);
        let limits = percent();
        let read = limits.clone();
        Configured::try_custom(ControlKind::Input, move |env| {
            let range = read.get().integers(0)?;
            Ok::<_, RangeError>(
                controls::SpinBox::new(text(&name, env), range).with_locale(env.locale()),
            )
        })
        .limited(limits)
        .bind(value, to_number, as_whole)
    }
}

pub type Progress = Configured<controls::Progress>;

impl Configured<controls::Progress> {
    pub fn new<M, N>(name: impl IntoLive<TextContent, M>, value: impl IntoLive<u32, N>) -> Self {
        let name = label(name);
        let limits = percent();
        let read = limits.clone();
        Configured::try_custom(ControlKind::Progress, move |env| {
            let maximum = read.get().maximum as u32;
            controls::Progress::new(text(&name, env), 0, maximum)
        })
        .limited(limits)
        .value(
            value
                .into_live()
                .map(|value| ControlValue::Number(f64::from(value))),
        )
    }

    #[must_use]
    pub fn maximum(self, maximum: u32) -> Self {
        self.change_limits(|limits| {
            limits.maximum = f64::from(maximum.max(1));
            (maximum == 0).then(|| "the maximum 0 is not positive; the view uses 1".to_owned())
        })
    }

    pub fn optional<M, N>(
        name: impl IntoLive<TextContent, M>,
        value: impl IntoLive<Option<u32>, N>,
    ) -> Self {
        let name = label(name);
        let limits = percent();
        let read = limits.clone();
        Configured::try_custom(ControlKind::Progress, move |env| {
            let maximum = read.get().maximum as u32;
            controls::Progress::new(text(&name, env), 0, maximum)
        })
        .limited(limits)
        .value(value.into_live().map(|value| match value {
            Some(value) => ControlValue::Number(f64::from(value)),
            None => ControlValue::Mixed(None),
        }))
    }

    pub fn indeterminate<M>(name: impl IntoLive<TextContent, M>) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Progress, move |env| {
            controls::Progress::indeterminate(text(&name, env))
        })
    }
}

pub type TextField = Configured<controls::TextField>;

impl Configured<controls::TextField> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, value: Binding<String>) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Input, move |env| {
            controls::TextField::new(text(&name, env), "")
        })
        .bind(value, ControlValue::Text, as_text)
    }
}

pub type RadioGroup = Configured<controls::HostedRadioGroup>;

impl Configured<controls::HostedRadioGroup> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        options: impl Items<String>,
        selected: Binding<usize>,
    ) -> Self {
        let name = label(name);
        Configured::try_custom(ControlKind::RadioGroup, move |env| {
            controls::RadioGroup::hosted(text(&name, env), options.items(env), 0)
        })
        .bind(selected, to_position, as_position)
    }

    #[must_use]
    pub fn disabled_option(self, index: usize) -> Self {
        self.with_check(move |group| {
            group
                .disable(index)
                .err()
                .map(|error| format!("option {index} stays enabled: {error}"))
        })
    }
}

pub type Tabs = Configured<controls::HostedTabs>;

impl Configured<controls::HostedTabs> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        tabs: impl Items<String>,
        selected: Binding<usize>,
    ) -> Self {
        let name = label(name);
        Configured::try_custom(ControlKind::Tabs, move |env| {
            controls::Tabs::hosted(text(&name, env), tabs.items(env), 0)
        })
        .bind(selected, to_position, as_position)
    }

    #[must_use]
    pub fn disabled_tab(self, index: usize) -> Self {
        self.with_check(move |tabs| {
            tabs.disable(index)
                .err()
                .map(|error| format!("tab {index} stays enabled: {error}"))
        })
    }
}

fn combo_items(items: Vec<String>) -> Vec<ComboItem> {
    items
        .into_iter()
        .enumerate()
        .map(|(index, text)| ComboItem {
            key: ItemKey(index as u64),
            text,
        })
        .collect()
}

pub type Combobox = Configured<controls::Combobox>;

impl Configured<controls::Combobox> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        items: impl Items<String>,
        selected: Binding<Option<usize>>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Combobox, move |env| {
            let mut combobox = controls::Combobox::new(text(&name, env), false);
            combobox.set_items(combo_items(items.items(env)));
            combobox
        })
        .bind(selected, ControlValue::Index, as_index)
    }

    pub fn editable<M>(
        name: impl IntoLive<TextContent, M>,
        items: impl Items<String>,
        value: Binding<String>,
    ) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::Combobox, move |env| {
            let mut combobox = controls::Combobox::new(text(&name, env), true);
            combobox.set_items(combo_items(items.items(env)));
            combobox
        })
        .bind(value, ControlValue::Text, as_text)
    }

    #[must_use]
    pub fn placeholder<M>(self, placeholder: impl IntoLive<TextContent, M>) -> Self {
        let placeholder = label(placeholder);
        self.with_env(move |combobox, env| combobox.with_placeholder(text(&placeholder, env)))
    }
}

pub type TextEditor = Configured<controls::TextEditor>;

impl Configured<controls::TextEditor> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, value: Binding<String>) -> Self {
        let name = label(name);
        Configured::custom(ControlKind::TextEditor, move |env| {
            controls::TextEditor::new(text(&name, env), "")
        })
        .bind(value, ControlValue::Text, as_text)
    }
}

pub type Calendar = Configured<controls::Calendar>;

impl Configured<controls::Calendar> {
    pub fn new(selected: Binding<CivilDate>) -> Self {
        Configured::try_custom(ControlKind::Calendar, move |env| {
            let day = Runtime::untracked(|| selected.try_get())?;
            Ok::<_, crate::reactive::ReactiveError>(controls::Calendar::new(env.locale(), day))
        })
        .value(move || ControlValue::Date(selected.try_get().ok()))
        .on_message(move |message| {
            if let ControlMessage::Changed(ControlValue::Date(Some(day))) = message {
                selected.set(*day);
            }
        })
    }

    pub fn dates(month: CivilDate, mode: CalendarMode, dates: Binding<Vec<CivilDate>>) -> Self {
        Configured::custom(ControlKind::Calendar, move |env| {
            controls::Calendar::new(env.locale(), month).with_mode(mode)
        })
        .bind(dates, ControlValue::Dates, as_dates)
    }
}
