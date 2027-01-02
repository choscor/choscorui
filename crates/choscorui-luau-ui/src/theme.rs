use crate::parse::{self, Parsed, check_fields, field};
use crate::plain;
use crate::problem::{Problem, unknown};
use crate::script::site_of;
use choscorui::compose::view::Fill;
use choscorui::controls::{
    Corners, Edges, Recipe, ResolvedStyle, Ring, Slot, StyleQuery, VisualState,
};
use choscorui::core::{
    Color, ColorRole, ColorScheme, Contrast, DesignTokens, FontWeight, ShadowScale, TextPreset,
};
use choscorui::{ControlKind, Property, Runtime};
use choscorui_luau::mlua::{Table, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) const CONTROLS: [(&str, ControlKind); 44] = [
    ("Button", ControlKind::Button),
    ("TextField", ControlKind::Input),
    ("TextEditor", ControlKind::Textarea),
    ("Checkbox", ControlKind::Checkbox),
    ("Toggle", ControlKind::Switch),
    ("Slider", ControlKind::Slider),
    ("Picker", ControlKind::Select),
    ("ComboBox", ControlKind::Combobox),
    ("RadioGroup", ControlKind::RadioGroup),
    ("Tabs", ControlKind::Tabs),
    ("ToggleButton", ControlKind::Toggle),
    ("ToggleGroup", ControlKind::ToggleGroup),
    ("Dial", ControlKind::Dial),
    ("CodeField", ControlKind::InputOtp),
    ("ColorPicker", ControlKind::ColorPicker),
    ("Calendar", ControlKind::Calendar),
    ("DatePicker", ControlKind::DatePicker),
    ("Badge", ControlKind::Badge),
    ("Avatar", ControlKind::Avatar),
    ("Keys", ControlKind::Kbd),
    ("Skeleton", ControlKind::Skeleton),
    ("Alert", ControlKind::Alert),
    ("EmptyState", ControlKind::Empty),
    ("Breadcrumb", ControlKind::Breadcrumb),
    ("Pagination", ControlKind::Pagination),
    ("Carousel", ControlKind::Carousel),
    ("Accordion", ControlKind::Accordion),
    ("GroupBox", ControlKind::Card),
    ("Field", ControlKind::Field),
    ("SplitView", ControlKind::Resizable),
    ("Toast", ControlKind::Toast),
    ("Table", ControlKind::Table),
    ("Tree", ControlKind::ListView),
    ("Chart", ControlKind::Chart),
    ("CommandList", ControlKind::Command),
    ("Progress", ControlKind::Progress),
    ("Spinner", ControlKind::Spinner),
    ("Divider", ControlKind::Separator),
    ("Dialog", ControlKind::Dialog),
    ("Sheet", ControlKind::Sheet),
    ("Drawer", ControlKind::Drawer),
    ("Popover", ControlKind::Popover),
    ("Tooltip", ControlKind::Tooltip),
    ("Menu", ControlKind::Menu),
];

pub(crate) fn styled_as(kind: &str) -> &str {
    match kind {
        "NumberField" | "TimeField" | "ShortcutField" => "TextField",
        "RangeSlider" => "Slider",
        kind => kind,
    }
}

pub(crate) const PLAIN: [&str; 4] = ["Text", "VStack", "HStack", "ZStack"];

const STATES: [(&str, VisualState); 8] = [
    ("checked", VisualState::CHECKED),
    ("selected", VisualState::SELECTED),
    ("open", VisualState::OPEN),
    ("invalid", VisualState::INVALID),
    ("hover", VisualState::HOVERED),
    ("focused", VisualState::FOCUS_VISIBLE),
    ("pressed", VisualState::PRESSED),
    ("disabled", VisualState::DISABLED),
];

