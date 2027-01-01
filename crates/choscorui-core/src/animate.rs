use crate::{Color, Easing, Insets, Point, Rect, Size};
use std::f64::consts::TAU;
use std::time::Duration;

const SETTLED: f64 = 1e-4;

pub type Components = [f64; 4];

pub trait Animatable: Clone + PartialEq + 'static {
    fn components(&self) -> Components;

    fn from_components(components: Components) -> Self;
}

impl Animatable for f64 {
    fn components(&self) -> Components {
        [*self, 0.0, 0.0, 0.0]
    }

    fn from_components([value, ..]: Components) -> Self {
        value
    }
}

impl Animatable for Point {
    fn components(&self) -> Components {
        [self.x, self.y, 0.0, 0.0]
    }

    fn from_components([x, y, ..]: Components) -> Self {
        Self::new(x, y)
    }
}

impl Animatable for Size {
    fn components(&self) -> Components {
        [self.width, self.height, 0.0, 0.0]
    }

    fn from_components([width, height, ..]: Components) -> Self {
        Self::new(width.max(0.0), height.max(0.0))
    }
}

impl Animatable for Rect {
    fn components(&self) -> Components {
        [
            self.origin.x,
            self.origin.y,
            self.size.width,
            self.size.height,
        ]
    }

    fn from_components([x, y, width, height]: Components) -> Self {
        Self::from_xywh(x, y, width.max(0.0), height.max(0.0))
    }
}

impl Animatable for Insets {
    fn components(&self) -> Components {
        [self.left, self.top, self.right, self.bottom]
    }

    fn from_components([left, top, right, bottom]: Components) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

impl Animatable for Color {
    fn components(&self) -> Components {
        let alpha = f64::from(self.alpha) / 255.0;
        [
            f64::from(self.red) * alpha,
            f64::from(self.green) * alpha,
            f64::from(self.blue) * alpha,
            alpha,
        ]
    }

