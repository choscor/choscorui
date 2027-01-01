use crate::ffi::system::set_user_text;
use crate::ffi::toast::{Toast, ToastEvent, Toaster};
use choscorui_core::{
    DesktopEvent, NotificationAction, NotificationSound, Poster, Service, ServiceError,
    SystemNotification,
};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Mutex};

const GROUP: &str = "choscorui";
const LONGEST_TAG: usize = 64;
const ACTION: &str = "action:";

pub(super) type Events = Arc<Mutex<Vec<DesktopEvent>>>;

pub(super) fn push(events: &Events, event: DesktopEvent) {
    events
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .push(event);
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' => escaped.push_str("&#10;"),
            letter if letter.is_control() || matches!(letter, '\u{fffe}' | '\u{ffff}') => {}
            letter => escaped.push(letter),
        }
    }
    escaped
}

fn file_uri(path: &Path) -> Option<String> {
    let mut uri = "file:///".to_owned();
    for byte in path.to_str()?.bytes() {
        match byte {
            b'\\' => uri.push('/'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(char::from(byte));
            }
            byte => write!(uri, "%{byte:02X}").ok()?,
        }
    }
    Some(uri)
}

fn add_action(actions: &mut String, index: usize, action: &NotificationAction) -> std::fmt::Result {
    let (id, title) = (escape(&action.id), escape(&action.title));
    let style = if action.destructive {
        " hint-buttonStyle=\"Critical\""
    } else {
        ""
    };
    write!(
        actions,
        "<action content=\"{title}\" arguments=\"{ACTION}{id}\"{style}"
    )?;
    if action.reply.is_some() {
        write!(actions, " hint-inputId=\"{index}\"")?;
    }
    actions.push_str("/>");
    Ok(())
}

fn add_input(inputs: &mut String, index: usize, action: &NotificationAction) -> std::fmt::Result {
    let Some(placeholder) = &action.reply else {
        return Ok(());
    };
    let placeholder = escape(placeholder);
    write!(
        inputs,
        "<input id=\"{index}\" type=\"text\" placeHolderContent=\"{placeholder}\"/>"
    )
}

fn content(notification: &SystemNotification) -> Result<String, std::fmt::Error> {
    let mut xml =
        "<toast launch=\"open\" useButtonStyle=\"true\"><visual><binding template=\"ToastGeneric\">"
            .to_owned();
    let subtitle = notification.subtitle.as_deref().unwrap_or_default();
    write!(xml, "<text>{}</text>", escape(&notification.title))?;
    for text in [subtitle, &notification.body] {
        if !text.is_empty() {
            write!(xml, "<text>{}</text>", escape(text))?;
        }
    }
    if let Some(image) = notification.image.as_deref().and_then(file_uri) {
        write!(xml, "<image src=\"{}\"/>", escape(&image))?;
    }
    xml.push_str("</binding></visual>");
    match &notification.sound {
        NotificationSound::Default => {}
        NotificationSound::Silent => xml.push_str("<audio silent=\"true\"/>"),
        NotificationSound::Named(name) => {
            let source = if name.contains(':') {
                escape(name)
            } else {
                format!("ms-winsoundevent:{}", escape(name))
            };
            write!(xml, "<audio src=\"{source}\"/>")?;
        }
    }
    if !notification.actions.is_empty() {
        let (mut inputs, mut actions) = (String::new(), String::new());
        for (index, action) in notification.actions.iter().enumerate() {
            add_input(&mut inputs, index, action)?;
            add_action(&mut actions, index, action)?;
        }
        write!(xml, "<actions>{inputs}{actions}</actions>")?;
    }
    xml.push_str("</toast>");
    Ok(xml)
}

