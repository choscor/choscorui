use super::portal;
use crate::dbus::{Connection, Error, MatchRule, Subscription, Value};
use crate::native::file_uri;
use choscorui_core::{DesktopEvent, NotificationSound, Service, ServiceError, SystemNotification};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

pub const SERVER: &str = "org.freedesktop.Notifications";
const SERVER_PATH: &str = "/org/freedesktop/Notifications";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Notification";

pub const DEFAULT_ACTION: &str = "default";
const CLOSED_BY_USER: u32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationRoute {
    Server,
    Portal,
}

pub struct Notifier {
    route: NotificationRoute,
    app_id: String,
    markup: bool,
    ids: RefCell<HashMap<String, u32>>,
    later: RefCell<Vec<(Instant, SystemNotification)>>,
    actions: Subscription,
    closed: Option<Subscription>,
}

fn body_has_markup(connection: &Connection) -> bool {
    connection
        .call_method(SERVER, SERVER_PATH, SERVER, "GetCapabilities", &[])
        .ok()
        .and_then(|reply| reply.first().and_then(Value::as_strings))
        .is_some_and(|names| names.iter().any(|name| name == "body-markup"))
}

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn body(notification: &SystemNotification) -> String {
    match &notification.subtitle {
        Some(subtitle) if notification.body.is_empty() => subtitle.clone(),
        Some(subtitle) => format!("{subtitle}\n{}", notification.body),
        None => notification.body.clone(),
    }
}

impl Notifier {
    pub fn new(
        connection: &Connection,
        route: NotificationRoute,
        app_id: &str,
    ) -> Result<Option<Self>, Error> {
        let name = match route {
            NotificationRoute::Server => SERVER,
            NotificationRoute::Portal => portal::DESKTOP,
        };
        if !connection.name_available(name)? {
            return Ok(None);
        }
        let (actions, closed) = match route {
            NotificationRoute::Server => {
                let rule = MatchRule::signal()
                    .sender(SERVER)
                    .path(SERVER_PATH)
                    .interface(SERVER);
                (
                    connection.subscribe(rule.clone().member("ActionInvoked"))?,
                    Some(connection.subscribe(rule.member("NotificationClosed"))?),
                )
            }
            NotificationRoute::Portal => (
                connection.subscribe(
                    MatchRule::signal()
                        .sender(portal::DESKTOP)
                        .path(portal::PATH)
                        .interface(PORTAL_INTERFACE)
                        .member("ActionInvoked"),
                )?,
                None,
            ),
        };
        let markup = route == NotificationRoute::Server && body_has_markup(connection);
        Ok(Some(Self {
            route,
            app_id: app_id.to_owned(),
            markup,
            ids: RefCell::default(),
            later: RefCell::default(),
            actions,
            closed,
        }))
    }

    pub fn route(&self) -> NotificationRoute {
        self.route
    }

    pub fn post(
        &self,
        connection: &Connection,
        notification: &SystemNotification,
    ) -> Result<(), Error> {
        self.forget_later(&notification.identifier);
        if let Some(delay) = notification.after {
            let due = Instant::now() + delay;
            self.later.borrow_mut().push((due, notification.clone()));
            return Ok(());
        }
        self.send(connection, notification)
    }

    fn forget_later(&self, identifier: &str) {
        self.later
            .borrow_mut()
            .retain(|(_, waiting)| waiting.identifier != identifier);
    }

    pub fn post_due(&self, connection: &Connection) -> Vec<DesktopEvent> {
        let now = Instant::now();
        let due: Vec<_> = self
            .later
            .borrow_mut()
            .extract_if(.., |(at, _)| *at <= now)
            .collect();
        due.into_iter()
            .filter(|(_, notification)| self.send(connection, notification).is_err())
            .map(|(_, notification)| DesktopEvent::NotificationPosted {
                identifier: notification.identifier,
                result: Err(ServiceError::Failed(Service::Notifications)),
            })
            .collect()
    }

    pub fn remove(&self, connection: &Connection, identifier: &str) -> Result<(), Error> {
        self.forget_later(identifier);
        match self.route {
            NotificationRoute::Server => {
                let Some(id) = self.ids.borrow_mut().remove(identifier) else {
                    return Ok(());
                };
                connection
                    .call_method(
                        SERVER,
                        SERVER_PATH,
                        SERVER,
                        "CloseNotification",
                        &[Value::from(id)],
                    )
                    .map(drop)
            }
            NotificationRoute::Portal => connection
                .call_method(
                    portal::DESKTOP,
                    portal::PATH,
                    PORTAL_INTERFACE,
                    "RemoveNotification",
                    &[Value::from(identifier)],
                )
                .map(drop),
        }
    }

