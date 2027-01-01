#![cfg(target_os = "macos")]

use choscorui_core::{Color, DisplayList, Point, PrintJob, Rect, Size};
use choscorui_macos::{DesktopError, decode_image, pdf};

fn page(bar: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    let white = Color::rgba8(255, 255, 255, 255);
    let black = Color::rgba8(0, 0, 0, 255);
    list.fill_rect(Rect::from_xywh(0.0, 0.0, 200.0, 100.0), white);
    list.fill_rect(bar, black);
    list.draw_text(Point::new(20.0, 80.0), "Total", "Helvetica", 14.0, black)
        .unwrap();
    list
}

#[test]
fn each_page_of_a_job_keeps_its_place_and_its_text_in_the_pdf() {
    let job = PrintJob {
        title: "Invoice 7".to_owned(),
        size: Size::new(200.0, 100.0),
        pages: vec![
            page(Rect::from_xywh(20.0, 10.0, 100.0, 20.0)),
            page(Rect::from_xywh(20.0, 40.0, 100.0, 20.0)),
        ],
    };
    let bytes = pdf(&job).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"), "two pages");
    assert!(text.contains("/Font"), "the text stays text");

    let image = decode_image(&bytes).unwrap();
    let scale = f64::from(image.width()) / job.size.width;
    let dark = |x: f64, y: f64| {
        let (x, y) = ((x * scale) as usize, (y * scale) as usize);
        image.pixels()[(y * image.width() as usize + x) * 4] < 64
    };
    assert!(dark(70.0, 20.0), "the bar is near the top");
    assert!(!dark(70.0, 50.0));
    assert!(!dark(150.0, 20.0));
}

#[test]
fn a_title_with_a_nul_is_refused() {
    let job = PrintJob {
        title: "a\0b".to_owned(),
        size: Size::new(100.0, 100.0),
        pages: Vec::new(),
    };
    assert_eq!(pdf(&job), Err(DesktopError::InvalidText));
}
