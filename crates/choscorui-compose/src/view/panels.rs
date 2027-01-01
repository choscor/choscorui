use super::effects::Attach;
use super::host::ShortcutEntry;
use super::layout::{Alignment, Divider, HStack, VStack, VerticalAlignment};
use super::modifier::Modifier;
use super::state::{Binding, IntoLive, Live};
use super::text::TextContent;
use super::widgets::Input;
use super::{AnyView, Branch, Cx, Edge, Frame, Transition, View, ViewExt};
use choscorui_controls::ShortcutModifiers;
use choscorui_core::Key;
use std::rc::Rc;

const PANEL_WIDTH: f64 = 260.0;
const GAP: f64 = 8.0;

fn fill() -> Frame {
    Frame::new()
        .max_width(f64::INFINITY)
        .max_height(f64::INFINITY)
        .alignment(Alignment::FILL)
}

pub struct SidePanel<V> {
    content: V,
    open: Binding<bool>,
    panel: Rc<dyn Fn() -> AnyView>,
    width: f64,
}

impl<V: View> SidePanel<V> {
    pub fn new<P: View>(content: V, open: Binding<bool>, panel: impl Fn() -> P + 'static) -> Self {
        Self {
            content,
            open,
            panel: Rc::new(move || panel().into_any()),
            width: PANEL_WIDTH,
        }
    }

    #[must_use]
    pub fn width(mut self, width: f64) -> Self {
        self.width = width;
        self
    }
}

impl<V: View> View for SidePanel<V> {
    fn mount(self, cx: &mut Cx) {
        let Self {
            content,
            open,
            panel,
            width,
        } = self;
        let side = Branch::new(
            move || open.get(),
            move |open| {
                open.then(|| {
                    let sized = Frame::new()
                        .width(width)
                        .max_height(f64::INFINITY)
                        .alignment(Alignment::FILL);
                    HStack::new((Divider, panel().frame(sized)))
                        .spacing(0.0)
                        .alignment(VerticalAlignment::Fill)
                        .transition(Transition::move_from(Edge::Trailing))
                })
            },
        );
        HStack::new((content.frame(fill()), side))
            .spacing(0.0)
            .alignment(VerticalAlignment::Fill)
            .mount(cx);
    }
}

fn clear_on_escape(query: Binding<String>) -> Attach {
    Box::new(move |cx, node| {
        cx.react(move |inner| {
            inner.key_presses.retain(|entry| entry.node != node);
            if !query.get().is_empty() {
                inner.key_presses.push(ShortcutEntry {
                    node,
                    key: Key::Escape,
                    modifiers: ShortcutModifiers::default(),
                    action: Rc::new(move || query.set(String::new())),
                });
            }
        });
    })
}

pub struct Searchable<V> {
    content: V,
    name: Live<TextContent>,
    query: Binding<String>,
}

impl<V: View> Searchable<V> {
    pub fn new<M>(name: impl IntoLive<TextContent, M>, query: Binding<String>, content: V) -> Self {
        Self {
            content,
            name: name.into_live(),
            query,
        }
    }
}

impl<V: View> View for Searchable<V> {
    fn mount(self, cx: &mut Cx) {
        let (query, asked) = (self.query, cx.state(false));
        let field = Input::search(self.name, query)
            .focused(asked.binding())
            .push(Modifier::Attach(clear_on_escape(query)));
        let chord = ShortcutModifiers {
            command: true,
            ..ShortcutModifiers::default()
        };
        VStack::new((field, self.content.frame(fill())))
            .spacing(GAP)
            .keyboard_shortcut(Key::Character('f'), chord, move || asked.set(true))
            .mount(cx);
    }
}
