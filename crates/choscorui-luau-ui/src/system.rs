use crate::desktop::{Desktop, invalid, refused};
use crate::gestures::{self, Event};
use crate::parse::{self, Parsed, field};
use crate::printing::Paper;
use crate::reply::reply;
use choscorui::compose::view::PrintError;
use choscorui::core::{
    AlertKind, AlertRequest, AppInfo, AppUsage, Attention, Awake, CrashReport, DragFormat,
    DragItem, NotificationPermission, Point, PowerState, Rect, Screen,
};
use choscorui_luau::mlua::{self, Buffer, IntoLua, Lua, Table, Value};
use choscorui_luau::{Fault, Kind, Runtime};
use std::rc::Rc;

const KINDS: [(&str, AlertKind); 3] = [
    ("information", AlertKind::Information),
    ("warning", AlertKind::Warning),
    ("critical", AlertKind::Critical),
];

const AWAKE: [(&str, Awake); 2] = [("system", Awake::System), ("display", Awake::Display)];

const FORMATS: [DragFormat; 5] = [
    DragFormat::Text,
    DragFormat::Html,
    DragFormat::Url,
    DragFormat::Files,
    DragFormat::Image,
];

struct Power(PowerState);

impl IntoLua for Power {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.raw_set("onBattery", self.0.on_battery)?;
        table.raw_set("charge", self.0.charge)?;
        table.raw_set("charging", self.0.charging)?;
        table.raw_set("lowPower", self.0.low_power)?;
        Ok(Value::Table(table))
    }
}

struct About(AppInfo);

impl IntoLua for About {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.raw_set("name", self.0.name)?;
        table.raw_set("identifier", self.0.identifier)?;
        table.raw_set("version", self.0.version)?;
        table.raw_set("build", self.0.build)?;
        Ok(Value::Table(table))
    }
}

struct Usage(AppUsage);

impl IntoLua for Usage {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.raw_set("cpu", self.0.cpu.as_secs_f64())?;
        table.raw_set("memory", self.0.memory as f64)?;
        table.raw_set("peakMemory", self.0.peak_memory as f64)?;
        Ok(Value::Table(table))
    }
}

struct Crash(CrashReport);

impl IntoLua for Crash {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.raw_set("run", self.0.run)?;
        table.raw_set("message", self.0.panic)?;
        table.raw_set("records", self.0.records)?;
        Ok(Value::Table(table))
    }
}

struct Bytes(Vec<u8>);

impl IntoLua for Bytes {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        lua.create_buffer(self.0)
            .map(|buffer: Buffer| Value::Buffer(buffer))
    }
}

fn alert(options: &Table) -> Parsed<AlertRequest> {
    parse::only(options, &["message", "detail", "kind", "buttons"])?;
    let message = field(options, "message", parse::text)?.ok_or("the alert needs a message")?;
    let buttons =
        field(options, "buttons", |value| parse::list(value, parse::text))?.unwrap_or_default();
    let mut request = AlertRequest::new(message, buttons);
    request.detail = field(options, "detail", parse::text)?;
    if let Some(kind) = field(options, "kind", |value| parse::name("kind", value, &KINDS))? {
        request = request.kind(kind);
    }
    Ok(request)
}

fn unprinted(error: PrintError) -> Fault {
    match error {
        PrintError::Service(error) => refused(error),
        error => Fault::new(Kind::Invalid, error.to_string()),
    }
}

pub(crate) fn natives(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    content(runtime, desktop, table)?;
    files(runtime, desktop, table)?;
    power(runtime, desktop, table)?;
    questions(runtime, desktop, table)?;
    presence(runtime, desktop, table)?;
    paper(runtime, desktop, table)
}

