use super::drag::{DragAndDrop, Dropped};
use super::host::{Inner, ViewHost};
use choscorui_controls::ShortcutModifiers;
use choscorui_core::{
    CursorShape, DragFormat, DragItem, DragOperation, GestureEvent, NodeId, Point, PointerButton,
    PointerEvent, Tree, WheelUnit,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

const DRAG_DISTANCE: f64 = 4.0;
const VELOCITY_WINDOW: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub position: Point,
    pub modifiers: ShortcutModifiers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DragPhase {
    Began,
    Changed,
    Ended,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub phase: DragPhase,
    pub start: Point,
    pub position: Point,
    pub velocity: Point,
    pub modifiers: ShortcutModifiers,
}

impl Drag {
    pub fn translation(&self) -> Point {
        offset(self.position, self.start)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub position: Point,
    pub delta: Point,
    pub unit: WheelUnit,
    pub modifiers: ShortcutModifiers,
}

#[derive(Clone)]
pub(crate) enum Gesture {
    Hover(Rc<dyn Fn(bool)>),
    PointerMove(Rc<dyn Fn(Option<Point>)>),
    Cursor(Rc<RefCell<CursorShape>>, NodeId),
    Tap(u32, Rc<dyn Fn(Tap)>),
    LongPress(Duration, Rc<dyn Fn(Point)>),
    Drag(Rc<dyn Fn(Drag)>),
    Magnify(Rc<dyn Fn(f64, Point)>),
    Rotate(Rc<dyn Fn(f64, Point)>),
    Wheel(Rc<dyn Fn(Wheel) -> bool>),
    Source(Rc<dyn Fn() -> Vec<DragItem>>),
    SourceEnded(Rc<dyn Fn(DragOperation)>),
    Drop(Vec<DragFormat>, Rc<dyn Fn(Dropped)>),
    DropHover(Rc<dyn Fn(bool)>),
}

#[derive(Clone)]
pub(super) struct Entry {
    pub(super) node: NodeId,
    pub(super) enabled: Rc<Cell<bool>>,
    pub(super) hovered: Rc<Cell<bool>>,
    pub(super) gesture: Gesture,
}

struct Press {
    entries: Vec<(Entry, Point)>,
    start: Point,
    clicks: u32,
    long: Option<(f64, usize)>,
    dragging: Option<usize>,
    samples: VecDeque<(f64, Point)>,
    modifiers: ShortcutModifiers,
}

#[derive(Default)]
pub(crate) struct Gestures {
    pub(super) entries: Vec<Entry>,
    pub(super) drag: DragAndDrop,
    press: Option<Press>,
    over: Option<NodeId>,
}

pub(super) fn offset(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn depth(tree: &Tree, node: NodeId) -> usize {
    std::iter::successors(Some(node), |node| tree.parent(*node)).count()
}

impl Press {
    fn velocity(&self) -> Point {
        let (Some((from, a)), Some((to, b))) = (self.samples.front(), self.samples.back()) else {
            return Point::new(0.0, 0.0);
        };
        let seconds = to - from;
        if seconds <= 0.0 {
            return Point::new(0.0, 0.0);
        }
        Point::new((b.x - a.x) / seconds, (b.y - a.y) / seconds)
    }

    fn sample(&mut self, time: f64, position: Point) {
        self.samples.push_back((time, position));
        while self.samples.len() > 2
            && self
                .samples
                .front()
                .is_some_and(|(at, _)| time - at > VELOCITY_WINDOW)
        {
            self.samples.pop_front();
        }
    }

    fn drag(&self, phase: DragPhase, position: Point) {
        let Some((entry, origin)) = self.dragging.and_then(|index| self.entries.get(index)) else {
            return;
        };
        if let Gesture::Drag(action) = &entry.gesture {
            action(Drag {
                phase,
                start: offset(self.start, *origin),
                position: offset(position, *origin),
                velocity: self.velocity(),
                modifiers: self.modifiers,
            });
        }
    }

    fn tap(&self, tree: &Tree, position: Point) {
        let mut best: Option<(NodeId, u32)> = None;
        let mut chosen = None;
        for (entry, origin) in &self.entries {
            let Gesture::Tap(count, action) = &entry.gesture else {
                continue;
            };
            let inside = tree
                .bounds(entry.node)
                .is_some_and(|bounds| bounds.contains(tree.local_point(entry.node, position)));
            let better = best.is_none_or(|(node, most)| node == entry.node && *count > most);
            if inside && better && self.clicks.is_multiple_of(*count) {
                best = Some((entry.node, *count));
                chosen = Some((
                    action,
                    offset(tree.local_point(entry.node, position), *origin),
                ));
            }
        }
        if let Some((action, position)) = chosen {
            action(Tap {
                position,
                modifiers: self.modifiers,
            });
        }
    }
}

impl Gestures {
    pub(crate) fn add(&mut self, node: NodeId, enabled: Rc<Cell<bool>>, gesture: Gesture) {
        self.entries.push(Entry {
            node,
            enabled,
            hovered: Rc::default(),
            gesture,
        });
    }

    pub(crate) fn prune(&mut self, tree: &Tree) {
        self.entries.retain(|entry| tree.contains(entry.node));
        self.over = self.over.filter(|node| tree.contains(*node));
        let alive = |press: &Press| {
            press.dragging.is_none_or(|index| {
                press
                    .entries
                    .get(index)
                    .is_some_and(|(entry, _)| tree.contains(entry.node))
            })
        };
        if !self.press.as_ref().is_none_or(alive) {
            self.press = None;
        }
    }

    pub(crate) fn deadline(&self) -> Option<f64> {
        self.press.as_ref()?.long.map(|(at, _)| at)
    }

    fn over(
        &self,
        tree: &Tree,
        target: NodeId,
        wanted: fn(&Gesture) -> bool,
    ) -> Vec<(Entry, Point)> {
        let mut found: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                entry.enabled.get() && wanted(&entry.gesture) && tree.is_within(target, entry.node)
            })
            .filter_map(|entry| Some((entry.clone(), tree.bounds(entry.node)?.origin)))
            .collect();
        found.sort_by_key(|(entry, _)| std::cmp::Reverse(depth(tree, entry.node)));
        found
    }
}

impl Inner {
    pub(super) fn gestures_at(
        &self,
        position: Point,
        wanted: fn(&Gesture) -> bool,
    ) -> Vec<(Entry, Point)> {
        if self.gestures.entries.is_empty() {
            return Vec::new();
        }
        self.controls
            .pointer_target(&self.tree, position)
            .map(|target| self.gestures.over(&self.tree, target, wanted))
            .unwrap_or_default()
    }
}

impl ViewHost {
    pub(crate) fn wheel_gesture(&self, event: PointerEvent, modifiers: ShortcutModifiers) -> bool {
        let PointerEvent::Wheel {
            position,
            delta,
            unit,
        } = event
        else {
            return false;
        };
        self.inner
            .gestures_at(position, |gesture| matches!(gesture, Gesture::Wheel(_)))
            .into_iter()
            .any(|(entry, origin)| match &entry.gesture {
                Gesture::Wheel(action) => action(Wheel {
                    position: offset(position, origin),
                    delta,
                    unit,
                    modifiers,
                }),
                _ => false,
            })
    }

    pub(crate) fn pointer_gestures(
        &mut self,
        event: PointerEvent,
        modifiers: ShortcutModifiers,
        clicks: u32,
        consumed: bool,
    ) {
        if self.inner.gestures.entries.is_empty() {
            return;
        }
        let position = event.position();
        self.hover_gestures(position);
        match event {
            PointerEvent::Down {
                button: PointerButton::Primary,
                ..
            } if !consumed => self.press_gestures(position, modifiers, clicks),
            PointerEvent::Down { .. } => self.cancel_gestures(),
            PointerEvent::Move { .. } => self.move_gestures(position, modifiers),
            PointerEvent::Up {
                button: PointerButton::Primary,
                ..
            } => self.release_gestures(position, modifiers),
            _ => {}
        }
    }

    fn hover_gestures(&mut self, position: Point) {
        let inner = &mut self.inner;
        let target = inner.controls.pointer_target(&inner.tree, position);
        inner.gestures.over = target;
        let entries: Vec<Entry> = inner
            .gestures
            .entries
            .iter()
            .filter(|entry| matches!(entry.gesture, Gesture::Hover(_) | Gesture::PointerMove(_)))
            .cloned()
            .collect();
        for entry in entries {
            let over = target.is_some_and(|target| inner.tree.is_within(target, entry.node));
            let changed = entry.hovered.replace(over) != over;
            match &entry.gesture {
                Gesture::Hover(action) if changed => action(over),
                Gesture::PointerMove(action) if over => {
                    let bounds = inner.tree.bounds(entry.node).unwrap_or_default();
                    let local = inner.tree.local_point(entry.node, position);
                    action(Some(offset(local, bounds.origin)));
                }
                Gesture::PointerMove(action) if changed => action(None),
                _ => {}
            }
        }
    }

    fn press_gestures(&mut self, start: Point, modifiers: ShortcutModifiers, clicks: u32) {
        let entries = self.inner.gestures_at(start, |gesture| {
            matches!(
                gesture,
                Gesture::Tap(..) | Gesture::LongPress(..) | Gesture::Drag(_) | Gesture::Source(_)
            )
        });
        if entries.is_empty() {
            return;
        }
        let time = self.inner.time;
        let long = entries
            .iter()
            .enumerate()
            .find_map(|(index, (entry, _))| match entry.gesture {
                Gesture::LongPress(after, _) => Some((time + after.as_secs_f64(), index)),
                _ => None,
            });
        self.inner.gestures.press = Some(Press {
            entries,
            start,
            clicks: clicks.max(1),
            long,
            dragging: None,
            samples: VecDeque::from([(time, start)]),
            modifiers,
        });
    }

    fn move_gestures(&mut self, position: Point, modifiers: ShortcutModifiers) {
        let time = self.inner.time;
        let Some(mut press) = self.inner.gestures.press.take() else {
            return;
        };
        press.modifiers = modifiers;
        press.sample(time, position);
        let moved = offset(position, press.start);
        if press.dragging.is_some() {
            press.drag(DragPhase::Changed, position);
        } else if moved.x.hypot(moved.y) >= DRAG_DISTANCE {
            press.long = None;
            press.dragging = press.entries.iter().position(|(entry, _)| {
                matches!(entry.gesture, Gesture::Drag(_) | Gesture::Source(_))
            });
            let Some((entry, _)) = press.dragging.and_then(|index| press.entries.get(index)) else {
                return;
            };
            if let Gesture::Source(items) = &entry.gesture {
                let (node, items) = (entry.node, items.clone());
                self.start_drag(node, press.start, items());
                return;
            }
            let _ = self.inner.tree.set_pointer_capture(Some(entry.node));
            press.drag(DragPhase::Began, position);
        }
        self.inner.gestures.press = Some(press);
    }

    fn release_gestures(&mut self, position: Point, modifiers: ShortcutModifiers) {
        let Some(mut press) = self.inner.gestures.press.take() else {
            return;
        };
        press.modifiers = modifiers;
        if press.dragging.is_some() {
            press.sample(self.inner.time, position);
            self.release_drag_capture();
            press.drag(DragPhase::Ended, position);
        } else {
            press.tap(&self.inner.tree, position);
        }
    }

    fn release_drag_capture(&mut self) {
        let _ = self.inner.tree.set_pointer_capture(None);
    }

    pub(crate) fn cancel_gestures(&mut self) {
        let Some(press) = self.inner.gestures.press.take() else {
            return;
        };
        if press.dragging.is_some() {
            self.release_drag_capture();
            let last = press.samples.back().map_or(press.start, |(_, at)| *at);
            press.drag(DragPhase::Cancelled, last);
        }
    }

    pub(crate) fn advance_gestures(&mut self, time: f64) -> bool {
        let gestures = &mut self.inner.gestures;
        let Some((press, index)) = gestures.press.as_ref().and_then(|press| {
            let (at, index) = press.long?;
            (at <= time).then_some((press, index))
        }) else {
            return false;
        };
        let held = press.entries.get(index).cloned();
        let start = press.start;
        gestures.press = None;
        if let Some((entry, origin)) = held
            && let Gesture::LongPress(_, action) = &entry.gesture
        {
            action(offset(start, origin));
        }
        true
    }

    pub(crate) fn touch_gesture(&self, event: GestureEvent) -> bool {
        let (position, amount) = match event {
            GestureEvent::Magnify { position, scale } => (position, scale),
            GestureEvent::Rotate { position, radians } => (position, radians),
            _ => return false,
        };
        let wanted: fn(&Gesture) -> bool = match event {
            GestureEvent::Magnify { .. } => |gesture| matches!(gesture, Gesture::Magnify(_)),
            _ => |gesture| matches!(gesture, Gesture::Rotate(_)),
        };
        let first = self.inner.gestures_at(position, wanted).into_iter().next();
        let Some((entry, origin)) = first else {
            return false;
        };
        if let Gesture::Magnify(action) | Gesture::Rotate(action) = &entry.gesture {
            action(amount, offset(position, origin));
        }
        true
    }

    pub(crate) fn gesture_cursor(&self) -> Option<CursorShape> {
        let inner = &self.inner;
        let target = inner.gestures.over?;
        let found = inner.gestures.over(&inner.tree, target, |gesture| {
            matches!(gesture, Gesture::Cursor(..))
        });
        let (entry, _) = found.into_iter().next()?;
        let plain = inner.controls.cursor() == choscorui_controls::Cursor::Auto;
        match &entry.gesture {
            Gesture::Cursor(shape, content) if plain || *content == target => {
                Some(shape.borrow().clone())
            }
            _ => None,
        }
    }
}
