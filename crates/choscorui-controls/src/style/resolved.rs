use choscorui_core::{
    Color, CursorShape, DesignTokens, FontWeight, Paint, ShadowLayers, TextSize, TypeSpec,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub inline_start: f64,
    pub inline_end: f64,
    pub block_start: f64,
    pub block_end: f64,
}

impl Edges {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn all(value: f64) -> Self {
        Self::axes(value, value)
    }

    pub const fn axes(inline: f64, block: f64) -> Self {
        Self {
            inline_start: inline,
            inline_end: inline,
            block_start: block,
            block_end: block,
        }
    }

    pub fn horizontal(&self) -> f64 {
        self.inline_start + self.inline_end
    }

    pub fn vertical(&self) -> f64 {
        self.block_start + self.block_end
    }

    pub fn left_right(&self, rtl: bool) -> (f64, f64) {
        if rtl {
            (self.inline_end, self.inline_start)
        } else {
            (self.inline_start, self.inline_end)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    pub top_start: f64,
    pub top_end: f64,
    pub bottom_end: f64,
    pub bottom_start: f64,
}

impl Corners {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn all(radius: f64) -> Self {
        Self {
            top_start: radius,
            top_end: radius,
            bottom_end: radius,
            bottom_start: radius,
        }
    }

    pub fn is_uniform(&self) -> bool {
        self.top_start == self.top_end
            && self.top_end == self.bottom_end
            && self.bottom_end == self.bottom_start
    }

    pub fn physical(&self, rtl: bool) -> [f64; 4] {
        if rtl {
            [
                self.top_end,
                self.top_start,
                self.bottom_start,
                self.bottom_end,
            ]
        } else {
            [
                self.top_start,
                self.top_end,
                self.bottom_end,
                self.bottom_start,
            ]
        }
    }

    #[must_use]
    pub fn square_start(mut self) -> Self {
        self.top_start = 0.0;
        self.bottom_start = 0.0;
        self
    }

    #[must_use]
    pub fn square_end(mut self) -> Self {
        self.top_end = 0.0;
        self.bottom_end = 0.0;
        self
    }

    #[must_use]
    pub fn square_top(mut self) -> Self {
        self.top_start = 0.0;
        self.top_end = 0.0;
        self
    }

    #[must_use]
    pub fn square_bottom(mut self) -> Self {
        self.bottom_start = 0.0;
        self.bottom_end = 0.0;
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Sides {
    pub block_start: bool,
    pub inline_end: bool,
    pub block_end: bool,
    pub inline_start: bool,
}

impl Sides {
    pub const ALL: Self = Self {
        block_start: true,
        inline_end: true,
        block_end: true,
        inline_start: true,
    };
    pub const NONE: Self = Self {
        block_start: false,
        inline_end: false,
        block_end: false,
        inline_start: false,
    };
    pub const BOTTOM: Self = Self {
        block_end: true,
        ..Self::NONE
    };
    pub const TOP: Self = Self {
        block_start: true,
        ..Self::NONE
    };
    pub const START: Self = Self {
        inline_start: true,
        ..Self::NONE
    };
    pub const END: Self = Self {
        inline_end: true,
        ..Self::NONE
    };

    pub fn is_all(&self) -> bool {
        *self == Self::ALL
    }
}

impl Default for Sides {
    fn default() -> Self {
        Self::ALL
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub width: f64,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Cursor {
    #[default]
    Auto,
    Arrow,
    Text,
    Pointer,
    ResizeHorizontal,
    ResizeVertical,
    ResizeDiagonalEnd,
    ResizeDiagonalStart,
    Grab,
    NotAllowed,
}

impl Cursor {
    pub fn shape(self, rtl: bool) -> CursorShape {
        let diagonal = |end: bool| {
            if end != rtl {
                CursorShape::ResizeNorthWestSouthEast
            } else {
                CursorShape::ResizeNorthEastSouthWest
            }
        };
        match self {
            Self::Auto | Self::Arrow => CursorShape::Arrow,
            Self::Text => CursorShape::IBeam,
            Self::Pointer => CursorShape::PointingHand,
            Self::ResizeHorizontal => CursorShape::ResizeLeftRight,
            Self::ResizeVertical => CursorShape::ResizeUpDown,
            Self::ResizeDiagonalEnd => diagonal(true),
            Self::ResizeDiagonalStart => diagonal(false),
            Self::Grab => CursorShape::OpenHand,
            Self::NotAllowed => CursorShape::NotAllowed,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStyle {
    pub background: Paint,
    pub foreground: Color,
    pub border: Color,
    pub border_width: f64,
    pub border_sides: Sides,
    pub radius: Corners,
    pub shadow: ShadowLayers,
    pub ring: Option<Ring>,
    pub padding: Edges,
    pub min_height: f64,
    pub min_width: f64,
    pub max_width: f64,
    pub gap: f64,
    pub text: TypeSpec,
    pub underline: bool,
    pub icon_size: f64,
    pub opacity: f64,
    pub offset_y: f64,
    pub cursor: Cursor,
    pub backdrop_blur: f64,
    pub motion_ms: u32,
}

impl ResolvedStyle {
    pub fn new(tokens: &DesignTokens) -> Self {
        Self {
            background: Paint::Solid(Color::TRANSPARENT),
            foreground: tokens.color(choscorui_core::ColorRole::Foreground),
            border: Color::TRANSPARENT,
            border_width: 0.0,
            border_sides: Sides::ALL,
            radius: Corners::ZERO,
            shadow: ShadowLayers::NONE,
            ring: None,
            padding: Edges::ZERO,
            min_height: 0.0,
            min_width: 0.0,
            max_width: f64::INFINITY,
            gap: 0.0,
            text: tokens.text(TextSize::Sm, FontWeight::NORMAL),
            underline: false,
            icon_size: 16.0,
            opacity: 1.0,
            offset_y: 0.0,
            cursor: Cursor::Auto,
            backdrop_blur: 0.0,
            motion_ms: if tokens.motion.reduced {
                0
            } else {
                tokens.motion.duration_ms
            },
        }
    }

    pub fn has_background(&self) -> bool {
        !self.background.is_transparent()
    }

    pub fn has_border(&self) -> bool {
        self.border_width > 0.0 && self.border.alpha > 0
    }
}
