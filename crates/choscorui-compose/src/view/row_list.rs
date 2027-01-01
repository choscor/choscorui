use super::env::Fill;
use super::host::{Cx, Flex, ViewError};
use super::layout::HorizontalAlignment;
use super::lazy::LazyVStack;
use super::row_list_controls::{Act, ListControl, RowAct, RowControl, RowFlags};
use super::scroll::{ScrollPosition, ScrollTarget, ScrollView};
use super::state::{Binding, IntoLive, Live, State};
use super::{AnyView, ForEach, View};
use choscorui_controls::ShortcutModifiers;
use choscorui_core::{
    Axis, ColorRole, Dirty, Insets, ItemAlign, Key, LayoutKind, LayoutStyle, MainAlign, Space,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

pub fn move_rows<T>(items: &mut Vec<T>, rows: &[usize], to: usize) {
    let rows: HashSet<usize> = rows.iter().copied().collect();
    let at = (0..to.min(items.len()))
        .filter(|index| !rows.contains(index))
        .count();
    let (mut moved, mut kept) = (Vec::new(), Vec::new());
    for (index, item) in std::mem::take(items).into_iter().enumerate() {
        if rows.contains(&index) {
            moved.push(item);
        } else {
            kept.push(item);
        }
    }
    kept.splice(at..at, moved);
    *items = kept;
}

struct Shared<T>(Rc<Vec<T>>);

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

enum Choice<K> {
    None,
    One(Binding<Option<K>>),
    Many(Binding<Vec<K>>),
}

impl<K: Clone + PartialEq + 'static> Choice<K> {
    fn read(&self) -> Vec<K> {
        match self {
            Self::None => Vec::new(),
            Self::One(one) => one.try_get().ok().flatten().into_iter().collect(),
            Self::Many(many) => many.try_get().unwrap_or_default(),
        }
    }

    fn write(&self, mut keys: Vec<K>) {
        match self {
            Self::None => {}
            Self::One(one) => one.set(keys.pop()),
            Self::Many(many) => many.set(keys),
        }
    }
}

type KeyOf<T, K> = Rc<dyn Fn(&T) -> K>;

type OnKey<K> = Rc<dyn Fn(&K)>;
type OnMove = Rc<dyn Fn(&[usize], usize)>;

struct Actions<K> {
    activate: Option<OnKey<K>>,
    delete: Option<Rc<dyn Fn(Vec<K>)>>,
    reorder: Option<OnMove>,
}

pub struct RowList<T, K> {
    items: Live<Vec<T>>,
    key: KeyOf<T, K>,
    row: Rc<dyn Fn(&T) -> AnyView>,
    extent: f64,
    choice: Choice<K>,
    actions: Actions<K>,
    position: Option<ScrollPosition>,
    near_end: Option<(f64, Rc<dyn Fn()>)>,
}

impl<T, K> RowList<T, K>
where
    T: Clone + PartialEq + 'static,
    K: Clone + Eq + Hash + std::fmt::Debug + 'static,
{
    pub fn new<M, V: View>(
        items: impl IntoLive<Vec<T>, M>,
        key: impl Fn(&T) -> K + 'static,
        extent: f64,
        row: impl Fn(&T) -> V + 'static,
    ) -> Self {
        Self {
            items: items.into_live(),
            key: Rc::new(key),
            row: Rc::new(move |item| row(item).into_any()),
            extent,
            choice: Choice::None,
            actions: Actions {
                activate: None,
                delete: None,
                reorder: None,
            },
            position: None,
            near_end: None,
        }
    }

    #[must_use]
    pub fn selected(mut self, selected: Binding<Option<K>>) -> Self {
        self.choice = Choice::One(selected);
        self
    }

    #[must_use]
    pub fn selection(mut self, selection: Binding<Vec<K>>) -> Self {
        self.choice = Choice::Many(selection);
        self
    }

    #[must_use]
    pub fn on_activate(mut self, action: impl Fn(&K) + 'static) -> Self {
        self.actions.activate = Some(Rc::new(action));
        self
    }

    #[must_use]
    pub fn on_delete(mut self, action: impl Fn(Vec<K>) + 'static) -> Self {
        self.actions.delete = Some(Rc::new(action));
        self
    }

    #[must_use]
    pub fn on_move(mut self, action: impl Fn(&[usize], usize) + 'static) -> Self {
        self.actions.reorder = Some(Rc::new(action));
        self
    }

    #[must_use]
    pub fn position(mut self, position: ScrollPosition) -> Self {
        self.position = Some(position);
        self
    }

    #[must_use]
    pub fn on_near_end(mut self, distance: f64, action: impl Fn() + 'static) -> Self {
        self.near_end = Some((distance, Rc::new(action)));
        self
    }
}

