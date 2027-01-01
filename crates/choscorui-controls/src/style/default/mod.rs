mod chat;
mod data;
mod feedback;
mod form;
mod layout;
mod navigation;
mod overlay;

use super::{ControlKind, Corners, Edges, ResolvedStyle, Ring, StyleQuery, VisualState};
use choscorui_core::{
    Color, ColorRole, ColorScheme, DesignTokens, FontWeight, RadiusScale, ShadowLayers,
    ShadowScale, TextSize, TypeSpec,
};

pub(super) fn resolve(query: &StyleQuery, tokens: &DesignTokens) -> ResolvedStyle {
    use ControlKind::*;
    let cx = Cx {
        t: tokens,
        q: query,
    };
    match query.kind {
        Button | ButtonGroup | Checkbox | Combobox | DatePicker | Input | InputOtp | InputGroup
        | Label | RadioGroup | Select | NativeSelect | Slider | Switch | Textarea | Toggle
        | ToggleGroup | Field | Kbd => form::resolve(&cx),
        AlertDialog | Dialog | Sheet | Drawer | Popover | Tooltip | HoverCard | Menu | Menubar
        | Command => overlay::resolve(&cx),
        Tabs | Breadcrumb | Pagination | NavigationMenu | Sidebar | Toolbar | StatusBar | Dock => {
            navigation::resolve(&cx)
        }
        Table | Card | Badge | Avatar | Chart | Calendar | Carousel | ListView | Dial
        | NumericDisplay | ColorPicker => data::resolve(&cx),
        Alert | Toast | Progress | Skeleton | Spinner | Empty => feedback::resolve(&cx),
        Separator | Resizable | ScrollArea | AspectRatio | Collapsible | Accordion | Item
        | Typography | SizeGrip | Canvas | TextEditor => layout::resolve(&cx),
        Message | Bubble | Attachment | Marker | MessageScroller | Questionnaire => {
            chat::resolve(&cx)
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Cx<'a> {
    pub t: &'a DesignTokens,
    pub q: &'a StyleQuery,
}

impl Cx<'_> {
    pub fn dark(&self) -> bool {
        self.t.scheme == ColorScheme::Dark
    }

    pub fn s(&self) -> VisualState {
        self.q.state
    }

    pub fn c(&self, role: ColorRole) -> Color {
        self.t.color(role)
    }

    pub fn a(&self, role: ColorRole, alpha: f64) -> Color {
        self.t.color(role).with_alpha(alpha)
    }

    pub fn pick<T>(&self, light: T, dark: T) -> T {
        if self.dark() { dark } else { light }
    }

    pub fn sp(&self, units: f64) -> f64 {
        self.t.space(units)
    }

    pub fn r(&self, step: RadiusScale) -> f64 {
        self.t.radius(step)
    }

    pub fn text(&self, size: TextSize, weight: FontWeight) -> TypeSpec {
        self.t.text(size, weight)
    }

    pub fn shadow(&self, step: ShadowScale) -> ShadowLayers {
        self.t.shadow(step)
    }

    pub fn base(&self) -> ResolvedStyle {
        ResolvedStyle::new(self.t)
    }

    pub fn motion(&self, ms: u32) -> u32 {
        if self.t.motion.reduced { 0 } else { ms }
    }

    pub fn ring(&self, width: f64, color: Color) -> Option<Ring> {
        Some(Ring { width, color })
    }

    pub fn invalid_ring(&self) -> Option<Ring> {
        self.ring(
            self.t.ring_width,
            self.a(ColorRole::Destructive, self.pick(0.2, 0.4)),
        )
    }

    pub fn focus_ring(&self) -> Option<Ring> {
        self.ring(
            self.t.ring_width,
            self.t.ring_color(self.c(ColorRole::Ring)),
        )
    }
}

pub(super) fn focus(style: &mut ResolvedStyle, cx: &Cx) {
    if cx.s().focus_visible() {
        style.border = cx.c(ColorRole::Ring);
        style.ring = cx.focus_ring();
    }
}

pub(super) fn field_invalid(style: &mut ResolvedStyle, cx: &Cx) {
    if cx.s().invalid() {
        style.border = cx.c(ColorRole::Destructive);
        if !cx.s().focus_visible() {
            style.ring = cx.invalid_ring();
        }
    }
}

pub(super) fn choice_invalid(style: &mut ResolvedStyle, cx: &Cx) {
    if cx.s().invalid() {
        style.border = cx.c(ColorRole::Destructive);
        style.shadow = ShadowLayers::NONE;
        if !cx.s().focus_visible() {
            style.ring = None;
        }
    }
}

pub(super) const DISABLED_OPACITY: f64 = 0.5;

pub(super) fn disabled(style: &mut ResolvedStyle, cx: &Cx) {
    if cx.s().disabled() {
        style.opacity = DISABLED_OPACITY;
        style.cursor = super::Cursor::Arrow;
    }
}

pub(super) fn text_selection(cx: &Cx) -> ResolvedStyle {
    let mut style = cx.base();
    let (role, alpha) = if cx.s().focused() {
        (ColorRole::Primary, 0.25)
    } else {
        (ColorRole::Foreground, 0.1)
    };
    style.background = cx.a(role, alpha).into();
    style
}

pub(super) fn field_states(style: &mut ResolvedStyle, cx: &Cx) {
    focus(style, cx);
    field_invalid(style, cx);
    disabled(style, cx);
}

pub(super) fn field_box(cx: &Cx) -> ResolvedStyle {
    let mut style = cx.base();
    style.border = cx.c(ColorRole::Input);
    style.border_width = cx.t.border_width;
    style.background = cx
        .pick(Color::TRANSPARENT, cx.a(ColorRole::Input, 0.3))
        .into();
    style.radius = Corners::all(cx.r(RadiusScale::Md));
    style.shadow = cx.shadow(ShadowScale::Xs);
    style.min_height = cx.sp(9.0);
    style.padding = Edges::axes(cx.sp(2.5), cx.sp(1.0));
    style
}

pub(super) fn surface(cx: &Cx, radius: RadiusScale) -> ResolvedStyle {
    let mut style = cx.base();
    style.background = cx.c(ColorRole::Popover).into();
    style.foreground = cx.c(ColorRole::PopoverForeground);
    style.ring = cx.ring(1.0, cx.a(ColorRole::Foreground, 0.1));
    style.radius = Corners::all(cx.r(radius));
    style.shadow = cx.shadow(ShadowScale::Md);
    style.motion_ms = cx.motion(100);
    style
}

pub(super) fn list_item(cx: &Cx, destructive: bool) -> ResolvedStyle {
    let mut style = cx.base();
    style.radius = Corners::all(cx.r(RadiusScale::Sm));
    style.gap = cx.sp(2.0);
    style.padding = Edges {
        inline_start: cx.sp(2.0),
        inline_end: cx.sp(2.0),
        block_start: cx.sp(1.5),
        block_end: cx.sp(1.5),
    };
    style.min_height = cx.sp(8.0);
    if destructive {
        style.foreground = cx.c(ColorRole::Destructive);
        if cx.s().highlighted() {
            style.background = cx.a(ColorRole::Destructive, cx.pick(0.1, 0.2)).into();
        }
    } else if cx.s().highlighted() {
        style.background = cx.c(ColorRole::Accent).into();
        style.foreground = cx.c(ColorRole::AccentForeground);
    }
    disabled(&mut style, cx);
    style
}

pub(super) fn group_label(cx: &Cx) -> ResolvedStyle {
    let mut style = cx.base();
    style.foreground = cx.c(ColorRole::MutedForeground);
    style.padding = Edges::axes(cx.sp(2.0), cx.sp(1.5));
    style.text = cx.text(TextSize::Xs, FontWeight::NORMAL);
    style
}

pub(super) fn rule(cx: &Cx, margin: f64) -> ResolvedStyle {
    let mut style = cx.base();
    style.background = cx.c(ColorRole::Border).into();
    style.min_height = 1.0;
    style.min_width = 1.0;
    style.padding = Edges::axes(-cx.sp(1.0), margin);
    style
}

pub(super) fn muted_text(cx: &Cx, size: TextSize) -> ResolvedStyle {
    let mut style = cx.base();
    style.foreground = cx.c(ColorRole::MutedForeground);
    style.text = cx.text(size, FontWeight::NORMAL);
    style
}

pub(super) fn text(cx: &Cx, role: ColorRole, size: TextSize, weight: FontWeight) -> ResolvedStyle {
    let mut style = cx.base();
    style.foreground = cx.c(role);
    style.text = cx.text(size, weight);
    style
}
