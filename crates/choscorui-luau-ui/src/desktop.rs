use crate::app::Options;
use crate::parse::{self, Parsed, field};
use crate::printing::Paper;
use crate::reply::reply;
use crate::script::Script;
use crate::system;
use crate::trays::Trays;
use choscorui::compose::Subscription;
use choscorui::compose::view::{Cx, Env, Live, Printer, View};
use choscorui::core::{
    DesktopEvent, DesktopListener, FileDialogKind, FileDialogRequest, KeepAwake,
    NotificationAction, NotificationSound, ServiceError, Services, SystemNotification,
};
use choscorui_luau::mlua::{self, Function, Table, Value};
use choscorui_luau::{Fault, Feature, Kind, Module, Runtime};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

const SCHEMES: [&str; 3] = ["http", "https", "mailto"];

type Show = Box<dyn FnOnce(&Desktop, &Runtime)>;

#[derive(Default)]
pub(crate) struct Reactions {
    pub on_notification: Option<Function>,
    pub on_open: Option<Function>,
    pub on_sleep: Option<Function>,
    pub on_wake: Option<Function>,
    pub on_activate: Option<Function>,
    pub on_deactivate: Option<Function>,
}

#[derive(Default)]
pub(crate) struct Desktop {
    env: OnceCell<Env>,
    listener: OnceCell<DesktopListener>,
    printer: RefCell<Option<(Printer, Weak<Script>)>>,
    waiting: RefCell<Vec<Show>>,
    awake: RefCell<BTreeMap<u64, KeepAwake>>,
    numbered: Cell<u64>,
    trays: Rc<Trays>,
    following: RefCell<Vec<Subscription>>,
    pub version: Option<String>,
    pub reactions: Rc<RefCell<Reactions>>,
}

impl Desktop {
    pub fn new(version: Option<String>) -> Self {
        Self {
            version,
            ..Self::default()
        }
    }