    fn send(
        &self,
        connection: &Connection,
        notification: &SystemNotification,
    ) -> Result<(), Error> {
        let text = body(notification);
        match self.route {
            NotificationRoute::Server => {
                let replaces = self
                    .ids
                    .borrow()
                    .get(&notification.identifier)
                    .copied()
                    .unwrap_or(0);
                let body = if self.markup {
                    escape_markup(&text)
                } else {
                    text
                };
                let mut hints = vec![("desktop-entry", Value::from(self.app_id.as_str()))];
                match &notification.sound {
                    NotificationSound::Default => {}
                    NotificationSound::Silent => hints.push(("suppress-sound", Value::Bool(true))),
                    NotificationSound::Named(name) => {
                        hints.push(("sound-name", Value::from(name.as_str())));
                    }
                }
                if let Some(image) = &notification.image {
                    hints.push(("image-path", Value::from(file_uri(image))));
                }
                let mut actions = vec![DEFAULT_ACTION, ""];
                for action in &notification.actions {
                    actions.extend([action.id.as_str(), action.title.as_str()]);
                }
                let reply = connection.call_method(
                    SERVER,
                    SERVER_PATH,
                    SERVER,
                    "Notify",
                    &[
                        Value::from(self.app_id.as_str()),
                        Value::from(replaces),
                        Value::from(""),
                        Value::from(notification.title.as_str()),
                        Value::from(body),
                        Value::strings(actions),
                        Value::vardict(hints),
                        Value::from(-1i32),
                    ],
                )?;
                let id = reply
                    .first()
                    .and_then(Value::as_u32)
                    .ok_or_else(|| Error::InvalidArgument("Notify returned no id".to_owned()))?;
                self.ids
                    .borrow_mut()
                    .insert(notification.identifier.clone(), id);
                Ok(())
            }
            NotificationRoute::Portal => {
                let buttons = notification.actions.iter().map(|action| {
                    Value::vardict([
                        ("label", Value::from(action.title.as_str())),
                        ("action", Value::from(action.id.as_str())),
                    ])
                });
                let content = Value::vardict([
                    ("title", Value::from(notification.title.as_str())),
                    ("body", Value::from(text)),
                    ("buttons", Value::array("a{sv}", buttons.collect())),
                    ("default-action", Value::from(DEFAULT_ACTION)),
                ]);
                connection
                    .call_method(
                        portal::DESKTOP,
                        portal::PATH,
                        PORTAL_INTERFACE,
                        "AddNotification",
                        &[Value::from(notification.identifier.as_str()), content],
                    )
                    .map(drop)
            }
        }
    }

    fn identifier(&self, id: u32) -> Option<String> {
        self.ids
            .borrow()
            .iter()
            .find(|(_, known)| **known == id)
            .map(|(identifier, _)| identifier.clone())
    }

    pub fn take_events(&self) -> Vec<DesktopEvent> {
        let mut events = Vec::new();
        for signal in self.actions.take() {
            let Ok(args) = signal.args() else {
                continue;
            };
            let identifier = match self.route {
                NotificationRoute::Server => args
                    .first()
                    .and_then(Value::as_u32)
                    .and_then(|id| self.identifier(id)),
                NotificationRoute::Portal => {
                    args.first().and_then(Value::as_str).map(str::to_owned)
                }
            };
            let action = args.get(1).and_then(Value::as_str);
            if let (Some(identifier), Some(action)) = (identifier, action) {
                self.ids.borrow_mut().remove(&identifier);
                let action = match action {
                    DEFAULT_ACTION => SystemNotification::OPENED,
                    action => action,
                };
                events.push(DesktopEvent::NotificationActivated {
                    identifier,
                    action: action.to_owned(),
                    reply: None,
                });
            }
        }
        if let Some(closed) = &self.closed {
            for signal in closed.take() {
                let args = signal.args().unwrap_or_default();
                let number = |index: usize| args.get(index).and_then(Value::as_u32);
                let Some(identifier) = number(0).and_then(|id| self.identifier(id)) else {
                    continue;
                };
                self.ids.borrow_mut().remove(&identifier);
                if number(1) == Some(CLOSED_BY_USER) {
                    events.push(DesktopEvent::NotificationActivated {
                        identifier,
                        action: SystemNotification::DISMISSED.to_owned(),
                        reply: None,
                    });
                }
            }
        }
        events
    }
}
