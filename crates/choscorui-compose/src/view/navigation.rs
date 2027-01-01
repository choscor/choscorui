use super::host::{Cx, Inner};
use super::layout::{Alignment, HorizontalAlignment, VerticalAlignment};
use super::modifier::{Frame, ViewExt};
use super::state::{Binding, IntoLive, Live};
use super::text::{Text, TextContent};
use super::transition::Transition;
use super::widgets::Button;
use super::{AnyView, Divider, Empty, ForEach, HStack, Spacer, VStack, View, ZStack};
use crate::reactive::Runtime;
use choscorui_controls::{ButtonVariant, ShortcutModifiers};
use choscorui_core::{
    Dirty, Icon, Key, LayoutDirection, LayoutKind, LayoutStyle, NodeId, Point, Space, TextPreset,
};
use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::Rc;

const SHIFT: f64 = 24.0;

pub struct Navigator<R> {
    path: Binding<Vec<R>>,
}

impl<R> Clone for Navigator<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for Navigator<R> {}

impl<R: Clone + PartialEq + 'static> Navigator<R> {
    pub fn path(&self) -> Vec<R> {
        self.path.try_get().unwrap_or_default()
    }

    fn change(&self, change: impl FnOnce(&mut Vec<R>)) {
        let mut path = Runtime::untracked(|| self.path());
        change(&mut path);
        self.path.set(path);
    }

    pub fn push(&self, route: R) {
        self.change(|path| path.push(route));
    }

    pub fn pop(&self) {
        self.change(|path| drop(path.pop()));
    }

    pub fn pop_to_root(&self) {
        self.change(Vec::clear);
    }
}

pub struct Screen {
    title: Live<TextContent>,
    content: AnyView,
    actions: AnyView,
    bar: bool,
}

impl Screen {
    pub fn new<M>(title: impl IntoLive<TextContent, M>, content: impl View) -> Self {
        Self {
            title: title.into_live(),
            content: content.into_any(),
            actions: Empty.into_any(),
            bar: true,
        }
    }

    #[must_use]
    pub fn actions(mut self, actions: impl View) -> Self {
        self.actions = actions.into_any();
        self
    }

    #[must_use]
    pub fn bar(mut self, shown: bool) -> Self {
        self.bar = shown;
        self
    }
}

#[derive(Default)]
struct Layers {
    nodes: RefCell<Vec<NodeId>>,
    titles: RefCell<Vec<Live<TextContent>>>,
    returns: RefCell<Vec<Option<NodeId>>>,
    inside: Cell<Option<NodeId>>,
}

impl Layers {
    fn title_below(&self, at: usize) -> Option<Live<TextContent>> {
        self.titles.borrow().get(at.checked_sub(1)?).cloned()
    }

    fn remember(&self, inner: &Inner, root: NodeId) {
        let focus = inner.tree.focus();
        self.inside
            .set(focus.filter(|focus| inner.tree.is_within(*focus, root)));
    }

    fn settle(&self, inner: &mut Inner, depth: usize) {
        for (at, node) in self.nodes.borrow().iter().enumerate() {
            let _ = inner.tree.set_visible(*node, at == depth);
            inner.data(*node).access.hidden = at != depth;
            inner.touch(*node, Dirty::PAINT.with(Dirty::SEMANTICS));
        }
        let had_focus = self.inside.take();
        let mut returns = self.returns.borrow_mut();
        if depth > returns.len() {
            returns.resize(depth, None);
            returns[depth - 1] = had_focus;
            if had_focus.is_some()
                && let Some(layer) = self.nodes.borrow().get(depth)
            {
                let first = inner.tree.focus_next_within(*layer, false);
                inner.controls.move_focus(&mut inner.tree, None);
                inner.controls.move_focus(&mut inner.tree, first);
            }
        } else if depth < returns.len() {
            let back = returns[depth];
            returns.truncate(depth);
            if let Some(node) = back.filter(|node| inner.tree.visible(*node) == Some(true)) {
                inner.controls.move_focus(&mut inner.tree, Some(node));
            }
        }
    }
}

struct Layer {
    at: usize,
    layers: Rc<Layers>,
    screen: Screen,
    back: Rc<dyn Fn()>,
}