    pub fn attach(&self, cx: &Cx, script: &Rc<Script>, options: &Live<Rc<Options>>) {
        *self.printer.borrow_mut() = Some((cx.printer(), Rc::downgrade(script)));
        let env = cx.env();
        if self.env.set(env.clone()).is_err() {
            return;
        }
        self.follow(env, script, options);
        let trays = self.trays.clone();
        let (script, log) = (Rc::downgrade(script), env.log().clone());
        let clicked = script.clone();
        let reactions = self.reactions.clone();
        let react = move |pick: fn(&Reactions) -> &Option<Function>,
                          run: &dyn Fn(&Script, &Function)| {
            let action = pick(&reactions.borrow()).clone();
            if let (Some(script), Some(action)) = (script.upgrade(), action) {
                run(&script, &action);
            }
        };
        let listener: DesktopListener = Rc::new(move |event| match event {
            DesktopEvent::NotificationActivated {
                identifier,
                action,
                reply,
            } => react(|on| &on.on_notification, &|script, act| {
                activated(script, act, identifier, action, reply.as_deref());
            }),
            DesktopEvent::OpenFiles(files) => react(|on| &on.on_open, &|script, act| {
                opened(script, act, files, &[]);
            }),
            DesktopEvent::OpenUrls(links) => react(|on| &on.on_open, &|script, act| {
                opened(script, act, &[], links);
            }),
            DesktopEvent::Sleeping => react(|on| &on.on_sleep, &|script, act| {
                script.act(act, ());
            }),
            DesktopEvent::Woke => react(|on| &on.on_wake, &|script, act| script.act(act, ())),
            DesktopEvent::Activated => react(|on| &on.on_activate, &|script, act| {
                script.act(act, ());
            }),
            DesktopEvent::Deactivated => react(|on| &on.on_deactivate, &|script, act| {
                script.act(act, ());
            }),
            DesktopEvent::StatusMenu(id) => trays.choose(*id, false),
            DesktopEvent::DockMenu(id) => trays.choose(*id, true),
            DesktopEvent::StatusClicked { identifier, frame } => {
                if let Some(script) = clicked.upgrade() {
                    trays.click(&script, identifier, *frame);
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

    fn follow(&self, env: &Env, script: &Script, options: &Live<Rc<Options>>) {
        let (trays, shown, now) = (self.trays.clone(), env.clone(), options.clone());
        let tray = script.reactive.effect(move || {
            let items = now.get().trays.as_ref().map(Live::get);
            trays.show_trays(&shown, &items.unwrap_or_default());
        });
        let (trays, shown, now) = (self.trays.clone(), env.clone(), options.clone());
        let dock = script.reactive.effect(move || {
            trays.show_dock(&shown, now.get().dock_menu.clone());
        });
        let (log, services, now) = (env.log().clone(), env.services().clone(), options.clone());
        let visible = script.reactive.effect(move || {
            let result = now.get().in_dock.as_ref().map(Live::get);
            if let Some(Err(error)) = result.map(|on| services.set_dock_visible(on)) {
                log.warn(
                    "choscorui.luau",
                    &format!("the Dock icon did not change: {error}"),
                );
            }
        });
        self.following.borrow_mut().extend([tray, dock, visible]);
    }

    pub fn stop_following(&self) -> Vec<Subscription> {
        self.following.take()
    }

    pub fn env(&self) -> Result<&Env, Fault> {
        self.env.get().ok_or_else(|| {
            invalid("the app has no window yet; call this in an action or in ui.task")
        })
    }

    pub fn services(&self) -> Result<&Services, Fault> {
        self.env().map(Env::services)
    }

    pub fn ask<T: Send + 'static, F>(
        &self,
        show: F,
    ) -> impl Future<Output = Result<T, Fault>> + Send + 'static + use<T, F>
    where
        F: FnOnce(&Self, &Runtime) -> Result<T, Fault> + 'static,
    {
        let (reply, answer) = reply();
        self.waiting
            .borrow_mut()
            .push(Box::new(move |desktop, runtime| {
                if reply.wanted() {
                    reply.send(show(desktop, runtime));
                }
            }));
        answer
    }

    pub fn show_dialogs(&self, runtime: &Runtime) {
        loop {
            let waiting = self.waiting.take();
            if waiting.is_empty() {
                return;
            }
            for show in waiting {
                show(self, runtime);
            }
        }
    }

    pub fn paper(&self, paper: Paper) -> Result<(Printer, impl View + use<>), Fault> {
        let (printer, script) = self
            .printer
            .borrow()
            .as_ref()
            .and_then(|(printer, script)| Some((printer.clone(), script.upgrade()?)))
            .ok_or_else(|| invalid("the app has no window yet; call this in an action"))?;
        Ok(paper.on(printer, &script))
    }

    pub fn keep(&self, awake: KeepAwake) -> u64 {
        let id = self.number();
        self.awake.borrow_mut().insert(id, awake);
        id
    }

    pub fn release(&self, id: u64) {
        let released = self.awake.borrow_mut().remove(&id);
        drop(released);
    }

    fn number(&self) -> u64 {
        let number = self.numbered.get() + 1;
        self.numbered.set(number);
        number
    }
}

fn opened(script: &Script, act: &Function, files: &[PathBuf], links: &[String]) {
    if let Some(permissions) = script.permissions() {
        for file in files {
            permissions.allow_chosen(file);
        }
    }
    let files: Vec<_> = files.iter().map(|file| file.to_string_lossy()).collect();
    let event = script.table().and_then(|event| {
        event.raw_set("files", files)?;
        event.raw_set("links", links.to_vec())?;
        Ok(event)
    });
    match event {
        Ok(event) => script.act(act, event),
        Err(error) => script.fail(&error),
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
    let (at, allowed) = (desktop.clone(), runtime.permissions());
    table.raw_set(
        "claimLinks",
        runtime.function("desktop.claimLinks", move |_, scheme: String| {
            allowed.feature(Feature::Links)?;
            at.services()?.claim_links(&scheme).map_err(refused)
        })?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "claimsLinks",
        runtime.function("desktop.claimsLinks", move |_, scheme: String| {
            at.services()?.claims_links(&scheme).map_err(refused)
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
            let notification = notification(&options, || format!("notification-{}", at.number()))
                .map_err(invalid)?;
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
                Ok(at.ask(move |desktop, runtime| {
                    let chosen = desktop.services()?.choose_files(&request);
                    let chosen = chosen.map_err(refused)?;
                    for path in &chosen {
                        runtime.permissions().allow_chosen(path);
                    }
                    Ok(chosen
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect::<Vec<_>>())
                }))
            },
        )?,
    )?;
    let at = desktop.clone();
    table.raw_set(
        "relaunch",
        runtime.function("desktop.relaunch", move |_, ()| {
            at.env()?.app().relaunch();
            Ok(())
        })?,
    )?;
    system::natives(runtime, desktop, &table)?;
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
    parse::only(
        options,
        &["title", "name", "extensions", "folder", "confirm"],
    )?;
    request.title = field(options, "title", parse::text)?;
    request.suggested_name = field(options, "name", parse::text)?;
    request.folder = field(options, "folder", parse::text)?.map(PathBuf::from);
    request.confirm = field(options, "confirm", parse::text)?;
    request.allowed_types = field(options, "extensions", |value| {
        parse::list(value, |extension| {
            parse::text(extension).map(|text| text.trim_start_matches('.').to_owned())
        })
    })?
    .unwrap_or_default();
    Ok(request)
}

fn notification(options: &Table, next_id: impl FnOnce() -> String) -> Parsed<SystemNotification> {
    parse::only(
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
        field(options, "actions", |value| parse::list(value, action))?.unwrap_or_default();
    Ok(notification)
}

fn action(value: &Value) -> Parsed<NotificationAction> {
    let Value::Table(options) = value else {
        return Err("expected a table with an id and a title".to_owned());
    };
    parse::only(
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

pub(crate) fn openable(url: &str) -> Result<(), Fault> {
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

pub(crate) fn invalid(message: impl Into<String>) -> Fault {
    Fault::new(Kind::Invalid, message)
}

pub(crate) fn refused(error: ServiceError) -> Fault {
    let kind = match error {
        ServiceError::Unsupported(_) | ServiceError::Unavailable { .. } => Kind::Unsupported,
        ServiceError::PermissionDenied => Kind::Permission,
        ServiceError::InvalidText | ServiceError::InvalidUrl => Kind::Invalid,
        ServiceError::NoHandler => Kind::NotFound,
        ServiceError::Failed(_) => Kind::System,
    };
    Fault::new(kind, error.to_string())
}
