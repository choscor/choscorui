#![cfg(any(target_os = "macos", target_os = "linux", windows))]

mod parity;

use choscorui_core::{Color, DisplayList, Image, Rect};
use choscorui_render::{Raster, compare};
use parity::{HEIGHT, WIDTH, background, fixtures};

#[cfg(target_os = "macos")]
fn native(list: &DisplayList, width: u32, height: u32, scale: f64) -> Image {
    choscorui_macos::MacBitmap::render(list, width, height, scale)
        .unwrap()
        .to_image()
        .unwrap()
}

#[cfg(any(target_os = "linux", windows))]
fn native(list: &DisplayList, width: u32, height: u32, scale: f64) -> Image {
    #[cfg(target_os = "linux")]
    use choscorui_linux::render_offscreen;
    #[cfg(windows)]
    use choscorui_windows::render_offscreen;
    let size = choscorui_core::Size::new(f64::from(width) / scale, f64::from(height) / scale);
    let image = render_offscreen(list, size, scale).unwrap();
    assert_eq!((image.width(), image.height()), (width, height));
    image
}

#[test]
fn software_and_native_painters_agree_at_one_and_two_times_scale() {
    let mut different = Vec::new();
    for (name, list) in fixtures() {
        for scale in [1.0, 2.0] {
            let width = (WIDTH * scale) as u32;
            let height = (HEIGHT * scale) as u32;
            let software = Raster::render(&list, width, height, scale).unwrap();
            let native = native(&list, width, height, scale);
            let (worst, share) = compare(software.pixels(), native.pixels(), 24).unwrap();
            if share >= 0.005 {
                let share = share * 100.0;
                different.push(format!("{name} at {scale}x: {share:.2}%, worst {worst}"));
            }
        }
    }
    assert!(different.is_empty(), "{different:#?}");
}

#[test]
fn backdrop_blur_softens_what_is_beneath() {
    let mut list = background();
    list.fill_rect(Rect::from_xywh(0.0, 0.0, 32.0, HEIGHT), Color::BLACK);
    list.backdrop_blur(Rect::from_xywh(16.0, 8.0, 32.0, 32.0), 0.0, 4.0)
        .unwrap();
    let native = native(&list, WIDTH as u32, HEIGHT as u32, 1.0);
    let software = Raster::render(&list, WIDTH as u32, HEIGHT as u32, 1.0).unwrap();
    for pixels in [native.pixels(), software.pixels()] {
        let at = (24 * WIDTH as usize + 32) * 4;
        assert!((64..192).contains(&pixels[at]), "{}", pixels[at]);
        let outside = (4 * WIDTH as usize + 32) * 4;
        assert_eq!(pixels[outside], 255);
    }
}
