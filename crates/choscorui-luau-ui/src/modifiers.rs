use crate::arrange;
use crate::content;
use crate::drawing;
use crate::extras;
use crate::gestures;
use crate::live::Place;
use crate::menus;
use crate::motion;
use crate::node::Dressed;
use crate::parse::{self, Parsed, check_fields, field};
use crate::problem::Site;
use crate::rows::RowKey;
use crate::script::{Phase, focused_value, gathered};
use crate::sheets;
use crate::theme::{CONTROLS, PLAIN, PlainStyle, styled_as};
use choscorui::compose::view::{
    AnyView, Corner, Edges, Elevation, Fill, Frame, Live, Styled, TextContent, View,
};
use choscorui::core::{Axis, Color, FontFamily, FontWeight, Point, ShadowScale, TextPreset};
use choscorui_luau::mlua::{Table, Value};
use std::rc::Rc;

pub(crate) struct Call {
    pub place: Place,
    args: Table,
    given: usize,
}

impl Call {
    pub fn arg(&self, index: usize) -> Value {
        self.args.raw_get(index).unwrap_or(Value::Nil)
    }

    pub fn live<T: Clone + 'static>(
        &self,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Live<T> {
        self.place.live(&self.arg(1), fallback, parse)
    }

    fn fill(&self) -> Live<Fill> {
        drawing::live_fill(&self.place, &self.arg(1), Color::TRANSPARENT.into())
    }

    pub fn flag(&self) -> Live<bool> {
        if self.given == 0 {
            return Live::Value(true);
        }
        self.live(true, parse::boolean)
    }

    pub fn value<T>(&self, index: usize, parse: impl Fn(&Value) -> Parsed<T>) -> Option<T> {
        self.place.or_report(parse(&self.arg(index)))
    }

    pub fn text(&self) -> Live<TextContent> {
        self.live(String::new(), parse::text).map(TextContent::from)
    }
}

pub(crate) fn apply(place: &Place, kind: &str, table: &Table, view: AnyView) -> AnyView {
    let calls: Vec<(String, Call)> = table
        .raw_get::<Table>("__modifiers")
        .map(|calls| calls.sequence_values::<Table>().flatten().collect())
        .unwrap_or_else(|_| Vec::new())
        .into_iter()
        .map(|args: Table| {
            let name: String = args.raw_get("name").unwrap_or_default();
            let site = Site {
                file: args.raw_get("file").unwrap_or_default(),
                line: args.raw_get("line").unwrap_or_default(),
            };
            let call = Call {
                place: Place::new(&place.script, site, format!("{kind}:{name}")),
                given: args.raw_get("count").unwrap_or_default(),
                args,
            };
            (name, call)
        })
        .collect();
    let kind = styled_as(kind);
    let named = calls
        .iter()
        .rfind(|(name, _)| name == "style")
        .and_then(|(_, call)| {
            let name = call.place.or_report(parse::text(&call.arg(1)))?;
            let look = &call.place.script.look;
            call.place.or_report(look.check_style(kind, &name))?;
            Some(name)
        });
    let mut styled = Styled::new(view);
    if PLAIN.contains(&kind) {
        styled = plain(place, kind, named, styled);
    } else if let Some((control, kind)) = CONTROLS.iter().find(|(name, _)| *name == kind) {
        let width = (*control == "Slider")
            .then(|| fixed_width(&calls))
            .flatten();
        if named.is_some() || width.is_some() {
            let look = &place.script.look;
            styled = styled.recipe(*kind, look.recipe(control, named.as_deref(), width));
        }
    }
    let mut framed = false;
    for (name, call) in &calls {
        if framed && name == "padding" {
            styled = styled.background(Color::TRANSPARENT);
        }
        framed = name == "frame" || (framed && name != "padding");
        styled = modify(styled, name, call);
    }
    styled.into_any()
}

fn fixed_width(calls: &[(String, Call)]) -> Option<f64> {
    let (_, call) = calls.iter().find(|(name, _)| name == "frame")?;
    let Value::Table(frame) = call.arg(1) else {
        return None;
    };
    field(&frame, "width", parse::length).ok().flatten()
}

