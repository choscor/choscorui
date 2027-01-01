#![cfg(target_os = "linux")]

use choscorui_core::{
    Color, DisplayList, FontSlant, FontWeight, Point, Size, Support, TextDirection, TextLayout,
    TextLayoutCache, TextRun, TextShaper, TextStyle,
};
use choscorui_linux::{
    LinuxTextShaper, add_font_file, available_font_families, render_offscreen, text_shaping_support,
};
use std::path::{Path, PathBuf};

static SHAPER: LinuxTextShaper = LinuxTextShaper;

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

fn renamed_font(source: &Path, from: &str, to: &str) -> PathBuf {
    assert_eq!(from.len(), to.len());
    let wide = |name: &str| -> Vec<u8> { name.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let mut bytes = std::fs::read(source).unwrap();
    for (from, to) in [(from.into(), to.into()), (wide(from), wide(to))] {
        let places: Vec<usize> = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, window)| *window == from)
            .map(|(at, _)| at)
            .collect();
        for at in places {
            bytes[at..at + to.len()].copy_from_slice(&to);
        }
    }
    let path = std::env::temp_dir().join(format!("choscorui-font-{}.ttf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_font_file_gives_its_family_to_the_app() {
    let installed = ["truetype/dejavu", "dejavu-sans-fonts", "TTF"]
        .map(|folder| {
            Path::new("/usr/share/fonts")
                .join(folder)
                .join("DejaVuSansMono.ttf")
        })
        .into_iter()
        .find(|path| path.exists())
        .expect("the DejaVu fonts");
    let path = renamed_font(&installed, "DejaVu", "Choscr");
    let style = TextStyle::new("Choscr Sans Mono", 20.0);
    let width = |text| shape(text, &style, None).lines()[0].width;
    assert!(
        (width("iiii") - width("mmmm")).abs() > 1.0,
        "a fallback font"
    );
    assert_eq!(add_font_file(&path), ["Choscr Sans Mono"]);
    assert_eq!(add_font_file(&path), ["Choscr Sans Mono"]);
    assert!(
        (width("iiii") - width("mmmm")).abs() < 0.01,
        "the added font"
    );
    assert!(add_font_file(Path::new("/nowhere.ttf")).is_empty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_libraries_load_and_list_the_installed_families() {
    assert_eq!(text_shaping_support(), Support::Supported);
    let families = available_font_families();
    assert!(
        families.iter().any(|family| family == "DejaVu Sans"),
        "{families:?}"
    );
    assert!(families.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn ascii_text_has_positive_width_and_one_glyph_per_character() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let layout = shape("Hello", &style, None);
    assert_eq!(layout.fonts(), vec!["DejaVuSans"]);
    assert!(layout.size().width > 20.0 && layout.size().width < 60.0);
    assert!(layout.first_baseline() > 10.0);
    let line = &layout.lines()[0];
    assert_eq!(line.carets.len(), 6);
    assert!(
        line.carets
            .windows(2)
            .all(|pair| pair[0].primary < pair[1].primary)
    );
    assert_eq!(line.runs[0].glyphs.len(), 5);
    assert!((line.carets[5].primary - line.width).abs() < 1e-9);
}

#[test]
fn shaping_scales_with_the_size() {
    let small = shape("Scaling text", &TextStyle::new("DejaVu Sans", 10.0), None);
    let large = shape("Scaling text", &TextStyle::new("DejaVu Sans", 13.5), None);
    let ratio = large.size().width / small.size().width;
    assert!((ratio - 1.35).abs() < 0.01, "{ratio}");
}

#[test]
fn weight_slant_and_tracking_change_the_face_and_the_width() {
    let regular = TextStyle::new("DejaVu Sans", 14.0);
    let bold = regular.clone().with_weight(FontWeight::BOLD);
    let text = "Weights";
    let regular_layout = shape(text, &regular, None);
    let bold_layout = shape(text, &bold, None);
    assert_eq!(bold_layout.fonts(), vec!["DejaVuSans-Bold"]);
    assert!(bold_layout.size().width > regular_layout.size().width);

    let italic = TextStyle::new("Liberation Sans", 14.0).with_slant(FontSlant::Italic);
    let italic_layout = shape(text, &italic, None);
    assert!(
        italic_layout.fonts()[0].contains("Italic"),
        "{:?}",
        italic_layout.fonts()
    );

    let tracked = regular.clone().with_tracking(2.0);
    let tracked_layout = shape(text, &tracked, None);
    let gain = tracked_layout.size().width - regular_layout.size().width;
    assert!((gain - 2.0 * text.len() as f64).abs() < 1e-6, "{gain}");
}

#[test]
fn generic_families_resolve() {
    let mono = TextStyle::new("ui-monospace", 12.0);
    let narrow = shape("iiii", &mono, None).size().width;
    let wide = shape("WWWW", &mono, None).size().width;
    assert!((narrow - wide).abs() < 1e-6);
    let ui = shape("System", &TextStyle::new("system-ui", 12.0), None);
    assert!(ui.size().width > 0.0);
}

#[test]
fn lines_wrap_at_spaces_within_the_width() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let text = "the quick brown fox jumps over the lazy dog";
    let one_line = shape(text, &style, None).size().width;
    let width = one_line / 3.0;
    let layout = shape(text, &style, Some(width));
    assert!(layout.lines().len() >= 3, "{:?}", line_texts(&layout));
    for line in layout.lines() {
        assert!(line.width <= width + 1e-6, "{} > {width}", line.width);
    }
    for text in &line_texts(&layout)[..layout.lines().len() - 1] {
        assert!(text.ends_with(' '), "{text:?}");
    }
    let joined: String = line_texts(&layout).concat();
    assert_eq!(joined, text);
    let mut previous = 0.0;
    for line in layout.lines() {
        assert!(line.baseline > previous);
        previous = line.baseline;
    }
}

#[test]
fn a_grapheme_wider_than_the_width_gets_its_own_line() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let layout = shape("WWW", &style, Some(1.0));
    assert_eq!(line_texts(&layout), vec!["W", "W", "W"]);
}

#[test]
fn a_missing_glyph_falls_back_per_cluster() {
    let style = TextStyle::new("Liberation Sans", 14.0);
    let layout = shape("abc مرحبا", &style, None);
    let fonts = layout.fonts();
    assert!(fonts.contains(&"LiberationSans"), "{fonts:?}");
    assert!(
        fonts.iter().any(|font| font.starts_with("DejaVuSans")),
        "{fonts:?}"
    );
    for run in layout.lines().iter().flat_map(|line| &line.runs) {
        assert!(run.glyphs.iter().all(|glyph| *glyph != 0), "{run:?}");
    }
    let mono = style.clone().with_fallback(&["DejaVu Sans Mono"]);
    let layout = shape("مرحبا", &mono, None);
    assert_eq!(layout.fonts(), vec!["DejaVuSansMono"]);
}

#[test]
fn cjk_text_falls_back_when_a_font_covers_it() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let layout = shape("漢字", &style, None);
    let glyphs: Vec<u16> = layout.lines()[0]
        .runs
        .iter()
        .flat_map(|run| run.glyphs.clone())
        .collect();
    if glyphs.contains(&0) {
        eprintln!(
            "skipped: no installed font covers 漢字 ({:?})",
            layout.fonts()
        );
        return;
    }
    assert_ne!(layout.fonts(), vec!["DejaVuSans"]);
}

#[test]
fn right_to_left_paragraphs_align_right_and_order_runs() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let text = "שלום abc";
    let layout = shape(text, &style, Some(200.0));
    let line = &layout.lines()[0];
    assert!(line.right_to_left);
    assert!(line.offset_x > 0.0);
    let (first_left, first_right) = line.extents[0];
    assert!(
        line.extents
            .iter()
            .all(|(left, _)| *left <= first_left + 1e-9)
    );
    assert!((line.carets[0].primary - first_right).abs() < 1e-9);
    let latin = &line.extents[5..8];
    assert!(latin.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert!(line.runs.iter().any(|run| run.right_to_left));
    assert!(line.runs.iter().any(|run| !run.right_to_left));
}

#[test]
fn hit_testing_returns_each_caret() {
    let style = TextStyle::new("DejaVu Sans", 14.0);
    let layout = shape("hit test\nsecond", &style, Some(300.0));
    for caret in 0..=layout.grapheme_count() {
        let rect = layout.caret_rect(caret).unwrap();
        let point = Point::new(rect.origin.x, rect.origin.y + rect.size.height / 2.0);
        assert_eq!(layout.hit_test(point), caret, "caret {caret}");
    }
}

#[test]
fn paragraphs_join_like_the_cache() {
    let style = TextStyle::new("DejaVu Sans", 14.0).with_line_height(1.25);
    let text = "first paragraph\n\nthird one";
    let direct = shape(text, &style, Some(80.0));
    let mut cache = TextLayoutCache::new(16, 1 << 20);
    let joined = cache
        .layout_paragraphs(&SHAPER, text, &style, Some(80.0))
        .unwrap();
    assert_eq!(*joined, direct);
}

#[test]
fn invalid_input_is_an_error() {
    assert!(SHAPER.shape("x", &TextStyle::new("", 14.0), None).is_err());
    assert!(
        SHAPER
            .shape("x", &TextStyle::new("DejaVu Sans", 14.0), Some(0.0))
            .is_err()
    );
    let empty = shape("", &TextStyle::new("DejaVu Sans", 14.0), None);
    assert_eq!(empty.lines().len(), 1);
    assert_eq!(empty.size().width, 0.0);
}

fn ink(image: &choscorui_core::Image) -> usize {
    image
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] < 128)
        .count()
}

