use super::animate::{Driver, Transaction, rect_change};
use super::env::Env;
use super::fragment::FragmentId;
use super::host::{Cx, Inner};
use choscorui_core::{
    Animation, Components, Dirty, DisplayList, LayoutDirection, LayoutKind, NodeId, Point, Pose,
    Rect, Size, Tree,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Top,
    Bottom,
    Leading,
    Trailing,
}

impl Edge {
    fn outward(self, rtl: bool) -> Point {
        let start = if rtl { 1.0 } else { -1.0 };
        match self {
            Self::Top => Point::new(0.0, -1.0),
            Self::Bottom => Point::new(0.0, 1.0),
            Self::Leading => Point::new(start, 0.0),
            Self::Trailing => Point::new(-start, 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitPoint {
    pub x: f64,
    pub y: f64,
}

impl UnitPoint {
    pub const CENTER: Self = Self::new(0.5, 0.5);
    pub const TOP: Self = Self::new(0.5, 0.0);
    pub const BOTTOM: Self = Self::new(0.5, 1.0);
    pub const LEFT: Self = Self::new(0.0, 0.5);
    pub const RIGHT: Self = Self::new(1.0, 0.5);
    pub const TOP_LEFT: Self = Self::new(0.0, 0.0);
    pub const TOP_RIGHT: Self = Self::new(1.0, 0.0);
    pub const BOTTOM_LEFT: Self = Self::new(0.0, 1.0);
    pub const BOTTOM_RIGHT: Self = Self::new(1.0, 1.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Fade,
    Scale(f64, UnitPoint),
    Move(Edge),
    Offset(Point),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transition {
    arrive: Vec<Change>,
    leave: Vec<Change>,
    animation: Option<Animation>,
}

impl Transition {
    fn symmetric(change: Change) -> Self {
        Self {
            arrive: vec![change],
            leave: vec![change],
            animation: None,
        }
    }

    pub fn identity() -> Self {
        Self::default()
    }

    pub fn fade() -> Self {
        Self::symmetric(Change::Fade)
    }

    pub fn scale(from: f64) -> Self {
        Self::scale_at(from, UnitPoint::CENTER)
    }

    pub fn scale_at(from: f64, anchor: UnitPoint) -> Self {
        Self::symmetric(Change::Scale(from, anchor))
    }

    pub fn move_from(edge: Edge) -> Self {
        Self::symmetric(Change::Move(edge))
    }

    pub fn offset(offset: Point) -> Self {
        Self::symmetric(Change::Offset(offset))
    }

    pub fn slide() -> Self {
        Self::asymmetric(
            Self::move_from(Edge::Leading),
            Self::move_from(Edge::Trailing),
        )
    }

    pub fn push(edge: Edge) -> Self {
        let opposite = match edge {
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
            Edge::Leading => Edge::Trailing,
            Edge::Trailing => Edge::Leading,
        };
        Self::asymmetric(Self::move_from(edge), Self::move_from(opposite)).and(Self::fade())
    }

    pub fn asymmetric(arrive: Self, leave: Self) -> Self {
        Self {
            arrive: arrive.arrive,
            leave: leave.leave,
            animation: arrive.animation.or(leave.animation),
        }
    }

    #[must_use]
    pub fn and(mut self, other: Self) -> Self {
        self.arrive.extend(other.arrive);
        self.leave.extend(other.leave);
        self.animation = self.animation.or(other.animation);
        self
    }

    #[must_use]
    pub fn animation(mut self, animation: impl Into<Animation>) -> Self {
        self.animation = Some(animation.into());
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Effect {
    pub opacity: f64,
    pub pose: Pose,
}

impl Effect {
    pub(crate) const NONE: Self = Self {
        opacity: 1.0,
        pose: Pose::IDENTITY,
    };

    fn of(changes: &[Change], progress: f64, rtl: bool) -> Self {
        let mut effect = Self::NONE;
        let left = 1.0 - progress;
        let pose = &mut effect.pose;
        for change in changes {
            match *change {
                Change::Fade => effect.opacity *= progress.clamp(0.0, 1.0),
                Change::Scale(from, anchor) => {
                    let scale = (from + (1.0 - from) * progress).max(0.0);
                    pose.scale = Point::new(pose.scale.x * scale, pose.scale.y * scale);
                    pose.anchor = Point::new(anchor.x, anchor.y);
                }
                Change::Move(edge) => {
                    let way = edge.outward(rtl);
                    pose.shift.x += way.x * left;
                    pose.shift.y += way.y * left;
                }
                Change::Offset(offset) => {
                    pose.offset.x += offset.x * left;
                    pose.offset.y += offset.y * left;
                }
            }
        }
        effect
    }
}

pub(crate) struct Presence {
    transition: Transition,
    env: Env,
    effect: Rc<Cell<Effect>>,
    driver: RefCell<Option<Rc<Driver>>>,
}

impl Presence {
    fn animation(&self, inner: &Inner) -> Transaction {
        let mut chosen = inner
            .transaction_for(&self.env)
            .unwrap_or(Transaction::from(Animation::default()));
        if chosen.animation.is_some() && self.transition.animation.is_some() {
            chosen.animation = self.transition.animation;
        }
        chosen
    }
}

pub(crate) struct Ghost {
    pub parent: NodeId,
    pub list: DisplayList,
    pub bounds: Rect,
    anchor: NodeId,
    origin: Point,
    effect: Rc<Cell<Effect>>,
    driver: Rc<Driver>,
}

impl Ghost {
    pub(crate) fn placed(&self, tree: &Tree) -> (Effect, Point) {
        let now = tree
            .bounds(self.anchor)
            .map_or(self.origin, |now| now.origin);
        let moved = Point::new(now.x - self.origin.x, now.y - self.origin.y);
        (self.effect.get(), moved)
    }
}

pub(crate) struct Glide {
    animation: Animation,
    matched: Option<u64>,
    last: Cell<Option<Rect>>,
    driver: Rc<Driver>,
}

#[derive(Default)]
pub(crate) struct MotionState {
    pub live: bool,
    pub ticking: bool,
    pub mounting: usize,
    pub ghosts: Vec<Ghost>,
    gliders: BTreeMap<NodeId, Rc<Glide>>,
    left: HashMap<u64, Rect>,
    window: Size,
}

impl MotionState {
    pub(super) fn sweep(inner: &mut Inner) {
        let tree = &inner.tree;
        let before = inner.motion.ghosts.len();
        inner
            .motion
            .ghosts
            .retain(|ghost| ghost.driver.is_flying() && tree.contains(ghost.parent));
        inner.needs_paint |= before != inner.motion.ghosts.len();
    }
}

pub(crate) fn hashed(id: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn add_transition(cx: &mut Cx, node: NodeId, env: &Env, transition: Transition) {
    let effect = Rc::new(Cell::new(Effect::NONE));
    let data = cx.inner.data(node);
    data.effects.push(effect.clone());
    data.presence = Some(Rc::new(Presence {
        transition,
        env: env.clone(),
        effect,
        driver: RefCell::default(),
    }));
}

pub(super) fn add_glide(
    cx: &mut Cx,
    node: NodeId,
    animation: Option<Animation>,
    matched: Option<u64>,
) {
    let effect = Rc::new(Cell::new(Effect::NONE));
    cx.inner.data(node).effects.push(effect.clone());
    let driver = Driver::new(move |inner, value| {
        let [x, y, width, height] = value.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        effect.set(Effect {
            opacity: 1.0,
            pose: Pose {
                offset: Point::new(x, y),
                scale: Point::new(width.max(0.0), height.max(0.0)),
                anchor: Point::new(0.0, 0.0),
                ..Pose::IDENTITY
            },
        });
        inner.touch(node, Dirty::PAINT);
    });
    let glide = Glide {
        animation: animation.unwrap_or_default(),
        matched,
        last: Cell::new(None),
        driver,
    };
    cx.inner.motion.gliders.insert(node, Rc::new(glide));
}

impl Inner {
    fn is_rtl(&self) -> bool {
        self.direction == LayoutDirection::Rtl
    }

    fn motion_anchor(&self, node: NodeId) -> NodeId {
        let scrolls = |id: NodeId| {
            matches!(
                self.engine.style(id).map(|style| &style.kind),
                Some(LayoutKind::Scroll { .. })
            )
        };
        std::iter::successors(self.tree.parent(node), |id| self.tree.parent(*id))
            .find(|id| {
                self.motion.gliders.contains_key(id) || self.tree.parent(*id).is_none_or(scrolls)
            })
            .unwrap_or(self.tree.root())
    }

    pub(crate) fn arrive(&mut self, fragment: FragmentId) {
        if !self.motion.live || self.motion.mounting > 0 {
            return;
        }
        for node in self.fragments.nodes(fragment) {
            let Some(presence) = self.data(node).presence.clone() else {
                continue;
            };
            let transaction = presence.animation(self);
            let (changes, effect) = (presence.transition.arrive.clone(), presence.effect.clone());
            let rtl = self.is_rtl();
            effect.set(Effect::of(&changes, 0.0, rtl));
            let driver = Driver::new(move |inner, value| {
                effect.set(value.map_or(Effect::NONE, |[progress, ..]| {
                    Effect::of(&changes, progress, rtl)
                }));
                inner.touch(node, Dirty::PAINT);
            });
            driver.place([0.0; 4]);
            driver.go(self, [1.0, 0.0, 0.0, 0.0], Some(transaction));
            *presence.driver.borrow_mut() = Some(driver);
        }
    }

    pub(crate) fn depart(&mut self, fragment: FragmentId) {
        if self.motion.mounting > 0 {
            return;
        }
        for node in self.fragments.nodes(fragment) {
            let presence = self.nodes.get(&node).and_then(|data| data.presence.clone());
            if let Some(presence) = presence {
                self.leave_ghost(node, &presence);
            }
        }
    }

    fn leave_ghost(&mut self, node: NodeId, presence: &Presence) {
        let transaction = presence.animation(self);
        let (Some(parent), Some(bounds)) = (self.tree.parent(node), self.tree.bounds(node)) else {
            return;
        };
        let anchor = self.motion_anchor(node);
        let origin = self.tree.bounds(anchor).unwrap_or_default().origin;
        let changes = presence.transition.leave.clone();
        let still = self.themes.base().motion.reduced || transaction.animation.is_none();
        if still || changes.is_empty() || bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
            return;
        }
        let started = presence.driver.borrow_mut().take();
        let shown = started.map_or([1.0, 0.0, 0.0, 0.0], |driver| driver.value());
        presence.effect.set(Effect::NONE);
        let list = super::paint::snapshot(self, node);
        let rtl = self.is_rtl();
        let effect = Rc::new(Cell::new(Effect::of(&changes, shown[0], rtl)));
        let moving = effect.clone();
        let driver = Driver::new(move |inner, value| {
            let progress = value.map_or(0.0, |[progress, ..]| progress);
            moving.set(Effect::of(&changes, progress, rtl));
            inner.touch(parent, Dirty::PAINT);
        });
        driver.place(shown);
        driver.go(self, [0.0; 4], Some(transaction));
        self.motion.ghosts.push(Ghost {
            parent,
            list,
            bounds,
            anchor,
            origin,
            effect,
            driver,
        });
    }

    pub(super) fn forget_motion(&mut self, node: NodeId) {
        let Some(glide) = self.motion.gliders.remove(&node) else {
            return;
        };
        if let (Some(id), Some(bounds)) = (glide.matched, self.tree.bounds(node)) {
            let [x, y, width, height] = glide.driver.value();
            let moving = glide.last.get().is_some() && width > 0.0 && height > 0.0;
            let shown = if moving {
                Rect::from_xywh(
                    bounds.origin.x + x,
                    bounds.origin.y + y,
                    bounds.size.width * width,
                    bounds.size.height * height,
                )
            } else {
                bounds
            };
            self.motion.left.insert(id, shown);
        }
    }

    pub(super) fn glide(&mut self) {
        if self.motion.gliders.is_empty() {
            return;
        }
        let root = self.tree.root();
        let window = self.tree.bounds(root).unwrap_or_default().size;
        let resized = std::mem::replace(&mut self.motion.window, window) != window;
        let left = std::mem::take(&mut self.motion.left);
        let gliders: Vec<(NodeId, Rc<Glide>)> = self
            .motion
            .gliders
            .iter()
            .map(|(node, glide)| (*node, glide.clone()))
            .collect();
        for (node, glide) in gliders {
            let Some(bounds) = self.tree.bounds(node) else {
                continue;
            };
            let base = self
                .tree
                .bounds(self.motion_anchor(node))
                .unwrap_or_default()
                .origin;
            let place = bounds.translate(-base.x, -base.y);
            let before = glide.last.replace(Some(place));
            let from: Option<Components> = match (before, glide.matched) {
                (None, Some(id)) => left.get(&id).map(|from| rect_change(*from, bounds)),
                (Some(before), _) if before.origin != place.origin && !resized => {
                    let [x, y, width, height] = glide.driver.value();
                    let moved = rect_change(before, place);
                    Some([x + moved[0], y + moved[1], width, height])
                }
                _ => None,
            };
            let still = [0.0, 0.0, 1.0, 1.0];
            match from {
                Some(from) => {
                    glide.driver.jump(from);
                    let transaction = Transaction::from(glide.animation);
                    glide.driver.go(self, still, Some(transaction));
                }
                None if before.is_none() => glide.driver.place(still),
                None => {}
            }
        }
    }
}
