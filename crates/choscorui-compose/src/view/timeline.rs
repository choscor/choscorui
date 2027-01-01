use super::View;
use super::animate::{Next, Ticker, with_animation};
use super::host::{Cx, Inner};
use super::state::{IntoLive, Live, State};
use choscorui_core::{Animatable, Animation, Components, Flight};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

fn keep(cx: &mut Cx, ticker: &Rc<dyn Ticker>, next: Next) {
    let (scope, kept) = (cx.scope, ticker.clone());
    cx.inner
        .on_dispose(scope, Box::new(move |_: &mut Inner| drop(kept)));
    cx.inner.tick_from(ticker, next);
}

fn on_change<K: Clone + PartialEq + 'static>(
    cx: &mut Cx,
    trigger: Live<K>,
    changed: impl Fn(&mut Inner) + 'static,
) {
    let seen: RefCell<Option<K>> = RefCell::default();
    cx.react(move |inner| {
        let now = trigger.get();
        let before = seen.replace(Some(now.clone()));
        if before.is_some_and(|before| before != now) {
            changed(inner);
        }
    });
}

pub struct Timeline<F> {
    every: Option<Duration>,
    content: F,
}

impl<V: View, F: FnOnce(State<f64>) -> V + 'static> Timeline<F> {
    pub fn frames(content: F) -> Self {
        Self {
            every: None,
            content,
        }
    }

    pub fn every(period: Duration, content: F) -> Self {
        Self {
            every: Some(period),
            content,
        }
    }
}

struct Clock {
    seconds: State<f64>,
    start: Cell<Option<f64>>,
    every: Option<f64>,
}

impl Ticker for Clock {
    fn tick(&self, inner: &mut Inner) -> Next {
        let start = self.start.get().unwrap_or(inner.time);
        self.start.set(Some(start));
        let elapsed = inner.time - start;
        let Some(every) = self.every else {
            self.seconds.set(elapsed);
            return Next::Frame;
        };
        let turn = ((elapsed + every * 1e-6) / every).floor();
        self.seconds.set(turn * every);
        Next::At(start + (turn + 1.0) * every)
    }
}

impl<V: View, F: FnOnce(State<f64>) -> V + 'static> View for Timeline<F> {
    fn mount(self, cx: &mut Cx) {
        let seconds = cx.state(0.0);
        let clock: Rc<dyn Ticker> = Rc::new(Clock {
            seconds,
            start: Cell::new(None),
            every: self.every.map(|every| every.as_secs_f64().max(0.001)),
        });
        keep(cx, &clock, Next::Frame);
        cx.mount((self.content)(seconds));
    }
}

pub struct PhaseAnimator<P, F> {
    phases: Vec<P>,
    animation: Rc<dyn Fn(&P) -> Animation>,
    trigger: Option<Live<u64>>,
    content: F,
}

impl<P, V, F> PhaseAnimator<P, F>
where
    P: Clone + PartialEq + Default + 'static,
    V: View,
    F: FnOnce(State<P>) -> V + 'static,
{
    pub fn new(
        phases: impl IntoIterator<Item = P>,
        animation: impl Fn(&P) -> Animation + 'static,
        content: F,
    ) -> Self {
        Self {
            phases: phases.into_iter().collect(),
            animation: Rc::new(animation),
            trigger: None,
            content,
        }
    }

    #[must_use]
    pub fn trigger<M>(mut self, trigger: impl IntoLive<u64, M>) -> Self {
        self.trigger = Some(trigger.into_live());
        self
    }
}

struct Phases<P> {
    phases: Vec<P>,
    animation: Rc<dyn Fn(&P) -> Animation>,
    phase: State<P>,
    index: Cell<usize>,
    once: bool,
}

impl<P: Clone + PartialEq + 'static> Ticker for Phases<P> {
    fn tick(&self, inner: &mut Inner) -> Next {
        let ended = self.once && self.index.get() == self.phases.len();
        if self.phases.len() < 2 || inner.themes.base().motion.reduced || ended {
            return Next::Done;
        }
        let index = self.index.get() % self.phases.len() + 1;
        self.index.set(index);
        let phase = self.phases[index % self.phases.len()].clone();
        let animation = (self.animation)(&phase);
        with_animation(animation, || self.phase.set(phase));
        let seconds = animation.seconds();
        if seconds.is_finite() {
            Next::At(inner.time + seconds.max(0.001))
        } else {
            Next::Done
        }
    }
}

