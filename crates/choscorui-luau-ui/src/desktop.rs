use crate::parse::{self, Parsed, check_fields, field};
use crate::reply::{Reply, reply};
use crate::script::Script;
use choscorui::compose::view::Env;
use choscorui::core::{
    DesktopEvent, DesktopListener, FileDialogKind, FileDialogRequest, NotificationAction,
    NotificationSound, ServiceError, Services, SystemNotification,
};
use choscorui_luau::mlua::{self, Function, Table, Value};
use choscorui_luau::{Fault, Kind, Module, Runtime, TaskHandle};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const SCHEMES: [&str; 3] = ["http", "https", "mailto"];

type Chosen = Result<Vec<PathBuf>, Fault>;

#[derive(Default)]
pub(crate) struct Desktop {
    env: OnceCell<Env>,
    listener: OnceCell<DesktopListener>,
    dialogs: RefCell<Vec<(FileDialogRequest, Reply<Chosen>)>>,
    notified: Cell<u64>,
    closing: RefCell<Option<TaskHandle>>,
}

impl Desktop {
    pub fn attach(&self, env: &Env, script: &Rc<Script>, on_notification: Option<&Function>) {
        if self.env.set(env.clone()).is_err() {
            return;
        }
        let (script, log) = (Rc::downgrade(script), env.log().clone());
        let on_notification = on_notification.cloned();
        let listener: DesktopListener = Rc::new(move |event| match event {
            DesktopEvent::NotificationActivated {
                identifier,
                action,
                reply,
            } => {
                if let (Some(script), Some(act)) = (script.upgrade(), &on_notification) {
                    activated(&script, act, identifier, action, reply.as_deref());
                }
            }
            DesktopEvent::NotificationPosted {
                identifier,
                result: Err(error),
            } => log.warn(
                "choscorui.luau",
                &format!("the notification {identifier:?} was not shown: {error}"),
            ),
            _ => {}
        });
        env.services().listen(&listener);
        let _ = self.listener.set(listener);
    }

    fn env(&self) -> Result<&Env, Fault> {
        self.env.get().ok_or_else(|| {
            invalid("the app has no window yet; call this in an action or in ui.task")
        })
    }

    fn services(&self) -> Result<&Services, Fault> {
        self.env().map(Env::services)
    }

    pub fn show_dialogs(&self, runtime: &Runtime) {
        let Ok(services) = self.services() else {
            return;
        };
        loop {
            let waiting = std::mem::take(&mut *self.dialogs.borrow_mut());
            if waiting.is_empty() {
                return;
            }
            for (request, reply) in waiting {
                if !reply.wanted() {
                    continue;
                }
                let chosen = services.choose_files(&request).map_err(refused);
                for path in chosen.iter().flatten() {
                    runtime.permissions().allow_chosen(path);
                }
                reply.send(chosen);
            }
        }
    }

    pub fn ask_to_close(&self, script: &Script, ask: &Function) {
        let mut closing = self.closing.borrow_mut();
        if closing.is_none() {
            *closing = script.start(ask, ());
        }
    }

    pub fn finish_closing(&self) {
        let outcome = self.closing.borrow().as_ref().and_then(TaskHandle::outcome);
        let Some(outcome) = outcome else {
            return;
        };
        self.closing.replace(None);
        let stay =
            outcome.is_ok_and(|values| matches!(values.front(), Some(Value::Boolean(false))));
        if let (false, Ok(env)) = (stay, self.env()) {
            env.app().quit();
        }
    }

    fn next_id(&self) -> String {
        let number = self.notified.get() + 1;
        self.notified.set(number);
        format!("notification-{number}")
    }
}

fn activated(script: &Script, act: &Function, id: &str, action: &str, reply: Option<&str>) {
    let event = script.table().and_then(|event| {
        event.raw_set("id", id)?;
        event.raw_set("action", action)?;
        event.raw_set("reply", reply)?;
        Ok(event)
    });
    match event {
        Ok(event) => drop(script.start(act, event)),
        Err(error) => script.fail(&error),
    }
}

pub(crate) fn module(desktop: Rc<Desktop>) -> Module {
    Module::new(
        "desktop",
        include_str!("../../choscorui-luau/luau/desktop.luau"),
        move |runtime| natives(runtime, &desktop),
    )
}

