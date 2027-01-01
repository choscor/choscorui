pub fn exif_orientation(jpeg: &[u8]) -> u16 {
    let mut at = 2;
    while at + 4 <= jpeg.len() {
        if jpeg[at] != 0xFF {
            return 1;
        }
        let marker = jpeg[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xDA || marker == 0xD9 {
            return 1;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            at += 2;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let Some(segment) = jpeg.get(at + 4..at + 2 + length) else {
            return 1;
        };
        if marker == 0xE1
            && let Some(tiff) = segment.strip_prefix(b"Exif\0\0")
            && let Some(orientation) = tiff_orientation(tiff)
        {
            return orientation;
        }
        at += 2 + length;
    }
    1
}

fn tiff_orientation(tiff: &[u8]) -> Option<u16> {
    let little = match tiff.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| {
        let bytes: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let u32_at = |at: usize| {
        let bytes: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let count = usize::from(u16_at(ifd)?);
    (0..count)
        .map(|entry| ifd + 2 + entry * 12)
        .find(|&entry| u16_at(entry) == Some(0x0112))
        .filter(|&entry| u16_at(entry + 2) == Some(3))
        .and_then(|entry| u16_at(entry + 8))
        .filter(|orientation| (1..=8).contains(orientation))
}

pub fn orient(size: (u32, u32), pixels: Vec<u8>, orientation: u16) -> ((u32, u32), Vec<u8>) {
    if !(2..=8).contains(&orientation) {
        return (size, pixels);
    }
    let (width, height) = (size.0 as usize, size.1 as usize);
    let transposed = orientation >= 5;
    let (out_width, out_height) = if transposed {
        (height, width)
    } else {
        (width, height)
    };
    let source = |x: usize, y: usize| match orientation {
        2 => (width - 1 - x, y),
        3 => (width - 1 - x, height - 1 - y),
        4 => (x, height - 1 - y),
        5 => (y, x),
        6 => (y, height - 1 - x),
        7 => (width - 1 - y, height - 1 - x),
        _ => (width - 1 - y, x),
    };
    let mut turned = Vec::with_capacity(pixels.len());
    for y in 0..out_height {
        for x in 0..out_width {
            let (sx, sy) = source(x, y);
            let at = (sy * width + sx) * 4;
            turned.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    ((out_width as u32, out_height as u32), turned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Vec<u8> {
        (0..2_u8)
            .flat_map(|y| (0..3_u8).flat_map(move |x| [x, y, 0, 255]))
            .collect()
    }

    #[test]
    fn orientations_move_the_stored_corners() {
        let cases = [
            (1, (3, 2), (0, 0), (2, 0)),
            (2, (3, 2), (2, 0), (0, 0)),
            (3, (3, 2), (2, 1), (0, 1)),
            (4, (3, 2), (0, 1), (2, 1)),
            (5, (2, 3), (0, 0), (0, 1)),
            (6, (2, 3), (0, 1), (0, 0)),
            (7, (2, 3), (2, 1), (2, 0)),
            (8, (2, 3), (2, 0), (2, 1)),
        ];
        for (orientation, size, top_left, top_right) in cases {
            let (turned, pixels) = orient((3, 2), grid(), orientation);
            let at = |x: usize| (pixels[x * 4], pixels[x * 4 + 1]);
            assert_eq!(turned, size, "{orientation}");
            assert_eq!(at(0), top_left, "{orientation}");
            assert_eq!(at(size.0 as usize - 1), top_right, "{orientation}");
        }
    }

    fn jpeg_with_exif(tiff: &[u8]) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0];
        let length = u16::try_from(2 + 6 + tiff.len()).unwrap();
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&length.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(tiff);
        jpeg.extend_from_slice(&[0xFF, 0xDA, 0, 2]);
        jpeg
    }

    #[test]
    fn exif_orientation_reads_both_byte_orders() {
        let big = [
            b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0,
        ];
        assert_eq!(exif_orientation(&jpeg_with_exif(&big)), 6);
        let little = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 8, 0, 0, 0,
        ];
        assert_eq!(exif_orientation(&jpeg_with_exif(&little)), 8);
    }

    #[test]
    fn damaged_exif_gives_orientation_one() {
        let out_of_range = [
            b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 9, 0, 0,
        ];
        assert_eq!(exif_orientation(&jpeg_with_exif(&out_of_range)), 1);
        let bad_offset = [b'M', b'M', 0, 42, 0xFF, 0xFF, 0xFF, 0xFF];
        assert_eq!(exif_orientation(&jpeg_with_exif(&bad_offset)), 1);
        assert_eq!(exif_orientation(&[0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF]), 1);
        assert_eq!(exif_orientation(&[0xFF, 0xD8]), 1);
    }
}
