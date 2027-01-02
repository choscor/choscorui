use crate::node::Node;
use crate::parse::{self, Parsed, field};
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Binding, Checkbox, ColorPicker, DecimalSpinBox, Dial, InputOtp, KeySequenceEdit, Live,
    RangeSlider, Slider, View, ViewExt,
};
use choscorui::controls::{self, InputMask, Shortcut, parse_sequence, shortcut_text};
use choscorui_luau::mlua::{self, IntoLua, Lua, Value};
use std::rc::Rc;

const MIXED: &str = "mixed";

struct Limits {
    minimum: f64,
    maximum: f64,
    step: f64,
}

fn limits(node: &Node) -> Option<Limits> {
    let minimum = node.optional("min", parse::number).unwrap_or(0.0);
    let maximum = node.optional("max", parse::number).unwrap_or(100.0);
    let step = node.optional("step", parse::number).unwrap_or(1.0);
    let steps = ((maximum - minimum) / step).round();
    if !(step > 0.0 && maximum > minimum && steps <= f64::from(i32::MAX)) {
        node.place.report(format!(
            "min ({minimum}) must be less than max ({maximum}), and step ({step}) must be more than 0"
        ));
        return None;
    }
    Some(Limits {
        minimum,
        maximum,
        step,
    })
}

impl Limits {
    fn steps(&self) -> i32 {
        ((self.maximum - self.minimum) / self.step).round() as i32
    }

    fn digits(&self) -> usize {
        let text = self.step.to_string();
        text.split_once('.').map_or(0, |(_, digits)| digits.len())
    }
}

fn stepped(node: &Node, limits: &Limits) -> Option<(Binding<i32>, Live<String>)> {
    let (minimum, step) = (limits.minimum, limits.step);
    let value = node.state(
        move |value| Ok(((parse::number(value)? - minimum) / step).round() as i32),
        move |position: i32| minimum + f64::from(position) * step,
    )?;
    let shown = Live::Computed(Rc::new(move || {
        let number = minimum + f64::from(value.get()) * step;
        ((number * 1e6).round() / 1e6).to_string()
    }));
    Some((value, shown))
}

pub(crate) fn slider(node: &Node) -> Option<AnyView> {
    let limits = limits(node)?;
    let (value, shown) = stepped(node, &limits)?;
    let make = if node.optional("vertical", parse::boolean) == Some(true) {
        Slider::vertical
    } else {
        Slider::new
    };
    Some(
        make(node.label(), value)
            .range(0..=limits.steps())
            .accessibility_value(shown)
            .into_any(),
    )
}

pub(crate) fn dial(node: &Node) -> Option<AnyView> {
    let limits = limits(node)?;
    let (value, shown) = stepped(node, &limits)?;
    Some(
        Dial::new(node.label(), value)
            .range(0..=limits.steps())
            .wrapping(node.optional("wraps", parse::boolean) == Some(true))
            .accessibility_value(shown)
            .into_any(),
    )
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Span {
    low: f64,
    high: f64,
}

impl IntoLua for Span {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table_with_capacity(0, 2)?;
        table.raw_set("low", self.low)?;
        table.raw_set("high", self.high)?;
        Ok(Value::Table(table))
    }
}

fn span(value: &Value) -> Parsed<(f64, f64)> {
    let Value::Table(table) = value else {
        return Err("expected a table with a low and a high number".to_owned());
    };
    let side = |name: &str| {
        field(table, name, parse::number)?.ok_or_else(|| format!("the {name} number is missing"))
    };
    Ok((side("low")?, side("high")?))
}

pub(crate) fn range_slider(node: &Node) -> Option<AnyView> {
    let limits = limits(node)?;
    let value = node.state(span, |(low, high)| Span { low, high })?;
    Some(
        RangeSlider::new(node.label(), value)
            .range(limits.minimum..=limits.maximum)
            .step(limits.step)
            .into_any(),
    )
}

