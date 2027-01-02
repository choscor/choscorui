use super::{Natives, invalid, luau};
use crate::fault::Fault;
use crate::modules::Module;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ToSpan, Unit, ZonedDateTime};
use mlua::{Lua, Table};

const LOCAL: &str = "local";

pub fn today() -> (i32, u8, u8) {
    let date = Timestamp::now()
        .to_zoned_datetime(TimeZone::system())
        .date();
    (i32::from(date.year()), date.month() as u8, date.day() as u8)
}

pub(super) fn module() -> Module {
    Module::new(
        "datetime",
        include_str!("../../luau/datetime.luau"),
        |runtime| {
            Ok(Natives::new(runtime, "datetime")?
                .function("now", |lua, name: Option<String>| {
                    describe(
                        lua,
                        &Timestamp::now().to_zoned_datetime(zone(name.as_deref())?),
                    )
                })?
                .function(
                    "fromTimestamp",
                    |lua, (seconds, name): (f64, Option<String>)| {
                        describe(
                            lua,
                            &from_seconds(seconds)?.to_zoned_datetime(zone(name.as_deref())?),
                        )
                    },
                )?
                .function("from", |lua, (parts, name): (Table, Option<String>)| {
                    describe(lua, &from_parts(&parts, zone(name.as_deref())?)?)
                })?
                .function("parse", |lua, (text, name): (String, Option<String>)| {
                    let problem =
                        |error| invalid(format!("{text:?} is not a date and time: {error}"));
                    let zoned = match text.parse::<ZonedDateTime>() {
                        Ok(zoned) => zoned,
                        Err(_) => with_offset(&text).map_err(problem)?,
                    };
                    match name {
                        Some(name) => describe(lua, &zoned.with_time_zone(zone(Some(&name))?)),
                        None => describe(lua, &zoned),
                    }
                })?
                .function("format", |_, (moment, pattern): (Table, String)| {
                    jiff::fmt::strtime::format(&pattern, &read(&moment)?).map_err(invalid)
                })?
                .function("toIso", |_, moment: Table| {
                    Ok(read(&moment)?
                        .strftime("%Y-%m-%dT%H:%M:%S%.f%:z")
                        .to_string())
                })?
                .function("add", |lua, (moment, amount): (Table, Table)| {
                    let moved = read(&moment)?
                        .checked_add(span(&amount)?)
                        .map_err(invalid)?;
                    describe(lua, &moved)
                })?
                .function("startOf", |lua, (moment, unit): (Table, String)| {
                    describe(lua, &start_of(&read(&moment)?, &unit)?)
                })?
                .function("count", |_, (from, to, name): (Table, Table, String)| {
                    count(&read(&from)?, &read(&to)?, unit(&name)?)
                })?
                .finish())
        },
    )
}

fn with_offset(text: &str) -> Result<ZonedDateTime, jiff::Error> {
    let timestamp: Timestamp = text.parse()?;
    let offset = jiff::fmt::temporal::Pieces::parse(text)?.to_numeric_offset();
    Ok(timestamp.to_zoned_datetime(offset.map_or(TimeZone::UTC, TimeZone::fixed)))
}

fn zone(name: Option<&str>) -> Result<TimeZone, Fault> {
    match name {
        None | Some(LOCAL) => Ok(TimeZone::system()),
        Some(name) => jiff::fmt::temporal::DateTimeParser::new()
            .parse_time_zone(name)
            .map_err(|_| invalid(format!("no time zone is named {name:?}"))),
    }
}

fn from_seconds(seconds: f64) -> Result<Timestamp, Fault> {
    let milliseconds = (seconds * 1000.0).round();
    if !milliseconds.is_finite() {
        return Err(invalid(format!("{seconds} is not a timestamp")));
    }
    Timestamp::from_millisecond(milliseconds as i64).map_err(invalid)
}

fn from_parts(parts: &Table, zone: TimeZone) -> Result<ZonedDateTime, Fault> {
    let part = |name: &str, fallback: Option<i16>| -> Result<i16, Fault> {
        parts
            .raw_get::<Option<i16>>(name)
            .map_err(luau)?
            .or(fallback)
            .ok_or_else(|| invalid(format!("the {name} is missing")))
    };
    let small = |name: &str, fallback: Option<i16>| {
        let value = part(name, fallback)?;
        i8::try_from(value).map_err(|_| invalid(format!("{value} is not a valid {name}")))
    };
    let date = Date::new(
        part("year", None)?,
        small("month", None)?,
        small("day", None)?,
    )
    .map_err(invalid)?;
    let milliseconds = i32::from(part("millisecond", Some(0))?);
    let time = Time::new(
        small("hour", Some(0))?,
        small("minute", Some(0))?,
        small("second", Some(0))?,
        milliseconds * 1_000_000,
    )
    .map_err(invalid)?;
    date.to_datetime(time)
        .to_zoned_datetime(zone)
        .map_err(invalid)
}

