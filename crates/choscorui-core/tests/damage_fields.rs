use choscorui_core::{
    Color, DisplayList, DisplayListError, FillRule, FontSlant, FontWeight, GlyphRun, GradientStop,
    Image, ImageSampling, LineCap, LineJoin, Paint, Path, Point, Rect, Shadow, StrokeStyle,
    TextRun, Transform, damage,
};
use std::sync::Arc;

type Drawn = Result<(), DisplayListError>;
type Draw = Box<dyn Fn(&mut DisplayList) -> Drawn>;

const AREA: Rect = Rect::from_xywh(10.0, 10.0, 40.0, 30.0);
const RED: Color = Color::rgb8(200, 0, 0);
const BLUE: Color = Color::rgb8(0, 0, 200);

fn draw(make: impl Fn(&mut DisplayList) -> Drawn + 'static) -> Draw {
    Box::new(make)
}

fn paints() -> Vec<Paint> {
    let stops = |middle: f64, last: Color| {
        vec![
            GradientStop {
                offset: middle,
                color: RED,
            },
            GradientStop {
                offset: 1.0,
                color: last,
            },
        ]
    };
    let linear = |x: f64, y: f64, stops: Vec<GradientStop>| Paint::LinearGradient {
        start: Point::new(x, 10.0),
        end: Point::new(50.0, y),
        stops,
    };
    let radial = |x: f64, radius: f64, stops: Vec<GradientStop>| Paint::RadialGradient {
        center: Point::new(x, 25.0),
        radius,
        stops,
    };
    vec![
        Paint::Solid(RED),
        Paint::Solid(BLUE),
        linear(10.0, 40.0, stops(0.0, BLUE)),
        linear(20.0, 40.0, stops(0.0, BLUE)),
        linear(10.0, 10.0, stops(0.0, BLUE)),
        linear(10.0, 40.0, stops(0.5, BLUE)),
        linear(10.0, 40.0, stops(0.0, Color::BLACK)),
        radial(30.0, 20.0, stops(0.0, BLUE)),
        radial(31.0, 20.0, stops(0.0, BLUE)),
        radial(30.0, 21.0, stops(0.0, BLUE)),
        radial(30.0, 20.0, stops(0.5, BLUE)),
    ]
}

fn curves() -> Vec<Path> {
    let corner = Point::new(50.0, 40.0);
    let bend = |x: f64| Point::new(x, 30.0);
    let curve = |finish: &dyn Fn(&mut Path)| {
        let mut path = Path::new();
        path.move_to(Point::new(10.0, 10.0));
        finish(&mut path);
        path
    };
    let quad = |x: f64| {
        curve(&|path| {
            path.quad_to(bend(x), corner);
        })
    };
    let cubic = |a: f64, b: f64| {
        curve(&|path| {
            path.cubic_to(bend(a), bend(b), corner);
        })
    };
    vec![
        curve(&|path| {
            path.line_to(corner);
        }),
        curve(&|path| {
            path.line_to(corner).close();
        }),
        quad(20.0),
        quad(21.0),
        cubic(20.0, 40.0),
        cubic(21.0, 40.0),
        cubic(20.0, 41.0),
    ]
}

fn strokes() -> Vec<StrokeStyle> {
    let base = StrokeStyle::new(2.0);
    let changed = |change: fn(&mut StrokeStyle)| {
        let mut style = base.clone();
        change(&mut style);
        style
    };
    vec![
        base.clone(),
        changed(|style| style.width = 3.0),
        changed(|style| style.cap = LineCap::Round),
        changed(|style| style.join = LineJoin::Bevel),
        changed(|style| style.dash = vec![4.0, 2.0]),
        changed(|style| style.dash = vec![2.0, 4.0]),
    ]
}

fn shadows() -> Vec<Shadow> {
    let base = Shadow::drop(Point::new(0.0, 2.0), 4.0, RED);
    vec![
        base,
        Shadow {
            offset: Point::new(0.0, 3.0),
            ..base
        },
        Shadow { blur: 5.0, ..base },
        Shadow {
            spread: 1.0,
            ..base
        },
        Shadow {
            color: BLUE,
            ..base
        },
        Shadow {
            inset: true,
            ..base
        },
    ]
}

fn texts() -> Vec<Draw> {
    let base = TextRun {
        family: "Mono",
        size: 12.0,
        weight: FontWeight::REGULAR,
        slant: FontSlant::Upright,
        tracking: 0.0,
    };
    let text = |x: f64, text: &'static str, run: TextRun<'static>, color: Color| {
        draw(move |list| list.draw_text_run(Point::new(x, 20.0), text, &run, color))
    };
    vec![
        text(10.0, "Count 1", base, RED),
        text(10.0, "Count 2", base, RED),
        text(11.0, "Count 1", base, RED),
        text(10.0, "Count 1", base, BLUE),
        text(
            10.0,
            "Count 1",
            TextRun {
                family: "Serif",
                ..base
            },
            RED,
        ),
        text(10.0, "Count 1", TextRun { size: 13.0, ..base }, RED),
        text(
            10.0,
            "Count 1",
            TextRun {
                weight: FontWeight::BOLD,
                ..base
            },
            RED,
        ),
        text(
            10.0,
            "Count 1",
            TextRun {
                slant: FontSlant::Italic,
                ..base
            },
            RED,
        ),
        text(
            10.0,
            "Count 1",
            TextRun {
                tracking: 0.5,
                ..base
            },
            RED,
        ),
    ]
}