const PROPERTIES: [&str; 18] = [
    "background",
    "foreground",
    "borderColor",
    "borderWidth",
    "outlineColor",
    "outlineWidth",
    "radius",
    "shadow",
    "padding",
    "gap",
    "minWidth",
    "maxWidth",
    "minHeight",
    "font",
    "weight",
    "iconSize",
    "opacity",
    "transition",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shade {
    Role(ColorRole),
    Pair { light: Color, dark: Color },
}

impl Shade {
    fn resolve(self, tokens: &DesignTokens) -> Color {
        match self {
            Self::Role(role) => tokens.color(role),
            Self::Pair { light, dark } => match tokens.scheme {
                ColorScheme::Light => light,
                ColorScheme::Dark => dark,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Patch {
    background: Option<Shade>,
    foreground: Option<Shade>,
    border_color: Option<Shade>,
    border_width: Option<f64>,
    outline_color: Option<Shade>,
    outline_width: Option<f64>,
    radius: Option<f64>,
    shadow: Option<ShadowScale>,
    padding: Option<(Option<f64>, Option<f64>)>,
    gap: Option<f64>,
    min_width: Option<f64>,
    max_width: Option<f64>,
    min_height: Option<f64>,
    font: Option<TextPreset>,
    weight: Option<FontWeight>,
    icon_size: Option<f64>,
    opacity: Option<f64>,
    transition: Option<f64>,
}

impl Patch {
    fn parse(table: &Table, colors: &Colors) -> Parsed<Self> {
        let shade = |value: &Value| colors.shade(&parse::text(value)?);
        Ok(Self {
            background: field(table, "background", shade)?,
            foreground: field(table, "foreground", shade)?,
            border_color: field(table, "borderColor", shade)?,
            border_width: field(table, "borderWidth", parse::length)?,
            outline_color: field(table, "outlineColor", shade)?,
            outline_width: field(table, "outlineWidth", parse::length)?,
            radius: field(table, "radius", parse::length)?,
            shadow: field(table, "shadow", parse::shadow)?,
            padding: field(table, "padding", padding)?,
            gap: field(table, "gap", parse::length)?,
            min_width: field(table, "minWidth", parse::length)?,
            max_width: field(table, "maxWidth", parse::length)?,
            min_height: field(table, "minHeight", parse::length)?,
            font: field(table, "font", parse::font)?,
            weight: field(table, "weight", parse::weight)?,
            icon_size: field(table, "iconSize", parse::length)?,
            opacity: field(table, "opacity", parse::length)?,
            transition: field(table, "transition", parse::length)?,
        })
    }

    fn apply(&self, style: &mut ResolvedStyle, tokens: &DesignTokens) {
        if tokens.contrast != Contrast::High {
            if let Some(shade) = self.background {
                style.background = shade.resolve(tokens).into();
            }
            if let Some(shade) = self.foreground {
                style.foreground = shade.resolve(tokens);
            }
            if let Some(shade) = self.border_color {
                style.border = shade.resolve(tokens);
                style.border_width = style.border_width.max(tokens.border_width);
            }
        }
        if let Some(width) = self.border_width {
            style.border_width = width;
        }
        if self.outline_color.is_some() || self.outline_width.is_some() {
            let current = style.ring.unwrap_or(Ring {
                width: 1.0,
                color: tokens.color(ColorRole::Ring),
            });
            let shade = self
                .outline_color
                .filter(|_| tokens.contrast != Contrast::High);
            style.ring = Some(Ring {
                width: self.outline_width.unwrap_or(current.width),
                color: shade.map_or(current.color, |shade| shade.resolve(tokens)),
            });
        }
        if let Some(shadow) = self.shadow {
            style.shadow = tokens.shadow(shadow);
        }
        if let Some(width) = self.max_width {
            style.max_width = width;
        }
        if let Some(size) = self.icon_size {
            style.icon_size = size;
        }
        if let Some(seconds) = self.transition.filter(|_| !tokens.motion.reduced) {
            style.motion_ms = (seconds * 1000.0).round() as u32;
        }
        if let Some(radius) = self.radius {
            style.radius = Corners::all(radius);
        }
        if let Some((horizontal, vertical)) = self.padding {
            style.padding = Edges::axes(
                horizontal.unwrap_or(style.padding.inline_start),
                vertical.unwrap_or(style.padding.block_start),
            );
        }
        if let Some(gap) = self.gap {
            style.gap = gap;
        }
        if let Some(width) = self.min_width {
            style.min_width = width;
        }
        if let Some(height) = self.min_height {
            style.min_height = height;
        }
        if let Some(font) = self.font {
            style.text = tokens.preset(font);
        }
        if let Some(weight) = self.weight {
            style.text = style.text.with_weight(weight);
        }
        if let Some(opacity) = self.opacity {
            style.opacity = opacity.min(1.0);
        }
    }
}

fn padding(value: &Value) -> Parsed<(Option<f64>, Option<f64>)> {
    let Value::Table(table) = value else {
        let all = parse::length(value)?;
        return Ok((Some(all), Some(all)));
    };
    if let Some(problem) = check_fields("padding field", table, &["horizontal", "vertical"])
        .into_iter()
        .next()
    {
        return Err(problem);
    }
    Ok((
        field(table, "horizontal", parse::length)?,
        field(table, "vertical", parse::length)?,
    ))
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Rule {
    rest: Patch,
    states: Vec<(VisualState, Patch)>,
    parts: HashMap<String, Rule>,
}

impl Rule {
    fn parse(table: &Table, colors: &Colors, control: Option<&str>) -> Parsed<Self> {
        let mut known: Vec<&str> = PROPERTIES.to_vec();
        known.extend(STATES.iter().map(|(name, _)| *name));
        if control.is_some() {
            known.push("parts");
        }
        if let Some(problem) = check_fields("style property", table, &known)
            .into_iter()
            .next()
        {
            return Err(problem);
        }
        let mut states = Vec::new();
        for (name, state) in STATES {
            let patch = field(table, name, |value| {
                let Value::Table(table) = value else {
                    return Err("expected a table of style properties".to_owned());
                };
                match check_fields("style property", table, &PROPERTIES)
                    .into_iter()
                    .next()
                {
                    Some(problem) => Err(problem),
                    None => Patch::parse(table, colors),
                }
            })?;
            states.extend(patch.map(|patch| (state, patch)));
        }
        let mut parts = HashMap::new();
        if let Ok(Some(table)) = table.raw_get::<Option<Table>>("parts") {
            let slots = plain::parts(control.unwrap_or_default());
            for (name, part) in table.pairs::<String, Table>().flatten() {
                if !slots.iter().any(|(slot, _)| *slot == name) {
                    return Err(unknown("part", &name, slots.iter().map(|(slot, _)| *slot)));
                }
                let rule = Self::parse(&part, colors, None)
                    .map_err(|error| format!("parts.{name}: {error}"))?;
                parts.insert(name, rule);
            }
        }
        Ok(Self {
            rest: Patch::parse(table, colors)?,
            states,
            parts,
        })
    }

    fn inherited(&self, slot: Slot) -> Patch {
        let text = matches!(
            slot,
            Slot::Value | Slot::Placeholder | Slot::Label | Slot::Item
        );
        Patch {
            font: self.rest.font.filter(|_| text),
            weight: self.rest.weight.filter(|_| text),
            foreground: self
                .rest
                .foreground
                .filter(|_| matches!(slot, Slot::Value | Slot::Icon)),
            ..Patch::default()
        }
    }

    fn part(&self, control: &str, query: &StyleQuery) -> Option<&Self> {
        if query.slot == plain::root(query.kind) {
            return Some(self);
        }
        let (name, _) = plain::parts(control)
            .iter()
            .find(|(_, slot)| *slot == query.slot)?;
        self.parts.get(*name)
    }

    fn apply(
        &self,
        control: &str,
        query: &StyleQuery,
        style: &mut ResolvedStyle,
        tokens: &DesignTokens,
    ) {
        if query.slot != plain::root(query.kind) {
            self.inherited(query.slot).apply(style, tokens);
        }
        let Some(rule) = self.part(control, query) else {
            return;
        };
        rule.rest.apply(style, tokens);
        for (state, patch) in &rule.states {
            if query.state.contains(*state) {
                patch.apply(style, tokens);
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Colors(HashMap<String, (Color, Color)>);

impl Colors {
    fn parse(table: &Table) -> Parsed<Self> {
        let mut colors = HashMap::new();
        for (name, value) in table.pairs::<String, Value>().flatten() {
            let named = |error: String| format!("colors.{name}: {error}");
            let pair = match &value {
                Value::Table(pair) => {
                    let tone = |key| {
                        field(pair, key, |value| parse::hex(&parse::text(value)?))
                            .and_then(|color| color.ok_or(format!("{key} is missing")))
                            .map_err(named)
                    };
                    (tone("light")?, tone("dark")?)
                }
                value => {
                    let color = parse::text(value)
                        .and_then(|text| parse::hex(&text))
                        .map_err(named)?;
                    (color, color)
                }
            };
            colors.insert(name, pair);
        }
        Ok(Self(colors))
    }

    fn shade(&self, name: &str) -> Parsed<Shade> {
        if name.starts_with('#') {
            return parse::hex(name).map(|color| Shade::Pair {
                light: color,
                dark: color,
            });
        }
        if let Some(role) = role(name) {
            return Ok(Shade::Role(role));
        }
        if let Some((light, dark)) = self.0.get(name) {
            return Ok(Shade::Pair {
                light: *light,
                dark: *dark,
            });
        }
        let mut names: Vec<&str> = self.0.keys().map(String::as_str).collect();
        names.extend(plain::COLORS.iter().map(|(name, _)| *name));
        names.sort_unstable();
        names.dedup();
        Err(unknown("color", name, names))
    }
}

fn role(name: &str) -> Option<ColorRole> {
    plain::COLORS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, role)| *role)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sheet {
    scheme: Option<ColorScheme>,
    colors: Colors,
    rules: HashMap<String, Rule>,
}

impl Sheet {
    pub fn parse(theme: &Table) -> Result<Self, Problem> {
        let site = site_of(theme);
        Self::read(theme).map_err(|error| Problem::error(&site, format!("Theme: {error}")))
    }

    fn read(theme: &Table) -> Parsed<Self> {
        let Ok(content) = theme.raw_get::<Table>("__theme") else {
            return Err("expected the result of ui.Theme({ ... })".to_owned());
        };
        let known = ["scheme", "colors", "styles"];
        if let Some(problem) = check_fields("option", &content, &known).into_iter().next() {
            return Err(problem);
        }
        let colors = match content.raw_get::<Option<Table>>("colors") {
            Ok(Some(table)) => Colors::parse(&table)?,
            _ => Colors::default(),
        };
        let mut rules = HashMap::new();
        if let Ok(Some(styles)) = content.raw_get::<Option<Table>>("styles") {
            for (name, style) in styles.pairs::<String, Value>().flatten() {
                let Value::Table(style) = style else {
                    return Err(format!("styles[\"{name}\"] must be a table"));
                };
                let control = name.split('.').next().unwrap_or_default();
                let targets = targets();
                if !targets.contains(&control) {
                    return Err(unknown("control", control, targets));
                }
                let rule = Rule::parse(&style, &colors, Some(control))
                    .map_err(|error| format!("styles[\"{name}\"]: {error}"))?;
                rules.insert(name, rule);
            }
        }
        Ok(Self {
            scheme: field(&content, "scheme", |value| {
                parse::name(
                    "scheme",
                    value,
                    &[("light", ColorScheme::Light), ("dark", ColorScheme::Dark)],
                )
            })?,
            colors,
            rules,
        })
    }

    fn tokens(&self, system: ColorScheme) -> DesignTokens {
        let scheme = self.scheme.unwrap_or(system);
        plain::tokens(scheme, |name| {
            let (light, dark) = self.colors.0.get(name)?;
            Some(match scheme {
                ColorScheme::Light => *light,
                ColorScheme::Dark => *dark,
            })
        })
    }
}

fn targets() -> Vec<&'static str> {
    CONTROLS
        .iter()
        .map(|(name, _)| *name)
        .chain(PLAIN)
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PlainStyle {
    pub background: Option<Fill>,
    pub foreground: Option<Fill>,
    pub border: Option<(Fill, f64)>,
    pub radius: Option<f64>,
    pub padding: (f64, f64),
    pub font: Option<TextPreset>,
    pub weight: Option<FontWeight>,
    pub opacity: Option<f64>,
}

#[derive(Clone)]
pub(crate) struct Look {
    sheet: Rc<RefCell<Sheet>>,
    system: Rc<Cell<ColorScheme>>,
    version: Property<u64>,
}

impl Look {
    pub fn new(reactive: &Runtime) -> Self {
        Self {
            sheet: Rc::default(),
            system: Rc::new(Cell::new(ColorScheme::Light)),
            version: reactive.property(0),
        }
    }

    pub fn set(&self, sheet: Sheet) {
        if *self.sheet.borrow() == sheet {
            return;
        }
        *self.sheet.borrow_mut() = sheet;
        self.version.update(|version| *version += 1);
    }

    pub fn follow(&self, system: ColorScheme) {
        if self.system.replace(system) != system {
            self.version.update(|version| *version += 1);
        }
    }

    pub fn version(&self) -> u64 {
        self.version.get()
    }

    pub fn tokens(&self) -> DesignTokens {
        self.version.with(|_| ());
        self.sheet.borrow().tokens(self.system.get())
    }

    pub fn fill(&self, name: &str) -> Parsed<Fill> {
        self.version.with(|_| ());
        let sheet = self.sheet.borrow();
        let tokens = sheet.tokens(self.system.get());
        Ok(match sheet.colors.shade(name)? {
            Shade::Role(role) => Fill::Role(role),
            shade => Fill::Color(shade.resolve(&tokens)),
        })
    }

    pub fn recipes(&self) -> impl Iterator<Item = (ControlKind, Rc<dyn Recipe>)> + use<> {
        let look = self.clone();
        ControlKind::ALL.iter().map(move |kind| {
            let control = CONTROLS.iter().find(|(_, known)| known == kind);
            let name = control.map_or("", |(name, _)| *name);
            (*kind, look.recipe(name, None, None))
        })
    }

    pub fn recipe(
        &self,
        control: &'static str,
        style: Option<&str>,
        width: Option<f64>,
    ) -> Rc<dyn Recipe> {
        Rc::new(SheetRecipe {
            sheet: self.sheet.clone(),
            control,
            style: style.map(|style| format!("{control}.{style}")),
            width,
        })
    }

    pub fn check_style(&self, control: &str, style: &str) -> Parsed<()> {
        let sheet = self.sheet.borrow();
        if sheet.rules.contains_key(&format!("{control}.{style}")) {
            return Ok(());
        }
        let prefix = format!("{control}.");
        let mut known: Vec<&str> = sheet
            .rules
            .keys()
            .filter_map(|name| name.strip_prefix(&prefix))
            .collect();
        known.sort_unstable();
        Err(format!(
            "{}. Named styles come from the theme: styles = {{ [\"{control}.{style}\"] = {{ ... }} }}",
            unknown(&format!("{control} style"), style, known)
        ))
    }

    pub fn plain(&self, control: &str, style: Option<&str>) -> PlainStyle {
        self.version.with(|_| ());
        let sheet = self.sheet.borrow();
        let tokens = sheet.tokens(self.system.get());
        let named = style.map(|style| format!("{control}.{style}"));
        let mut plain = PlainStyle::default();
        let rules = [sheet.rules.get(control)]
            .into_iter()
            .chain([named.and_then(|name| sheet.rules.get(&name))]);
        for patch in rules.flatten().map(|rule| &rule.rest) {
            let fill = |shade: Shade| match shade {
                Shade::Role(role) => Fill::Role(role),
                shade => Fill::Color(shade.resolve(&tokens)),
            };
            plain.background = patch.background.map(fill).or(plain.background);
            plain.foreground = patch.foreground.map(fill).or(plain.foreground);
            let width = patch.border_width.unwrap_or(tokens.border_width);
            plain.border = patch
                .border_color
                .map(|shade| (fill(shade), width))
                .or(plain.border);
            plain.radius = patch.radius.or(plain.radius);
            if let Some((horizontal, vertical)) = patch.padding {
                plain.padding = (
                    horizontal.unwrap_or(plain.padding.0),
                    vertical.unwrap_or(plain.padding.1),
                );
            }
            plain.font = patch.font.or(plain.font);
            plain.weight = patch.weight.or(plain.weight);
            plain.opacity = patch.opacity.or(plain.opacity);
        }
        plain
    }
}

struct SheetRecipe {
    sheet: Rc<RefCell<Sheet>>,
    control: &'static str,
    style: Option<String>,
    width: Option<f64>,
}

impl SheetRecipe {
    fn style(&self, query: &StyleQuery, tokens: &DesignTokens) -> ResolvedStyle {
        let sheet = self.sheet.borrow();
        let shared = sheet.rules.get(self.control);
        let named = self.style.as_ref().and_then(|name| sheet.rules.get(name));
        let mut style = plain::resolve(query, tokens);
        for rule in [shared, named].into_iter().flatten() {
            rule.apply(self.control, query, &mut style, tokens);
        }
        style
    }
}

impl Recipe for SheetRecipe {
    fn resolve(&self, query: &StyleQuery, tokens: &DesignTokens) -> Option<ResolvedStyle> {
        let mut style = self.style(query, tokens);
        if query.kind == ControlKind::Slider && query.slot == Slot::Root {
            let parts =
                [Slot::Track, Slot::Thumb].map(|slot| self.style(&query.slot(slot), tokens));
            let natural = style.min_width.max(parts[0].min_width);
            style.min_width = self.width.unwrap_or(natural);
            style.min_height = parts[0].min_height.max(parts[1].min_height);
        }
        if query.kind == ControlKind::Select && query.slot == Slot::Trigger {
            let value = self.style(&query.slot(Slot::Value), tokens);
            let line = value.text.line_height + style.padding.vertical();
            style.min_height = style.min_height.max(line);
        }
        if matches!(query.kind, ControlKind::Button | ControlKind::Input)
            && query.slot == Slot::Root
        {
            let line = style.text.line_height + style.padding.vertical();
            style.min_height = style.min_height.max(line);
        }
        Some(style)
    }
}