struct Model<K> {
    keys: State<Shared<K>>,
    choice: Choice<K>,
    actions: Actions<K>,
    cursor: State<Option<K>>,
    anchor: RefCell<Option<K>>,
    drop: State<Option<usize>>,
    position: ScrollPosition,
    extent: f64,
}

impl<K: Clone + Eq + Hash + 'static> Model<K> {
    fn keys(&self) -> Rc<Vec<K>> {
        self.keys
            .get_untracked()
            .map(|keys| keys.0)
            .unwrap_or_default()
    }

    fn index(&self, keys: &[K], key: Option<&K>) -> Option<usize> {
        keys.iter().position(|each| Some(each) == key)
    }

    fn cursor(&self, keys: &[K]) -> Option<usize> {
        let cursor = self.cursor.get_untracked().ok().flatten();
        self.index(keys, cursor.as_ref()).or_else(|| {
            let chosen = self.choice.read();
            self.index(keys, chosen.last())
        })
    }

    fn step_to(&self, keys: &[K], index: usize) {
        self.cursor.set(keys.get(index).cloned());
        self.position.scroll_to(ScrollTarget::item(index));
    }

    fn choose(&self, keys: &[K], index: usize) {
        *self.anchor.borrow_mut() = keys.get(index).cloned();
        self.choice.write(keys[index..=index].to_vec());
    }

    fn extend(&self, keys: &[K], index: usize) {
        let from = self
            .index(keys, self.anchor.borrow().as_ref())
            .or_else(|| self.cursor(keys))
            .unwrap_or(index);
        *self.anchor.borrow_mut() = keys.get(from).cloned();
        let span = from.min(index)..=from.max(index);
        self.choice.write(keys[span].to_vec());
    }

    fn toggle(&self, keys: &[K], index: usize) {
        let mut chosen = self.choice.read();
        match self.index(&chosen, keys.get(index)) {
            Some(at) => {
                chosen.remove(at);
            }
            None => chosen.extend(keys.get(index).cloned()),
        }
        *self.anchor.borrow_mut() = keys.get(index).cloned();
        self.choice.write(chosen);
    }

    fn press(&self, keys: &[K], index: usize, modifiers: ShortcutModifiers) {
        let many = matches!(self.choice, Choice::Many(_));
        if many && modifiers.shift {
            self.extend(keys, index);
        } else if modifiers.command {
            self.toggle(keys, index);
        } else if !self.choice.read().contains(&keys[index]) {
            self.choose(keys, index);
        }
        self.step_to(keys, index);
    }

    fn moving(&self, keys: &[K]) -> Vec<usize> {
        let chosen: HashSet<K> = self.choice.read().into_iter().collect();
        let cursor = self.cursor(keys);
        if cursor.is_none_or(|index| chosen.contains(&keys[index])) {
            (0..keys.len())
                .filter(|index| chosen.contains(&keys[*index]))
                .collect()
        } else {
            cursor.into_iter().collect()
        }
    }

    fn shift(&self, keys: &[K], down: bool) -> bool {
        let (Some(reorder), rows) = (&self.actions.reorder, self.moving(keys)) else {
            return false;
        };
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return false;
        };
        let to = if down {
            (last + 2 <= keys.len()).then_some(last + 2)
        } else {
            first.checked_sub(1)
        };
        if let Some(to) = to {
            reorder(&rows, to);
            let next = if down { last + 1 } else { to };
            self.position.scroll_to(ScrollTarget::item(next));
        }
        true
    }

    fn key(&self, key: Key, modifiers: ShortcutModifiers) -> bool {
        let keys = self.keys();
        let Some(last) = keys.len().checked_sub(1) else {
            return false;
        };
        let (plain, command) = (!modifiers.command && !modifiers.control, modifiers.command);
        let many = matches!(self.choice, Choice::Many(_));
        if modifiers.option && matches!(key, Key::ArrowUp | Key::ArrowDown) {
            return self.shift(&keys, key == Key::ArrowDown);
        }
        let cursor = self.cursor(&keys);
        let viewport = self.position.viewport();
        let page = ((viewport / self.extent) as usize).saturating_sub(1).max(1);
        let target = match key {
            Key::ArrowDown if plain => cursor.map_or(0, |index| (index + 1).min(last)),
            Key::ArrowUp if plain => cursor.map_or(last, |index| index.saturating_sub(1)),
            Key::PageDown => cursor.map_or(0, |index| (index + page).min(last)),
            Key::PageUp => cursor.map_or(0, |index| index.saturating_sub(page)),
            Key::Home => 0,
            Key::End => last,
            Key::ArrowDown if command => last,
            Key::ArrowUp if command => 0,
            Key::Character('a' | 'A') if command && many => {
                self.choice.write(keys.to_vec());
                return true;
            }
            Key::Space if plain => {
                if let Some(index) = cursor {
                    self.toggle(&keys, index);
                }
                return cursor.is_some();
            }
            Key::Enter if plain => return cursor.is_some_and(|index| self.activate(&keys, index)),
            Key::Delete | Key::Backspace => return self.delete(),
            _ => return false,
        };
        if many && modifiers.shift {
            self.extend(&keys, target);
        } else {
            self.choose(&keys, target);
        }
        self.step_to(&keys, target);
        true
    }

    fn activate(&self, keys: &[K], index: usize) -> bool {
        let (Some(activate), Some(key)) = (&self.actions.activate, keys.get(index)) else {
            return false;
        };
        activate(key);
        true
    }

    fn delete(&self) -> bool {
        let (Some(delete), chosen) = (&self.actions.delete, self.choice.read()) else {
            return false;
        };
        if !chosen.is_empty() {
            delete(chosen);
        }
        true
    }

    fn slot(&self, y: f64, count: usize) -> usize {
        let along = (y + self.position.offset()) / self.extent;
        (along.round().max(0.0) as usize).min(count)
    }

    fn drag(&self, y: f64, count: usize) {
        self.drop.set(Some(self.slot(y, count)));
        let edge = self.slot(y, count.saturating_sub(1));
        if y < 0.0 {
            self.position
                .scroll_to(ScrollTarget::item(edge.saturating_sub(1)));
        } else if y > self.position.viewport() {
            self.position.scroll_to(ScrollTarget::item(edge));
        }
    }

    fn act(&self, act: RowAct) -> bool {
        let keys = self.keys();
        match act {
            RowAct::Press { index, modifiers } if index < keys.len() => {
                self.press(&keys, index, modifiers);
            }
            RowAct::Click { index } if index < keys.len() => self.choose(&keys, index),
            RowAct::Activate { index } => return self.activate(&keys, index),
            RowAct::Key { key, modifiers } => return self.key(key, modifiers),
            RowAct::Drag { y } => self.drag(y, keys.len()),
            RowAct::Drop { y } => {
                self.drop.set(None);
                let (rows, to) = (self.moving(&keys), self.slot(y, keys.len()));
                if let Some(reorder) = &self.actions.reorder
                    && changes(&rows, to)
                {
                    reorder(&rows, to);
                }
            }
            RowAct::Cancel => self.drop.set(None),
            _ => return false,
        }
        true
    }
}