fn plain(place: &Place, kind: &str, named: Option<String>, mut view: Dressed) -> Dressed {
    let look = place.script.look.clone();
    let kind = kind.to_owned();
    let read: Rc<dyn Fn() -> PlainStyle> = Rc::new(move || look.plain(&kind, named.as_deref()));
    let now = choscorui::Runtime::untracked(|| read());
    let live = |pick: fn(PlainStyle) -> Fill| {
        let read = read.clone();
        Live::Computed(Rc::new(move || pick(read())) as Rc<dyn Fn() -> Fill>)
    };
    if now.padding != (0.0, 0.0) {
        let (horizontal, vertical) = now.padding;
        view = view.padding(Edges::new(vertical, horizontal, vertical, horizontal));
    }
    if now.background.is_some() {
        view = view.background(live(|style| {
            style.background.unwrap_or(Fill::Color(Color::TRANSPARENT))
        }));
    }
    if let Some((_, width)) = now.border {
        view = view.border(
            live(|style| {
                let border = style.border.map(|(fill, _)| fill);
                border.unwrap_or(Fill::Color(Color::TRANSPARENT))
            }),
            width,
        );
    }
    if now.radius.is_some() {
        let read = read.clone();
        view = view.corner_radius(move || Corner::Points(read().radius.unwrap_or(0.0)));
    }
    if now.foreground.is_some() {
        view = view.foreground(live(|style| {
            style
                .foreground
                .unwrap_or(Fill::Role(choscorui::core::ColorRole::Foreground))
        }));
    }
    if now.font.is_some() {
        let read = read.clone();
        view = view.text_style(move || read().font.unwrap_or(TextPreset::Paragraph));
    }
    if now.weight.is_some() {
        let read = read.clone();
        view = view.font_weight(move || read().weight.unwrap_or(FontWeight::REGULAR));
    }
    if now.opacity.is_some() {
        view = view.opacity(move || read().opacity.unwrap_or(1.0));
    }
    view
}

fn growth(axis: &Value) -> Parsed<Frame> {
    let axis = if axis.is_nil() {
        None
    } else {
        Some(parse::axis(axis)?)
    };
    let mut frame = Frame::new();
    if axis != Some(Axis::Vertical) {
        frame = frame.max_width(f64::INFINITY);
    }
    if axis != Some(Axis::Horizontal) {
        frame = frame.max_height(f64::INFINITY);
    }
    Ok(frame)
}

