use choscorui_core::{Rect, ScaleFactor, UniformStack};

fn any_quarter_points() -> f64 {
    f64::from(kani::any::<i16>() >> 4) / 4.0
}

fn any_extent() -> f64 {
    f64::from(kani::any::<u16>() >> 4) / 4.0
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn rect(self, start: f64, extent: f64) -> Rect {
        match self {
            Self::Horizontal => Rect::from_xywh(start, 0.0, extent, 1.0),
            Self::Vertical => Rect::from_xywh(0.0, start, 1.0, extent),
        }
    }
}

fn assert_pixels_cover(axis: Axis) {
    const SCALES: [f64; 5] = [1.0, 1.25, 1.5, 2.0, 3.0];
    let scale = SCALES[kani::any_where(|index: &usize| *index < SCALES.len())];
    let rect = axis.rect(any_quarter_points(), any_extent());
    let pixels = ScaleFactor::new(scale).unwrap().cover_pixels(rect);
    let (first, count, start, end) = match axis {
        Axis::Horizontal => (pixels.x, pixels.width, rect.min_x(), rect.max_x()),
        Axis::Vertical => (pixels.y, pixels.height, rect.min_y(), rect.max_y()),
    };
    assert!(first as f64 <= start * scale);
    assert!((first + count as i64) as f64 >= end * scale);
}

#[kani::proof]
fn covering_pixels_leave_no_column_out() {
    assert_pixels_cover(Axis::Horizontal);
}

#[kani::proof]
fn covering_pixels_leave_no_row_out() {
    assert_pixels_cover(Axis::Vertical);
}

#[kani::proof]
fn the_lazy_window_holds_every_item_that_overlaps() {
    const PITCHES: [(f64, f64); 4] = [(20.0, 4.0), (24.0, 0.0), (13.5, 2.25), (1.0, 0.0)];
    let (extent, spacing) = PITCHES[kani::any_where(|index: &usize| *index < PITCHES.len())];
    let count = usize::from(kani::any::<u8>());
    let stack = UniformStack::new(count, extent, spacing).unwrap();
    let (start, end) = (any_quarter_points(), any_quarter_points());
    kani::assume(start < end);
    let window = stack.window(start, end);
    assert!(window.start <= window.end && window.end <= count);
    let item = usize::from(kani::any::<u8>());
    kani::assume(item < count);
    let overlaps = stack.offset(item) < end && stack.offset(item) + extent > start;
    assert_eq!(window.contains(&item), overlaps);
}
