use crate::live::Place;
use crate::modifiers::Call;
use crate::motion::seconds;
use crate::node::Dressed;
use crate::parse::{self, Parsed, field, kind_of};
use choscorui::compose::view::{Drag, DragPhase, Dropped, Tap, Wheel};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{CursorShape, DragFormat, DragItem, Point, WheelUnit};
use choscorui_luau::mlua::{self, IntoLua, Lua, Value};
use std::time::Duration;

const LONG_PRESS: Duration = Duration::from_millis(500);

const CURSORS: [(&str, CursorShape); 11] = [
    ("arrow", CursorShape::Arrow),
    ("text", CursorShape::IBeam),
    ("pointer", CursorShape::PointingHand),
    ("grab", CursorShape::OpenHand),
    ("grabbing", CursorShape::ClosedHand),
    ("crosshair", CursorShape::Crosshair),
    ("notAllowed", CursorShape::NotAllowed),
    ("resizeHorizontal", CursorShape::ResizeLeftRight),
    ("resizeVertical", CursorShape::ResizeUpDown),
    ("resizeDown", CursorShape::ResizeNorthWestSouthEast),
    ("resizeUp", CursorShape::ResizeNorthEastSouthWest),
];

pub(crate) struct Event(Vec<(&'static str, Field)>);

enum Field {
    Number(f64),
    Flag(bool),
    Text(String),
    Bytes(Vec<u8>),
    List(Vec<String>),
}

impl IntoLua for Field {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::Number(number) => number.into_lua(lua),
            Self::Flag(flag) => flag.into_lua(lua),
            Self::Text(text) => text.into_lua(lua),
            Self::Bytes(bytes) => mlua::BString::from(bytes).into_lua(lua),
            Self::List(list) => list.into_lua(lua),
        }
    }
}

impl IntoLua for Event {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table_with_capacity(0, self.0.len())?;
        for (name, value) in self.0 {
            table.raw_set(name, value)?;
        }
        Ok(Value::Table(table))
    }
}

impl Event {
    pub fn at(position: Point) -> Self {
        Self(Vec::new()).point("x", "y", position)
    }

    fn with(mut self, name: &'static str, value: Field) -> Self {
        self.0.push((name, value));
        self
    }

    fn point(self, x: &'static str, y: &'static str, point: Point) -> Self {
        self.with(x, Field::Number(point.x))
            .with(y, Field::Number(point.y))
    }

    pub fn of(items: Vec<DragItem>) -> Self {
        Self(Vec::new()).items(items)
    }

    fn items(mut self, items: Vec<DragItem>) -> Self {
        for item in items {
            self = match item {
                DragItem::Text(text) => self.with("text", Field::Text(text)),
                DragItem::Url(url) => self.with("url", Field::Text(url)),
                DragItem::Html(html) => self.with("html", Field::Text(html)),
                DragItem::Image(bytes) => self.with("image", Field::Bytes(bytes)),
                DragItem::Files(files) => {
                    let files = files.iter().map(|file| file.display().to_string());
                    self.with("files", Field::List(files.collect()))
                }
                DragItem::Custom { bytes, .. } => self.with("data", Field::Bytes(bytes)),
            };
        }
        self
    }

    fn keys(self, modifiers: ShortcutModifiers) -> Self {
        self.with("cmd", Field::Flag(modifiers.command))
            .with("ctrl", Field::Flag(modifiers.control))
            .with("alt", Field::Flag(modifiers.option))
            .with("shift", Field::Flag(modifiers.shift))
    }
}

fn tap(tap: Tap) -> Event {
    Event::at(tap.position).keys(tap.modifiers)
}

fn drag(drag: Drag) -> Event {
    let phase = match drag.phase {
        DragPhase::Began => "began",
        DragPhase::Changed => "changed",
        DragPhase::Ended => "ended",
        DragPhase::Cancelled => "cancelled",
    };
    Event::at(drag.position)
        .point("startX", "startY", drag.start)
        .point("dx", "dy", drag.translation())
        .point("velocityX", "velocityY", drag.velocity)
        .with("phase", Field::Text(phase.to_owned()))
        .keys(drag.modifiers)
}

fn wheel(wheel: Wheel) -> Event {
    Event::at(wheel.position)
        .point("dx", "dy", wheel.delta)
        .with("precise", Field::Flag(wheel.unit == WheelUnit::Points))
        .keys(wheel.modifiers)
}

