use super::color_f;
use crate::ffi::com::HResult;
use crate::ffi::direct2d::{
    Brush, Canvas, D2D_POINT_2F, D2D_RECT_F, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND,
    D2D1_CAP_STYLE_SQUARE, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP,
    D2D1_LINE_JOIN_BEVEL, D2D1_LINE_JOIN_MITER_OR_BEVEL, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_STROKE_STYLE_PROPERTIES, Geometry, GeometrySink, Stroke,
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

fn stops(stops: &[GradientStop]) -> Vec<D2D1_GRADIENT_STOP> {
    stops
        .iter()
        .map(|stop| D2D1_GRADIENT_STOP {
            position: stop.offset as f32,
            color: color_f(stop.color),
        })
        .collect()
}

const LONGEST_CHORD_ERROR: f64 = 0.1;

fn split(curve: [Point; 4], scale: f64) -> impl Iterator<Item = [Point; 3]> {
    let bend =
        |a: Point, b: Point, c: Point| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y) * scale;
    let [start, first, second, end] = curve;
    let bend = bend(start, first, second).max(bend(first, second, end));
    let parts = (0.75 * bend / LONGEST_CHORD_ERROR).sqrt().ceil();
    let parts = if parts.is_finite() {
        parts.clamp(1.0, 256.0)
    } else {
        1.0
    };
    let mix = |a: Point, b: Point, t: f64| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    let mut rest = curve;
    (0..parts as u32).map(move |part| {
        let t = 1.0 / (parts - f64::from(part));
        let [a, b, c, d] = rest;
        let (ab, bc, cd) = (mix(a, b, t), mix(b, c, t), mix(c, d, t));
        let (abc, bcd) = (mix(ab, bc, t), mix(bc, cd, t));
        let middle = mix(abc, bcd, t);
        rest = [middle, bcd, cd, d];
        [ab, abc, middle]
    })
}

fn draw(path: &Path, scale: f64, sink: &GeometrySink) {
    let curve = |curve: [Point; 4]| {
        for [first, second, to] in split(curve, scale) {
            sink.cubic(point(first), point(second), point(to));
        }
    };
    let mut open = false;
    let (mut start, mut current) = (Point::default(), Point::default());
    for element in path.elements() {
        if let PathElement::MoveTo(to) = element {
            if open {
                sink.end(false);
            }
            open = false;
            start = *to;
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
            sink.begin(point(current));
            start = current;
            open = true;
        }
        match element {
            PathElement::LineTo(to) => {
                current = *to;
                sink.line(point(current));
            }
            PathElement::QuadTo(control, to) => {
                let toward = |from: Point| {
                    let third = |from: f64, to: f64| from + (to - from) * 2.0 / 3.0;
                    Point::new(third(from.x, control.x), third(from.y, control.y))
                };
                curve([current, toward(current), toward(*to), *to]);
                current = *to;
            }
            PathElement::CubicTo(first, second, to) => {
                curve([current, *first, *second, *to]);
                current = *to;
            }
            PathElement::MoveTo(_) | PathElement::Close => {}
        }
    }
    if open {
        sink.end(false);
    }
}

impl Shapes<'_> {
    pub(super) fn geometry(
        &self,
        path: &Path,
        rule: FillRule,
        scale: f64,
    ) -> Result<Geometry, HResult> {
        let mode = match rule {
            FillRule::NonZero => D2D1_FILL_MODE_WINDING,
            FillRule::EvenOdd => D2D1_FILL_MODE_ALTERNATE,
        };
        self.canvas.geometry(mode, |sink| draw(path, scale, sink))
    }

    pub(super) fn outline(&self, path: &Path, scale: f64) -> Result<Geometry, HResult> {
        self.geometry(path, FillRule::NonZero, scale)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_curve_stay_on_it_and_end_with_it() {
        let kappa = 0.552_284_75;
        let corner = [
            Point::new(0.0, 8.0),
            Point::new(8.0 * kappa, 8.0),
            Point::new(8.0, 8.0 * kappa),
            Point::new(8.0, 0.0),
        ];
        let parts: Vec<_> = split(corner, 1.0).collect();
        assert!(parts.len() > 2);
        for [_, _, end] in &parts {
            assert!((end.x.hypot(end.y) - 8.0).abs() < 0.01, "{end:?}");
        }
        assert_eq!(parts.last().map(|part| part[2]), Some(corner[3]));
        assert!(split(corner, 4.0).count() > parts.len());
    }
}
