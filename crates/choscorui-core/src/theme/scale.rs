use crate::{Color, ColorRole, FontSlant, FontWeight, Point, Shadow, TextStyle};
use std::collections::BTreeSet;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RadiusScale {
    None,
    Sm,
    Md,
    Lg,
    Xl,
    Xl2,
    Xl3,
    Xl4,
    Full,
}

impl RadiusScale {
    pub const fn factor(self) -> Option<f64> {
        match self {
            Self::None => Some(0.0),
            Self::Sm => Some(0.6),
            Self::Md => Some(0.8),
            Self::Lg => Some(1.0),
            Self::Xl => Some(1.4),
            Self::Xl2 => Some(1.8),
            Self::Xl3 => Some(2.2),
            Self::Xl4 => Some(2.6),
            Self::Full => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Space {
    S0,
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
    S8,
    S10,
    S12,
    S16,
}

impl Space {
    pub const fn units(self) -> f64 {
        match self {
            Self::S0 => 0.0,
            Self::S1 => 1.0,
            Self::S2 => 2.0,
            Self::S3 => 3.0,
            Self::S4 => 4.0,
            Self::S5 => 5.0,
            Self::S6 => 6.0,
            Self::S8 => 8.0,
            Self::S10 => 10.0,
            Self::S12 => 12.0,
            Self::S16 => 16.0,
        }
    }
}

pub const FULL_RADIUS: f64 = 9999.0;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TextSize {
    Xs,
    Sm,
    Base,
    Lg,
    Xl,
    Xl2,
    Xl3,
    Xl4,
}

impl TextSize {
    pub const ALL: [TextSize; 8] = [
        Self::Xs,
        Self::Sm,
        Self::Base,
        Self::Lg,
        Self::Xl,
        Self::Xl2,
        Self::Xl3,
        Self::Xl4,
    ];

    pub const fn metrics(self) -> (f64, f64) {
        match self {
            Self::Xs => (12.0, 16.0),
            Self::Sm => (14.0, 20.0),
            Self::Base => (16.0, 24.0),
            Self::Lg => (18.0, 28.0),
            Self::Xl => (20.0, 28.0),
            Self::Xl2 => (24.0, 32.0),
            Self::Xl3 => (30.0, 36.0),
            Self::Xl4 => (36.0, 40.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale([(f64, f64); 8]);

impl TypeScale {
    pub const DEFAULT: Self = {
        let mut steps = [(0.0, 0.0); 8];
        let mut index = 0;
        while index < 8 {
            steps[index] = TextSize::ALL[index].metrics();
            index += 1;
        }
        Self(steps)
    };

    pub const fn metrics(&self, size: TextSize) -> (f64, f64) {
        self.0[size as usize]
    }

    #[must_use]
    pub const fn with(mut self, size: TextSize, font_size: f64, line_height: f64) -> Self {
        self.0[size as usize] = (font_size, line_height);
        self
    }

    pub fn is_valid(&self) -> bool {
        self.0
            .iter()
            .all(|(size, line)| size.is_finite() && line.is_finite() && *size > 0.0 && *line > 0.0)
    }
}

impl Default for TypeScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typeset {
    pub size: f64,
    pub leading: f64,
    pub flow: f64,
}

impl Typeset {
    pub const DEFAULT: Self = Self {
        size: 16.0,
        leading: 1.75,
        flow: 1.25,
    };
    pub const CHAT: Self = Self {
        size: 16.0,
        leading: 1.6,
        flow: 1.0,
    };
    pub const COMPACT: Self = Self {
        size: 14.0,
        leading: 1.6,
        flow: 1.0,
    };

    pub fn line_height(&self) -> f64 {
        self.size * self.leading
    }

    pub fn block_gap(&self) -> f64 {
        self.size * self.flow
    }
}

impl Default for Typeset {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Tracking {
    Tighter,
    Tight,
    Normal,
    Wide,
    Wider,
    Widest,
}

impl Tracking {
    pub const fn em(self) -> f64 {
        match self {
            Self::Tighter => -0.05,
            Self::Tight => -0.025,
            Self::Normal => 0.0,
            Self::Wide => 0.025,
            Self::Wider => 0.05,
            Self::Widest => 0.1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FontFamily(pub &'static str);

impl Default for FontFamily {
    fn default() -> Self {
        Self::SYSTEM_UI
    }
}

impl FontFamily {
    pub const SYSTEM_UI: Self = Self("system-ui");
    pub const SYSTEM_MONO: Self = Self("ui-monospace");

    pub fn named(name: &str) -> Self {
        static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
        let mut names = NAMES.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(known) = names.get(name) {
            return Self(known);
        }
        let name: &'static str = Box::leak(name.into());
        names.insert(name);
        Self(name)
    }

    pub const fn name(self) -> &'static str {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShadowLayers {
    layers: [Option<Shadow>; 3],
}

impl ShadowLayers {
    pub const NONE: Self = Self {
        layers: [None, None, None],
    };

    pub fn new(layers: &[Shadow]) -> Self {
        let mut out = Self::NONE;
        for (slot, layer) in out.layers.iter_mut().zip(layers) {
            *slot = Some(*layer);
        }
        out
    }

    pub fn iter(&self) -> impl Iterator<Item = &Shadow> {
        self.layers.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.layers[0].is_none()
    }

    pub fn faded(mut self, factor: f64) -> Self {
        for layer in self.layers.iter_mut().flatten() {
            layer.color = layer.color.with_alpha(factor);
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShadowScale {
    None,
    Xs2,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xl2,
    InsetXs2,
    InsetXs,
    InsetSm,
}

impl ShadowScale {
    pub const ALL: [ShadowScale; 11] = [
        Self::None,
        Self::Xs2,
        Self::Xs,
        Self::Sm,
        Self::Md,
        Self::Lg,
        Self::Xl,
        Self::Xl2,
        Self::InsetXs2,
        Self::InsetXs,
        Self::InsetSm,
    ];

    pub fn layers(self) -> ShadowLayers {
        let drop = |y: f64, blur: f64, spread: f64, alpha: f64| Shadow {
            offset: Point::new(0.0, y),
            blur,
            spread,
            color: Color::BLACK.with_alpha(alpha),
            inset: false,
        };
        let inset = |y: f64, blur: f64, alpha: f64| Shadow {
            inset: true,
            ..drop(y, blur, 0.0, alpha)
        };
        match self {
            Self::None => ShadowLayers::NONE,
            Self::Xs2 => ShadowLayers::new(&[drop(1.0, 0.0, 0.0, 0.05)]),
            Self::Xs => ShadowLayers::new(&[drop(1.0, 2.0, 0.0, 0.05)]),
            Self::Sm => ShadowLayers::new(&[drop(1.0, 3.0, 0.0, 0.1), drop(1.0, 2.0, -1.0, 0.1)]),
            Self::Md => ShadowLayers::new(&[drop(4.0, 6.0, -1.0, 0.1), drop(2.0, 4.0, -2.0, 0.1)]),
            Self::Lg => {
                ShadowLayers::new(&[drop(10.0, 15.0, -3.0, 0.1), drop(4.0, 6.0, -4.0, 0.1)])
            }
            Self::Xl => {
                ShadowLayers::new(&[drop(20.0, 25.0, -5.0, 0.1), drop(8.0, 10.0, -6.0, 0.1)])
            }
            Self::Xl2 => ShadowLayers::new(&[drop(25.0, 50.0, -12.0, 0.25)]),
            Self::InsetXs2 => ShadowLayers::new(&[inset(1.0, 0.0, 0.05)]),
            Self::InsetXs => ShadowLayers::new(&[inset(1.0, 1.0, 0.05)]),
            Self::InsetSm => ShadowLayers::new(&[inset(2.0, 4.0, 0.05)]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowTable([ShadowLayers; 11]);

impl ShadowTable {
    pub fn standard() -> Self {
        Self(ShadowScale::ALL.map(ShadowScale::layers))
    }

    pub fn get(&self, step: ShadowScale) -> ShadowLayers {
        self.0[step as usize]
    }

    #[must_use]
    pub fn with(mut self, step: ShadowScale, layers: ShadowLayers) -> Self {
        self.0[step as usize] = layers;
        self
    }

    pub fn is_valid(&self) -> bool {
        self.0.iter().flat_map(ShadowLayers::iter).all(|shadow| {
            shadow.offset.is_finite()
                && shadow.blur.is_finite()
                && shadow.blur >= 0.0
                && shadow.spread.is_finite()
        })
    }

    pub(crate) fn hash_into(&self, hasher: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for shadow in self.0.iter().flat_map(ShadowLayers::iter) {
            for value in [shadow.offset.x, shadow.offset.y, shadow.blur, shadow.spread] {
                value.to_bits().hash(hasher);
            }
            (shadow.color, shadow.inset).hash(hasher);
        }
    }
}

impl Default for ShadowTable {
    fn default() -> Self {
        Self::standard()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeSpec {
    pub family: FontFamily,
    pub size: f64,
    pub line_height: f64,
    pub weight: FontWeight,
    pub slant: FontSlant,
    pub tracking: f64,
}

impl TypeSpec {
    pub fn text_style(&self) -> TextStyle {
        TextStyle::new(self.family.name(), self.size)
            .with_weight(self.weight)
            .with_slant(self.slant)
            .with_line_height(self.line_height / (self.size * 1.2))
            .with_tracking(self.tracking)
    }

    pub fn with_weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    pub fn with_family(mut self, family: FontFamily) -> Self {
        self.family = family;
        self
    }

    pub fn with_tracking(mut self, tracking: Tracking) -> Self {
        self.tracking = tracking.em() * self.size;
        self
    }

    pub fn baseline(&self) -> f64 {
        (self.line_height - self.size * 1.2) / 2.0 + self.size * 0.95
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TextPreset {
    H1,
    H2,
    H3,
    H4,
    Paragraph,
    Lead,
    Large,
    Small,
    Muted,
    Blockquote,
    List,
    InlineCode,
}

impl TextPreset {
    pub const ALL: [TextPreset; 12] = [
        Self::H1,
        Self::H2,
        Self::H3,
        Self::H4,
        Self::Paragraph,
        Self::Lead,
        Self::Large,
        Self::Small,
        Self::Muted,
        Self::Blockquote,
        Self::List,
        Self::InlineCode,
    ];

    pub(crate) const fn rule(self) -> PresetRule {
        let rule = PresetRule {
            size: TextSize::Base,
            line_height: None,
            weight: FontWeight::REGULAR,
            tracking: Tracking::Normal,
            slant: FontSlant::Upright,
            mono: false,
            color: ColorRole::Foreground,
        };
        match self {
            Self::H1 => PresetRule {
                size: TextSize::Xl4,
                weight: FontWeight::EXTRABOLD,
                tracking: Tracking::Tight,
                ..rule
            },
            Self::H2 => PresetRule {
                size: TextSize::Xl3,
                weight: FontWeight::SEMIBOLD,
                tracking: Tracking::Tight,
                ..rule
            },
            Self::H3 => PresetRule {
                size: TextSize::Xl2,
                weight: FontWeight::SEMIBOLD,
                tracking: Tracking::Tight,
                ..rule
            },
            Self::H4 => PresetRule {
                size: TextSize::Xl,
                weight: FontWeight::SEMIBOLD,
                tracking: Tracking::Tight,
                ..rule
            },
            Self::Paragraph | Self::List => PresetRule {
                line_height: Some(28.0),
                ..rule
            },
            Self::Blockquote => PresetRule {
                slant: FontSlant::Italic,
                ..rule
            },
            Self::Lead => PresetRule {
                size: TextSize::Xl,
                color: ColorRole::MutedForeground,
                ..rule
            },
            Self::Large => PresetRule {
                size: TextSize::Lg,
                weight: FontWeight::SEMIBOLD,
                ..rule
            },
            Self::Small => PresetRule {
                size: TextSize::Sm,
                line_height: Some(14.0),
                weight: FontWeight::MEDIUM,
                ..rule
            },
            Self::Muted => PresetRule {
                size: TextSize::Sm,
                color: ColorRole::MutedForeground,
                ..rule
            },
            Self::InlineCode => PresetRule {
                size: TextSize::Sm,
                weight: FontWeight::SEMIBOLD,
                mono: true,
                ..rule
            },
        }
    }

    pub const fn color(self) -> ColorRole {
        self.rule().color
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PresetRule {
    pub size: TextSize,
    pub line_height: Option<f64>,
    pub weight: FontWeight,
    pub tracking: Tracking,
    pub slant: FontSlant,
    pub mono: bool,
    pub color: ColorRole,
}
