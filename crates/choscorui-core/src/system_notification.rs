use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum NotificationSound {
    #[default]
    Default,
    Silent,
    Named(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct NotificationAction {
    pub id: String,
    pub title: String,
    pub destructive: bool,
    pub opens_app: bool,
    pub reply: Option<String>,
}

impl NotificationAction {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            destructive: false,
            opens_app: false,
            reply: None,
        }
    }

    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    #[must_use]
    pub fn opens_app(mut self) -> Self {
        self.opens_app = true;
        self
    }

    #[must_use]
    pub fn reply(mut self, placeholder: impl Into<String>) -> Self {
        self.reply = Some(placeholder.into());
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemNotification {
    pub identifier: String,
    pub title: String,
    pub body: String,
    pub subtitle: Option<String>,
    pub sound: NotificationSound,
    pub actions: Vec<NotificationAction>,
    pub image: Option<PathBuf>,
    pub group: Option<String>,
    pub after: Option<Duration>,
}

impl SystemNotification {
    pub const OPENED: &str = "open";
    pub const DISMISSED: &str = "dismiss";

    pub fn new(
        identifier: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            identifier: identifier.into(),
            title: title.into(),
            body: body.into(),
            subtitle: None,
            sound: NotificationSound::default(),
            actions: Vec::new(),
            image: None,
            group: None,
            after: None,
        }
    }

    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    #[must_use]
    pub fn sound(mut self, sound: NotificationSound) -> Self {
        self.sound = sound;
        self
    }

    #[must_use]
    pub fn action(mut self, action: NotificationAction) -> Self {
        self.actions.push(action);
        self
    }

    #[must_use]
    pub fn image(mut self, path: impl Into<PathBuf>) -> Self {
        self.image = Some(path.into());
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    #[must_use]
    pub fn after(mut self, delay: Duration) -> Self {
        self.after = Some(delay);
        self
    }
}
