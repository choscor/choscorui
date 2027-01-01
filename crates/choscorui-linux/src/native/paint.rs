use choscorui_core::{DisplayList, Point, Rect};

pub(crate) struct Pixels<'a> {
    pub(crate) bytes: &'a mut [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: usize,
}

pub(crate) fn paint(list: &DisplayList, pixels: &mut Pixels<'_>, scale: f64, region: Rect) {
    paint_at(list, pixels, scale, region, Point::new(0.0, 0.0));
}

pub(crate) fn paint_at(
    list: &DisplayList,
    pixels: &mut Pixels<'_>,
    scale: f64,
    region: Rect,
    origin: Point,
) {
    let result = crate::paint::paint_into_at(
        list,
        pixels.bytes,
        (pixels.width, pixels.height, pixels.stride),
        scale,
        Some(region),
        origin,
    );
    if let Err(error) = result {
        eprintln!("choscorui: painting failed: {error}");
    }
}