fn changes(rows: &[usize], to: usize) -> bool {
    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return false;
    };
    let solid = last - first + 1 == rows.len();
    let inside: Range<usize> = *first..last + 2;
    !(solid && inside.contains(&to))
}

impl<T, K> View for RowList<T, K>
where
    T: Clone + PartialEq + 'static,
    K: Clone + Eq + Hash + std::fmt::Debug + 'static,
{
    fn mount(self, cx: &mut Cx) {
        if !(self.extent.is_finite() && self.extent > 0.0) {
            let error = choscorui_core::EngineError::InvalidStyle;
            cx.inner.report(ViewError::Layout(error));
            return;
        }
        let items: State<Shared<T>> = cx.state(Shared::default());
        let keys: State<Shared<K>> = cx.state(Shared::default());
        let (source, key_of) = (self.items, self.key.clone());
        cx.react(move |_| {
            let next = source.get();
            keys.set(Shared(Rc::new(
                next.iter().map(|item| key_of(item)).collect(),
            )));
            items.set(Shared(Rc::new(next)));
        });
        let position = self.position.unwrap_or_else(|| cx.scroll_position());
        let movable = self.actions.reorder.is_some();
        let model = Rc::new(Model {
            keys,
            choice: self.choice,
            actions: self.actions,
            cursor: cx.state(None),
            anchor: RefCell::default(),
            drop: cx.state(None),
            position,
            extent: self.extent,
        });
        let focused = cx.state(false);
        let doing = model.clone();
        let act: Act = Rc::new(move |act| doing.act(act));
        let place = model.clone();
        let row_at = Rc::new(move |y: f64| {
            let index = ((y + place.position.offset()) / place.extent).floor();
            (index >= 0.0 && index < place.keys().len() as f64).then_some(index as usize)
        });
        let node = cx.control(Box::new(ListControl::new(act.clone(), row_at, movable)));
        let chosen: State<Shared<K>> = cx.state(Shared::default());
        let choice = model.clone();
        cx.react(move |_| chosen.set(Shared(Rc::new(choice.choice.read()))));
        let style = LayoutStyle {
            kind: LayoutKind::Overlay,
            shrink: true,
            ..LayoutStyle::default()
        };
        cx.inner.set_style(node, style);
        cx.inner.data(node).child_align = Some((ItemAlign::Stretch, ItemAlign::Stretch));
        cx.inner.data(node).focus_binding = Some(focused.binding());
        cx.inner.make_flexible(node, Flex::BOTH);
        let (row, key, extent) = (self.row, self.key, self.extent);
        let stack = LazyVStack::new(
            move || items.get().0.len(),
            extent,
            move |index| Row {
                index,
                items,
                keys,
                chosen,
                focused,
                model: model.clone(),
                act: act.clone(),
                key: key.clone(),
                row: row.clone(),
            },
        )
        .spacing(0.0)
        .alignment(HorizontalAlignment::Fill);
        let mut scroll = ScrollView::new(stack).position(position);
        if let Some((distance, action)) = self.near_end {
            scroll = scroll.on_near_end(distance, move || action());
        }
        let env = cx.env.clone();
        cx.within(node, env).mount(scroll);
    }
}

