use crate::ffi::com::HResult;
use crate::ffi::imaging::Codecs;
use choscorui_core::{Image, ImageError, Support, exif_orientation, orient};

const MAX_PIXELS: usize = 64 * 1024 * 1024;
const DAMAGE: [HResult; 7] = [
    HResult(0x8898_2F60_u32 as i32),
    HResult(0x8898_2F61_u32 as i32),
    HResult(0x8898_2F62_u32 as i32),
    HResult(0x8898_2F63_u32 as i32),
    HResult(0x8898_2F70_u32 as i32),
    HResult(0x8898_2F72_u32 as i32),
    HResult(0x8898_2F73_u32 as i32),
];

fn decode_error(error: HResult) -> ImageError {
    if DAMAGE.contains(&error) {
        ImageError::DecodeFailed
    } else {
        ImageError::UnsupportedFormat
    }
}

pub fn decode_image(bytes: &[u8]) -> Result<Image, ImageError> {
    if bytes.is_empty() {
        return Err(ImageError::UnsupportedFormat);
    }
    let codecs = Codecs::new().map_err(|_| ImageError::UnsupportedFormat)?;
    let frame = codecs.first_frame(bytes).map_err(decode_error)?;
    let size = frame.size().map_err(decode_error)?;
    let pixels = size.0 as usize * size.1 as usize;
    if pixels == 0 || pixels > MAX_PIXELS {
        return Err(ImageError::InvalidDimensions);
    }
    let pixels = frame.rgba().map_err(decode_error)?;
    let orientation = if bytes.starts_with(&[0xFF, 0xD8]) {
        exif_orientation(bytes)
    } else {
        1
    };
    let ((width, height), pixels) = orient(size, pixels, orientation);
    Image::from_rgba8(width, height, pixels)
}

pub fn encode_png(image: &Image) -> Result<Vec<u8>, ImageError> {
    let codecs = Codecs::new().map_err(|_| ImageError::EncodeFailed)?;
    codecs
        .encode_png((image.width(), image.height()), &mut bgra(image))
        .map_err(|_| ImageError::EncodeFailed)
}

pub(crate) fn bgra(image: &Image) -> Vec<u8> {
    let mut bytes = image.pixels().to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    bytes
}

pub(crate) fn premultiplied_bgra(image: &Image) -> Vec<u8> {
    let mut bytes = bgra(image);
    for [blue, green, red, alpha] in bytes.as_chunks_mut::<4>().0 {
        for channel in [blue, green, red] {
            *channel = ((u16::from(*channel) * u16::from(*alpha) + 127) / 255) as u8;
        }
    }
    bytes
}

pub fn image_codecs_support() -> Support {
    if Codecs::new().is_ok() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}