fn dropped(dropped: Dropped) -> Event {
    Event::at(dropped.position).items(dropped.items)
}
fn formats(value: &Value) -> Parsed<Vec<DragFormat>> {
    let Value::Table(table) = value else {
        return Err(format!(
            "expected a list such as {{ \"text\", \"files\" }}, got a {}",
            kind_of(value)
        ));
    };
    let names = [
        ("text", 0),
        ("files", 1),
        ("image", 2),
        ("url", 3),
        ("html", 4),
    ];
    let formats: Vec<DragFormat> = table
        .sequence_values::<Value>()
        .flatten()
        .map(|value| {
            Ok(match parse::name("format", &value, &names)? {
                0 => DragFormat::Text,
                1 => DragFormat::Files,
                2 => DragFormat::Image,
                3 => DragFormat::Url,
                _ => DragFormat::Html,
            })
        })
        .collect::<Parsed<_>>()?;
    if formats.is_empty() {
        return Err("name at least one format, such as \"text\"".to_owned());
    }
    Ok(formats)
}

pub(crate) fn carried(value: &Value) -> Parsed<Vec<DragItem>> {
    let Value::Table(table) = value else {
        return Ok(vec![DragItem::Text(parse::text(value)?)]);
    };
    parse::only(table, &["text", "html", "url", "files"])?;
    let mut items = Vec::new();
    if let Some(text) = field(table, "text", parse::text)? {
        items.push(DragItem::Text(text));
    }
    if let Some(html) = field(table, "html", parse::text)? {
        items.push(DragItem::Html(html));
    }
    if let Some(url) = field(table, "url", parse::text)? {
        items.push(DragItem::Url(url));
    }
    if let Some(files) = field(table, "files", files)? {
        items.push(DragItem::Files(files));
    }
    if items.is_empty() {
        return Err("give some text, html, a url or files".to_owned());
    }
    Ok(items)
}

fn files(value: &Value) -> Parsed<Vec<std::path::PathBuf>> {
    let Value::Table(table) = value else {
        return Err(format!(
            "expected a list of paths, got a {}",
            kind_of(value)
        ));
    };
    let paths = table.sequence_values::<Value>().flatten();
    paths
        .map(|path| parse::text(&path).map(Into::into))
        .collect()
}

fn handler<E: 'static, F: Fn(E) -> Event + 'static>(
    place: &Place,
    action: &Value,
    event: F,
) -> impl Fn(E) + 'static + use<E, F> {
    let action = place.handler(action);
    move |happened| action(event(happened))
}

pub(crate) fn modify(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    let place = &call.place;
    Ok(match name {
        "onTap" => view.on_tap(handler(place, &call.arg(1), tap)),
        "onDoubleTap" => view.on_double_tap(handler(place, &call.arg(1), tap)),
        "onLongPress" => {
            let after = match call.arg(2) {
                Value::Nil => LONG_PRESS,
                after => place.or_report(seconds(&after)).unwrap_or(LONG_PRESS),
            };
            view.on_long_press(after, handler(place, &call.arg(1), Event::at))
        }
        "onHover" => {
            let action = place.handler::<bool>(&call.arg(1));
            view.on_hover(move |inside| action(inside))
        }
        "onDrag" => view.on_drag(handler(place, &call.arg(1), drag)),
        "onWheel" => {
            let action = handler(place, &call.arg(1), wheel);
            view.on_wheel(move |moved| {
                action(moved);
                true
            })
        }
        "onMagnify" => view.on_magnify(amount(place, &call.arg(1))),
        "onRotate" => {
            let turn = amount(place, &call.arg(1));
            view.on_rotate(move |angle, at| turn(angle.to_degrees(), at))
        }
        "cursor" => view.cursor(call.live(CursorShape::Arrow, |value| {
            let names: [(&str, usize); CURSORS.len()] =
                std::array::from_fn(|index| (CURSORS[index].0, index));
            let index = parse::name("cursor", value, &names)?;
            Ok(CURSORS[index].1.clone())
        })),
        "draggable" => {
            let items = call.live(Vec::new(), carried);
            view.draggable(move || choscorui::Runtime::untracked(|| items.get()))
        }
        "onDrop" => {
            let Some(formats) = place.or_report(formats(&call.arg(1))) else {
                return Ok(view);
            };
            let mut view = view.on_drop(&formats, handler(place, &call.arg(2), dropped));
            if !matches!(call.arg(3), Value::Nil)
                && let Some(over) = place.binding(&call.arg(3), false, parse::boolean, |over| over)
            {
                view = view.on_drop_hover(move |inside| over.set(inside));
            }
            view
        }
        _ => return Err(view),
    })
}

fn amount(place: &Place, action: &Value) -> impl Fn(f64, Point) + 'static + use<> {
    let action = place.handler::<(f64, Event)>(action);
    move |amount, at| action((amount, Event::at(at)))
}
