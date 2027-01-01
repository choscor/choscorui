use choscorui_core::{
    Color, DisplayList, DisplayListError, FillRule, GradientStop, Image, ImageError, ImageSampling,
    Paint, Path, Point, Rect, Shadow, Size, StrokeStyle, SvgDocument, SvgError, Transform, damage,
    parse_path_data,
};

fn red() -> Paint {
    Paint::Solid(Color::rgb8(255, 0, 0))
}

#[test]
fn paths_flatten_bound_and_hit_test_with_fill_rules() {
    let circle = Path::ellipse(Rect::from_xywh(0.0, 0.0, 20.0, 20.0));
    assert!(circle.contains(Point::new(10.0, 10.0), FillRule::NonZero));
    assert!(!circle.contains(Point::new(1.0, 1.0), FillRule::NonZero));
    let bounds = circle.bounds();
    assert!((bounds.size.width - 20.0).abs() < 1e-9);
    let mut rings = Path::rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0));
    rings.extend(&Path::rect(Rect::from_xywh(3.0, 3.0, 4.0, 4.0)));
    assert!(rings.contains(Point::new(5.0, 5.0), FillRule::NonZero));
    assert!(!rings.contains(Point::new(5.0, 5.0), FillRule::EvenOdd));
    let moved =
        Path::rect(Rect::from_xywh(0.0, 0.0, 1.0, 1.0)).transformed(Transform::translate(5.0, 5.0));
    assert_eq!(moved.bounds(), Rect::from_xywh(5.0, 5.0, 1.0, 1.0));
    let flat = circle.flatten(0.1);
    assert_eq!(flat.len(), 1);
    assert!(flat[0].1, "ellipse is closed");
}

#[test]
fn paints_interpolate_and_validate() {
    let gradient = Paint::LinearGradient {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::rgb8(0, 0, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb8(200, 100, 0),
            },
        ],
    };
    assert_eq!(
        gradient.color_at(Point::new(5.0, 3.0)),
        Color::rgb8(100, 50, 0)
    );
    assert_eq!(
        gradient.color_at(Point::new(-5.0, 0.0)),
        Color::rgb8(0, 0, 0)
    );
    let bad = Paint::RadialGradient {
        center: Point::new(0.0, 0.0),
        radius: 0.0,
        stops: vec![],
    };
    let mut list = DisplayList::new();
    assert_eq!(
        list.fill_path(
            Path::rect(Rect::from_xywh(0.0, 0.0, 1.0, 1.0)),
            bad,
            FillRule::NonZero
        ),
        Err(DisplayListError::InvalidPaint)
    );
    assert_eq!(
        list.stroke_path(
            Path::line(Point::new(0.0, 0.0), Point::new(1.0, 1.0)),
            red(),
            StrokeStyle::new(0.0)
        ),
        Err(DisplayListError::InvalidGeometry)
    );
    assert_eq!(
        list.pop_transform(),
        Err(DisplayListError::UnbalancedTransform)
    );
    assert!(Color::BLACK.contrast_ratio(Color::WHITE) > 20.9);
}

#[test]
fn images_validate_dimensions_and_compare_by_identity() {
    assert_eq!(
        Image::from_rgba8(0, 1, vec![]),
        Err(ImageError::InvalidDimensions)
    );
    assert_eq!(
        Image::from_rgba8(1, 1, vec![0; 3]),
        Err(ImageError::LengthMismatch)
    );
    let a = Image::from_rgba8(1, 1, vec![1, 2, 3, 4]).unwrap();
    let b = Image::from_rgba8(1, 1, vec![1, 2, 3, 4]).unwrap();
    assert_eq!(a, a.clone());
    assert_ne!(a, b);
    assert_eq!(a.pixel(0, 0), Some([1, 2, 3, 4]));
}

#[test]
fn images_from_a_function_always_build() {
    let image = Image::from_fn(3, 2, |x, y| [x as u8, y as u8, 0, 255]);
    assert_eq!((image.width(), image.height()), (3, 2));
    assert_eq!(image.pixel(2, 1), Some([2, 1, 0, 255]));
    assert_eq!(image.pixels().len(), 3 * 2 * 4);
    let empty = Image::from_fn(0, 0, |_, _| [9, 9, 9, 9]);
    assert_eq!((empty.width(), empty.height()), (1, 1));
    assert_eq!(empty.pixel(0, 0), Some([9, 9, 9, 9]));
}

