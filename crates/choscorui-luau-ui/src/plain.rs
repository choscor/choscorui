use choscorui::ControlKind;
use choscorui::controls::{
    Corners, Cursor, DefaultRecipe, Edges, Recipe, ResolvedStyle, Ring, Slot, StyleQuery,
};
use choscorui::core::{BaseColor, Color, ColorRole, ColorScheme, DesignTokens, ShadowLayers};

pub(crate) const COLORS: [(&str, ColorRole); 4] = [
    ("background", ColorRole::Background),
    ("foreground", ColorRole::Foreground),
    ("focus", ColorRole::Ring),
    ("selection", ColorRole::Primary),
];

const MARK: f64 = 16.0;
const LINE: f64 = 1.0;
const FAINT: f64 = 0.3;
const SOFT: f64 = 0.6;

pub(crate) fn parts(control: &str) -> &'static [(&'static str, Slot)] {
    match control {
        "TextField" => &[("placeholder", Slot::Placeholder), ("icon", Slot::Icon)],
        "TextEditor" => &[
            ("placeholder", Slot::Placeholder),
            ("selection", Slot::Range),
        ],
        "Checkbox" => &[("label", Slot::Label)],
        "Toggle" => &[("thumb", Slot::Thumb), ("label", Slot::Label)],
        "Slider" => &[("fill", Slot::Range), ("thumb", Slot::Thumb)],
        "Picker" => &[
            ("value", Slot::Value),
            ("placeholder", Slot::Placeholder),
            ("icon", Slot::Icon),
            ("menu", Slot::Content),
            ("item", Slot::Item),
            ("check", Slot::ItemIndicator),
            ("scrollUp", Slot::Previous),
            ("scrollDown", Slot::Next),
        ],
        "ComboBox" => &[
            ("value", Slot::Value),
            ("placeholder", Slot::Placeholder),
            ("menu", Slot::Content),
            ("item", Slot::Item),
            ("check", Slot::ItemIndicator),
        ],
        "RadioGroup" => &[("mark", Slot::Indicator), ("label", Slot::Label)],
        "Tabs" => &[("tab", Slot::Trigger), ("indicator", Slot::Indicator)],
        "Dial" => &[
            ("track", Slot::Track),
            ("fill", Slot::Range),
            ("thumb", Slot::Thumb),
        ],
        "Calendar" => &[
            ("caption", Slot::Caption),
            ("weekday", Slot::Weekday),
            ("day", Slot::Day),
            ("range", Slot::Range),
            ("previous", Slot::Previous),
            ("next", Slot::Next),
        ],
        "DatePicker" => &[("placeholder", Slot::Placeholder), ("menu", Slot::Content)],
        "Avatar" => &[("initials", Slot::Fallback)],
        "Alert" => &[
            ("title", Slot::Title),
            ("text", Slot::Description),
            ("icon", Slot::Icon),
        ],
        "EmptyState" => &[
            ("title", Slot::Title),
            ("text", Slot::Description),
            ("icon", Slot::Media),
        ],
        "Breadcrumb" => &[
            ("link", Slot::Link),
            ("current", Slot::Item),
            ("separator", Slot::Separator),
        ],
        "Pagination" => &[
            ("page", Slot::Link),
            ("previous", Slot::Previous),
            ("next", Slot::Next),
        ],
        "Carousel" => &[("previous", Slot::Previous), ("next", Slot::Next)],
        "Accordion" => &[
            ("title", Slot::Trigger),
            ("text", Slot::Content),
            ("icon", Slot::Icon),
        ],
        "GroupBox" => &[("title", Slot::Title)],
        "Field" => &[
            ("label", Slot::Label),
            ("description", Slot::Description),
            ("error", Slot::Error),
        ],
        "SplitView" => &[("handle", Slot::Handle), ("grip", Slot::Thumb)],
        "Table" => &[
            ("header", Slot::HeaderCell),
            ("row", Slot::Row),
            ("cell", Slot::Cell),
        ],
        "Tree" => &[("row", Slot::Row), ("arrow", Slot::Indicator)],
        "CommandList" => &[
            ("field", Slot::Input),
            ("title", Slot::GroupLabel),
            ("item", Slot::Item),
            ("shortcut", Slot::Shortcut),
        ],
        "Toast" => &[
            ("title", Slot::Title),
            ("text", Slot::Description),
            ("icon", Slot::Icon),
            ("action", Slot::Action),
            ("close", Slot::Close),
        ],
        "Progress" => &[("fill", Slot::Indicator)],
        "Dialog" | "Sheet" | "Drawer" => &[("backdrop", Slot::Overlay)],
        "Tooltip" => &[("arrow", Slot::Indicator)],
        "Menu" => &[("item", Slot::Item), ("separator", Slot::Separator)],
        _ => &[],
    }
}

