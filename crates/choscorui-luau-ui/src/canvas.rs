use crate::arrange::Extent;
use crate::node::Node;
use crate::parse::{self, Parsed, field};
use crate::script::{Phase, Script};
use crate::theme::Look;
use choscorui::compose::view::{AnyView, Canvas, CanvasContext, Cx, Fill, View, ViewExt};
use choscorui::core::{
    ColorRole, FillRule, FontSlant, FontWeight, LineCap, LineJoin, Paint, Path, Point, Rect, Size,
    StrokeStyle, TextRun,
};
use choscorui_luau::mlua::{Function, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;

enum Mark {
    Shape {
        path: Path,
        fill: Option<Fill>,
        stroke: Option<(Fill, StrokeStyle)>,
    },
    Text {
        baseline: Point,
        text: String,
        size: f64,
        weight: FontWeight,
        fill: Fill,
    },
}

fn numbers(value: &Value) -> Parsed<Vec<f64>> {
    parse::list(value, parse::number)
}

fn points(table: &Table) -> Parsed<Vec<Point>> {
    let points = field(table, "points", |value| {
        parse::list(value, |point| match numbers(point)?[..] {
            [x, y] => Ok(Point::new(x, y)),
            _ => Err("write a point like { 10, 20 }".to_owned()),
        })
    })?
    .ok_or("the line needs points")?;
    if points.len() < 2 {
        return Err("the line needs at least two points".to_owned());
    }
    Ok(points)
}

fn line(table: &Table) -> Parsed<Path> {
    let points = points(table)?;
    let mut path = Path::new();
    path.move_to(points[0]);
    for point in &points[1..] {
        path.line_to(*point);
    }
    if field(table, "closed", parse::boolean)? == Some(true) {
        path.close();
    }
    Ok(path)
}

fn curves(table: &Table) -> Parsed<Path> {
    let mut path = Path::new();
    let steps = field(table, "steps", |value| parse::list(value, numbers))?;
    for (index, step) in steps.ok_or("the path needs steps")?.iter().enumerate() {
        match step[..] {
            [x, y] if index == 0 => path.move_to(Point::new(x, y)),
            _ if index == 0 => return Err("the first step is a point like { 0, 0 }".to_owned()),
            [x, y] => path.line_to(Point::new(x, y)),
            [cx, cy, x, y] => path.quad_to(Point::new(cx, cy), Point::new(x, y)),
            [ax, ay, bx, by, x, y] => {
                path.cubic_to(Point::new(ax, ay), Point::new(bx, by), Point::new(x, y))
            }
            _ => {
                return Err(format!(
                    "step {} has {} numbers; a step has 2, 4, or 6 numbers",
                    index + 1,
                    step.len()
                ));
            }
        };
    }
    if field(table, "closed", parse::boolean)? == Some(true) {
        path.close();
    }
    Ok(path)
}

fn place(table: &Table) -> Parsed<Point> {
    let side = |name| field(table, name, parse::number).map(Option::unwrap_or_default);
    Ok(Point::new(side("x")?, side("y")?))
}

fn area(table: &Table) -> Parsed<Rect> {
    let side = |name: &str| {
        field(table, name, parse::length)?.ok_or_else(|| format!("the shape needs a {name}"))
    };
    Ok(Rect::new(
        place(table)?,
        Size::new(side("width")?, side("height")?),
    ))
}

const MARKS: [(&str, u8); 6] = [
    ("line", 0),
    ("path", 1),
    ("rectangle", 2),
    ("ellipse", 3),
    ("circle", 4),
    ("text", 5),
];

const STROKE: [&str; 6] = ["shape", "fill", "stroke", "width", "dash", "round"];

fn mark(look: &Look, value: &Value) -> Parsed<Mark> {
    let Value::Table(table) = value else {
        return Err("expected a shape, such as { shape = \"circle\", radius = 4 }".to_owned());
    };
    let kind = table.raw_get("shape").unwrap_or(Value::Nil);
    let kind = parse::name("shape", &kind, &MARKS)?;
    let color = |name| field(table, name, |value| look.fill(&parse::text(value)?));
    if kind == 5 {
        parse::only(
            table,
            &["shape", "x", "y", "text", "size", "weight", "fill"],
        )?;
        return Ok(Mark::Text {
            baseline: place(table)?,
            text: field(table, "text", parse::text)?.ok_or("the text is missing")?,
            size: field(table, "size", parse::length)?.unwrap_or(14.0),
            weight: field(table, "weight", parse::weight)?.unwrap_or(FontWeight::REGULAR),
            fill: color("fill")?.unwrap_or(ColorRole::Foreground.into()),
        });
    }
    let (own, path): (&[&str], _) = match kind {
        0 => (&["points", "closed"], line(table)?),
        1 => (&["steps", "closed"], curves(table)?),
        2 => {
            let radius = field(table, "radius", parse::length)?.unwrap_or(0.0);
            (
                &["x", "y", "width", "height", "radius"],
                Path::rounded_rect(area(table)?, radius),
            )
        }
        3 => (&["x", "y", "width", "height"], Path::ellipse(area(table)?)),
        _ => {
            let radius =
                field(table, "radius", parse::length)?.ok_or("the circle needs a radius")?;
            let center = place(table)?;
            let corner = Point::new(center.x - radius, center.y - radius);
            let size = Size::new(radius * 2.0, radius * 2.0);
            (
                &["x", "y", "radius"],
                Path::ellipse(Rect::new(corner, size)),
            )
        }
    };
    let width = if kind < 4 && own.contains(&"width") {
        "thickness"
    } else {
        "width"
    };
    let mut known = [own, &STROKE].concat();
    known.push(width);
    parse::only(table, &known)?;
    let (fill, stroke) = (color("fill")?, color("stroke")?);
    let plain = fill.is_none() && stroke.is_none();
    let open = kind < 2;
    let stroke = stroke.or((plain && open).then(|| ColorRole::Foreground.into()));
    let mut style = StrokeStyle::new(field(table, width, parse::length)?.unwrap_or(1.0));
    if let Some(dash) = field(table, "dash", |value| parse::list(value, parse::length))? {
        style.dash = dash;
    }
    if field(table, "round", parse::boolean)? == Some(true) {
        (style.cap, style.join) = (LineCap::Round, LineJoin::Round);
    }
    Ok(Mark::Shape {
        path,
        fill: fill.or((plain && !open).then(|| ColorRole::Foreground.into())),
        stroke: stroke.map(|stroke| (stroke, style)),
    })
}

fn paint(mark: &Mark, canvas: &mut CanvasContext<'_>) {
    match mark {
        Mark::Shape { path, fill, stroke } => {
            if let Some(fill) = fill {
                let paint = Paint::from(fill.resolve(canvas.tokens));
                let _ = canvas
                    .list
                    .fill_path(path.clone(), paint, FillRule::NonZero);
            }
            if let Some((stroke, style)) = stroke {
                let paint = Paint::from(stroke.resolve(canvas.tokens));
                let _ = canvas.list.stroke_path(path.clone(), paint, style.clone());
            }
        }
        Mark::Text {
            baseline,
            text,
            size,
            weight,
            fill,
        } => {
            let family = canvas.tokens.font_sans.name();
            let run = TextRun {
                family,
                size: *size,
                weight: *weight,
                slant: FontSlant::Upright,
                tracking: 0.0,
            };
            let color = fill.resolve(canvas.tokens);
            let _ = canvas.list.draw_text_run(*baseline, text, &run, color);
        }
    }
}

struct Drawing {
    script: Rc<Script>,
    place: crate::live::Place,
    draw: Function,
    label: String,
    zoomable: bool,
}

impl Drawing {
    fn marks(&self, size: Size) -> Option<Vec<Mark>> {
        let drawn = match self.script.call(Phase::Live, &self.draw, Extent(size)) {
            Ok(drawn) => drawn,
            Err(problem) => {
                self.script.report(problem);
                return None;
            }
        };
        let look = &self.script.look;
        self.place
            .or_report(parse::list(&drawn, |value| mark(look, value)))
    }
}

impl View for Drawing {
    fn mount(self, cx: &mut Cx) {
        let size = cx.state(Size::default());
        let marks: Rc<RefCell<Vec<Mark>>> = Rc::default();
        let (painted, label, zoomable) = (marks.clone(), self.label.clone(), self.zoomable);
        Canvas::new(move |canvas, _| {
            for mark in painted.borrow().iter() {
                paint(mark, canvas);
            }
        })
        .label(label)
        .zoomable(zoomable)
        .redraw_after(move || {
            if let Some(now) = self.marks(size.get()) {
                *marks.borrow_mut() = now;
            }
        })
        .on_size(move |now| size.set(now))
        .mount(cx);
    }
}

pub(crate) fn canvas(node: &Node) -> Option<AnyView> {
    Some(
        Drawing {
            script: node.place.script.clone(),
            place: node.place.clone(),
            draw: node.function("draw")?,
            label: node.optional("label", parse::text).unwrap_or_default(),
            zoomable: node.optional("zoomable", parse::boolean) == Some(true),
        }
        .into_any(),
    )
}
