#![cfg(target_os = "macos")]

use choscorui_core::{Color, DisplayList, Image, Point, PrintJob, Rect, Size};
use choscorui_macos::{DesktopError, decode_image, pdf};
use std::process::Command;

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

fn first_page(pdf: &[u8]) -> Image {
    let folder = std::env::temp_dir().join(format!("choscorui-printing-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (paper, picture) = (folder.join("page.pdf"), folder.join("page.png"));
    std::fs::write(&paper, pdf).unwrap();
    let output = Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(&paper)
        .arg("--out")
        .arg(&picture)
        .output()
        .unwrap();
    let image = std::fs::read(&picture);
    std::fs::remove_dir_all(&folder).unwrap();
    let image = image.unwrap_or_else(|error| panic!("{error}: {output:?}"));
    decode_image(&image).unwrap()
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

    let image = first_page(&bytes);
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
