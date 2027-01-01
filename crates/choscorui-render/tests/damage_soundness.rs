use choscorui_core::{
    Color, DisplayList, LineCap, Paint, Path, Point, Rect, Shadow, StrokeStyle, Transform, damage,
};
use choscorui_render::Raster;

const SIDE: u32 = 32;
const ANTIALIAS_MARGIN: f64 = 1.0;
const RED: Color = Color::rgb8(220, 30, 30);
const BLUE: Color = Color::rgb8(30, 30, 220);

type Draw = fn(&mut DisplayList);

const DRAWS: &[(&str, Draw)] = &[
    ("red", |list| {
        list.fill_rect(Rect::from_xywh(4.0, 4.0, 10.0, 10.0), RED);
    }),
    ("blue", |list| {
        list.fill_rect(Rect::from_xywh(9.0, 9.0, 10.0, 10.0), BLUE);
    }),
    ("translucent", |list| {
        list.fill_rect(
            Rect::from_xywh(7.0, 2.0, 6.0, 20.0),
            Color::rgba8(20, 200, 20, 120),
        );
    }),
    ("clipped", |list| {
        list.push_clip(Rect::from_xywh(6.0, 6.0, 5.0, 5.0));
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 20.0, 20.0), BLUE);
        list.pop_clip().unwrap();
    }),
    ("rotated", |list| {
        list.push_transform(Transform::rotate(0.5)).unwrap();
        list.fill_rect(Rect::from_xywh(12.0, 2.0, 8.0, 5.0), RED);
        list.pop_transform().unwrap();
    }),
    ("faded red", |list| {
        list.push_opacity(0.5).unwrap();
        list.fill_rect(Rect::from_xywh(4.0, 4.0, 10.0, 10.0), RED);
        list.pop_opacity().unwrap();
    }),
    ("faded blue", |list| {
        list.push_opacity(0.5).unwrap();
        list.fill_rect(Rect::from_xywh(9.0, 9.0, 10.0, 10.0), BLUE);
        list.pop_opacity().unwrap();
    }),
    ("faded group", |list| {
        list.push_opacity(0.5).unwrap();
        list.fill_rect(Rect::from_xywh(4.0, 4.0, 10.0, 10.0), RED);
        list.fill_rect(Rect::from_xywh(9.0, 9.0, 10.0, 10.0), BLUE);
        list.pop_opacity().unwrap();
    }),
    ("blur", |list| {
        list.backdrop_blur(Rect::from_xywh(10.0, 0.0, 14.0, 28.0), 0.0, 2.0)
            .unwrap();
    }),
    ("clipped blur", |list| {
        list.push_clip(Rect::from_xywh(16.0, 6.0, 4.0, 10.0));
        list.backdrop_blur(Rect::from_xywh(8.0, 2.0, 20.0, 20.0), 3.0, 3.0)
            .unwrap();
        list.pop_clip().unwrap();
    }),
    ("sharp miter", |list| {
        let mut path = Path::new();
        path.move_to(Point::new(2.0, 15.0));
        path.line_to(Point::new(10.0, 16.0));
        path.line_to(Point::new(2.0, 17.0));
        list.stroke_path(path, Paint::Solid(BLUE), StrokeStyle::new(3.0))
            .unwrap();
    }),
    ("square cap", |list| {
        let mut path = Path::new();
        path.move_to(Point::new(8.0, 8.0));
        path.line_to(Point::new(16.0, 16.0));
        let mut style = StrokeStyle::new(8.0);
        style.cap = LineCap::Square;
        list.stroke_path(path, Paint::Solid(RED), style).unwrap();
    }),
    ("shadow", |list| {
        let shadow = Shadow::drop(Point::new(1.0, 3.0), 4.0, Color::BLACK);
        list.draw_shadow(Rect::from_xywh(10.0, 10.0, 8.0, 8.0), 2.0, shadow)
            .unwrap();
    }),
];

struct Frame {
    draws: Vec<usize>,
    list: DisplayList,
    pixels: Vec<[u8; 4]>,
}

impl Frame {
    fn new(draws: Vec<usize>) -> Self {
        let mut list = DisplayList::new();
        for draw in &draws {
            DRAWS[*draw].1(&mut list);
        }
        let raster = Raster::render(&list, SIDE, SIDE, 1.0).unwrap();
        let pixels = raster.pixels().as_chunks::<4>().0.to_vec();
        Self {
            draws,
            list,
            pixels,
        }
    }

    fn names(&self) -> Vec<&'static str> {
        self.draws.iter().map(|draw| DRAWS[*draw].0).collect()
    }
}

fn stale_pixels(old: &Frame, new: &Frame) -> usize {
    if old.pixels == new.pixels {
        return 0;
    }
    let repainted = damage(&old.list, &new.list).map(|region| region.inset(-ANTIALIAS_MARGIN));
    let side = SIDE as usize;
    (0..side * side)
        .filter(|index| old.pixels[*index] != new.pixels[*index])
        .filter(|index| {
            let pixel = Rect::from_xywh((index % side) as f64, (index / side) as f64, 1.0, 1.0);
            !repainted.is_some_and(|region| region.intersects(pixel))
        })
        .count()
}

fn assert_repaints(old: &Frame, new: &Frame) {
    let stale = stale_pixels(old, new);
    assert_eq!(stale, 0, "{:?} -> {:?}", old.names(), new.names());
}

#[test]
fn damage_covers_every_changed_pixel_between_all_lists_of_two_draws() {
    let count = DRAWS.len();
    let mut frames = vec![Frame::new(Vec::new())];
    for first in 0..count {
        frames.push(Frame::new(vec![first]));
        frames.extend((0..count).map(|second| Frame::new(vec![first, second])));
    }
    for old in &frames {
        for new in &frames {
            assert_repaints(old, new);
        }
    }
}

#[test]
fn damage_covers_every_changed_pixel_when_three_draws_reorder_or_lose_one() {
    let count = DRAWS.len();
    for first in 0..count {
        for second in first..count {
            for third in second..count {
                let [a, b, c] = [first, second, third];
                let family = [
                    vec![a, b, c],
                    vec![a, c, b],
                    vec![b, a, c],
                    vec![b, c, a],
                    vec![c, a, b],
                    vec![c, b, a],
                    vec![a, b],
                    vec![a, c],
                    vec![b, c],
                ]
                .map(Frame::new);
                for old in &family {
                    for new in &family {
                        assert_repaints(old, new);
                    }
                }
            }
        }
    }
}

#[test]
fn reordering_draws_repaints_only_the_draws_that_moved() {
    let rect = |x| Rect::from_xywh(x, 0.0, 10.0, 10.0);
    let list = |order: [f64; 3]| {
        let mut list = DisplayList::new();
        for x in order {
            list.fill_rect(rect(x), RED);
        }
        list
    };
    let raised = damage(&list([0.0, 20.0, 40.0]), &list([20.0, 40.0, 0.0]));
    assert_eq!(raised, Some(rect(0.0)));
}
