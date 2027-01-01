use super::Env;
use super::env::{Corner, Fill};
use super::host::{Cx, Inner, ReactionId};
use super::state::Live;
use super::transition::MotionState;
use choscorui_core::{Animatable, Animation, Color, Components, Flight, NodeId, Point, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

thread_local! {
    static CURRENT: RefCell<Option<Transaction>> = const { RefCell::new(None) };
}

pub(crate) struct Completion(Cell<Option<Box<dyn FnOnce()>>>);

impl Drop for Completion {
    fn drop(&mut self) {
        if let Some(done) = self.0.take() {
            done();
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Transaction {
    pub animation: Option<Animation>,
    done: Option<Rc<Completion>>,
}

impl From<Animation> for Transaction {
    fn from(animation: Animation) -> Self {
        Self {
            animation: Some(animation),
            done: None,
        }
    }
}

struct Restore(Option<Transaction>);

impl Drop for Restore {
    fn drop(&mut self) {
        let own = CURRENT.replace(self.0.take());
        drop(own);
    }
}

fn transact<R>(transaction: Transaction, change: impl FnOnce() -> R) -> R {
    let _restore = Restore(CURRENT.replace(Some(transaction)));
    change()
}

pub fn with_animation<R>(animation: impl Into<Option<Animation>>, change: impl FnOnce() -> R) -> R {
    let animation = animation.into();
    transact(
        Transaction {
            animation,
            done: None,
        },
        change,
    )
}

pub fn with_animation_then<R>(
    animation: impl Into<Option<Animation>>,
    change: impl FnOnce() -> R,
    done: impl FnOnce() + 'static,
) -> R {
    let animation = animation.into();
    let done = Completion(Cell::new(Some(Box::new(done))));
    transact(
        Transaction {
            animation,
            done: Some(Rc::new(done)),
        },
        change,
    )
}

#[derive(Clone, Default)]
pub(crate) struct Transactions(Rc<RefCell<HashMap<ReactionId, Transaction>>>);

impl Transactions {
    pub(crate) fn note(&self, reaction: ReactionId) {
        let current = CURRENT.with_borrow(Clone::clone);
        if let Some(current) = current {
            let earlier = self.0.borrow_mut().insert(reaction, current);
            drop(earlier);
        }
    }

    pub(crate) fn take(&self, reaction: ReactionId) -> Option<Transaction> {
        self.0.borrow_mut().remove(&reaction)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Next {
    Done,
    Frame,
    At(f64),
}

pub(crate) trait Ticker {
    fn tick(&self, inner: &mut Inner) -> Next;
}

#[derive(Default)]
pub(crate) struct Tickers(Vec<(Weak<dyn Ticker>, Next)>);

impl Tickers {
    fn alive(&self) -> impl Iterator<Item = Next> {
        self.0
            .iter()
            .filter(|(ticker, _)| ticker.strong_count() > 0)
            .map(|(_, next)| *next)
    }

    pub(crate) fn needs_frame(&self) -> bool {
        self.alive().any(|next| next == Next::Frame)
    }

    pub(crate) fn deadline(&self) -> Option<f64> {
        self.alive()
            .filter_map(|next| match next {
                Next::At(time) => Some(time),
                _ => None,
            })
            .reduce(f64::min)
    }
}

#[derive(Default)]
struct DriverState {
    started: bool,
    value: Components,
    velocity: Components,
    flight: Option<Flight>,
    since: Option<f64>,
    done: Option<Rc<Completion>>,
}

type Show = Box<dyn Fn(&mut Inner, Option<Components>)>;

pub(crate) struct Driver {
    show: Show,
    state: RefCell<DriverState>,
}

fn same(a: &Components, b: &Components) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| a == b || (a.is_nan() && b.is_nan()))
}

impl Driver {
    pub(crate) fn new(show: impl Fn(&mut Inner, Option<Components>) + 'static) -> Rc<Self> {
        Rc::new(Self {
            show: Box::new(show),
            state: RefCell::default(),
        })
    }

    pub(crate) fn value(&self) -> Components {
        self.state.borrow().value
    }

    pub(crate) fn is_flying(&self) -> bool {
        self.state.borrow().flight.is_some()
    }

    pub(crate) fn place(&self, value: Components) {
        let mut state = self.state.borrow_mut();
        *state = DriverState {
            started: true,
            value,
            ..DriverState::default()
        };
    }

    pub(crate) fn jump(&self, value: Components) {
        let mut state = self.state.borrow_mut();
        state.value = value;
        state.started = true;
        state.flight = None;
    }

    pub(crate) fn go(
        self: &Rc<Self>,
        inner: &mut Inner,
        to: Components,
        transaction: Option<Transaction>,
    ) {
        let still = inner.themes.base().motion.reduced;
        let Transaction { animation, done } = transaction.unwrap_or_default();
        let mut state = self.state.borrow_mut();
        let heading = state.flight.map_or(state.value, |flight| flight.to);
        if state.started && state.flight.is_some() && same(&heading, &to) {
            return;
        }
        let moves = state.started && !same(&state.value, &to) && !still;
        let Some(animation) = animation.filter(|_| moves) else {
            *state = DriverState {
                started: true,
                value: to,
                ..DriverState::default()
            };
            drop(state);
            (self.show)(inner, None);
            return;
        };
        for (from, to) in state.value.iter_mut().zip(to) {
            if from.is_nan() || to.is_nan() {
                *from = to;
            }
        }
        state.flight = Some(Flight {
            from: state.value,
            to,
            velocity: state.velocity,
            animation,
        });
        state.since = inner.motion.ticking.then_some(inner.time);
        let earlier = std::mem::replace(&mut state.done, done);
        let value = state.value;
        drop(state);
        drop(earlier);
        (self.show)(inner, Some(value));
        let ticker: Rc<dyn Ticker> = self.clone();
        inner.tick_from(&ticker, Next::Frame);
    }
}

impl Ticker for Driver {
    fn tick(&self, inner: &mut Inner) -> Next {
        let mut state = self.state.borrow_mut();
        let Some(flight) = state.flight else {
            return Next::Done;
        };
        let since = *state.since.get_or_insert(inner.time);
        let sample = flight.sample(inner.time - since);
        state.value = sample.value;
        state.velocity = sample.velocity;
        if !sample.finished {
            drop(state);
            (self.show)(inner, Some(sample.value));
            return Next::Frame;
        }
        state.flight = None;
        let done = state.done.take();
        drop(state);
        (self.show)(inner, None);
        drop(done);
        Next::Done
    }
}

impl Inner {
    pub(crate) fn tick_from(&mut self, ticker: &Rc<dyn Ticker>, next: Next) {
        let tickers = &mut self.tickers.0;
        tickers.retain(|(known, _)| !std::ptr::addr_eq(known.as_ptr(), Rc::as_ptr(ticker)));
        tickers.push((Rc::downgrade(ticker), next));
        if let Some(waker) = &self.waker {
            waker();
        }
    }

    pub(crate) fn run_tickers(&mut self) {
        let time = self.time;
        let due = std::mem::take(&mut self.tickers.0);
        let mut kept = Vec::with_capacity(due.len());
        for (weak, next) in due {
            let Some(ticker) = weak.upgrade() else {
                continue;
            };
            let next = match next {
                Next::At(at) if at > time => next,
                _ => ticker.tick(self),
            };
            if next != Next::Done {
                kept.push((weak, next));
            }
        }
        kept.append(&mut self.tickers.0);
        self.tickers.0 = kept;
        MotionState::sweep(self);
    }

    pub(crate) fn transaction_for(&self, env: &Env) -> Option<Transaction> {
        self.transaction
            .clone()
            .or_else(|| Some(Transaction::from(env.animation?)))
    }

    fn color(&self, node: NodeId, fill: Fill) -> Color {
        let tokens = self.themes.resolve(&self.tree, node);
        fill.resolve(&tokens.unwrap_or_else(|_| self.themes.application()))
    }
}

impl Cx<'_> {
    pub(crate) fn animate_by<T: Clone + 'static>(
        &mut self,
        env: &Env,
        live: Live<T>,
        measure: impl Fn(&Inner, &T) -> Components + 'static,
        show: impl Fn(&mut Inner, &T, Option<Components>) + 'static,
    ) {
        let env = env.clone();
        let target: Rc<RefCell<Option<T>>> = Rc::default();
        let shown = target.clone();
        let driver = Driver::new(move |inner, value| {
            let target = shown.borrow().clone();
            if let Some(target) = target {
                show(inner, &target, value);
            }
        });
        self.react(move |inner| {
            let next = live.get();
            let to = measure(inner, &next);
            *target.borrow_mut() = Some(next);
            let transaction = inner.transaction_for(&env);
            driver.go(inner, to, transaction);
        });
    }

    pub(crate) fn animate<T: Animatable>(
        &mut self,
        env: &Env,
        live: Live<T>,
        show: impl Fn(&mut Inner, T) + 'static,
    ) {
        self.animate_by(
            env,
            live,
            |_, target| target.components(),
            move |inner, target, value| {
                show(
                    inner,
                    value.map_or_else(|| target.clone(), T::from_components),
                );
            },
        );
    }

    pub(crate) fn animate_fill(
        &mut self,
        env: &Env,
        node: NodeId,
        live: Live<Fill>,
        show: impl Fn(&mut Inner, Fill) + 'static,
    ) {
        self.animate_by(
            env,
            live,
            move |inner, fill| inner.color(node, *fill).components(),
            move |inner, fill, value| {
                show(
                    inner,
                    value.map_or(*fill, |value| Fill::Color(Color::from_components(value))),
                );
            },
        );
    }

    pub(crate) fn animate_corner(
        &mut self,
        env: &Env,
        node: NodeId,
        live: Live<Corner>,
        show: impl Fn(&mut Inner, Corner) + 'static,
    ) {
        self.animate_by(
            env,
            live,
            move |inner, corner| {
                let tokens = inner.themes.resolve(&inner.tree, node);
                let tokens = tokens.unwrap_or_else(|_| inner.themes.application());
                let bounds = inner.tree.bounds(node).unwrap_or_default();
                corner.resolve(&tokens, bounds).components()
            },
            move |inner, corner, value| {
                show(
                    inner,
                    value.map_or(*corner, |[radius, ..]| Corner::Points(radius.max(0.0))),
                );
            },
        );
    }

    pub(crate) fn animate_pose<T: Animatable>(
        &mut self,
        env: &Env,
        node: NodeId,
        live: Live<T>,
        change: impl Fn(&mut choscorui_core::Pose, T) + 'static,
    ) {
        self.animate(env, live, move |inner, value| {
            let mut pose = inner.tree.pose(node);
            change(&mut pose, value);
            if let Err(error) = inner.tree.set_pose(node, pose) {
                inner.report(super::ViewError::Tree(error));
            }
            inner.touch(
                node,
                choscorui_core::Dirty::PAINT.with(choscorui_core::Dirty::SEMANTICS),
            );
        });
    }
}

pub(crate) fn rect_change(from: Rect, to: Rect) -> Components {
    let ratio = |a: f64, b: f64| if b > 0.0 && a > 0.0 { a / b } else { 1.0 };
    let moved = Point::new(from.origin.x - to.origin.x, from.origin.y - to.origin.y);
    [
        moved.x,
        moved.y,
        ratio(from.size.width, to.size.width),
        ratio(from.size.height, to.size.height),
    ]
}
