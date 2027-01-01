use crate::parse::{self, Parsed, check_fields, field};
use choscorui::compose::view::{Edge, Transition};
use choscorui::core::{Animation, Point, Spring};
use choscorui_luau::mlua::{Table, Value};
use std::time::Duration;

const TIME: f64 = 0.25;
const LONGEST: f64 = 3600.0;
const SMALL: f64 = 0.9;

#[derive(Clone, Copy)]
enum Curve {
    Spring(Spring),
    Timed(fn(Duration) -> Animation),
}

const CURVES: [(&str, Curve); 7] = [
    ("smooth", Curve::Spring(Spring::SMOOTH)),
    ("snappy", Curve::Spring(Spring::SNAPPY)),
    ("bouncy", Curve::Spring(Spring::BOUNCY)),
    ("linear", Curve::Timed(Animation::linear)),
    ("easeIn", Curve::Timed(Animation::ease_in)),
    ("easeOut", Curve::Timed(Animation::ease_out)),
    ("easeInOut", Curve::Timed(Animation::ease_in_out)),
];

const EDGES: [(&str, Edge); 4] = [
    ("top", Edge::Top),
    ("bottom", Edge::Bottom),
    ("leading", Edge::Leading),
    ("trailing", Edge::Trailing),
];

pub(crate) fn seconds(value: &Value) -> Parsed<Duration> {
    let seconds = parse::length(value)?;
    if seconds > LONGEST {
        return Err(format!(
            "expected at most {LONGEST} seconds, got {seconds}; write 0.3 for 300 milliseconds"
        ));
    }
    Ok(Duration::from_secs_f64(seconds))
}

fn curve(curve: Curve, duration: Option<Duration>, bounce: Option<f64>) -> Animation {
    let time = duration.unwrap_or(Duration::from_secs_f64(TIME));
    match curve {
        Curve::Timed(make) => make(time),
        Curve::Spring(spring) if duration.is_none() && bounce.is_none() => {
            Animation::spring(spring)
        }
        Curve::Spring(_) => Animation::spring(Spring::new(
            duration.unwrap_or(Duration::from_millis(500)),
            bounce.unwrap_or(0.0),
        )),
    }
}

pub(crate) fn animation(value: &Value) -> Parsed<Animation> {
    let Value::Table(table) = value else {
        return parse::name("animation", value, &CURVES).map(|found| curve(found, None, None));
    };
    let known = ["curve", "duration", "delay", "bounce", "speed", "repeats"];
    first(check_fields("option", table, &known))?;
    let shape = field(table, "curve", |value| parse::name("curve", value, &CURVES))?;
    let mut animation = curve(
        shape.unwrap_or(CURVES[0].1),
        field(table, "duration", seconds)?,
        field(table, "bounce", parse::length)?,
    );
    if let Some(delay) = field(table, "delay", seconds)? {
        animation = animation.delay(delay);
    }
    if let Some(speed) = field(table, "speed", parse::length)? {
        animation = animation.speed(speed);
    }
    Ok(match table.raw_get("repeats").unwrap_or(Value::Nil) {
        Value::Nil | Value::Boolean(false) => animation,
        Value::Boolean(true) => animation.repeat_forever(true),
        count => {
            let count = parse::length(&count).map_err(|error| format!("repeats: {error}"))?;
            animation.repeat(count.round() as u32, true)
        }
    })
}

fn first(problems: Vec<String>) -> Parsed<()> {
    problems.into_iter().next().map_or(Ok(()), Err)
}

fn named_transition(value: &Value) -> Parsed<Transition> {
    let names = [("fade", 0), ("scale", 1), ("slide", 2), ("none", 3)];
    Ok(match parse::name("transition", value, &names)? {
        0 => Transition::fade(),
        1 => Transition::scale(SMALL).and(Transition::fade()),
        2 => Transition::slide(),
        _ => Transition::identity(),
    })
}

fn one_way(table: &Table) -> Parsed<Option<Transition>> {
    let mut parts = Vec::new();
    if field(table, "fade", parse::boolean)? == Some(true) {
        parts.push(Transition::fade());
    }
    if let Some(from) = field(table, "scale", parse::length)? {
        parts.push(Transition::scale(from));
    }
    if let Some(edge) = field(table, "edge", |value| parse::name("edge", value, &EDGES))? {
        parts.push(Transition::move_from(edge));
    }
    if let Some(edge) = field(table, "push", |value| parse::name("edge", value, &EDGES))? {
        parts.push(Transition::push(edge));
    }
    let (x, y) = (
        field(table, "x", parse::number)?,
        field(table, "y", parse::number)?,
    );
    if x.is_some() || y.is_some() {
        let offset = Point::new(x.unwrap_or(0.0), y.unwrap_or(0.0));
        parts.push(Transition::offset(offset));
    }
    Ok(parts.into_iter().reduce(Transition::and))
}

pub(crate) fn transition(value: &Value) -> Parsed<Transition> {
    let Value::Table(table) = value else {
        return named_transition(value);
    };
    let known = [
        "fade",
        "scale",
        "edge",
        "push",
        "x",
        "y",
        "arrive",
        "leave",
        "animation",
    ];
    first(check_fields("option", table, &known))?;
    let arrive = field(table, "arrive", transition)?;
    let leave = field(table, "leave", transition)?;
    let mut whole = one_way(table)?.unwrap_or_else(Transition::identity);
    if arrive.is_some() || leave.is_some() {
        whole = Transition::asymmetric(
            arrive.unwrap_or_else(|| whole.clone()),
            leave.unwrap_or(whole),
        );
    }
    Ok(match field(table, "animation", animation)? {
        Some(animation) => whole.animation(animation),
        None => whole,
    })
}

#[cfg(test)]
mod tests {
    use super::{animation, transition};
    use choscorui::compose::view::{Edge, Transition};
    use choscorui::core::{Animation, Spring};
    use choscorui_luau::mlua::{Lua, Value};
    use std::time::Duration;

    fn parsed<T>(source: &str, parse: fn(&Value) -> Result<T, String>) -> Result<T, String> {
        let lua = Lua::new();
        parse(&lua.load(source).eval().expect("the value is valid Luau"))
    }

    #[test]
    fn an_animation_is_a_name_or_a_table() {
        assert_eq!(
            parsed("'bouncy'", animation),
            Ok(Animation::spring(Spring::BOUNCY))
        );
        assert_eq!(
            parsed(
                "{ curve = 'easeOut', duration = 0.2, delay = 0.1, repeats = true }",
                animation
            ),
            Ok(Animation::ease_out(Duration::from_millis(200))
                .delay(Duration::from_millis(100))
                .repeat_forever(true))
        );
        for bad in ["'bounce'", "{ duration = 300000 }", "{ time = 1 }", "4"] {
            assert!(parsed(bad, animation).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_transition_can_differ_for_arriving_and_leaving() {
        let both = parsed(
            "{ arrive = { edge = 'leading', fade = true }, leave = 'fade' }",
            transition,
        );
        let arrive = Transition::fade().and(Transition::move_from(Edge::Leading));
        assert_eq!(both, Ok(Transition::asymmetric(arrive, Transition::fade())));
        assert!(parsed("{ edge = 'left' }", transition).is_err());
    }
}
