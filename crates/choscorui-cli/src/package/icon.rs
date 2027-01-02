use super::{BuildError, at};
use png::{BitDepth, ColorType, Decoder, Encoder, Transformations};
use std::fs;
use std::io::Cursor;
use std::path::Path;

pub const SIDE: u32 = 1024;
const SMALLEST: u32 = 16;
const ICO_LARGEST: u32 = 256;
const MAC_KINDS: [(u32, &[u8; 4]); 7] = [
    (16, b"icp4"),
    (32, b"icp5"),
    (64, b"icp6"),
    (128, b"ic07"),
    (256, b"ic08"),
    (512, b"ic09"),
    (1024, b"ic10"),
];

struct Image {
    side: u32,
    png: Vec<u8>,
}

pub struct Icon {
    images: Vec<Image>,
}

impl Icon {
    pub fn read(path: &Path) -> Result<Self, BuildError> {
        let data = fs::read(path).map_err(at(path))?;
        Self::parse(&data).map_err(|problem| BuildError::Icon(path.to_owned(), problem))
    }

    fn parse(data: &[u8]) -> Result<Self, String> {
        let (mut side, mut pixels) = (SIDE, decode(data)?);
        let mut images = vec![Image {
            side,
            png: encode(side, &pixels)?,
        }];
        while side > SMALLEST {
            pixels = halved(side, &pixels);
            side /= 2;
            images.push(Image {
                side,
                png: encode(side, &pixels)?,
            });
        }
        Ok(Self { images })
    }

    pub fn png(&self, side: u32) -> Option<&[u8]> {
        let image = self.images.iter().find(|image| image.side == side)?;
        Some(&image.png)
    }

    pub fn icns(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for (side, kind) in MAC_KINDS {
            if let Some(png) = self.png(side) {
                body.extend_from_slice(kind);
                body.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
                body.extend_from_slice(png);
            }
        }
        let mut file = b"icns".to_vec();
        file.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
        file.extend_from_slice(&body);
        file
    }

    pub fn ico(&self) -> Vec<u8> {
        let small = || self.images.iter().filter(|image| image.side <= ICO_LARGEST);
        let count = small().count();
        let mut file = vec![0, 0, 1, 0, count as u8, 0];
        let mut offset = 6 + 16 * count as u32;
        for image in small() {
            let side = (image.side % ICO_LARGEST) as u8;
            file.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
            file.extend_from_slice(&(image.png.len() as u32).to_le_bytes());
            file.extend_from_slice(&offset.to_le_bytes());
            offset += image.png.len() as u32;
        }
        small().for_each(|image| file.extend_from_slice(&image.png));
        file
    }
}

fn decode(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = Decoder::new(Cursor::new(data));
    decoder.set_transformations(
        Transformations::EXPAND | Transformations::STRIP_16 | Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = (reader.info().width, reader.info().height);
    if size != (SIDE, SIDE) {
        return Err(format!(
            "expected {SIDE} by {SIDE} pixels, got {} by {}",
            size.0, size.1
        ));
    }
    let length = reader.output_buffer_size().ok_or("it is too large")?;
    let mut pixels = vec![0; length];
    let frame = reader
        .next_frame(&mut pixels)
        .map_err(|error| error.to_string())?;
    pixels.truncate(frame.buffer_size());
    Ok(match frame.color_type {
        ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        _ => pixels,
    })
}

fn encode(side: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    let mut encoder = Encoder::new(&mut data, side, side);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(pixels)?;
            writer.finish()
        })
        .map_err(|error| error.to_string())?;
    Ok(data)
}

fn halved(side: u32, pixels: &[u8]) -> Vec<u8> {
    let (side, half) = (side as usize, side as usize / 2);
    let mut smaller = Vec::with_capacity(half * half * 4);
    for (row, column) in (0..half).flat_map(|row| (0..half).map(move |column| (row, column))) {
        let corners = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(down, right)| {
            let start = ((row * 2 + down) * side + column * 2 + right) * 4;
            &pixels[start..start + 4]
        });
        let alpha: u32 = corners.iter().map(|corner| u32::from(corner[3])).sum();
        for channel in 0..3 {
            let sum: u32 = corners
                .iter()
                .map(|corner| u32::from(corner[channel]) * u32::from(corner[3]))
                .sum();
            smaller.push((sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8);
        }
        smaller.push(((alpha + 2) / 4) as u8);
    }
    smaller
}

#[cfg(test)]
mod tests {
    use super::{Icon, SIDE, decode, encode, halved};

    fn picture() -> Vec<u8> {
        [200, 100, 50, 255].repeat((SIDE * SIDE) as usize)
    }

    #[test]
    fn an_icon_has_each_size_for_each_system() {
        let icon = Icon::parse(&encode(SIDE, &picture()).unwrap()).unwrap();
        for side in [16, 32, 64, 128, 256, 512, 1024] {
            let png = icon.png(side).unwrap();
            assert_eq!(png[16..20], side.to_be_bytes());
        }
        let icns = icon.icns();
        assert_eq!(icns[4..8], (icns.len() as u32).to_be_bytes());
        let ico = icon.ico();
        assert_eq!(ico[4], 5);
        let last = 6 + 16 * 4;
        let field = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap());
        assert_eq!((field(last + 8) + field(last + 12)) as usize, ico.len());
    }

    #[test]
    fn clear_pixels_do_not_darken_an_edge() {
        let pixels = [[200, 100, 50, 255], [0; 4], [0; 4], [200, 100, 50, 255]].concat();
        assert_eq!(halved(2, &pixels), [200, 100, 50, 128]);
    }

    #[test]
    fn only_a_picture_of_the_right_size_is_an_icon() {
        let small = encode(16, &[0; 16 * 16 * 4]).unwrap();
        assert!(decode(&small).unwrap_err().contains("1024 by 1024"));
        assert!(decode(b"not a picture").is_err());
    }
}