impl<P, V, F> View for PhaseAnimator<P, F>
where
    P: Clone + PartialEq + Default + 'static,
    V: View,
    F: FnOnce(State<P>) -> V + 'static,
{
    fn mount(self, cx: &mut Cx) {
        let phase = cx.state(self.phases.first().cloned().unwrap_or_default());
        let phases = Rc::new(Phases {
            phases: self.phases,
            animation: self.animation,
            phase,
            index: Cell::new(0),
            once: self.trigger.is_some(),
        });
        let ticker: Rc<dyn Ticker> = phases.clone();
        match self.trigger {
            Some(trigger) => on_change(cx, trigger, move |inner| {
                phases.index.set(0);
                inner.tick_from(&ticker, Next::Frame);
            }),
            None => keep(cx, &ticker, Next::Frame),
        }
        cx.mount((self.content)(phase));
    }
}

#[derive(Clone, Debug)]
pub struct Keyframes<T> {
    initial: T,
    frames: Vec<(Animation, Components)>,
}

impl<T: Animatable> Keyframes<T> {
    pub fn new(initial: T) -> Self {
        Self {
            initial,
            frames: Vec::new(),
        }
    }

    fn last(&self) -> Components {
        self.frames
            .last()
            .map_or_else(|| self.initial.components(), |(_, value)| *value)
    }

    #[must_use]
    pub fn to(mut self, value: T, animation: impl Into<Animation>) -> Self {
        self.frames.push((animation.into(), value.components()));
        self
    }

    #[must_use]
    pub fn hold(mut self, duration: Duration) -> Self {
        self.frames.push((Animation::linear(duration), self.last()));
        self
    }

    #[must_use]
    pub fn jump(self, value: T) -> Self {
        self.to(value, Animation::linear(Duration::ZERO))
    }

    pub fn seconds(&self) -> f64 {
        self.frames
            .iter()
            .map(|(animation, _)| animation.seconds())
            .sum()
    }

    pub fn value(&self, seconds: f64) -> T {
        let (mut from, mut left) = (self.initial.components(), seconds);
        for (animation, to) in &self.frames {
            let length = animation.seconds();
            if left < length {
                let flight = Flight {
                    from,
                    to: *to,
                    velocity: [0.0; 4],
                    animation: *animation,
                };
                return T::from_components(flight.sample(left.max(0.0)).value);
            }
            from = *to;
            left -= length;
        }
        T::from_components(from)
    }
}

pub struct KeyframeAnimator<T, F> {
    keyframes: Keyframes<T>,
    trigger: Option<Live<u64>>,
    content: F,
}

impl<T: Animatable, V: View, F: FnOnce(State<T>) -> V + 'static> KeyframeAnimator<T, F> {
    pub fn new(keyframes: Keyframes<T>, content: F) -> Self {
        Self {
            keyframes,
            trigger: None,
            content,
        }
    }

    #[must_use]
    pub fn trigger<M>(mut self, trigger: impl IntoLive<u64, M>) -> Self {
        self.trigger = Some(trigger.into_live());
        self
    }
}

struct KeyframeRun<T: Animatable> {
    keyframes: Keyframes<T>,
    value: State<T>,
    start: Cell<Option<f64>>,
    once: bool,
}

impl<T: Animatable> Ticker for KeyframeRun<T> {
    fn tick(&self, inner: &mut Inner) -> Next {
        let length = self.keyframes.seconds();
        if length <= 0.0 || inner.themes.base().motion.reduced {
            return Next::Done;
        }
        let start = self.start.get().unwrap_or(inner.time);
        self.start.set(Some(start));
        let elapsed = inner.time - start;
        let ended = self.once && elapsed >= length;
        let at = if ended { length } else { elapsed % length };
        self.value.set(self.keyframes.value(at));
        if ended { Next::Done } else { Next::Frame }
    }
}

impl<T: Animatable, V: View, F: FnOnce(State<T>) -> V + 'static> View for KeyframeAnimator<T, F> {
    fn mount(self, cx: &mut Cx) {
        let value = cx.state(self.keyframes.initial.clone());
        let run = Rc::new(KeyframeRun {
            keyframes: self.keyframes,
            value,
            start: Cell::new(None),
            once: self.trigger.is_some(),
        });
        let ticker: Rc<dyn Ticker> = run.clone();
        match self.trigger {
            Some(trigger) => on_change(cx, trigger, move |inner| {
                run.start.set(None);
                inner.tick_from(&ticker, Next::Frame);
            }),
            None => keep(cx, &ticker, Next::Frame),
        }
        cx.mount((self.content)(value));
    }
}

impl Cx<'_> {
    pub fn animated<T: Animatable, M>(
        &mut self,
        source: impl IntoLive<T, M>,
        animation: impl Into<Animation>,
    ) -> State<T> {
        let source = source.into_live();
        let value = self.state(source.get());
        let mut env = self.env().clone();
        env.animation = Some(animation.into());
        let shown = value;
        self.animate(&env, source, move |_, next| shown.set(next));
        value
    }
}