#[test]
fn damage_covers_only_changed_draws_including_state() {
    let mut base = DisplayList::new();
    base.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK);
    base.fill_rect(Rect::from_xywh(100.0, 0.0, 10.0, 10.0), Color::BLACK);
    assert_eq!(damage(&base, &base.clone()), None);
    let mut changed = DisplayList::new();
    changed.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK);
    changed.fill_rect(Rect::from_xywh(100.0, 0.0, 10.0, 10.0), Color::WHITE);
    assert_eq!(
        damage(&base, &changed),
        Some(Rect::from_xywh(100.0, 0.0, 10.0, 10.0))
    );
    let mut moved = DisplayList::new();
    moved.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK);
    moved.fill_rect(Rect::from_xywh(100.0, 50.0, 10.0, 10.0), Color::BLACK);
    assert_eq!(
        damage(&base, &moved),
        Some(Rect::from_xywh(100.0, 0.0, 10.0, 60.0))
    );
    let wrap = |dx: f64| {
        let mut list = DisplayList::new();
        list.push_transform(Transform::translate(dx, 0.0)).unwrap();
        list.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK);
        list.pop_transform().unwrap();
        list
    };
    assert_eq!(
        damage(&wrap(0.0), &wrap(20.0)),
        Some(Rect::from_xywh(0.0, 0.0, 30.0, 10.0))
    );
    let clipped = |color| {
        let mut list = DisplayList::new();
        list.push_clip(Rect::from_xywh(0.0, 0.0, 5.0, 5.0));
        list.fill_rect(Rect::from_xywh(50.0, 50.0, 5.0, 5.0), color);
        list.pop_clip().unwrap();
        list
    };
    assert_eq!(damage(&clipped(Color::BLACK), &clipped(Color::WHITE)), None);
    let mut shadow = DisplayList::new();
    shadow
        .draw_shadow(
            Rect::from_xywh(10.0, 10.0, 10.0, 10.0),
            2.0,
            Shadow::drop(Point::new(0.0, 2.0), 4.0, Color::BLACK),
        )
        .unwrap();
    assert_eq!(
        damage(&DisplayList::new(), &shadow),
        Some(Rect::from_xywh(3.0, 5.0, 24.0, 24.0))
    );
}

#[test]
fn path_data_supports_all_commands() {
    let path = parse_path_data(
        "M10 10 h10 v10 H10 z m5 5 l1,1 c1 0 2 1 2 2 s1 2 2 2 q1 1 2 2 t2 2 a5 5 0 0 1 10 0 Z",
    )
    .unwrap();
    assert!(path.elements().len() > 10);
    assert!(path.contains(Point::new(15.0, 12.0), FillRule::NonZero));
    let arc = parse_path_data("M0 10 A10 10 0 0 1 20 10").unwrap();
    let top = arc.flatten(0.01)[0]
        .0
        .iter()
        .map(|p| p.y)
        .fold(f64::MAX, f64::min);
    assert!(
        (top - 0.0).abs() < 0.05,
        "semicircle reaches y=0, got {top}"
    );
    assert!(matches!(
        parse_path_data("M10"),
        Err(SvgError::InvalidPathData(_))
    ));
    assert!(matches!(
        parse_path_data("10 10"),
        Err(SvgError::InvalidPathData(_))
    ));
    assert!(matches!(
        parse_path_data("M0 0 X1"),
        Err(SvgError::Unsupported(_))
    ));
    let exp = parse_path_data("M1e1-5L.5.5").unwrap();
    assert_eq!(exp.bounds(), Rect::from_xywh(0.5, -5.0, 9.5, 5.5));
}

#[test]
fn svg_documents_import_shapes_styles_and_transforms() {
    let source = r##"<?xml version="1.0"?>
<!-- icon -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <title>Save</title>
  <g fill="currentColor" transform="translate(2 2)">
    <rect x="0" y="0" width="10" height="10" rx="2"/>
    <circle cx="15" cy="15" r="3" style="fill:#f00; fill-opacity:0.5"/>
  </g>
  <polyline points="0,0 4,4 8,0" fill="none" stroke="rgb(0, 0, 255)" stroke-width="2" stroke-linecap="round"/>
  <path d="M0 20 L4 20" stroke="#00f" fill="none"/>
</svg>"##;
    let doc = SvgDocument::parse(source).unwrap();
    assert_eq!(doc.view_box, Rect::from_xywh(0.0, 0.0, 24.0, 24.0));
    assert_eq!(doc.shapes.len(), 4);
    assert_eq!(
        doc.shapes[0].path.bounds(),
        Rect::from_xywh(2.0, 2.0, 10.0, 10.0)
    );
    let mut list = DisplayList::new();
    doc.draw(
        &mut list,
        Rect::from_xywh(0.0, 0.0, 48.0, 48.0),
        Color::rgb8(1, 2, 3),
    )
    .unwrap();
    assert_eq!(list.len(), 4);
    match &list.commands()[0] {
        choscorui_core::DisplayCommand::FillPath { path, paint, .. } => {
            assert_eq!(path.bounds(), Rect::from_xywh(4.0, 4.0, 20.0, 20.0));
            assert_eq!(*paint, Paint::Solid(Color::rgb8(1, 2, 3)));
        }
        other => panic!("{other:?}"),
    }
    match &list.commands()[1] {
        choscorui_core::DisplayCommand::FillPath { paint, .. } => {
            assert_eq!(*paint, Paint::Solid(Color::rgba8(255, 0, 0, 128)));
        }
        other => panic!("{other:?}"),
    }
    match &list.commands()[2] {
        choscorui_core::DisplayCommand::StrokePath { style, .. } => assert_eq!(style.width, 4.0),
        other => panic!("{other:?}"),
    }
}