fn bar(
    hint: String,
    at: usize,
    layers: &Layers,
    back: Rc<dyn Fn()>,
    screen: (Live<TextContent>, AnyView),
) -> AnyView {
    let (title, actions) = screen;
    let back = match layers.title_below(at) {
        Some(title) => Button::new(title, move || back())
            .icon(Icon::ChevronLeft)
            .variant(ButtonVariant::Ghost)
            .accessibility_hint(hint)
            .into_any(),
        None => Empty.into_any(),
    };
    HStack::new((
        back,
        Text::new(title).text_style(TextPreset::Large),
        Spacer::new(),
        actions,
    ))
    .alignment(VerticalAlignment::Center)
    .spacing(Space::S2)
    .padding(Space::S2)
    .into_any()
}

impl View for Layer {
    fn mount(self, cx: &mut Cx) {
        let Self {
            at,
            layers,
            screen,
            back,
        } = self;
        let node = cx.node(LayoutStyle {
            kind: LayoutKind::Overlay,
            ..LayoutStyle::default()
        });
        cx.inner.data(node).child_align = Some(Alignment::FILL.items());
        {
            let mut nodes = layers.nodes.borrow_mut();
            nodes.truncate(at);
            nodes.push(node);
            let mut titles = layers.titles.borrow_mut();
            titles.truncate(at);
            titles.push(screen.title.clone());
        }
        let hint = cx.env().text("choscorui.navigation.back", &[]);
        let bar = if screen.bar {
            let bar = bar(hint, at, &layers, back, (screen.title, screen.actions));
            (bar, Divider).into_any()
        } else {
            Empty.into_any()
        };
        let fill = Frame::new()
            .max_width(f64::INFINITY)
            .max_height(f64::INFINITY)
            .alignment(Alignment::TOP_LEADING);
        let env = cx.env.clone();
        cx.within(node, env).mount(
            VStack::new((bar, screen.content.frame(fill)))
                .alignment(HorizontalAlignment::Fill)
                .spacing(0.0),
        );
    }
}

pub struct NavigationStack<R> {
    path: Binding<Vec<R>>,
    root: Screen,
    screen: Rc<dyn Fn(&R) -> Screen>,
}

impl<R> NavigationStack<R>
where
    R: Clone + Eq + Hash + std::fmt::Debug + 'static,
{
    pub fn new(
        path: Binding<Vec<R>>,
        root: Screen,
        screen: impl Fn(&R) -> Screen + 'static,
    ) -> Self {
        Self {
            path,
            root,
            screen: Rc::new(screen),
        }
    }
}

struct Settle<F>(F);

impl<F: Fn(&mut Inner) + 'static> View for Settle<F> {
    fn mount(self, cx: &mut Cx) {
        cx.react(self.0);
    }
}

impl<R> View for NavigationStack<R>
where
    R: Clone + Eq + Hash + std::fmt::Debug + 'static,
{
    fn mount(self, cx: &mut Cx) {
        let Self { path, root, screen } = self;
        let navigator = Navigator { path };
        let layers = Rc::new(Layers::default());
        let back: Rc<dyn Fn()> = Rc::new(move || navigator.pop());
        let base = Layer {
            at: 0,
            layers: layers.clone(),
            screen: root,
            back: back.clone(),
        };
        let parent = cx.parent;
        let shift = match cx.env().direction() {
            LayoutDirection::Ltr => Point::new(SHIFT, 0.0),
            LayoutDirection::Rtl => Point::new(-SHIFT, 0.0),
        };
        let (before, after, above) = (layers.clone(), layers.clone(), layers);
        let pushed = ForEach::new(
            move || navigator.path().into_iter().enumerate().collect::<Vec<_>>(),
            |entry: &(usize, R)| entry.clone(),
            move |(at, route): &(usize, R)| {
                Layer {
                    at: at + 1,
                    layers: above.clone(),
                    screen: screen(route),
                    back: back.clone(),
                }
                .transition(Transition::offset(shift).and(Transition::fade()))
            },
        );
        let command = ShortcutModifiers {
            command: true,
            ..ShortcutModifiers::default()
        };
        ZStack::new((
            Settle(move |inner: &mut Inner| {
                navigator.path();
                before.remember(inner, parent);
            }),
            base,
            pushed,
            Settle(move |inner: &mut Inner| after.settle(inner, navigator.path().len())),
        ))
        .alignment(Alignment::FILL)
        .clip_shape()
        .environment(move |env| env.set_value(navigator))
        .keyboard_shortcut(Key::Character('['), command, move || navigator.pop())
        .mount(cx);
    }
}