pub(crate) fn root(kind: ControlKind) -> Slot {
    match kind {
        ControlKind::Select | ControlKind::Combobox => Slot::Trigger,
        ControlKind::ToggleGroup | ControlKind::InputOtp => Slot::Item,
        ControlKind::Tabs => Slot::Group,
        ControlKind::Progress | ControlKind::Slider => Slot::Track,
        _ => Slot::Root,
    }
}

pub(crate) fn tokens(scheme: ColorScheme, custom: impl Fn(&str) -> Option<Color>) -> DesignTokens {
    let fallback = |name: &str| match (name, scheme) {
        ("background", ColorScheme::Light) | ("foreground", ColorScheme::Dark) => Color::WHITE,
        ("background", ColorScheme::Dark) => Color::rgb8(0x1e, 0x1e, 0x1e),
        ("foreground", ColorScheme::Light) => Color::BLACK,
        _ => Color::rgb8(0x0a, 0x84, 0xff),
    };
    let color = |name: &str| custom(name).unwrap_or_else(|| fallback(name));
    let (background, foreground) = (color("background"), color("foreground"));
    let mut tokens = DesignTokens::new(BaseColor::Neutral, scheme);
    for role in ColorRole::ALL {
        let derived = match role {
            ColorRole::Background
            | ColorRole::Card
            | ColorRole::Popover
            | ColorRole::Sidebar
            | ColorRole::PrimaryForeground
            | ColorRole::SidebarPrimaryForeground => background,
            ColorRole::Primary => color("selection"),
            ColorRole::Ring | ColorRole::SidebarRing => color("focus"),
            ColorRole::MutedForeground => background.mix(foreground, SOFT),
            ColorRole::Secondary
            | ColorRole::Muted
            | ColorRole::Accent
            | ColorRole::SidebarAccent
            | ColorRole::Border
            | ColorRole::Input
            | ColorRole::SidebarBorder => background.mix(foreground, 0.15),
            ColorRole::Destructive
            | ColorRole::Chart1
            | ColorRole::Chart2
            | ColorRole::Chart3
            | ColorRole::Chart4
            | ColorRole::Chart5 => continue,
            _ => foreground,
        };
        tokens.palette.set(role, derived);
    }
    tokens
}

const fn has_own_shape(kind: ControlKind) -> bool {
    matches!(
        kind,
        ControlKind::Button
            | ControlKind::Input
            | ControlKind::Textarea
            | ControlKind::Checkbox
            | ControlKind::Switch
            | ControlKind::Slider
            | ControlKind::Select
            | ControlKind::Progress
            | ControlKind::Spinner
            | ControlKind::Separator
            | ControlKind::Dialog
            | ControlKind::Tooltip
            | ControlKind::Menu
    )
}

fn bare(query: &StyleQuery, tokens: &DesignTokens) -> ResolvedStyle {
    let mut style = DefaultRecipe
        .resolve(query, tokens)
        .unwrap_or_else(|| ResolvedStyle::new(tokens));
    let round = matches!(query.kind, ControlKind::RadioGroup | ControlKind::Dial);
    if !round {
        style.radius = Corners::ZERO;
    }
    style.shadow = ShadowLayers::NONE;
    style.motion_ms = 0;
    style
}

pub(crate) fn resolve(query: &StyleQuery, tokens: &DesignTokens) -> ResolvedStyle {
    if !has_own_shape(query.kind) {
        return bare(query, tokens);
    }
    let mut style = ResolvedStyle::new(tokens);
    style.motion_ms = 0;
    shape(query, tokens, &mut style);
    let slider = query.kind == ControlKind::Slider;
    let focused = if slider {
        Slot::Thumb
    } else {
        root(query.kind)
    };
    if query.slot == focused && query.state.focus_visible() {
        style.ring = Some(Ring {
            width: 2.0,
            color: tokens.color(ColorRole::Ring),
        });
    }
    if (slider || query.slot == root(query.kind)) && query.state.disabled() {
        style.opacity = 0.5;
    }
    style
}