fn content(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let at = desktop.clone();
    table.raw_set(
        "copyContent",
        runtime.function("desktop.copyContent", move |_, content: Value| {
            let items: Vec<DragItem> = gestures::carried(&content).map_err(invalid)?;
            at.services()?.set_clipboard(&items).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "pasteContent",
        runtime.function("desktop.pasteContent", move |_, ()| {
            let items = at.services()?.clipboard(&FORMATS).map_err(refused)?;
            Ok(Event::of(items))
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "clipboardChanges",
        runtime.function("desktop.clipboardChanges", move |_, ()| {
            let changes = at.services()?.clipboard_changes().map_err(refused)?;
            Ok(changes as f64)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "usage",
        runtime.function("desktop.usage", move |_, ()| {
            Ok(at.services()?.app_usage().map(Usage))
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "lastCrash",
        runtime.function("desktop.lastCrash", move |_, ()| {
            let env = at.env()?;
            Ok(env.services().last_crash(env.log()).map(Crash))
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "about",
        runtime.function("desktop.about", move |_, ()| {
            let mut info = at.services()?.app_info();
            info.version = at.version.clone().or(info.version);
            Ok(About(info))
        })?,
    )
}

fn files(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let (at, paths) = (desktop.clone(), runtime.permissions());
    table.raw_set(
        "trash",
        runtime.function("desktop.trash", move |_, path: String| {
            let path = paths.removable(&path)?;
            at.services()?.trash(&path).map_err(refused)
        })?,
    )?;
    let (at, paths) = (desktop.clone(), runtime.permissions());
    table.raw_set(
        "addFont",
        runtime.function("desktop.addFont", move |_, path: String| {
            let path = paths.readable(&path)?;
            let families = at.services()?.add_font_file(&path).map_err(refused)?;
            Ok(families
                .iter()
                .map(|family| family.name())
                .collect::<Vec<_>>())
        })?,
    )?;
    let (at, paths) = (desktop.clone(), runtime.permissions());
    table.raw_set(
        "addRecentFile",
        runtime.function("desktop.addRecentFile", move |_, path: String| {
            let path = paths.readable(&path)?;
            at.services()?.add_recent_file(&path).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "recentFiles",
        runtime.function("desktop.recentFiles", move |_, ()| {
            let files = at.services()?.recent_files().map_err(refused)?;
            Ok(files
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>())
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "clearRecentFiles",
        runtime.function("desktop.clearRecentFiles", move |_, ()| {
            at.services()?.clear_recent_files().map_err(refused)
        })?,
    )
}

fn power(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let at = desktop.clone();
    table.raw_set(
        "power",
        runtime.function("desktop.power", move |_, ()| {
            at.services()?.power().map(Power).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "idleTime",
        runtime.function("desktop.idleTime", move |_, ()| {
            let idle = at.services()?.idle_time().map_err(refused)?;
            Ok(idle.as_secs_f64())
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "keepAwake",
        runtime.function(
            "desktop.keepAwake",
            move |_, (reason, what): (String, Value)| {
                let awake = match what {
                    Value::Nil => Awake::System,
                    what => parse::name("kind", &what, &AWAKE).map_err(invalid)?,
                };
                let kept = at.services()?.keep_awake(awake, &reason).map_err(refused)?;
                Ok(at.keep(kept))
            },
        )?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "allowSleep",
        runtime.function("desktop.allowSleep", move |_, id: u64| {
            at.release(id);
            Ok(())
        })?,
    )
}

fn questions(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let at = desktop.clone();
    table.raw_set(
        "alert",
        runtime.waitable("desktop.alert", move |_, options: Table| {
            let request = alert(&options).map_err(invalid)?;
            Ok(at.ask(move |desktop, _| {
                let answer = desktop.services()?.alert(&request).map_err(refused)?;
                Ok(answer + 1)
            }))
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "authenticate",
        runtime.waitable("desktop.authenticate", move |_, reason: String| {
            let (reply, answer) = reply::<Result<bool, Fault>>();
            at.services()?
                .authenticate(&reason, move |granted| reply.send(Ok(granted)))
                .map_err(refused)?;
            Ok(answer)
        })?,
    )
}

fn rect(lua: &Lua, rect: Rect) -> mlua::Result<Table> {
    let table = Place(rect.origin).table(lua)?;
    table.raw_set("width", rect.size.width)?;
    table.raw_set("height", rect.size.height)?;
    Ok(table)
}

struct Place(Point);

impl Place {
    fn table(&self, lua: &Lua) -> mlua::Result<Table> {
        let table = lua.create_table()?;
        table.raw_set("x", self.0.x)?;
        table.raw_set("y", self.0.y)?;
        Ok(table)
    }
}

impl IntoLua for Place {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        self.table(lua).map(Value::Table)
    }
}

struct Display(Screen);

impl IntoLua for Display {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = rect(lua, self.0.frame)?;
        table.raw_set("name", self.0.name)?;
        table.raw_set("usable", rect(lua, self.0.usable)?)?;
        table.raw_set("scale", self.0.scale)?;
        table.raw_set("primary", self.0.primary)?;
        Ok(Value::Table(table))
    }
}

fn presence(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let at = desktop.clone();
    table.raw_set(
        "requestAttention",
        runtime.function("desktop.requestAttention", move |_, until: Option<bool>| {
            let attention = match until {
                Some(true) => Attention::UntilActive,
                _ => Attention::Once,
            };
            at.services()?.request_attention(attention).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "notificationPermission",
        runtime.function("desktop.notificationPermission", move |_, ()| {
            let permission = at.services()?.notification_permission().map_err(refused)?;
            Ok(match permission {
                NotificationPermission::NotRequested => "ask",
                NotificationPermission::Pending => "pending",
                NotificationPermission::Granted => "granted",
                NotificationPermission::Denied => "denied",
            })
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "askForNotifications",
        runtime.function("desktop.askForNotifications", move |_, ()| {
            at.services()?
                .request_notification_permission()
                .map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "screens",
        runtime.function("desktop.screens", move |_, ()| {
            let screens = at.services()?.screens();
            Ok(screens.into_iter().map(Display).collect::<Vec<_>>())
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "pointer",
        runtime.function("desktop.pointer", move |_, ()| {
            Ok(at.services()?.pointer_position().map(Place))
        })?,
    )
}

fn paper(runtime: &Runtime, desktop: &Rc<Desktop>, table: &Table) -> mlua::Result<()> {
    let at = desktop.clone();
    table.raw_set(
        "print",
        runtime.waitable("desktop.print", move |_, options: Table| {
            let paper = Paper::parse(&options).map_err(invalid)?;
            Ok(at.ask(move |desktop, _| {
                let (printer, view) = desktop.paper(paper)?;
                printer.print(view).map_err(unprinted)
            }))
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "pdf",
        runtime.waitable("desktop.pdf", move |_, options: Table| {
            let paper = Paper::parse(&options).map_err(invalid)?;
            Ok(at.ask(move |desktop, _| {
                let (printer, view) = desktop.paper(paper)?;
                printer.pdf(view).map(Bytes).map_err(unprinted)
            }))
        })?,
    )
}