fn read(moment: &Table) -> Result<ZonedDateTime, Fault> {
    let seconds: f64 = moment.raw_get("timestamp").map_err(luau)?;
    let name: String = moment.raw_get("zone").map_err(luau)?;
    Ok(from_seconds(seconds)?.to_zoned_datetime(zone(Some(&name))?))
}

fn describe(lua: &Lua, zoned: &ZonedDateTime) -> Result<Table, Fault> {
    let fields = || -> mlua::Result<Table> {
        let table = lua.create_table()?;
        let zone = zoned
            .time_zone()
            .iana_name()
            .map_or_else(|| zoned.offset().to_string(), str::to_owned);
        table.raw_set(
            "timestamp",
            zoned.timestamp().as_millisecond() as f64 / 1000.0,
        )?;
        table.raw_set("zone", zone)?;
        table.raw_set("offset", zoned.offset().seconds())?;
        table.raw_set("year", zoned.year())?;
        table.raw_set("month", zoned.month())?;
        table.raw_set("day", zoned.day())?;
        table.raw_set("hour", zoned.hour())?;
        table.raw_set("minute", zoned.minute())?;
        table.raw_set("second", zoned.second())?;
        table.raw_set("millisecond", zoned.millisecond())?;
        table.raw_set("weekday", zoned.weekday().to_monday_one_offset())?;
        table.raw_set("dayOfYear", zoned.day_of_year())?;
        table.set_readonly(true);
        Ok(table)
    };
    fields().map_err(luau)
}

fn span(amount: &Table) -> Result<Span, Fault> {
    let mut span = Span::new();
    for pair in amount.pairs::<String, f64>() {
        let (name, count) = pair.map_err(luau)?;
        if count.fract() != 0.0 {
            return Err(invalid(format!("{count} {name} is not a whole number")));
        }
        let count = count as i64;
        span = match name.as_str() {
            "years" => span.try_years(count),
            "months" => span.try_months(count),
            "weeks" => span.try_weeks(count),
            "days" => span.try_days(count),
            "hours" => span.try_hours(count),
            "minutes" => span.try_minutes(count),
            "seconds" => span.try_seconds(count),
            "milliseconds" => span.try_milliseconds(count),
            other => return Err(invalid(format!("no unit is named {other:?}"))),
        }
        .map_err(invalid)?;
    }
    Ok(span)
}

fn unit(name: &str) -> Result<Unit, Fault> {
    Ok(match name {
        "year" => Unit::Year,
        "month" => Unit::Month,
        "week" => Unit::Week,
        "day" => Unit::Day,
        "hour" => Unit::Hour,
        "minute" => Unit::Minute,
        "second" => Unit::Second,
        other => return Err(invalid(format!("no unit is named {other:?}"))),
    })
}

fn start_of(zoned: &ZonedDateTime, name: &str) -> Result<ZonedDateTime, Fault> {
    let first = match unit(name)? {
        Unit::Year => zoned.first_of_year(),
        Unit::Month => zoned.first_of_month(),
        Unit::Week => zoned.checked_sub(i64::from(zoned.weekday().to_monday_zero_offset()).days()),
        Unit::Day => Ok(zoned.clone()),
        small => {
            return zoned
                .round(
                    jiff::ZonedDateTimeRound::new()
                        .smallest(small)
                        .mode(jiff::RoundMode::Trunc),
                )
                .map_err(invalid);
        }
    };
    first
        .and_then(|first| first.start_of_day())
        .map_err(invalid)
}

fn count(from: &ZonedDateTime, to: &ZonedDateTime, unit: Unit) -> Result<i64, Fault> {
    let to = to.with_time_zone(from.time_zone().clone());
    let span = from.until((unit, &to)).map_err(invalid)?;
    Ok(match unit {
        Unit::Year => span.get_years().into(),
        Unit::Month => span.get_months().into(),
        Unit::Week => span.get_weeks().into(),
        Unit::Day => span.get_days().into(),
        Unit::Hour => span.get_hours().into(),
        Unit::Minute => span.get_minutes(),
        _ => span.get_seconds(),
    })
}