fn shape(query: &StyleQuery, tokens: &DesignTokens, style: &mut ResolvedStyle) {
    let foreground = tokens.color(ColorRole::Foreground);
    let background = tokens.color(ColorRole::Background);
    match (query.kind, query.slot) {
        (_, Slot::Placeholder) => style.foreground = tokens.color(ColorRole::MutedForeground),
        (ControlKind::Input | ControlKind::Textarea, Slot::Root) => {
            style.cursor = Cursor::Text;
        }
        (ControlKind::Textarea, Slot::Range) => {
            style.background = tokens.color(ColorRole::Primary).with_alpha(0.25).into();
        }
        (ControlKind::Checkbox, Slot::Root) => {
            (style.min_width, style.min_height) = (MARK, MARK);
            (style.border, style.border_width) = (foreground, LINE);
        }
        (ControlKind::Checkbox | ControlKind::Switch, Slot::Label) => style.gap = 8.0,
        (ControlKind::Switch, Slot::Root) => {
            (style.min_width, style.min_height) = (2.0 * MARK, MARK);
            (style.border, style.border_width) = (foreground, LINE);
            if query.state.checked() {
                style.background = foreground.with_alpha(FAINT).into();
            }
        }
        (ControlKind::Switch, Slot::Thumb) => {
            (style.min_width, style.min_height) = (MARK - 6.0, MARK - 6.0);
            style.background = foreground.into();
        }
        (ControlKind::Slider, Slot::Root) => style.min_width = 160.0,
        (ControlKind::Slider, Slot::Track) => {
            (style.min_width, style.min_height) = (2.0, 2.0);
            style.background = foreground.with_alpha(FAINT).into();
        }
        (ControlKind::Slider, Slot::Range) | (ControlKind::Progress, Slot::Indicator) => {
            style.background = foreground.into();
        }
        (ControlKind::Slider, Slot::Thumb) => {
            (style.min_width, style.min_height) = (MARK / 2.0, MARK);
            style.background = foreground.into();
        }
        (ControlKind::Progress, Slot::Track) => {
            style.min_height = 4.0;
            style.background = foreground.with_alpha(FAINT).into();
        }
        (ControlKind::Spinner, _) => {
            style.motion_ms = if tokens.motion.reduced { 0 } else { 1000 };
        }
        (ControlKind::Separator, _) | (ControlKind::Menu, Slot::Separator) => {
            (style.min_width, style.min_height) = (LINE, LINE);
            style.background = foreground.with_alpha(FAINT).into();
        }
        (ControlKind::Button, _) | (ControlKind::Select, Slot::Trigger) => style.gap = 4.0,
        (ControlKind::Select, Slot::Item) => {
            style.padding = Edges {
                inline_end: MARK,
                ..Edges::ZERO
            };
            if query.state.highlighted() {
                style.background = foreground.with_alpha(0.15).into();
            }
        }
        (ControlKind::Menu, Slot::Content) => style.min_width = 128.0,
        (ControlKind::Menu, Slot::Item) => {
            style.padding = Edges::axes(8.0, 2.0);
            if query.state.highlighted() {
                style.background = foreground.with_alpha(0.15).into();
            }
            if query.state.disabled() {
                style.opacity = 0.5;
            }
        }
        (ControlKind::Select, Slot::ItemIndicator) => style.min_width = MARK,
        (ControlKind::Select, Slot::Previous | Slot::Next) => {
            style.min_height = MARK;
            style.background = background.into();
        }
        (ControlKind::Select, Slot::Content)
        | (ControlKind::Dialog | ControlKind::Tooltip | ControlKind::Menu, Slot::Root) => {
            style.background = background.into();
            (style.border, style.border_width) = (foreground.with_alpha(FAINT), LINE);
            if query.kind == ControlKind::Dialog {
                style.max_width = 448.0;
            }
            if query.kind == ControlKind::Tooltip {
                style.max_width = 320.0;
            }
        }
        (ControlKind::Dialog, Slot::Overlay) => {
            style.background = Color::BLACK.with_alpha(FAINT).into();
        }
        _ => {}
    }
}
