use super::state::{IntoLive, Live};
use super::text::TextContent;
use super::widgets::Button;
use super::{Cx, View, ViewExt};
use choscorui_controls::ButtonVariant;
use choscorui_core::SemanticRole;

pub struct Link {
    label: Live<TextContent>,
    url: Live<String>,
}

impl Link {
    pub fn new<L, U>(label: impl IntoLive<TextContent, L>, url: impl IntoLive<String, U>) -> Self {
        Self {
            label: label.into_live(),
            url: url.into_live(),
        }
    }
}

impl View for Link {
    fn mount(self, cx: &mut Cx) {
        let (services, log) = (cx.env().services().clone(), cx.env().log().clone());
        let url = self.url;
        Button::new(self.label, move || {
            if let Err(error) = services.open_url(&url.get()) {
                log.warn("choscorui.link", &format!("a link did not open: {error}"));
            }
        })
        .variant(ButtonVariant::Link)
        .accessibility_role(SemanticRole::Link)
        .mount(cx);
    }
}
