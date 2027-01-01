#![cfg(windows)]

use choscorui_core::{
    Color, DisplayList, FontSlant, FontWeight, Image, Point, Rect, Size, Support, TextLayout,
    TextLayoutCache, TextRun, TextShaper, TextStyle,
};
use choscorui_windows::{
    WindowsTextShaper, add_font_file, available_font_families, render_offscreen,
    text_shaping_support,
};
use std::path::{Path, PathBuf};

static SHAPER: WindowsTextShaper = WindowsTextShaper;
const FAMILY: &str = "Arial";

fn shape(text: &str, style: &TextStyle, width: Option<f64>) -> TextLayout {
    SHAPER.shape(text, style, width).unwrap()
}

fn line_texts(layout: &TextLayout) -> Vec<&str> {
    layout
        .lines()
        .iter()
        .map(|line| &layout.text()[line.bytes.clone()])
        .collect()
}

#[test]
fn the_installed_families_come_in_order_without_repeats() {
    assert_eq!(text_shaping_support(), Support::Supported);
    let families = available_font_families();
    assert!(!families.is_empty());
    assert!(families.windows(2).all(|pair| pair[0] < pair[1]));
}

fn consolas_named(name: &str) -> PathBuf {
    let wide = |name: &str| -> Vec<u8> { name.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let (from, to) = (wide("Consolas"), wide(name));
    assert_eq!(from.len(), to.len());
    let windows = std::env::var_os("SystemRoot").unwrap();
    let mut bytes = std::fs::read(Path::new(&windows).join("Fonts\\consola.ttf")).unwrap();
    while let Some(at) = bytes.windows(from.len()).position(|part| part == from) {
        bytes[at..at + to.len()].copy_from_slice(&to);
    }
    let path = std::env::temp_dir().join(format!("choscorui-font-{}.ttf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_font_file_gives_its_family_to_the_app() {
    let path = consolas_named("Choscory");
    let style = TextStyle::new("Choscory", 20.0);
    let width = |text| shape(text, &style, None).lines()[0].width;
    assert!(
        (width("iiii") - width("mmmm")).abs() > 1.0,
        "a fallback font"
    );
    assert_eq!(add_font_file(&path), ["Choscory"]);
    assert_eq!(add_font_file(&path), ["Choscory"]);
    assert!(
        (width("iiii") - width("mmmm")).abs() < 0.01,
        "the added font"
    );
    assert!(available_font_families().contains(&"Choscory".to_owned()));
    assert!(add_font_file(Path::new("C:\\nowhere.ttf")).is_empty());
}

#[test]
fn latin_text_has_one_caret_per_character_and_scales_with_the_size() {
    let small = shape("Hello", &TextStyle::new(FAMILY, 10.0), None);
    let line = &small.lines()[0];
    assert_eq!(line.carets.len(), 6);
    assert!(
        line.carets
            .windows(2)
            .all(|pair| pair[0].primary < pair[1].primary)
    );
    assert!((line.carets[5].primary - line.width).abs() < 1e-9);
    let large = shape("Hello", &TextStyle::new(FAMILY, 13.5), None);
    let ratio = large.size().width / small.size().width;
    assert!((ratio - 1.35).abs() < 0.01, "{ratio}");
}

#[test]
fn weight_slant_and_tracking_change_the_text() {
    let regular = TextStyle::new(FAMILY, 14.0);
    let text = "Weights";
    let plain = shape(text, &regular, None);
    let bold = shape(text, &regular.clone().with_weight(FontWeight::BOLD), None);
    assert_ne!(bold.fonts(), plain.fonts());
    assert!(bold.size().width > plain.size().width);
    let italic = shape(text, &regular.clone().with_slant(FontSlant::Italic), None);
    assert_ne!(italic.fonts(), plain.fonts());
    let tracked = shape(text, &regular.with_tracking(2.0), None);
    let gain = tracked.size().width - plain.size().width;
    assert!((gain - 2.0 * text.len() as f64).abs() < 1e-6, "{gain}");
}

#[test]
fn lines_wrap_at_spaces_and_split_only_wide_words() {
    let style = TextStyle::new(FAMILY, 14.0);
    let text = "the quick brown fox jumps over the lazy dog";
    let width = shape(text, &style, None).size().width / 3.0;
    let layout = shape(text, &style, Some(width));
    let lines = line_texts(&layout);
    assert!(lines.len() >= 3, "{lines:?}");
    assert!(layout.lines().iter().all(|line| line.width <= width + 1e-6));
    assert!(
        lines[..lines.len() - 1]
            .iter()
            .all(|line| line.ends_with(' ')),
        "{lines:?}"
    );
    assert_eq!(lines.concat(), text);
    assert_eq!(
        line_texts(&shape("WWW", &style, Some(1.0))),
        ["W", "W", "W"]
    );
}

#[test]
fn a_missing_glyph_falls_back_to_another_font() {
    let style = TextStyle::new("Consolas", 14.0);
    for text in ["漢字", "שלום", "안녕"] {
        let layout = shape(text, &style, None);
        let runs: Vec<_> = layout.lines().iter().flat_map(|line| &line.runs).collect();
        if !available_font_families()
            .iter()
            .any(|family| family == "Segoe UI")
        {
            return;
        }
        assert!(
            runs.iter().all(|run| !run.glyphs.contains(&0)),
            "{text}: {:?}",
            layout.fonts()
        );
    }
}

#[test]
fn right_to_left_paragraphs_align_right_and_order_runs() {
    let style = TextStyle::new(FAMILY, 14.0);
    let layout = shape("שלום abc", &style, Some(200.0));
    let line = &layout.lines()[0];
    assert!(line.right_to_left && line.offset_x > 0.0);
    let (first_left, first_right) = line.extents[0];
    assert!(
        line.extents
            .iter()
            .all(|(left, _)| *left <= first_left + 1e-9)
    );
    assert!((line.carets[0].primary - first_right).abs() < 1e-9);
    let latin = &line.extents[5..8];
    assert!(latin.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn hit_tests_and_paragraphs_agree_with_the_shared_layout() {
    let style = TextStyle::new(FAMILY, 14.0).with_line_height(1.25);
    let text = "first paragraph\n\nthird one";
    let layout = shape(text, &style, Some(80.0));
    for caret in 0..=layout.grapheme_count() {
        let rect = layout.caret_rect(caret).unwrap();
        let point = Point::new(rect.origin.x, rect.center().y);
        assert_eq!(layout.hit_test(point), caret, "caret {caret}");
    }
    let mut cache = TextLayoutCache::new(16, 1 << 20);
    let joined = cache
        .layout_paragraphs(&SHAPER, text, &style, Some(80.0))
        .unwrap();
    assert_eq!(*joined, layout);
}

#[test]
fn invalid_input_is_an_error() {
    let valid = TextStyle::new(FAMILY, 14.0);
    assert!(SHAPER.shape("x", &TextStyle::new("", 14.0), None).is_err());
    assert!(SHAPER.shape("x", &valid, Some(0.0)).is_err());
    let empty = shape("", &valid, None);
    assert_eq!((empty.lines().len(), empty.size().width), (1, 0.0));
}

fn ink(image: &Image) -> usize {
    let pixels = image.pixels().as_chunks::<4>().0;
    pixels.iter().filter(|pixel| pixel[0] < 128).count()
}

#[test]
fn text_and_its_glyphs_paint_the_same_pixels() {
    let run = TextRun {
        family: FAMILY,
        size: 16.0,
        weight: FontWeight::REGULAR,
        slant: FontSlant::Upright,
        tracking: 0.5,
    };
    let style = TextStyle::new(FAMILY, 16.0).with_tracking(0.5);
    let baseline = Point::new(6.0, 30.0);
    let size = Size::new(200.0, 48.0);
    let mut by_text = DisplayList::new();
    by_text.fill_rect(Rect::new(Point::new(0.0, 0.0), size), Color::WHITE);
    let mut by_glyphs = by_text.clone();
    by_text
        .draw_text_run(baseline, "Hello, glyphs!", &run, Color::BLACK)
        .unwrap();
    let layout = shape("Hello, glyphs!", &style, None);
    let origin = Point::new(baseline.x, baseline.y - layout.first_baseline());
    layout.draw(&mut by_glyphs, origin, Color::BLACK).unwrap();
    for scale in [1.0, 2.0] {
        let text = render_offscreen(&by_text, size, scale).unwrap();
        let glyphs = render_offscreen(&by_glyphs, size, scale).unwrap();
        assert!(ink(&text) > 50, "no text");
        assert_eq!(text.pixels(), glyphs.pixels(), "at {scale}x");
    }
}