#[test]
fn svg_rejects_unsupported_and_malformed_input_explicitly() {
    let unsupported = SvgDocument::parse(r#"<svg viewBox="0 0 1 1"><text>hi</text></svg>"#);
    assert_eq!(unsupported, Err(SvgError::Unsupported("text".into())));
    let gradient = SvgDocument::parse(r#"<svg viewBox="0 0 1 1"><linearGradient id="g"/></svg>"#);
    assert_eq!(
        gradient,
        Err(SvgError::Unsupported("linearGradient".into()))
    );
    assert!(matches!(
        SvgDocument::parse(r#"<svg viewBox="0 0 1 1"><g></svg>"#),
        Err(SvgError::Malformed(_))
    ));
    assert!(matches!(
        SvgDocument::parse("<svg>"),
        Err(SvgError::MissingSize)
    ));
    assert!(matches!(
        SvgDocument::parse(r##"<svg width="1" height="1"><rect fill="#zz"/></svg>"##),
        Err(SvgError::InvalidColor(_))
    ));
    assert!(matches!(
        SvgDocument::parse(r#"<div/>"#),
        Err(SvgError::Malformed(_))
    ));
    let sized = SvgDocument::parse(r#"<svg width="16px" height="8"/>"#).unwrap();
    assert_eq!(sized.view_box, Rect::from_xywh(0.0, 0.0, 16.0, 8.0));
    assert_eq!(
        SvgError::Unsupported("text".into()).to_string(),
        "unsupported SVG feature `text`"
    );
    let _ = ImageSampling::Nearest;
}

#[test]
fn a_shadow_follows_the_radius_of_each_corner() {
    let rect = Rect::new(Point::new(10.0, 10.0), Size::new(40.0, 30.0));
    let shadow = Shadow::drop(Point::new(0.0, 0.0), 4.0, Color::BLACK);
    let uniform = shadow.mask(rect, 6.0, 1.0).unwrap();
    let corners = shadow.mask_corners(rect, [6.0; 4], 1.0).unwrap();
    assert_eq!(uniform.pixels(), corners.pixels());
    let square = shadow
        .mask_corners(rect, [0.0, 6.0, 6.0, 6.0], 1.0)
        .unwrap();
    let alpha =
        |image: &Image, x: u32, y: u32| image.pixels()[((y * image.width() + x) * 4 + 3) as usize];
    let bounds = shadow.bounds(rect);
    let (x, y) = (
        (10.0 - bounds.min_x()) as u32,
        (10.0 - bounds.min_y()) as u32,
    );
    assert!(alpha(&square, x - 1, y - 1) > alpha(&uniform, x - 1, y - 1));
    let right = (50.0 - bounds.min_x()) as u32;
    assert_eq!(alpha(&square, right, y - 1), alpha(&uniform, right, y - 1));
}

#[test]
fn per_corner_shadows_and_blurs_check_their_radii() {
    let rect = Rect::new(Point::new(0.0, 0.0), Size::new(20.0, 20.0));
    let shadow = Shadow::drop(Point::new(0.0, 1.0), 2.0, Color::BLACK);
    let mut list = DisplayList::new();
    assert_eq!(
        list.draw_shadow_corners(rect, [1.0, -1.0, 0.0, 0.0], shadow),
        Err(DisplayListError::InvalidGeometry)
    );
    assert_eq!(
        list.backdrop_blur_corners(rect, [f64::NAN, 0.0, 0.0, 0.0], 2.0),
        Err(DisplayListError::InvalidGeometry)
    );
    list.draw_shadow_corners(rect, [4.0, 0.0, 4.0, 0.0], shadow)
        .unwrap();
    list.backdrop_blur_corners(rect, [4.0, 0.0, 4.0, 0.0], 2.0)
        .unwrap();
    assert_eq!(list.len(), 2);
    let region = damage(&DisplayList::new(), &list).unwrap();
    assert!(region.size.width > rect.size.width);
}

#[test]
fn a_paint_converts_from_a_color_and_reports_its_visibility() {
    let paint = Paint::from(Color::rgb8(1, 2, 3));
    assert_eq!(paint.solid_color(), Some(Color::rgb8(1, 2, 3)));
    assert!(!paint.is_transparent());
    assert!(Paint::from(Color::TRANSPARENT).is_transparent());
    let gradient = |alpha| Paint::LinearGradient {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::TRANSPARENT,
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgba8(0, 0, 0, alpha),
            },
        ],
    };
    assert_eq!(gradient(255).solid_color(), None);
    assert!(!gradient(255).is_transparent());
    assert!(gradient(0).is_transparent());
}

#[test]
fn rounded_rect_paths_report_their_rect_and_radii() {
    let rect = Rect::from_xywh(4.0, 6.0, 40.0, 20.0);
    assert_eq!(Path::rect(rect).as_rounded_rect(), Some((rect, [0.0; 4])));
    assert_eq!(
        Path::rounded_rect(rect, 6.0).as_rounded_rect(),
        Some((rect, [6.0; 4]))
    );
    let radii = [8.0, 0.0, 4.0, 2.0];
    assert_eq!(
        Path::rounded_rect_corners(rect, radii).as_rounded_rect(),
        Some((rect, radii))
    );
    let moved = Path::rounded_rect_corners(rect, radii).transformed(Transform::translate(0.3, 7.1));
    let (bounds, found) = moved.as_rounded_rect().unwrap();
    assert!((bounds.origin.x - 4.3).abs() < 1e-9 && (found[0] - 8.0).abs() < 1e-9);
    assert_eq!(Path::ellipse(rect).as_rounded_rect(), None);
    let mut open = Path::rect(rect);
    open.line_to(Point::new(0.0, 0.0));
    assert_eq!(open.as_rounded_rect(), None);
    let skewed = Path::polygon(&[
        Point::new(0.0, 0.0),
        Point::new(10.0, 1.0),
        Point::new(10.0, 10.0),
        Point::new(0.0, 10.0),
    ]);
    assert_eq!(skewed.as_rounded_rect(), None);
}

#[test]
fn ellipse_paths_report_their_bounds() {
    let rect = Rect::from_xywh(4.0, 6.0, 40.0, 20.0);
    assert_eq!(Path::ellipse(rect).as_ellipse(), Some(rect));
    let moved = Path::ellipse(rect).transformed(Transform::translate(0.3, 7.1));
    let bounds = moved.as_ellipse().unwrap();
    assert!((bounds.origin.y - 13.1).abs() < 1e-9 && (bounds.size.width - 40.0).abs() < 1e-9);
    assert_eq!(Path::rounded_rect(rect, 10.0).as_ellipse(), None);
    assert_eq!(Path::rect(rect).as_ellipse(), None);
    let squashed =
        Path::ellipse(rect).transformed(Transform::scale(1.0, 0.5).then(Transform::rotate(0.3)));
    assert_eq!(squashed.as_ellipse(), None);
}

#[test]
fn a_gradient_blends_between_its_stops_and_holds_the_ends() {
    let stop = |offset, color| GradientStop { offset, color };
    let stops = vec![
        stop(0.25, Color::rgba8(0, 100, 200, 0)),
        stop(0.5, Color::rgba8(100, 0, 200, 200)),
        stop(0.75, Color::WHITE),
    ];
    let linear = Paint::LinearGradient {
        start: Point::new(10.0, 0.0),
        end: Point::new(50.0, 0.0),
        stops: stops.clone(),
    };
    let radial = Paint::RadialGradient {
        center: Point::new(0.0, 7.0),
        radius: 40.0,
        stops,
    };
    for (t, expected) in [
        (-1.0, Color::rgba8(0, 100, 200, 0)),
        (0.25, Color::rgba8(0, 100, 200, 0)),
        (0.3, Color::rgba8(20, 80, 200, 40)),
        (0.5, Color::rgba8(100, 0, 200, 200)),
        (0.7, Color::rgba8(224, 204, 244, 244)),
        (2.0, Color::WHITE),
    ] {
        let along = Point::new(10.0 + 40.0 * t, 33.0);
        assert_eq!(linear.color_at(along), expected, "linear at {t}");
        let out = Point::new(0.0, 7.0 + 40.0 * f64::max(t, 0.0));
        assert_eq!(radial.color_at(out), expected, "radial at {t}");
    }
}

#[test]
fn a_cropped_image_keeps_the_pixels_inside_the_region() {
    let image = Image::from_fn(8, 6, |x, y| [x as u8, y as u8, 0, 255]);
    let region = Rect::new(Point::new(1.0, 1.0), Size::new(10.0, 1.0));
    let cropped = image.crop(region, 2.0).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (6, 2));
    assert_eq!(cropped.pixels()[..4], [2, 2, 0, 255]);
    assert_eq!(
        cropped.pixels()[cropped.pixels().len() - 4..],
        [7, 3, 0, 255]
    );
    let outside = Rect::new(Point::new(9.0, 0.0), Size::new(1.0, 1.0));
    assert!(image.crop(outside, 1.0).is_err());
}
