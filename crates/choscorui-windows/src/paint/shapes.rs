use super::color_f;
use crate::ffi::com::HResult;
use crate::ffi::direct2d::{
    Brush, Canvas, D2D_POINT_2F, D2D_RECT_F, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND,
    D2D1_CAP_STYLE_SQUARE, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP,
    D2D1_LINE_JOIN_BEVEL, D2D1_LINE_JOIN_MITER_OR_BEVEL, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, Geometry, GeometrySink, Stroke,
};
use choscorui_core::{
    FillRule, GradientStop, LineCap, LineJoin, MITER_LIMIT, Paint, Path, PathElement, Point, Rect,
    StrokeStyle,
};

pub(super) struct Shapes<'a> {
    pub(super) canvas: &'a Canvas,
}

pub(super) fn point(point: Point) -> D2D_POINT_2F {
    D2D_POINT_2F {
        x: point.x as f32,
        y: point.y as f32,
    }
}

pub(super) fn rect_f(rect: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.min_x() as f32,
        top: rect.min_y() as f32,
        right: rect.max_x() as f32,
        bottom: rect.max_y() as f32,
    }
}

pub(super) fn rounded(rect: Rect, radius: f64) -> D2D1_ROUNDED_RECT {
    let radius = radius
        .min(rect.size.width / 2.0)
        .min(rect.size.height / 2.0)
        .max(0.0) as f32;
    D2D1_ROUNDED_RECT {
        rect: rect_f(rect),
        radiusX: radius,
        radiusY: radius,
    }
}

fn stops(stops: &[GradientStop]) -> Vec<D2D1_GRADIENT_STOP> {
    stops
        .iter()
        .map(|stop| D2D1_GRADIENT_STOP {
            position: stop.offset as f32,
            color: color_f(stop.color),
        })
        .collect()
}

fn draw(path: &Path, sink: &GeometrySink) {
    let mut open = false;
    let (mut start, mut current) = (D2D_POINT_2F::default(), D2D_POINT_2F::default());
    for element in path.elements() {
        if let PathElement::MoveTo(to) = element {
            if open {
                sink.end(false);
            }
            open = false;
            start = point(*to);
            current = start;
            continue;
        }
        if let PathElement::Close = element {
            if open {
                sink.end(true);
            }
            open = false;
            current = start;
            continue;
        }
        if !open {
            sink.begin(current);
            start = current;
            open = true;
        }
        match element {
            PathElement::LineTo(to) => {
                current = point(*to);
                sink.line(current);
            }
            PathElement::QuadTo(control, to) => {
                current = point(*to);
                sink.quadratic(point(*control), current);
            }
            PathElement::CubicTo(first, second, to) => {
                current = point(*to);
                sink.cubic(point(*first), point(*second), current);
            }
            PathElement::MoveTo(_) | PathElement::Close => {}
        }
    }
    if open {
        sink.end(false);
    }
}

impl Shapes<'_> {
    pub(super) fn geometry(&self, path: &Path, rule: FillRule) -> Result<Geometry, HResult> {
        let mode = match rule {
            FillRule::NonZero => D2D1_FILL_MODE_WINDING,
            FillRule::EvenOdd => D2D1_FILL_MODE_ALTERNATE,
        };
        self.canvas.geometry(mode, |sink| draw(path, sink))
    }

    pub(super) fn outline(&self, path: &Path) -> Result<Geometry, HResult> {
        self.geometry(path, FillRule::NonZero)
    }

    pub(super) fn stroke(&self, style: &StrokeStyle) -> Result<Stroke, HResult> {
        let cap = match style.cap {
            LineCap::Butt => D2D1_CAP_STYLE_FLAT,
            LineCap::Round => D2D1_CAP_STYLE_ROUND,
            LineCap::Square => D2D1_CAP_STYLE_SQUARE,
        };
        let width = if style.width > 0.0 { style.width } else { 1.0 };
        let mut dashes: Vec<f32> = style.dash.iter().map(|d| (d / width) as f32).collect();
        if dashes.len() % 2 == 1 {
            dashes.extend_from_within(..);
        }
        self.canvas.stroke_style(
            D2D1_STROKE_STYLE_PROPERTIES {
                startCap: cap,
                endCap: cap,
                dashCap: cap,
                lineJoin: match style.join {
                    LineJoin::Miter => D2D1_LINE_JOIN_MITER_OR_BEVEL,
                    LineJoin::Round => D2D1_LINE_JOIN_ROUND,
                    LineJoin::Bevel => D2D1_LINE_JOIN_BEVEL,
                },
                miterLimit: MITER_LIMIT as f32,
                ..D2D1_STROKE_STYLE_PROPERTIES::default()
            },
            &dashes,
        )
    }

    pub(super) fn brush(&self, paint: &Paint) -> Result<Brush, HResult> {
        match paint {
            Paint::Solid(color) => self.canvas.solid_brush(color_f(*color)),
            Paint::LinearGradient {
                start,
                end,
                stops: list,
            } => self.canvas.linear_brush(
                D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(*start),
                    endPoint: point(*end),
                },
                &stops(list),
            ),
            Paint::RadialGradient {
                center,
                radius,
                stops: list,
            } => self.canvas.radial_brush(
                D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: point(*center),
                    radiusX: *radius as f32,
                    radiusY: *radius as f32,
                    ..D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES::default()
                },
                &stops(list),
            ),
        }
    }
}
