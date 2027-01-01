use crate::ffi::codecs::{self, CodecError, PixelLayout, Raster, gif::GifFrame};
use choscorui_core::{Image, ImageError, Support, exif_orientation, orient};

const MAX_PIXELS: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Format {
    Png,
    Jpeg,
    Gif,
    Tiff,
    WebP,
    Heif,
}

const HEIF_BRANDS: &[&[u8; 4]] = &[
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"msf1",
    b"avif", b"avis",
];

fn is_heif(bytes: &[u8]) -> bool {
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let Some(size) = bytes.get(0..4) else {
        return false;
    };
    let size = u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize;
    let end = size.min(bytes.len());
    bytes
        .get(8..12)
        .into_iter()
        .chain(bytes.get(16..end))
        .flat_map(|brands| brands.as_chunks::<4>().0)
        .any(|brand| HEIF_BRANDS.contains(&brand))
}

fn sniff(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(Format::Gif)
    } else if [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
        .iter()
        .any(|magic| bytes.starts_with(*magic))
    {
        Some(Format::Tiff)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(Format::WebP)
    } else if is_heif(bytes) {
        Some(Format::Heif)
    } else {
        None
    }
}

fn decode_error(error: CodecError) -> ImageError {
    match error {
        CodecError::Unavailable => ImageError::UnsupportedFormat,
        CodecError::Invalid => ImageError::DecodeFailed,
        CodecError::TooLarge => ImageError::InvalidDimensions,
    }
}

pub fn decode_image(bytes: &[u8]) -> Result<Image, ImageError> {
    let format = sniff(bytes).ok_or(ImageError::UnsupportedFormat)?;
    let raster = match format {
        Format::Png => codecs::png::decode(bytes, MAX_PIXELS),
        Format::Jpeg => {
            codecs::jpeg::decode(bytes, MAX_PIXELS).map(|raster| upright(raster, bytes))
        }
        Format::Gif => codecs::gif::decode(bytes, MAX_PIXELS).map(compose),
        Format::Tiff => codecs::tiff::decode(bytes, MAX_PIXELS),
        Format::WebP => codecs::webp::decode(bytes, MAX_PIXELS),
        Format::Heif => codecs::heif::decode(bytes, MAX_PIXELS),
    }
    .map_err(decode_error)?;
    let pixels = straight_rgba(raster.layout, raster.pixels);
    Image::from_rgba8(raster.width, raster.height, pixels)
}

pub fn encode_png(image: &Image) -> Result<Vec<u8>, ImageError> {
    codecs::png::encode(image.width(), image.height(), image.pixels())
        .map_err(|_| ImageError::EncodeFailed)
}

pub fn image_codecs_support() -> Support {
    if codecs::png::Png::available() && codecs::jpeg::TurboJpeg::available() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}

fn straight_rgba(layout: PixelLayout, mut pixels: Vec<u8>) -> Vec<u8> {
    match layout {
        PixelLayout::Rgba => {}
        PixelLayout::PremultipliedRgba => {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                *pixel = unpremultiply(*pixel);
            }
        }
        PixelLayout::Cmyk => {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                *pixel = inverted_cmyk_to_rgba(*pixel);
            }
        }
    }
    pixels
}

fn unpremultiply(pixel: [u8; 4]) -> [u8; 4] {
    let alpha = pixel[3];
    if alpha == 0 {
        return [0, 0, 0, 0];
    }
    let channel = |value: u8| {
        ((u16::from(value) * 255 + u16::from(alpha) / 2) / u16::from(alpha)).min(255) as u8
    };
    [
        channel(pixel[0]),
        channel(pixel[1]),
        channel(pixel[2]),
        alpha,
    ]
}

fn inverted_cmyk_to_rgba([cyan, magenta, yellow, black]: [u8; 4]) -> [u8; 4] {
    let channel = |value: u8| ((u16::from(value) * u16::from(black) + 127) / 255) as u8;
    [channel(cyan), channel(magenta), channel(yellow), 255]
}

fn upright(raster: Raster, jpeg: &[u8]) -> Raster {
    let size = (raster.width, raster.height);
    let ((width, height), pixels) = orient(size, raster.pixels, exif_orientation(jpeg));
    Raster {
        width,
        height,
        layout: raster.layout,
        pixels,
    }
}

fn compose(frame: GifFrame) -> Raster {
    let (width, height) = frame.canvas;
    let mut pixels = vec![0_u8; width as usize * height as usize * 4];
    let (left, top) = (frame.origin.0 as usize, frame.origin.1 as usize);
    let (frame_width, frame_height) = (frame.size.0 as usize, frame.size.1 as usize);
    for y in 0..frame_height.min((height as usize).saturating_sub(top)) {
        for x in 0..frame_width.min((width as usize).saturating_sub(left)) {
            let index = frame.indices[y * frame_width + x];
            if Some(index) == frame.transparent {
                continue;
            }
            let Some(&[red, green, blue]) = frame.palette.get(usize::from(index)) else {
                continue;
            };
            let at = ((top + y) * width as usize + left + x) * 4;
            pixels[at..at + 4].copy_from_slice(&[red, green, blue, 255]);
        }
    }
    Raster {
        width,
        height,
        layout: PixelLayout::Rgba,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_name_each_format() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some(Format::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
        assert_eq!(sniff(b"GIF89a"), Some(Format::Gif));
        assert_eq!(sniff(b"MM\0*\0\0\0\x08"), Some(Format::Tiff));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::WebP));
        assert_eq!(
            sniff(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"),
            Some(Format::Heif)
        );
        assert_eq!(
            sniff(b"\0\0\0\x18ftypisom\0\0\0\0mif1heic"),
            Some(Format::Heif)
        );
        assert_eq!(sniff(b"\0\0\0\x14ftypisom\0\0\0\0mp41"), None);
        assert_eq!(sniff(b"BM"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn pixel_layouts_become_straight_rgba() {
        assert_eq!(unpremultiply([64, 32, 0, 128]), [128, 64, 0, 128]);
        assert_eq!(unpremultiply([10, 10, 10, 0]), [0, 0, 0, 0]);
        assert_eq!(
            inverted_cmyk_to_rgba([255, 0, 255, 255]),
            [255, 0, 255, 255]
        );
        assert_eq!(inverted_cmyk_to_rgba([255, 255, 255, 0]), [0, 0, 0, 255]);
    }

    #[test]
    fn a_gif_frame_lands_on_its_screen() {
        let frame = GifFrame {
            canvas: (3, 2),
            origin: (1, 1),
            size: (3, 1),
            indices: vec![0, 1, 2],
            palette: vec![[10, 20, 30], [40, 50, 60]],
            transparent: Some(1),
        };
        let raster = compose(frame);
        assert_eq!((raster.width, raster.height), (3, 2));
        let pixel = |x: usize, y: usize| raster.pixels[(y * 3 + x) * 4..][..4].to_vec();
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(1, 1), [10, 20, 30, 255]);
        assert_eq!(pixel(2, 1), [0, 0, 0, 0]);
    }
}
