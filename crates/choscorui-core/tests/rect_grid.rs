use choscorui_core::{Point, Rect};

const QUARTER: f64 = 0.25;

fn grid(range: std::ops::RangeInclusive<i32>) -> impl Iterator<Item = f64> + Clone {
    range.map(|step| f64::from(step) * QUARTER)
}

fn spans() -> Vec<(f64, f64)> {
    grid(-6..=6)
        .flat_map(|start| grid(0..=6).map(move |extent| (start, extent)))
        .collect()
}

fn for_every_pair_and_point(check: impl Fn(Rect, Rect, Point)) {
    let column = |(start, extent)| Rect::from_xywh(start, 0.0, extent, 1.0);
    let row = |(start, extent)| Rect::from_xywh(0.0, start, 1.0, extent);
    for first in spans() {
        for second in spans() {
            for at in grid(-7..=13) {
                check(column(first), column(second), Point::new(at, 0.5));
                check(row(first), row(second), Point::new(0.5, at));
            }
        }
    }
}

#[test]
fn an_intersection_holds_exactly_the_shared_points() {
    for_every_pair_and_point(|a, b, point| {
        let shared = a
            .intersection(b)
            .is_some_and(|overlap| overlap.contains(point));
        assert_eq!(
            shared,
            a.contains(point) && b.contains(point),
            "{a:?} {b:?} {point:?}"
        );
    });
}

#[test]
fn a_union_holds_every_point_of_both() {
    for_every_pair_and_point(|a, b, point| {
        if a.contains(point) || b.contains(point) {
            assert!(a.union(b).contains(point), "{a:?} {b:?} {point:?}");
        }
    });
}
