use super::{
    Alignment, AnyView, Cx, Frame, HStack, Spacer, VerticalAlignment, View, ViewExt, WindowActions,
};

const HEIGHT: f64 = 38.0;
const MARGIN: f64 = 12.0;

pub struct WindowBar {
    content: AnyView,
}

impl WindowBar {
    pub fn new(content: impl View) -> Self {
        Self {
            content: content.into_any(),
        }
    }
}

fn buttons(window: &WindowActions) -> Frame {
    Frame::new()
        .width(window.state().buttons_width.max(MARGIN))
        .height(0.0)
}

fn bar(window: &WindowActions) -> Frame {
    Frame::new()
        .height(window.state().title_bar_height.max(HEIGHT))
        .max_width(f64::INFINITY)
}

impl View for WindowBar {
    fn mount(self, cx: &mut Cx) {
        let (buttons_of, bar_of) = (cx.env().window().clone(), cx.env().window().clone());
        HStack::new((
            Spacer::new().frame(move || buttons(&buttons_of)),
            self.content.frame(
                Frame::new()
                    .max_width(f64::INFINITY)
                    .alignment(Alignment::LEADING),
            ),
        ))
        .alignment(VerticalAlignment::Center)
        .spacing(0.0)
        .frame(move || bar(&bar_of))
        .window_drag_area()
        .mount(cx);
    }
}