fn natives(runtime: &Runtime, desktop: &Rc<Desktop>) -> mlua::Result<Table> {
    let table = runtime.lua().create_table()?;
    let at = desktop.clone();
    table.raw_set(
        "copy",
        runtime.function("desktop.copy", move |_, text: String| {
            at.services()?.set_clipboard_text(&text).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "paste",
        runtime.function("desktop.paste", move |_, ()| {
            at.services()?.clipboard_text().map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "open",
        runtime.function("desktop.open", move |_, url: String| {
            openable(&url)?;
            at.services()?.open_url(&url).map_err(refused)
        })?,
    )?;
    let (at, paths) = (desktop.clone(), runtime.permissions());
    table.raw_set(
        "reveal",
        runtime.function("desktop.reveal", move |_, path: String| {
            let path = paths.readable(&path)?;
            at.services()?.reveal_path(path).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "notify",
        runtime.function("desktop.notify", move |_, options: Table| {
            let notification = notification(&options, || at.next_id()).map_err(invalid)?;
            at.services()?
                .post_notification(&notification)
                .map_err(refused)?;
            Ok(notification.identifier)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "removeNotification",
        runtime.function("desktop.removeNotification", move |_, id: String| {
            at.services()?.remove_notification(&id).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "setBadge",
        runtime.function("desktop.setBadge", move |_, text: Option<String>| {
            at.services()?.set_badge(text.as_deref()).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "setProgress",
        runtime.function("desktop.setProgress", move |_, fraction: Option<f64>| {
            at.services()?.set_progress(fraction).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "quit",
        runtime.function("desktop.quit", move |_, ()| {
            at.env()?.app().quit();
            Ok(())
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "choose",
        runtime.waitable(
            "desktop.choose",
            move |_, (kind, options): (String, Option<Table>)| {
                let request = request(&kind, options.as_ref()).map_err(invalid)?;
                let (reply, answer) = reply::<Chosen>();
                at.dialogs.borrow_mut().push((request, reply));
                Ok(async move {
                    answer.await.map(|paths| {
                        paths
                            .iter()
                            .map(|path| path.to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                    })
                })
            },
        )?,
    )?;
    Ok(table)
}

fn request(kind: &str, options: Option<&Table>) -> Parsed<FileDialogRequest> {
    let kind = match kind {
        "file" => FileDialogKind::Open,
        "files" => FileDialogKind::OpenMany,
        "folder" => FileDialogKind::Directory,
        _ => FileDialogKind::Save,
    };
    let mut request = FileDialogRequest::new(kind);
    let Some(options) = options else {
        return Ok(request);
    };
    only(options, &["title", "name", "extensions"])?;
    request.title = field(options, "title", parse::text)?;
    request.suggested_name = field(options, "name", parse::text)?;
    request.allowed_types = field(options, "extensions", |value| {
        list(value, |extension| {
            parse::text(extension).map(|text| text.trim_start_matches('.').to_owned())
        })
    })?
    .unwrap_or_default();
    Ok(request)
}

fn notification(options: &Table, next_id: impl FnOnce() -> String) -> Parsed<SystemNotification> {
    only(
        options,
        &[
            "id", "title", "body", "subtitle", "silent", "after", "actions",
        ],
    )?;
    let title = field(options, "title", parse::text)?.ok_or("the notification needs a title")?;
    let body = field(options, "body", parse::text)?.unwrap_or_default();
    let id = field(options, "id", parse::text)?.unwrap_or_else(next_id);
    let mut notification = SystemNotification::new(id, title, body);
    notification.subtitle = field(options, "subtitle", parse::text)?;
    if field(options, "silent", parse::boolean)? == Some(true) {
        notification.sound = NotificationSound::Silent;
    }
    notification.after = field(options, "after", |value| {
        Duration::try_from_secs_f64(parse::length(value)?).map_err(|error| error.to_string())
    })?;
    notification.actions =
        field(options, "actions", |value| list(value, action))?.unwrap_or_default();
    Ok(notification)
}

fn action(value: &Value) -> Parsed<NotificationAction> {
    let Value::Table(options) = value else {
        return Err("expected a table with an id and a title".to_owned());
    };
    only(
        options,
        &["id", "title", "reply", "destructive", "opensApp"],
    )?;
    let id = field(options, "id", parse::text)?.ok_or("each action needs an id")?;
    let title = field(options, "title", parse::text)?.ok_or("each action needs a title")?;
    let mut action = NotificationAction::new(id, title);
    action.reply = field(options, "reply", parse::text)?;
    action.destructive = field(options, "destructive", parse::boolean)? == Some(true);
    action.opens_app = field(options, "opensApp", parse::boolean)? == Some(true);
    Ok(action)
}

fn only(options: &Table, known: &[&str]) -> Parsed<()> {
    check_fields("option", options, known)
        .into_iter()
        .next()
        .map_or(Ok(()), Err)
}

fn list<T>(value: &Value, parse: impl Fn(&Value) -> Parsed<T>) -> Parsed<Vec<T>> {
    let Value::Table(items) = value else {
        return Err("expected a list".to_owned());
    };
    items
        .sequence_values::<Value>()
        .flatten()
        .map(|item| parse(&item))
        .collect()
}

fn openable(url: &str) -> Result<(), Fault> {
    let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
    if SCHEMES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(scheme))
    {
        return Ok(());
    }
    Err(Fault::new(
        Kind::Permission,
        format!("{url:?} is not an http, https, or mailto link"),
    ))
}

fn invalid(message: impl Into<String>) -> Fault {
    Fault::new(Kind::Invalid, message)
}

fn refused(error: ServiceError) -> Fault {
    let kind = match error {
        ServiceError::Unsupported(_) | ServiceError::Unavailable { .. } => Kind::Unsupported,
        ServiceError::PermissionDenied => Kind::Permission,
        ServiceError::InvalidText | ServiceError::InvalidUrl => Kind::Invalid,
        ServiceError::NoHandler => Kind::NotFound,
        ServiceError::Failed(_) => Kind::System,
    };
    Fault::new(kind, error.to_string())
}