struct Row<T, K> {
    index: usize,
    items: State<Shared<T>>,
    keys: State<Shared<K>>,
    chosen: State<Shared<K>>,
    focused: State<bool>,
    model: Rc<Model<K>>,
    act: Act,
    key: KeyOf<T, K>,
    row: Rc<dyn Fn(&T) -> AnyView>,
}

impl<T, K> View for Row<T, K>
where
    T: Clone + PartialEq + 'static,
    K: Clone + Eq + Hash + std::fmt::Debug + 'static,
{
    fn mount(self, cx: &mut Cx) {
        let index = self.index;
        let flags: Rc<RowFlags> = Rc::default();
        let node = cx.control(Box::new(RowControl {
            index,
            act: self.act,
            flags: flags.clone(),
        }));
        cx.inner.data(node).access.named_by_text = true;
        let gap = cx.inner.themes.application().gap(Space::S2);
        let style = LayoutStyle {
            kind: LayoutKind::Stack {
                axis: Axis::Horizontal,
                spacing: gap,
                main_align: MainAlign::Start,
                cross_align: ItemAlign::Center,
            },
            grow: 1.0,
            padding: Insets {
                left: gap,
                right: gap,
                ..Insets::default()
            },
            ..LayoutStyle::default()
        };
        cx.inner.set_style(node, style);
        let selected = cx.state(false);
        let (keys, chosen, focused, model) = (self.keys, self.chosen, self.focused, self.model);
        cx.react(move |inner| {
            let keys = keys.get().0;
            let key = keys.get(index);
            let on = key.is_some_and(|key| chosen.get().0.contains(key));
            let drop = model.drop.get();
            selected.set(on && focused.get());
            flags.selected.set(on);
            flags.active.set(focused.get());
            flags
                .current
                .set(key.is_some() && model.cursor.get().as_ref() == key && !on);
            flags.above.set(drop == Some(index));
            flags
                .below
                .set(drop == Some(index + 1) && index + 1 == keys.len());
            inner.touch(node, Dirty::PAINT.with(Dirty::SEMANTICS));
        });
        let mut env = cx.env.clone();
        let outer = env.text.foreground.clone();
        env.text.foreground = Some(Live::Computed(Rc::new(move || {
            if selected.get() {
                Fill::Role(ColorRole::AccentForeground)
            } else {
                outer
                    .as_ref()
                    .map_or(Fill::Role(ColorRole::Foreground), Live::get)
            }
        })));
        let items = self.items;
        let (key, row) = (self.key, self.row);
        cx.within(node, env).mount(ForEach::new(
            move || {
                items
                    .get()
                    .0
                    .get(index)
                    .cloned()
                    .into_iter()
                    .collect::<Vec<T>>()
            },
            move |item: &T| key(item),
            move |item: &T| row(item),
        ));
    }
}
