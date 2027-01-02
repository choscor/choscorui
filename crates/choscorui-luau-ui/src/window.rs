use crate::live::Place;
use crate::parse::{self, Parsed, field};
use crate::script::{Phase, Script, site_of};
use crate::windows::{self, Windows};
use choscorui::compose::view::WindowActions;
use choscorui::core::{
    Point, Size, TitleBar, WindowBackdrop, WindowLevel, WindowMaterial, WindowStyle,
};
use choscorui_luau::mlua::{self, Lua, Table, Value};
use std::path::PathBuf;
use std::rc::Rc;

const KNOWN: [&str; 16] = [
    "titleBar",
    "buttonsAt",
    "resizable",
    "closable",
    "minimizable",
    "movable",
    "maxWidth",
    "maxHeight",
    "aspectRatio",
    "level",
    "backdrop",
    "opacity",
    "shadow",
    "everyDesktop",
    "clickThrough",
    "private",
];

const TITLE_BARS: [(&str, TitleBar); 3] = [
    ("standard", TitleBar::Standard),
    ("overlay", TitleBar::Overlay),
    ("hidden", TitleBar::Hidden),
];

const LEVELS: [(&str, WindowLevel); 4] = [
    ("behind", WindowLevel::Behind),
    ("normal", WindowLevel::Normal),
    ("floating", WindowLevel::Floating),
    ("topmost", WindowLevel::Topmost),
];

const BACKDROPS: [(&str, WindowBackdrop); 8] = [
    ("opaque", WindowBackdrop::Opaque),
    ("clear", WindowBackdrop::Clear),
    ("window", WindowBackdrop::Material(WindowMaterial::Window)),
    ("sidebar", WindowBackdrop::Material(WindowMaterial::Sidebar)),
    ("header", WindowBackdrop::Material(WindowMaterial::Header)),
    ("menu", WindowBackdrop::Material(WindowMaterial::Menu)),
    ("popover", WindowBackdrop::Material(WindowMaterial::Popover)),
    ("hud", WindowBackdrop::Material(WindowMaterial::Hud)),
];

fn set<T>(target: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *target = value;
    }
}

pub(crate) fn point(value: &Value) -> Parsed<Point> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { x = 20, y = 20 }".to_owned());
    };
    let side = |name| Ok::<f64, String>(field(table, name, parse::number)?.unwrap_or(0.0));
    Ok(Point::new(side("x")?, side("y")?))
}

pub(crate) fn restyle(mut style: WindowStyle, value: &Value) -> Parsed<WindowStyle> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { titleBar = \"overlay\" }".to_owned());
    };
    parse::only(table, &KNOWN)?;
    let flag = |name| field(table, name, parse::boolean);
    let named = |name| field(table, name, parse::length);
    set(
        &mut style.title_bar,
        field(table, "titleBar", |value| {
            parse::name("title bar", value, &TITLE_BARS)
        })?,
    );
    set(
        &mut style.level,
        field(table, "level", |value| parse::name("level", value, &LEVELS))?,
    );
    set(
        &mut style.backdrop,
        field(table, "backdrop", |value| {
            parse::name("backdrop", value, &BACKDROPS)
        })?,
    );
    if let Some(at) = field(table, "buttonsAt", point)? {
        style.buttons_at = Some(at);
    }
    set(&mut style.resizable, flag("resizable")?);
    set(&mut style.closable, flag("closable")?);
    set(&mut style.minimizable, flag("minimizable")?);
    set(&mut style.movable, flag("movable")?);
    set(&mut style.shadow, flag("shadow")?);
    set(&mut style.every_desktop, flag("everyDesktop")?);
    set(&mut style.click_through, flag("clickThrough")?);
    set(&mut style.private, flag("private")?);
    set(&mut style.opacity, named("opacity")?);
    if let Some(ratio) = named("aspectRatio")? {
        style.aspect_ratio = Some(ratio);
    }
    let (width, height) = (named("maxWidth")?, named("maxHeight")?);
    if width.is_some() || height.is_some() {
        let (Some(width), Some(height)) = (width, height) else {
            return Err("give both maxWidth and maxHeight".to_owned());
        };
        style.maximum = Some(Size::new(width, height));
    }
    if !style.is_valid() {
        return Err(
            "opacity must be from 0 to 1, aspectRatio more than 0, and the largest size at least the smallest size"
                .to_owned(),
        );
    }
    Ok(style)
}