#[test]
fn draw_text_and_draw_glyphs_place_glyphs_identically() {
    for (family, text) in [
        ("DejaVu Sans", "Hello, glyphs!"),
        ("Liberation Serif", "Fallback: مرحبا"),
    ] {
        let run = TextRun {
            family,
            size: 16.0,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Upright,
            tracking: 0.5,
        };
        let style = TextStyle::new(family, 16.0).with_tracking(0.5);
        let baseline = Point::new(6.0, 30.0);
        let mut by_text = DisplayList::new();
        by_text.fill_rect(
            choscorui_core::Rect::from_xywh(0.0, 0.0, 200.0, 48.0),
            Color::WHITE,
        );
        let mut by_glyphs = by_text.clone();
        by_text
            .draw_text_run(baseline, text, &run, Color::BLACK)
            .unwrap();
        let layout = shape(text, &style, None);
        let origin = Point::new(baseline.x, baseline.y - layout.first_baseline());
        layout.draw(&mut by_glyphs, origin, Color::BLACK).unwrap();
        for scale in [1.0, 2.0] {
            let size = Size::new(200.0, 48.0);
            let a = render_offscreen(&by_text, size, scale).unwrap();
            let b = render_offscreen(&by_glyphs, size, scale).unwrap();
            assert!(ink(&a) > 50, "{family} drew no text");
            assert_eq!(a.pixels(), b.pixels(), "{family} at {scale}x");
        }
    }
}