fn glyphs() -> Vec<Draw> {
    let base = GlyphRun {
        font: "Mono".into(),
        size: 12.0,
        glyphs: vec![1, 2],
        positions: vec![Point::new(0.0, 0.0), Point::new(8.0, 0.0)],
        text: 0..2,
        right_to_left: false,
        bounds: Rect::from_xywh(0.0, -10.0, 16.0, 12.0),
    };
    let glyphs = |x: f64, change: fn(&mut GlyphRun), color: Color| {
        let mut run = base.clone();
        change(&mut run);
        let run = Arc::new(run);
        draw(move |list| list.draw_glyphs(Point::new(x, 20.0), run.clone(), color))
    };
    vec![
        glyphs(10.0, |_| {}, RED),
        glyphs(11.0, |_| {}, RED),
        glyphs(10.0, |_| {}, BLUE),
        glyphs(10.0, |run| run.font = "Serif".into(), RED),
        glyphs(10.0, |run| run.size = 13.0, RED),
        glyphs(10.0, |run| run.glyphs[1] = 3, RED),
        glyphs(10.0, |run| run.positions[1].x = 9.0, RED),
    ]
}

fn images() -> Vec<Draw> {
    let image = |channel: u8| Image::from_rgba8(1, 1, vec![channel, 0, 0, 255]).unwrap();
    let (red, dark) = (image(255), image(100));
    let place = |image: &Image, rect: Rect, sampling: ImageSampling| {
        let image = image.clone();
        draw(move |list| list.draw_image(image.clone(), rect, sampling))
    };
    vec![
        place(&red, AREA, ImageSampling::Linear),
        place(&dark, AREA, ImageSampling::Linear),
        place(&red, AREA.inset(1.0), ImageSampling::Linear),
        place(&red, AREA, ImageSampling::Nearest),
    ]
}

fn variants() -> Vec<(&'static str, Vec<Draw>)> {
    let square = || draw(|list| list.fill_rounded_rect(AREA, 4.0, RED));
    let wrapped = |push: Draw, pop: fn(&mut DisplayList) -> Drawn| {
        let inner = square();
        draw(move |list| {
            push(list)?;
            inner(list)?;
            pop(list)
        })
    };
    let opacity = |value: f64| {
        wrapped(
            Box::new(move |list| list.push_opacity(value)),
            DisplayList::pop_opacity,
        )
    };
    let transform = |value: Transform| {
        wrapped(
            Box::new(move |list| list.push_transform(value)),
            DisplayList::pop_transform,
        )
    };
    let clip = |path: Path| {
        wrapped(
            Box::new(move |list| list.push_clip_path(path.clone())),
            DisplayList::pop_clip,
        )
    };
    vec![
        (
            "path",
            curves()
                .into_iter()
                .map(|path| {
                    draw(move |list| {
                        list.stroke_path(path.clone(), Paint::Solid(RED), StrokeStyle::new(2.0))
                    })
                })
                .collect(),
        ),
        (
            "fill paint",
            paints()
                .into_iter()
                .map(|paint| {
                    draw(move |list| {
                        list.fill_path(Path::rect(AREA), paint.clone(), FillRule::NonZero)
                    })
                })
                .collect(),
        ),
        (
            "fill rule",
            [FillRule::NonZero, FillRule::EvenOdd]
                .map(|rule| {
                    draw(move |list| list.fill_path(Path::rect(AREA), Paint::Solid(RED), rule))
                })
                .into(),
        ),
        (
            "stroke",
            strokes()
                .into_iter()
                .map(|style| {
                    draw(move |list| {
                        list.stroke_path(Path::rect(AREA), Paint::Solid(RED), style.clone())
                    })
                })
                .collect(),
        ),
        (
            "shadow",
            shadows()
                .into_iter()
                .map(|shadow| draw(move |list| list.draw_shadow(AREA, 4.0, shadow)))
                .collect(),
        ),
        ("text", texts()),
        ("glyphs", glyphs()),
        ("image", images()),
        ("opacity", vec![opacity(1.0), opacity(0.5)]),
        (
            "transform",
            vec![
                transform(Transform::IDENTITY),
                transform(Transform::scale(1.5, 1.0)),
                transform(Transform::translate(0.0, 1.0)),
            ],
        ),
        (
            "clip path",
            vec![
                clip(Path::rounded_rect(AREA, 2.0)),
                clip(Path::rounded_rect(AREA, 12.0)),
            ],
        ),
    ]
}

fn list(draw: &Draw) -> DisplayList {
    let mut list = DisplayList::new();
    draw(&mut list).unwrap();
    list
}

#[test]
fn a_change_to_any_visible_field_of_a_command_repaints_it() {
    for (kind, draws) in variants() {
        let lists: Vec<DisplayList> = draws.iter().map(list).collect();
        for (a, old) in lists.iter().enumerate() {
            assert_eq!(damage(old, &list(&draws[a])), None, "{kind} {a} unchanged");
            for (b, new) in lists.iter().enumerate().filter(|(b, _)| *b != a) {
                assert!(damage(old, new).is_some(), "{kind}: {a} became {b}");
            }
        }
    }
}