pub(crate) fn number_field(node: &Node) -> Option<AnyView> {
    let limits = limits(node)?;
    let digits = node
        .optional("digits", parse::digits)
        .unwrap_or_else(|| limits.digits());
    let value = node.state(parse::number, |number| number)?;
    Some(
        DecimalSpinBox::new(
            node.label(),
            limits.minimum..=limits.maximum,
            limits.step,
            digits,
            value,
        )
        .into_any(),
    )
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Checked(Option<bool>);

impl IntoLua for Checked {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self.0 {
            Some(checked) => Ok(Value::Boolean(checked)),
            None => MIXED.into_lua(lua),
        }
    }
}

pub(crate) fn checkbox(node: &Node) -> Option<AnyView> {
    let checked = node.state(
        |value| match value {
            Value::String(text) if *text == MIXED => Ok(None),
            value => parse::boolean(value)
                .map(Some)
                .map_err(|_| format!("expected true, false, or \"{MIXED}\"")),
        },
        Checked,
    )?;
    Some(Checkbox::mixed(node.label(), checked).into_any())
}

pub(crate) fn code_field(node: &Node) -> Option<AnyView> {
    let length = node.optional("length", parse::count).unwrap_or(6);
    let value = node.state(parse::text, |text| text)?;
    Some(InputOtp::new(node.label(), length, value).into_any())
}

pub(crate) fn color_picker(node: &Node) -> Option<AnyView> {
    let value = node.state(
        |value| {
            let text = parse::text(value)?;
            parse::hex(&text)?;
            Ok(text)
        },
        |text| text,
    )?;
    Some(ColorPicker::new(node.label(), value).into_any())
}

pub(crate) fn shortcut_field(node: &Node) -> Option<AnyView> {
    let chords = node.optional("chords", parse::count).unwrap_or(1);
    let value = node.state(
        |value| {
            let text = parse::text(value)?;
            let parts = text.split(", ").filter(|part| !part.is_empty());
            let engine = parts.map(|part| {
                let (key, modifiers) = parse::shortcut(part)?;
                Ok(shortcut_text(Shortcut { key, modifiers }))
            });
            Ok(engine.collect::<Parsed<Vec<_>>>()?.join(", "))
        },
        |text: String| {
            let chords = parse_sequence(&text).unwrap_or_default().into_iter();
            let names = chords.map(|chord| parse::shortcut_name(chord.key, chord.modifiers));
            names.collect::<Vec<_>>().join(", ")
        },
    )?;
    Some(
        KeySequenceEdit::new(node.label(), chords, value)
            .placeholder(node.placeholder())
            .clear_button()
            .into_any(),
    )
}

type Accepts = Rc<dyn Fn(&str) -> bool>;

#[derive(Clone)]
pub(crate) struct Rules {
    length: Option<usize>,
    mask: Option<InputMask>,
    accepts: Option<Accepts>,
}

impl Rules {
    pub fn of(node: &Node) -> Self {
        let place = node.place.part("accepts");
        let accepts = node.optional("accepts", parse::function).map(|accepts| {
            let accepted =
                move |text: &str| match place.script.call(Phase::Live, &accepts, text.to_owned()) {
                    Ok(answer) => parse::truthy(&answer).unwrap_or(true),
                    Err(problem) => {
                        place.script.report(problem);
                        true
                    }
                };
            Rc::new(accepted) as Accepts
        });
        Self {
            length: node.optional("maxLength", parse::count),
            mask: node.optional("mask", |value| {
                InputMask::parse(&parse::text(value)?).map_err(|error| error.to_string())
            }),
            accepts,
        }
    }
}

pub(crate) fn ruled(input: controls::Input, rules: &Rules) -> controls::Input {
    if let Some(mask) = &rules.mask {
        return input.masked(mask.clone());
    }
    let mut filter = input.field().filter().clone();
    if let Some(length) = rules.length {
        filter = filter.max_length(length);
    }
    if let Some(accepts) = rules.accepts.clone() {
        filter = filter.rule(move |text| accepts(text));
    }
    input.with_filter(filter)
}