#[test]
fn glyphs_land_inside_the_measured_box() {
    let style = TextStyle::new("DejaVu Sans", 20.0);
    let layout = shape("Box", &style, None);
    let mut list = DisplayList::new();
    let origin = Point::new(10.0, 10.0);
    layout.draw(&mut list, origin, Color::BLACK).unwrap();
    let image = render_offscreen(&list, Size::new(80.0, 48.0), 1.0).unwrap();
    let size = layout.size();
    let (mut left, mut right) = (u32::MAX, 0);
    for y in 0..image.height() {
        for x in 0..image.width() {
            if image.pixel(x, y).unwrap()[3] > 128 {
                left = left.min(x);
                right = right.max(x);
                assert!(
                    f64::from(y) >= origin.y - 1.0 && f64::from(y) <= origin.y + size.height + 1.0
                );
            }
        }
    }
    assert!(f64::from(left) >= origin.x - 1.0, "{left}");
    assert!(f64::from(right) <= origin.x + size.width + 1.0, "{right}");
    assert!(f64::from(right - left) > size.width * 0.8);
}

#[test]
fn right_to_left_direction_can_be_forced() {
    let style = TextStyle::new("DejaVu Sans", 14.0).with_direction(TextDirection::RightToLeft);
    let layout = shape("abc", &style, Some(100.0));
    let line = &layout.lines()[0];
    assert!(line.right_to_left);
    assert!((line.offset_x + line.width - 100.0).abs() < 1e-6);
}