fn tag(identifier: &str) -> String {
    if !identifier.is_empty() && identifier.encode_utf16().count() <= LONGEST_TAG {
        return identifier.to_owned();
    }
    let mut hasher = DefaultHasher::new();
    identifier.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn desktop_event(identifier: &str, event: ToastEvent) -> DesktopEvent {
    let identifier = identifier.to_owned();
    let (action, reply) = match event {
        ToastEvent::Activated { arguments, reply } => match arguments.strip_prefix(ACTION) {
            Some(action) => (action.to_owned(), reply),
            None => (SystemNotification::OPENED.to_owned(), None),
        },
        ToastEvent::DismissedByUser => (SystemNotification::DISMISSED.to_owned(), None),
        ToastEvent::Failed => {
            return DesktopEvent::NotificationPosted {
                identifier,
                result: Err(ServiceError::Failed(Service::Notifications)),
            };
        }
    };
    DesktopEvent::NotificationActivated {
        identifier,
        action,
        reply,
    }
}

pub(super) struct Notifier {
    toaster: Toaster,
    events: Events,
    poster: Poster,
}

impl Notifier {
    pub(super) fn new(app: &str, name: &str, events: &Events, poster: Poster) -> Option<Self> {
        let key = format!("Software\\Classes\\AppUserModelId\\{app}");
        if !set_user_text(&key, "DisplayName", name) {
            return None;
        }
        Some(Self {
            toaster: Toaster::new(app).ok()?,
            events: Arc::clone(events),
            poster,
        })
    }

    pub(super) fn is_blocked(&self) -> bool {
        self.toaster.is_blocked()
    }

    pub(super) fn post(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        let failed = ServiceError::Failed(Service::Notifications);
        let xml = content(notification).map_err(|_| failed.clone())?;
        let inputs: Vec<(String, String)> = notification
            .actions
            .iter()
            .enumerate()
            .filter(|(_, action)| action.reply.is_some())
            .map(|(index, action)| (format!("{ACTION}{}", action.id), index.to_string()))
            .collect();
        let input = move |arguments: &str| {
            let known = inputs.iter().find(|(action, _)| action == arguments);
            known.map(|(_, input)| input.clone())
        };
        let (events, poster) = (Arc::clone(&self.events), self.poster.clone());
        let identifier = notification.identifier.clone();
        let report = move |event| {
            push(&events, desktop_event(&identifier, event));
            let _ = poster.wake();
        };
        let toast = Toast {
            tag: &tag(&notification.identifier),
            group: GROUP,
            xml: &xml,
        };
        self.toaster.show(&toast, input, report).map_err(|_| failed)
    }

    pub(super) fn remove(&self, identifier: &str) -> Result<(), ServiceError> {
        self.toaster
            .remove(&tag(identifier), GROUP)
            .map_err(|_| ServiceError::Failed(Service::Notifications))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_becomes_escaped_toast_content() {
        let mut notification = SystemNotification::new("1", "A & B", "<b>\n\u{1}x")
            .subtitle("\"Tin\"")
            .sound(NotificationSound::Silent);
        notification.actions = vec![
            NotificationAction::new("reply", "Trả lời").reply("Viết…"),
            NotificationAction::new("x\"y", "Xóa").destructive(),
        ];
        assert_eq!(
            content(&notification).unwrap(),
            "<toast launch=\"open\" useButtonStyle=\"true\"><visual>\
             <binding template=\"ToastGeneric\"><text>A &amp; B</text>\
             <text>&quot;Tin&quot;</text><text>&lt;b&gt;&#10;x</text></binding></visual>\
             <audio silent=\"true\"/><actions>\
             <input id=\"0\" type=\"text\" placeHolderContent=\"Viết…\"/>\
             <action content=\"Trả lời\" arguments=\"action:reply\" hint-inputId=\"0\"/>\
             <action content=\"Xóa\" arguments=\"action:x&quot;y\" \
             hint-buttonStyle=\"Critical\"/></actions></toast>"
        );
        assert_eq!(
            file_uri(Path::new("C:\\Ảnh 1.png")).unwrap(),
            "file:///C:/%E1%BA%A2nh%201.png"
        );
    }

    #[test]
    fn a_long_identifier_gets_a_short_and_stable_tag() {
        let long = "x".repeat(65);
        assert_eq!(tag("new-mail"), "new-mail");
        assert_eq!(tag(&long).len(), 16);
        assert_eq!(tag(&long), tag(&long));
        assert_ne!(tag(&long), tag(&"y".repeat(65)));
    }

    #[test]
    fn toast_events_name_the_action_of_the_user() {
        let activated = |arguments: &str, reply: Option<&str>| ToastEvent::Activated {
            arguments: arguments.into(),
            reply: reply.map(Into::into),
        };
        let expected = |action: &str, reply: Option<&str>| DesktopEvent::NotificationActivated {
            identifier: "1".into(),
            action: action.into(),
            reply: reply.map(Into::into),
        };
        for (event, wanted) in [
            (activated("open", None), expected("open", None)),
            (
                activated("action:open", Some("Chào")),
                expected("open", Some("Chào")),
            ),
            (ToastEvent::DismissedByUser, expected("dismiss", None)),
        ] {
            assert_eq!(desktop_event("1", event), wanted);
        }
    }
}
