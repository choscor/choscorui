use super::dynamic::Dynamic;
use super::host::{Cx, Inner};
use super::layout::{HStack, VerticalAlignment};
use super::state::{Binding, State};
use super::text::Text;
use super::widgets::{Button, Input};
use super::{AnyView, Empty, View, ViewExt};
use crate::t;
use choscorui_controls::{ButtonVariant, ControlSize, ShortcutModifiers, TextMarks};
use choscorui_core::{Dirty, Icon, Key, NodeId, Rect, Space, TextPreset};
use std::cell::RefCell;
use std::rc::Rc;

const FIELD: f64 = 200.0;

pub(crate) type MarkPlace = Rc<dyn Fn() -> Option<Rect>>;

#[derive(Clone)]
pub(super) struct Searched {
    pub(super) node: NodeId,
    pub(super) text: Rc<dyn Fn() -> String>,
    pub(super) mark: Rc<dyn Fn(TextMarks)>,
    pub(super) place: MarkPlace,
}

#[derive(Default)]
struct Index {
    texts: RefCell<Vec<Searched>>,
    last: RefCell<(String, usize)>,
}

#[derive(Clone)]
pub struct TextFind {
    open: State<bool>,
    focused: State<bool>,
    query: State<String>,
    current: State<usize>,
    total: State<usize>,
    revision: State<u64>,
    index: Rc<Index>,
}

impl TextFind {
    pub fn query(&self) -> Binding<String> {
        let (query, current) = (self.query, self.current);
        Binding::new(
            move || query.get(),
            move |text| {
                current.set(0);
                query.set(text);
            },
        )
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn open(&self) {
        self.open.set(true);
        self.focused.set(true);
    }

    pub fn close(&self) {
        self.open.set(false);
    }

    pub fn total(&self) -> usize {
        self.total.get()
    }

    pub fn current(&self) -> Option<usize> {
        let (total, current) = (self.total.get(), self.current.get());
        (total > 0).then(|| current.min(total - 1))
    }

    pub fn next(&self) {
        self.step(true);
    }

    pub fn previous(&self) {
        self.step(false);
    }

    fn step(&self, forward: bool) {
        let total = self.total.get_untracked().unwrap_or(0);
        if total > 0 {
            self.current.update(|current| {
                let back = total - 1;
                *current = (*current + if forward { 1 } else { back }) % total;
            });
        }
    }

    pub(super) fn text_changed(&self) {
        self.revision.update(|revision| *revision += 1);
    }

    pub(super) fn add(&self, cx: &mut Cx, searched: Searched) {
        let node = searched.node;
        self.index.texts.borrow_mut().push(searched);
        self.text_changed();
        let find = self.clone();
        let scope = cx.scope;
        cx.inner.on_dispose(
            scope,
            Box::new(move |_| {
                let mut texts = find.index.texts.borrow_mut();
                texts.retain(|text| text.node != node);
                drop(texts);
                find.text_changed();
            }),
        );
    }

    fn refresh(&self, inner: &mut Inner) {
        self.revision.get();
        let query = if self.open.get() {
            self.query.get()
        } else {
            String::new()
        };
        let current = self.current.get();
        let mut texts = self.index.texts.borrow().clone();
        texts.retain(|text| inner.tree.contains(text.node));
        if !query.is_empty() {
            texts.sort_by_cached_key(|text| path(inner, text.node));
        }
        let found: Vec<(Searched, TextMarks)> = texts
            .into_iter()
            .map(|text| {
                let marks = TextMarks::find(&(text.text)(), &query);
                (text, marks)
            })
            .collect();
        let total: usize = found.iter().map(|(_, marks)| marks.len()).sum();
        let current = current.min(total.saturating_sub(1));
        let moved = self.index.last.replace((query.clone(), current)) != (query, current);
        let mut before = 0;
        for (text, marks) in found {
            let count = marks.len();
            let active = current
                .checked_sub(before)
                .filter(|index| *index < count && total > 0);
            (text.mark)(marks.active(active));
            inner.touch(text.node, Dirty::LAYOUT);
            if active.is_some() && moved {
                inner.reveal = Some((text.node, Some(text.place.clone())));
            }
            before += count;
        }
        self.total.set(total);
    }
}

fn path(inner: &Inner, node: NodeId) -> Vec<usize> {
    let mut path = Vec::new();
    let mut at = node;
    while let Some(parent) = inner.tree.parent(at) {
        let siblings = inner.tree.children(parent).unwrap_or_default();
        path.push(siblings.iter().position(|each| *each == at).unwrap_or(0));
        at = parent;
    }
    path.reverse();
    path
}

impl Cx<'_> {
    pub fn text_find(&mut self) -> TextFind {
        let find = TextFind {
            open: self.state(false),
            focused: self.state(false),
            query: self.state(String::new()),
            current: self.state(0),
            total: self.state(0),
            revision: self.state(0),
            index: Rc::default(),
        };
        let refreshed = find.clone();
        self.react(move |inner| refreshed.refresh(inner));
        find
    }
}

pub struct FindBar {
    find: TextFind,
}

impl FindBar {
    pub fn new(find: &TextFind) -> Self {
        Self { find: find.clone() }
    }
}

impl View for FindBar {
    fn mount(self, cx: &mut Cx) {
        let find = self.find;
        Dynamic::new(move || {
            if find.is_open() {
                bar(&find)
            } else {
                Empty.into_any()
            }
        })
        .mount(cx);
    }
}

fn icon(label: &'static str, icon: Icon, action: impl Fn() + 'static) -> Button {
    Button::new(t!(label), action)
        .icon(icon)
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::IconSm)
}

fn bar(find: &TextFind) -> AnyView {
    let [next, previous, close] = [find.clone(), find.clone(), find.clone()];
    let [enter, escape, count, after, before] = std::array::from_fn(|_| find.clone());
    let chord = |shift| ShortcutModifiers {
        command: true,
        shift,
        ..ShortcutModifiers::default()
    };
    let position = move || match count.current() {
        Some(current) => {
            t!("choscorui.find.position", index = current + 1).arg("count", count.total())
        }
        None => t!("choscorui.list.no_results"),
    };
    let asked = find.query;
    HStack::new((
        Input::search(t!("choscorui.find"), find.query())
            .focused(find.focused.binding())
            .on_submit(move || enter.next())
            .on_key_press(Key::Escape, move || escape.close())
            .frame(super::Frame::new().width(FIELD)),
        Text::new(position)
            .text_style(TextPreset::Muted)
            .hidden(move || asked.get().is_empty()),
        icon("choscorui.find.previous", Icon::ChevronUp, move || {
            previous.previous()
        }),
        icon("choscorui.find.next", Icon::ChevronDown, move || {
            next.next()
        }),
        icon("choscorui.find.close", Icon::X, move || close.close()),
    ))
    .spacing(Space::S2)
    .alignment(VerticalAlignment::Center)
    .keyboard_shortcut(Key::Character('g'), chord(false), move || after.next())
    .keyboard_shortcut(Key::Character('g'), chord(true), move || before.previous())
    .into_any()
}