    fn from_components([red, green, blue, alpha]: Components) -> Self {
        let alpha = alpha.clamp(0.0, 1.0);
        if alpha == 0.0 {
            return Self::TRANSPARENT;
        }
        let channel = |value: f64| (value / alpha).round().clamp(0.0, 255.0) as u8;
        Self {
            red: channel(red),
            green: channel(green),
            blue: channel(blue),
            alpha: (alpha * 255.0).round() as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    frequency: f64,
    damping: f64,
}

impl Spring {
    pub const SMOOTH: Self = Self {
        frequency: TAU / 0.5,
        damping: 1.0,
    };
    pub const SNAPPY: Self = Self {
        frequency: TAU / 0.5,
        damping: 0.85,
    };
    pub const BOUNCY: Self = Self {
        frequency: TAU / 0.5,
        damping: 0.7,
    };

    pub fn new(duration: Duration, bounce: f64) -> Self {
        let bounce = if bounce.is_finite() { bounce } else { 0.0 };
        let bounce = bounce.clamp(-0.99, 0.99);
        Self {
            frequency: TAU / duration.as_secs_f64().max(0.001),
            damping: if bounce >= 0.0 {
                1.0 - bounce
            } else {
                1.0 / (1.0 + bounce)
            },
        }
    }

    pub fn physical(mass: f64, stiffness: f64, damping: f64) -> Option<Self> {
        let valid = |value: f64| value.is_finite() && value > 0.0;
        if !(valid(mass) && valid(stiffness) && valid(damping)) {
            return None;
        }
        Some(Self {
            frequency: (stiffness / mass).sqrt(),
            damping: damping / (2.0 * (stiffness * mass).sqrt()),
        })
    }

    fn settles_after(self) -> f64 {
        let slowest = if self.damping > 1.0 {
            self.damping - (self.damping * self.damping - 1.0).sqrt()
        } else {
            self.damping
        };
        let margin = if (self.damping - 1.0).abs() < 0.05 {
            1.35
        } else {
            1.0
        };
        -SETTLED.ln() * margin / (slowest * self.frequency)
    }

    fn sample(self, distance: f64, velocity: f64, time: f64) -> (f64, f64) {
        let (w, z) = (self.frequency, self.damping);
        if (z - 1.0).abs() < 1e-6 {
            let slope = velocity + w * distance;
            let decay = (-w * time).exp();
            let at = decay * (distance + slope * time);
            return (at, decay * slope - w * at);
        }
        if z < 1.0 {
            let damped = w * (1.0 - z * z).sqrt();
            let decay = (-z * w * time).exp();
            let (sin, cos) = (damped * time).sin_cos();
            let b = (velocity + z * w * distance) / damped;
            let at = decay * (distance * cos + b * sin);
            let speed = decay * damped * (b * cos - distance * sin) - z * w * at;
            return (at, speed);
        }
        let root = (z * z - 1.0).sqrt();
        let (slow, fast) = (-w * (z - root), -w * (z + root));
        let a = (velocity - fast * distance) / (slow - fast);
        let b = distance - a;
        let (x, y) = (a * (slow * time).exp(), b * (fast * time).exp());
        (x + y, slow * x + fast * y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    Timed { seconds: f64, easing: Easing },
    Spring(Spring),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animation {
    curve: Curve,
    delay: f64,
    speed: f64,
    count: f64,
    reverses: bool,
}

impl Default for Animation {
    fn default() -> Self {
        Self::spring(Spring::SMOOTH)
    }
}

impl From<Spring> for Animation {
    fn from(spring: Spring) -> Self {
        Self::spring(spring)
    }
}

impl Animation {
    const fn with(curve: Curve) -> Self {
        Self {
            curve,
            delay: 0.0,
            speed: 1.0,
            count: 1.0,
            reverses: false,
        }
    }

    pub const fn spring(spring: Spring) -> Self {
        Self::with(Curve::Spring(spring))
    }

    pub fn timed(duration: Duration, easing: Easing) -> Self {
        Self::with(Curve::Timed {
            seconds: duration.as_secs_f64(),
            easing,
        })
    }

    pub fn linear(duration: Duration) -> Self {
        Self::timed(duration, Easing::Linear)
    }

    pub fn ease_in(duration: Duration) -> Self {
        Self::timed(duration, Easing::In)
    }

    pub fn ease_out(duration: Duration) -> Self {
        Self::timed(duration, Easing::Out)
    }

    pub fn ease_in_out(duration: Duration) -> Self {
        Self::timed(duration, Easing::EaseInOut)
    }

    #[must_use]
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay.as_secs_f64();
        self
    }

    #[must_use]
    pub fn speed(mut self, speed: f64) -> Self {
        if speed.is_finite() && speed > 0.0 {
            self.speed = speed;
        }
        self
    }

    #[must_use]
    pub fn repeat(mut self, count: u32, reverses: bool) -> Self {
        self.count = f64::from(count.max(1));
        self.reverses = reverses;
        self
    }

    #[must_use]
    pub fn repeat_forever(mut self, reverses: bool) -> Self {
        self.count = f64::INFINITY;
        self.reverses = reverses;
        self
    }

    fn cycle(&self) -> f64 {
        match self.curve {
            Curve::Timed { seconds, .. } => seconds,
            Curve::Spring(spring) => spring.settles_after(),
        }
    }

    pub fn seconds(&self) -> f64 {
        self.delay + self.cycle() * self.count / self.speed
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub from: Components,
    pub to: Components,
    pub velocity: Components,
    pub animation: Animation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightSample {
    pub value: Components,
    pub velocity: Components,
    pub finished: bool,
}

impl Flight {
    pub fn sample(&self, seconds: f64) -> FlightSample {
        let animation = &self.animation;
        let time = (seconds - animation.delay) * animation.speed;
        let cycle = animation.cycle();
        if cycle <= 0.0 || time >= cycle * animation.count {
            return FlightSample {
                value: self.to,
                velocity: [0.0; 4],
                finished: true,
            };
        }
        if time < 0.0 {
            return FlightSample {
                value: self.from,
                velocity: self.velocity,
                finished: false,
            };
        }
        let turn = (time / cycle).floor();
        let (within, direction) = if animation.reverses && turn % 2.0 == 1.0 {
            (cycle - (time - turn * cycle), -animation.speed)
        } else {
            (time - turn * cycle, animation.speed)
        };
        let mut value = [0.0; 4];
        let mut velocity = [0.0; 4];
        for index in 0..4 {
            let (from, to) = (self.from[index], self.to[index]);
            let start = self.velocity[index] / animation.speed;
            let (at, slope) = match animation.curve {
                Curve::Timed { seconds, easing } => {
                    let progress = |time: f64| from + (to - from) * easing.apply(time / seconds);
                    let step = seconds * 1e-3;
                    let slope = (progress(within + step) - progress(within - step)) / (2.0 * step);
                    (progress(within), slope)
                }
                Curve::Spring(spring) => {
                    let (distance, slope) = spring.sample(from - to, start, within);
                    (to + distance, slope)
                }
            };
            value[index] = at;
            velocity[index] = slope * direction;
        }
        FlightSample {
            value,
            velocity,
            finished: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(animation: Animation, velocity: f64) -> Flight {
        Flight {
            from: 0.0.components(),
            to: 100.0.components(),
            velocity: velocity.components(),
            animation,
        }
    }

    fn springs() -> [Spring; 5] {
        let duration = Duration::from_millis(400);
        [
            Spring::SMOOTH,
            Spring::BOUNCY,
            Spring::new(duration, -0.5),
            Spring::new(duration, 0.9),
            Spring::physical(1.0, 170.0, 26.0).unwrap(),
        ]
    }

    #[test]
    fn every_spring_starts_still_and_settles_on_its_target() {
        for spring in springs() {
            let flight = fly(spring.into(), 0.0);
            let start = flight.sample(0.0);
            assert!(
                (start.value[0], start.velocity[0]) == (0.0, 0.0) || start.value[0].abs() < 1e-9
            );
            let end = flight.sample(flight.animation.seconds() - 1e-6);
            assert!((end.value[0] - 100.0).abs() < 0.1, "{spring:?} {end:?}");
            assert!(!end.finished);
            assert!(flight.sample(flight.animation.seconds()).finished);
        }
    }

    #[test]
    fn the_reported_velocity_is_the_slope_of_the_value() {
        let second = Duration::from_secs(1);
        let timed = [
            Animation::ease_in_out(second),
            Animation::ease_out(second).speed(2.0),
            Animation::linear(second).repeat(3, true),
        ];
        let all = springs().map(Animation::from).into_iter().chain(timed);
        for animation in all {
            for velocity in [0.0, 300.0] {
                let flight = fly(animation, velocity);
                for at in [0.05, 0.12, 0.3] {
                    let (a, b) = (flight.sample(at - 1e-5), flight.sample(at + 1e-5));
                    let slope = (b.value[0] - a.value[0]) / 2e-5;
                    let told = flight.sample(at).velocity[0];
                    assert!((slope - told).abs() < 1.0, "{animation:?} {slope} {told}");
                }
            }
        }
    }

    #[test]
    fn only_a_bouncy_spring_passes_its_target() {
        let peak = |spring: Spring| {
            let flight = fly(spring.into(), 0.0);
            (0..200)
                .map(|step| flight.sample(f64::from(step) * 0.005).value[0])
                .fold(0.0, f64::max)
        };
        assert!(peak(Spring::BOUNCY) > 102.0);
        assert!(peak(Spring::SMOOTH) <= 100.0);
    }

    #[test]
    fn delay_speed_and_repeat_shape_the_timeline() {
        let linear = Animation::linear(Duration::from_secs(1));
        let at = |animation: Animation, time: f64| fly(animation, 0.0).sample(time).value[0];
        assert_eq!(at(linear.delay(Duration::from_secs(1)), 0.5), 0.0);
        assert_eq!(at(linear.delay(Duration::from_secs(1)), 1.5), 50.0);
        assert_eq!(at(linear.speed(2.0), 0.25), 50.0);
        assert_eq!(at(linear.repeat(2, false), 1.25), 25.0);
        assert_eq!(at(linear.repeat_forever(true), 1.25), 75.0);
        assert!(!fly(linear.repeat_forever(true), 0.0).sample(1e6).finished);
    }

    #[test]
    fn a_color_fades_without_a_dark_edge() {
        let red = Color {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 255,
        };
        let (a, b) = (Color::TRANSPARENT.components(), red.components());
        let middle: Vec<f64> = a.iter().zip(b).map(|(a, b)| (a + b) / 2.0).collect();
        let middle = Color::from_components(middle.try_into().unwrap());
        assert_eq!((middle.red, middle.alpha), (255, 128));
        assert_eq!(Color::from_components(red.components()), red);
    }
}
