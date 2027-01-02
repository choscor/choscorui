use crate::node::Node;
use crate::parse::{self, Parsed};
use choscorui::ControlKind;
use choscorui::compose::view::{AnyView, Binding, Configured, DatePicker, DateTimeEdit, View};
use choscorui::controls::{self, CalendarMode, ControlValue, DateTimeKind};
use choscorui::core::{CivilDate, CivilDateTime, CivilTime};
use choscorui_luau::mlua::Value;

pub(crate) fn date(value: &Value) -> Parsed<CivilDate> {
    let text = parse::text(value)?;
    CivilDate::parse_iso(&text)
        .map_err(|_| format!("\"{text}\" is not a date; write it like \"2026-10-12\""))
}

pub(crate) fn time(text: &str) -> Parsed<CivilTime> {
    CivilTime::parse(text).map_err(|_| format!("\"{text}\" is not a time; write it like \"09:30\""))
}

fn some_date(value: &Value) -> Parsed<Option<CivilDate>> {
    if value.is_nil() {
        Ok(None)
    } else {
        date(value).map(Some)
    }
}

fn today() -> CivilDate {
    let (year, month, day) = choscorui_luau::today();
    CivilDate::clamped(year, month, day)
}

struct Days {
    shown: CivilDate,
    mode: CalendarMode,
    first: Option<CivilDate>,
    last: Option<CivilDate>,
}

enum Chosen {
    One(Binding<Option<CivilDate>>),
    More(Binding<Vec<CivilDate>>),
}

impl Chosen {
    fn bind<C: controls::CustomControl + 'static>(self, control: Configured<C>) -> Configured<C> {
        match self {
            Self::One(date) => control.bind(date, ControlValue::Date, |value| match value {
                ControlValue::Date(date) => Some(*date),
                _ => None,
            }),
            Self::More(dates) => control.bind(dates, ControlValue::Dates, |value| match value {
                ControlValue::Dates(dates) => Some(dates.clone()),
                _ => None,
            }),
        }
    }
}

fn days(node: &Node) -> Option<(Days, Chosen)> {
    let modes = [
        ("one", CalendarMode::Single),
        ("range", CalendarMode::Range),
        ("several", CalendarMode::Multiple),
    ];
    let mode = node
        .optional("choose", |value| parse::name("choose", value, &modes))
        .unwrap_or_default();
    let chosen = if mode == CalendarMode::Single {
        Chosen::One(node.state(some_date, |date: Option<CivilDate>| {
            date.map(CivilDate::iso)
        })?)
    } else {
        Chosen::More(node.state(
            |value| parse::list(value, date),
            |dates: Vec<CivilDate>| dates.into_iter().map(CivilDate::iso).collect::<Vec<_>>(),
        )?)
    };
    let shown = choscorui::Runtime::untracked(|| match &chosen {
        Chosen::One(date) => date.get(),
        Chosen::More(dates) => dates.get().first().copied(),
    });
    let days = Days {
        shown: shown.unwrap_or_else(today),
        mode,
        first: node.optional("min", date),
        last: node.optional("max", date),
    };
    Some((days, chosen))
}

pub(crate) fn calendar(node: &Node) -> Option<AnyView> {
    let (days, chosen) = days(node)?;
    let name = node.label();
    let control = Configured::custom(ControlKind::Calendar, move |env| {
        let mut calendar = controls::Calendar::new(env.locale(), days.shown)
            .with_name(name.get().resolve(env))
            .with_mode(days.mode)
            .with_today(today());
        calendar.set_range(days.first, days.last);
        calendar
    });
    Some(chosen.bind(control).into_any())
}

pub(crate) fn date_picker(node: &Node) -> Option<AnyView> {
    let (days, chosen) = days(node)?;
    let (name, hint) = (node.label(), node.placeholder());
    let control: DatePicker = Configured::custom(ControlKind::DatePicker, move |env| {
        controls::DatePicker::new(name.get().resolve(env), env.locale(), days.shown)
            .with_mode(days.mode)
            .with_placeholder(hint.get().resolve(env))
            .with_range(days.first, days.last)
            .with_today(today())
    });
    Some(chosen.bind(control).into_any())
}

fn clock(time: CivilTime) -> String {
    let minutes = format!("{:02}:{:02}", time.hour(), time.minute());
    match time.second() {
        0 => minutes,
        second => format!("{minutes}:{second:02}"),
    }
}

pub(crate) fn time_field(node: &Node) -> Option<AnyView> {
    let kinds = [
        ("time", DateTimeKind::Time),
        ("date", DateTimeKind::Date),
        ("dateTime", DateTimeKind::DateTime),
    ];
    let kind = node
        .optional("kind", |value| parse::name("kind", value, &kinds))
        .unwrap_or(DateTimeKind::Time);
    let value = node.state_or(
        CivilDateTime {
            date: today(),
            time: CivilTime::clamped(0, 0, 0),
        },
        move |value| {
            let text = parse::text(value)?;
            let (date, time) = match kind {
                DateTimeKind::Time => (today(), time(&text)?),
                DateTimeKind::Date => (date(value)?, CivilTime::clamped(0, 0, 0)),
                DateTimeKind::DateTime => {
                    let parts = text.split_once('T').ok_or_else(|| {
                        format!(
                            "\"{text}\" needs a date, a T, and a time, like \"2026-10-12T09:30\""
                        )
                    })?;
                    let day = CivilDate::parse_iso(parts.0)
                        .map_err(|_| format!("\"{}\" is not a date", parts.0))?;
                    (day, time(parts.1)?)
                }
            };
            Ok(CivilDateTime { date, time })
        },
        move |value: CivilDateTime| match kind {
            DateTimeKind::Time => clock(value.time),
            DateTimeKind::Date => value.date.iso(),
            DateTimeKind::DateTime => format!("{}T{}", value.date.iso(), clock(value.time)),
        },
    )?;
    Some(DateTimeEdit::new(node.label(), kind, value).into_any())
}