fn modify(view: Dressed, name: &str, call: &Call) -> Dressed {
    let view = match gestures::modify(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let view = match extras::modify(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let view = match arrange::modify(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let view = match drawing::modify(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let view = match edits(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let view = match draw(view, name, call) {
        Ok(view) => return view,
        Err(view) => view,
    };
    let place = &call.place;
    match name {
        "padding" => match place.or_report(edges(&call.arg(1))) {
            Some(edges) => view.padding(edges),
            None => view,
        },
        "frame" => match place.or_report(frame(&call.arg(1))) {
            Some(frame) => view.frame(Live::Value(frame)),
            None => view,
        },
        "grow" => match place.or_report(growth(&call.arg(1))) {
            Some(frame) => view.frame(Live::Value(frame)),
            None => view,
        },
        "font" => view.text_style(call.live(TextPreset::Paragraph, parse::font)),
        "fontFamily" => view.font_family(call.live(FontFamily::SYSTEM_UI, parse::family)),
        "weight" => view.font_weight(call.live(FontWeight::REGULAR, parse::weight)),
        "foreground" => view.foreground(call.fill()),
        "background" => view.background(call.fill()),
        "border" => {
            let width = if call.given > 1 {
                place.or_report(parse::length(&call.arg(2)))
            } else {
                None
            };
            view.border(call.fill(), width.unwrap_or(1.0))
        }
        "radius" => view.corner_radius(call.live(0.0, parse::length).map(Corner::Points)),
        "opacity" => view.opacity(call.live(1.0, parse::length)),
        "hidden" => view.hidden(call.live(false, parse::boolean)),
        "disabled" => view.disabled(call.live(false, parse::boolean)),
        "preventsDismissal" => view.prevents_dismissal(call.flag()),
        "tooltip" => view.tooltip(call.text()),
        "accessibilityHint" => view.accessibility_hint(call.live(String::new(), parse::text)),
        "accessibilityValue" => view.accessibility_value(call.live(String::new(), parse::text)),
        "accessibilityHidden" => view.accessibility_hidden(call.flag()),
        "accessibilityAction" => {
            let action = place.action(&call.arg(2));
            view.accessibility_action(call.live(String::new(), parse::text), move || action())
        }
        "accessibilityLabel" => view.accessibility_label(call.live(String::new(), parse::text)),
        "focused" => match place.binding(&call.arg(1), false, parse::boolean, |value| value) {
            Some(focused) => view.focused(focused),
            None => view,
        },
        "focusedValue" | "windowValue" => {
            let Some(target) = call.value(1, focused_value) else {
                return view;
            };
            let value = place.live(&call.arg(2), Value::Nil, |value| Ok(value.clone()));
            if name == "focusedValue" {
                view.focused_value(&target, value)
            } else {
                view.window_value(&target, value)
            }
        }
        "gives" => {
            let Some(target) = call.value(1, gathered) else {
                return view;
            };
            view.gives(
                &target,
                place.live(&call.arg(2), Value::Nil, |value| Ok(value.clone())),
            )
        }
        "onSubmit" => {
            let action = place.action(&call.arg(1));
            view.on_submit(move || action())
        }
        "shortcut" => {
            let keys = parse::text(&call.arg(1)).and_then(|text| parse::shortcut(&text));
            let action = place.action(&call.arg(2));
            match place.or_report(keys) {
                Some((key, modifiers)) => view.keyboard_shortcut(key, modifiers, move || action()),
                None => view,
            }
        }
        "dialog" => sheets::dialog(view, call),
        "sheet" => sheets::sheet(view, call, false),
        "drawer" => sheets::sheet(view, call, true),
        "popover" => sheets::popover(view, call),
        "hoverCard" => sheets::hover_card(view, call),
        "contextMenu" => {
            menus::check(place, &call.arg(1));
            view.context_menu(menus::items(place, call.arg(1)))
        }
        "menu" => {
            menus::check(place, &call.arg(2));
            match place.binding(&call.arg(1), false, parse::boolean, |value| value) {
                Some(open) => view.dropdown_menu(open, menus::items(place, call.arg(2))),
                None => view,
            }
        }
        _ => view,
    }
}

fn copied(call: &Call) -> impl Fn() -> Option<String> + 'static + use<> {
    let place = call.place.clone();
    let text = place.or_report(parse::function(&call.arg(1)));
    move || {
        let said = place.script.call(Phase::Action, text.as_ref()?, ());
        match said {
            Ok(Value::Nil) => None,
            Ok(said) => place.or_report(parse::text(&said)),
            Err(problem) => {
                place.script.report(problem);
                None
            }
        }
    }
}

fn edits(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    Ok(match name {
        "onCopy" => view.on_copy(copied(call)),
        "onCut" => view.on_cut(copied(call)),
        "onPaste" => {
            let action = call.place.handler::<String>(&call.arg(1));
            view.on_paste(move |text| action(text))
        }
        _ => return Err(view),
    })
}

fn draw(view: Dressed, name: &str, call: &Call) -> Result<Dressed, Dressed> {
    Ok(match name {
        "italic" => view.italic(call.flag()),
        "underline" => view.underline(call.flag()),
        "strikethrough" => view.strikethrough(call.flag()),
        "lineLimit" => match call.value(1, parse::count) {
            Some(lines) => view.line_limit(lines),
            None => view,
        },
        "lineSpacing" => match call.value(1, parse::length) {
            Some(points) => view.line_spacing(points),
            None => view,
        },
        "selectable" => {
            view.text_selection(call.given == 0 || call.value(1, parse::boolean) == Some(true))
        }
        "shadow" => view.shadow(
            call.live(ShadowScale::None, parse::shadow)
                .map(Elevation::Scale),
        ),
        "offset" => view.offset(call.live(Point::new(0.0, 0.0), point)),
        "scale" => view.scale(call.live(1.0, parse::length)),
        "rotation" => view.rotation(call.live(0.0, parse::number).map(f64::to_radians)),
        "aspectRatio" => match call.value(1, ratio) {
            Some(ratio) => view.aspect_ratio(ratio),
            None => view,
        },
        "priority" => match call.value(1, parse::length) {
            Some(priority) => view.layout_priority(priority),
            None => view,
        },
        "findable" => Styled::new(content::Findable(view.into_any()).into_any()),
        "scrollId" => match call.value(1, RowKey::parse) {
            Some(id) => view.scroll_id(id),
            None => view,
        },
        "onVisible" => {
            let action = call.place.handler::<bool>(&call.arg(1));
            view.on_visible(move |visible| action(visible))
        }
        "animation" => match call.value(1, motion::animation) {
            Some(animation) => view.animation(animation),
            None => view,
        },
        "layoutAnimation" => match call.value(1, motion::animation) {
            Some(animation) => view.layout_animation(animation),
            None => view,
        },
        "transition" => match call.value(1, motion::transition) {
            Some(transition) => view.transition(transition),
            None => view,
        },
        _ => return Err(view),
    })
}

fn ratio(value: &Value) -> Parsed<f64> {
    let ratio = parse::length(value)?;
    if ratio == 0.0 {
        return Err("expected width divided by height, such as 16 / 9, got 0".to_owned());
    }
    Ok(ratio)
}

fn point(value: &Value) -> Parsed<Point> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { x = 10 }".to_owned());
    };
    parse::only(table, &["x", "y"])?;
    let side = |name| Ok::<f64, String>(field(table, name, finite)?.unwrap_or(0.0));
    Ok(Point::new(side("x")?, side("y")?))
}

fn finite(value: &Value) -> Parsed<f64> {
    let number = parse::number(value)?;
    if number.is_infinite() {
        return Err("expected a number that is not infinite".to_owned());
    }
    Ok(number)
}

fn edges(value: &Value) -> Parsed<Edges> {
    let Value::Table(table) = value else {
        return parse::length(value).map(Edges::all);
    };
    let known = [
        "top",
        "bottom",
        "leading",
        "trailing",
        "horizontal",
        "vertical",
    ];
    if let Some(problem) = check_fields("edge", table, &known).into_iter().next() {
        return Err(problem);
    }
    let side = |name, axis| -> Parsed<f64> {
        let own = field(table, name, parse::length)?;
        Ok(own.or(field(table, axis, parse::length)?).unwrap_or(0.0))
    };
    Ok(Edges::new(
        side("top", "vertical")?,
        side("leading", "horizontal")?,
        side("bottom", "vertical")?,
        side("trailing", "horizontal")?,
    ))
}

type SetSize = fn(Frame, f64) -> Frame;

fn frame(value: &Value) -> Parsed<Frame> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { width = 200 }".to_owned());
    };
    let known = [
        "width",
        "height",
        "minWidth",
        "minHeight",
        "maxWidth",
        "maxHeight",
        "alignment",
    ];
    parse::only(table, &known)?;
    let mut frame = Frame::new();
    let sizes: [(&str, SetSize); 6] = [
        ("width", Frame::width),
        ("height", Frame::height),
        ("minWidth", Frame::min_width),
        ("minHeight", Frame::min_height),
        ("maxWidth", Frame::max_width),
        ("maxHeight", Frame::max_height),
    ];
    for (name, set) in sizes {
        if let Some(size) = field(table, name, parse::length)? {
            frame = set(frame, size);
        }
    }
    if let Some(alignment) = field(table, "alignment", parse::alignment)? {
        frame = frame.alignment(alignment);
    }
    Ok(frame)
}
