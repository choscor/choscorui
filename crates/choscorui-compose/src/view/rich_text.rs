use super::control_ref::Shared;
use super::dynamic::ForEach;
use super::find::Searched;
use super::host::{Cx, InternalHandler};
use super::layout::{Divider, Grid, GridItem, HorizontalAlignment, VStack};
use super::modifier::{Frame, update_style};
use super::state::{IntoLive, Live};
use super::{AnyView, View, ViewExt};
use choscorui_controls::{self as controls, ControlMessage, ControlValue, CustomControl};
use choscorui_core::{
    ColorRole, Dirty, MarkdownPart, MarkdownTable, RadiusScale, RichDocument, Space, read_markdown,
};
use std::cell::RefCell;
use std::rc::Rc;

type OpenLink = Rc<dyn Fn(&str)>;

pub struct RichText {
    document: Live<RichDocument>,
    on_link: Option<OpenLink>,
}

impl RichText {
    pub fn new<M>(document: impl IntoLive<RichDocument, M>) -> Self {
        Self {
            document: document.into_live(),
            on_link: None,
        }
    }

    #[must_use]
    pub fn on_link(mut self, action: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Rc::new(action));
        self
    }
}

impl View for RichText {
    fn mount(self, cx: &mut Cx) {
        let env = cx.env.clone();
        let text = env.text_env().clone();
        let control = controls::RichText::new(RichDocument::new()).selectable(text.selectable);
        let control = Rc::new(RefCell::new(control));
        let node = cx.control(Box::new(Shared::new(control.clone())));
        cx.inner.data(node).text = true;
        update_style(cx.inner, node, |style| style.shrink = true);
        let (services, log) = (env.services().clone(), env.log().clone());
        let open = self.on_link.unwrap_or_else(|| {
            Rc::new(move |url: &str| {
                if let Err(error) = services.open_url(url) {
                    log.warn("choscorui.link", &format!("a link did not open: {error}"));
                }
            })
        });
        let internal: InternalHandler = Rc::new(move |_, message| {
            if let ControlMessage::Changed(ControlValue::Text(url)) = message {
                open(url);
            }
        });
        cx.inner.data(node).internal = Some(internal);
        if let Some(find) = &text.find {
            let [read, mark, placed] = std::array::from_fn(|_| control.clone());
            find.add(
                cx,
                Searched {
                    node,
                    text: Rc::new(move || read.borrow().text().to_owned()),
                    mark: Rc::new(move |marks| mark.borrow_mut().set_marks(marks)),
                    place: Rc::new(move || placed.borrow().active_mark()),
                },
            );
        }
        let (document, shared, find) = (self.document, control.clone(), text.find.clone());
        cx.react(move |inner| {
            let changed = shared.borrow_mut().set_document(document.get());
            if changed {
                let control = shared.borrow();
                let _ = inner.tree.set_focusable(node, control.focusable());
                let _ = inner.tree.set_tab_stop(node, control.tab_stop());
                drop(control);
                inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
                if let Some(find) = &find {
                    find.text_changed();
                }
            }
        });
        cx.react(move |inner| {
            let preset = text.preset.as_ref().map(Live::get);
            let foreground = text.foreground.as_ref().map(Live::get);
            let tokens = inner.themes.resolve(&inner.tree, node);
            let tokens = tokens.unwrap_or_else(|_| inner.themes.application());
            let mut control = control.borrow_mut();
            control.set_preset(preset);
            control.set_foreground(foreground.map(|fill| fill.resolve(&tokens)));
            drop(control);
            inner.touch(node, Dirty::LAYOUT);
        });
    }
}

pub struct Markdown {
    source: Live<String>,
    on_link: Option<OpenLink>,
}

impl Markdown {
    pub fn new<M>(source: impl IntoLive<String, M>) -> Self {
        Self {
            source: source.into_live(),
            on_link: None,
        }
    }

    #[must_use]
    pub fn on_link(mut self, action: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Rc::new(action));
        self
    }
}

impl View for Markdown {
    fn mount(self, cx: &mut Cx) {
        let (source, on_link) = (self.source, self.on_link);
        let parts = cx.memo(move || Parts(Rc::new(read_markdown(&source.get()))));
        let keyed = move || {
            let count = parts.get().0.len();
            (0..count)
                .map(|index| (index, parts.get().kind(index)))
                .collect::<Vec<_>>()
        };
        VStack::new(ForEach::new(
            keyed,
            |key| *key,
            move |(index, kind): &(usize, Kind)| part(parts, *index, *kind, on_link.clone()),
        ))
        .alignment(HorizontalAlignment::Fill)
        .spacing(Space::S3)
        .mount(cx);
    }
}

#[derive(Clone, Default)]
struct Parts(Rc<Vec<MarkdownPart>>);

impl PartialEq for Parts {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Kind {
    Text,
    Table,
    Rule,
}

impl Parts {
    fn kind(&self, index: usize) -> Kind {
        match self.0.get(index) {
            Some(MarkdownPart::Text(_)) => Kind::Text,
            Some(MarkdownPart::Table(_)) => Kind::Table,
            Some(MarkdownPart::Rule) | None => Kind::Rule,
        }
    }

    fn text(&self, index: usize) -> RichDocument {
        match self.0.get(index) {
            Some(MarkdownPart::Text(document)) => document.clone(),
            _ => RichDocument::new(),
        }
    }

    fn table(&self, index: usize) -> Option<MarkdownTable> {
        match self.0.get(index) {
            Some(MarkdownPart::Table(table)) => Some(table.clone()),
            _ => None,
        }
    }
}

fn linked(document: RichText, on_link: Option<&OpenLink>) -> RichText {
    match on_link.cloned() {
        Some(open) => document.on_link(move |url| open(url)),
        None => document,
    }
}

fn part(parts: super::Memo<Parts>, index: usize, kind: Kind, on_link: Option<OpenLink>) -> AnyView {
    match kind {
        Kind::Text => linked(
            RichText::new(move || parts.get().text(index)),
            on_link.as_ref(),
        )
        .into_any(),
        Kind::Rule => Divider.into_any(),
        Kind::Table => super::Dynamic::new(move || match parts.get().table(index) {
            Some(shown) => table(shown, on_link.as_ref()),
            None => super::Empty.into_any(),
        })
        .into_any(),
    }
}

fn table(table: MarkdownTable, on_link: Option<&OpenLink>) -> AnyView {
    let column = GridItem::Flexible {
        min: 0.0,
        max: f64::INFINITY,
    };
    let columns = vec![column; table.alignments.len().max(1)];
    let cells: Vec<AnyView> = std::iter::once((table.header, true))
        .chain(table.rows.into_iter().map(|row| (row, false)))
        .flat_map(|(row, header)| row.into_iter().map(move |cell| (cell, header)))
        .map(|(cell, header)| {
            let fill = if header {
                ColorRole::Muted
            } else {
                ColorRole::Background
            };
            linked(RichText::new(cell), on_link)
                .frame(
                    Frame::new()
                        .max_width(f64::INFINITY)
                        .alignment(super::Alignment::FILL),
                )
                .padding(Space::S2)
                .background(fill)
                .border(ColorRole::Border, 0.5)
                .into_any()
        })
        .collect();
    Grid::new(columns, cells)
        .spacing(0.0)
        .border(ColorRole::Border, 0.5)
        .corner_radius(RadiusScale::Sm)
        .into_any()
}
