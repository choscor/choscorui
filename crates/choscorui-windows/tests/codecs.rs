#![cfg(windows)]

use choscorui_core::{Image, ImageError, Support};
use choscorui_windows::{decode_image, encode_png, image_codecs_support};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const HALF_ORANGE: [u8; 4] = [200, 100, 50, 128];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../choscorui-linux/tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn assert_pixel(image: &Image, name: &str, (x, y): (u32, u32), expected: [u8; 4], tolerance: u8) {
    let actual = image.pixel(x, y).unwrap();
    let close = if expected[3] == 0 {
        actual[3] <= tolerance
    } else {
        actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual.abs_diff(expected) <= tolerance)
    };
    assert!(
        close,
        "{name}: pixel ({x}, {y}) is {actual:?}, expected {expected:?} within {tolerance}"
    );
}

fn assert_quadrants(name: &str, bottom_right: [u8; 4], tolerance: u8) {
    let image = decode_image(&fixture(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!((image.width(), image.height()), (32, 16), "{name}");
    assert_pixel(&image, name, (8, 4), RED, tolerance);
    assert_pixel(&image, name, (24, 4), GREEN, tolerance);
    assert_pixel(&image, name, (8, 12), BLUE, tolerance);
    assert_pixel(&image, name, (24, 12), bottom_right, tolerance);
}

#[test]
fn png_decodes_with_straight_alpha() {
    assert_quadrants("quadrants.png", HALF_ORANGE, 0);
}

#[test]
fn jpeg_decodes() {
    assert_quadrants("quadrants.jpg", WHITE, 8);
}

#[test]
fn gif_decodes_its_first_frame_with_transparency() {
    assert_quadrants("quadrants.gif", CLEAR, 0);
}

#[test]
fn tiff_decodes_with_straight_alpha() {
    assert_quadrants("quadrants.tiff", HALF_ORANGE, 1);
}

#[test]
fn formats_of_the_store_decode_or_are_unsupported() {
    for (name, bottom_right, tolerance) in [
        ("quadrants.webp", HALF_ORANGE, 1),
        ("quadrants.heic", WHITE, 8),
    ] {
        match decode_image(&fixture(name)) {
            Ok(_) => assert_quadrants(name, bottom_right, tolerance),
            Err(error) => assert_eq!(error, ImageError::UnsupportedFormat, "{name}"),
        }
    }
}

#[test]
fn jpeg_exif_orientation_rotates_the_image() {
    let name = "quadrants-orientation-6.jpg";
    let image = decode_image(&fixture(name)).unwrap();
    assert_eq!((image.width(), image.height()), (16, 32));
    assert_pixel(&image, name, (4, 8), BLUE, 8);
    assert_pixel(&image, name, (12, 8), RED, 8);
    assert_pixel(&image, name, (4, 24), WHITE, 8);
    assert_pixel(&image, name, (12, 24), GREEN, 8);
}

#[test]
fn encode_png_round_trips() {
    let source = Image::from_fn(7, 5, |x, y| {
        [x as u8 * 30, y as u8 * 50, 200, (x * y) as u8 * 9]
    });
    let encoded = encode_png(&source).unwrap();
    assert!(encoded.starts_with(b"\x89PNG\r\n\x1a\n"));
    let decoded = decode_image(&encoded).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (7, 5));
    assert_eq!(decoded.pixels(), source.pixels());
}

#[test]
fn unknown_bytes_are_unsupported() {
    assert_eq!(decode_image(b""), Err(ImageError::UnsupportedFormat));
    assert_eq!(
        decode_image(b"this is not an image"),
        Err(ImageError::UnsupportedFormat)
    );
}

#[test]
fn damaged_data_fails_without_a_panic() {
    let damaged: [&[u8]; 6] = [
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR garbage",
        &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, 1, 2, 3],
        b"GIF89a\x20\0\x10\0garbage",
        b"II*\0\x08\0\0\0\xff\xff",
        b"RIFF\x20\0\0\0WEBPVP8 garbage",
        b"\0\0\0\x18ftypheic\0\0\0\0mif1heic garbage",
    ];
    for bytes in damaged {
        assert!(decode_image(bytes).is_err(), "{bytes:?}");
    }
    let png = fixture("quadrants.png");
    assert!(decode_image(&png[..png.len() / 2]).is_err());
}

#[test]
fn every_truncation_of_every_fixture_returns() {
    for name in [
        "quadrants.png",
        "quadrants.jpg",
        "quadrants.gif",
        "quadrants.tiff",
        "quadrants.webp",
        "quadrants.heic",
    ] {
        let bytes = fixture(name);
        for length in 0..bytes.len() {
            let _ = decode_image(&bytes[..length]);
        }
    }
}

#[test]
fn png_and_jpeg_make_the_codecs_supported() {
    assert_eq!(image_codecs_support(), Support::Supported);
}