pub(crate) fn run(window: &WindowActions, command: &str, value: &Value) -> Parsed<()> {
    match command {
        "center" => window.center(),
        "show" => window.show(),
        "hide" => window.hide(),
        "focus" => window.focus(),
        "minimize" => window.minimize(),
        "restore" => window.restore(),
        "zoom" => window.zoom(),
        "close" => window.request_close(),
        "move" => windows::moved(window, point(value)?),
        "startDrag" => window.begin_drag(),
        "setFullScreen" => window.set_full_screen(parse::boolean(value)?),
        "setEdited" => window.set_edited(parse::boolean(value)?),
        "setDocument" => {
            let path = match value {
                Value::Nil => None,
                path => Some(PathBuf::from(parse::text(path)?)),
            };
            window.set_document(path.as_deref());
        }
        "resize" => {
            let Value::Table(size) = value else {
                return Err("expected a size, such as { width = 800, height = 600 }".to_owned());
            };
            let side = |name| {
                field(size, name, parse::length)?
                    .filter(|side| *side > 0.0 && side.is_finite())
                    .ok_or(format!("{name} must be more than 0"))
            };
            window.resize(Size::new(side("width")?, side("height")?));
        }
        "restyle" => {
            let style = restyle(window.style(), value)?;
            window.restyle(|old| *old = style);
        }
        _ => return Err(format!("no window command is named {command}")),
    }
    Ok(())
}

fn state(lua: &Lua, window: &WindowActions) -> mlua::Result<Table> {
    let state = window.state();
    let table = lua.create_table()?;
    table.raw_set("x", state.frame.origin.x)?;
    table.raw_set("y", state.frame.origin.y)?;
    table.raw_set("width", state.content.width)?;
    table.raw_set("height", state.content.height)?;
    table.raw_set("focused", state.focused)?;
    table.raw_set("visible", state.visible)?;
    table.raw_set("minimized", state.minimized)?;
    table.raw_set("zoomed", state.zoomed)?;
    table.raw_set("fullScreen", state.full_screen)?;
    table.raw_set("titleBarHeight", state.title_bar_height)?;
    table.raw_set("buttonsWidth", state.buttons_width)?;
    Ok(table)
}

pub(crate) fn native(script: &Rc<Script>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let acting = script.clone();
    table.raw_set(
        "run",
        lua.create_function(
            move |_, (number, command, value, site): (u64, String, Value, Table)| {
                let place = Place::new(&acting, site_of(&site), format!("window.{command}"));
                let result = acting.windows.run(&place, number, &command, &value);
                Ok(result.err())
            },
        )?,
    )?;
    let opening = script.clone();
    table.raw_set(
        "open",
        lua.create_function(move |_, (content, site): (Table, Table)| {
            let place = Place::new(&opening, site_of(&site), "openWindow");
            Ok(match Windows::open(&opening, &place, &content) {
                Ok(number) => (Some(number), None),
                Err(problem) => (None, Some(problem)),
            })
        })?,
    )?;
    let reading = script.clone();
    table.raw_set(
        "state",
        lua.create_function(move |lua, number: u64| {
            let window = reading.windows.actions(number);
            let now = state(lua, &window.clone().unwrap_or_default())?;
            now.raw_set("open", window.is_some())?;
            Ok((now, reading.phase() == Some(Phase::Build)))
        })?,
    )?;
    Ok(table)
}
