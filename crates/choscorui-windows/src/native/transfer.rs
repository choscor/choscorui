use super::types::Error;
use crate::ffi::clipboard::{
    CF_DIB, CF_HDROP, CF_UNICODETEXT, format, path_from_units, path_units,
};
use crate::imaging::{bgra, decode_image, encode_png};
use choscorui_core::{DragFormat, DragItem, Image};
use std::path::PathBuf;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const DROP_HEADER: usize = 20;
const BITMAP_HEADER: usize = 40;
const FILE_HEADER: u32 = 14;
const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

pub(super) type Payload = Vec<(u32, Vec<u8>)>;

fn png() -> u32 {
    format("PNG")
}

fn url() -> u32 {
    format("UniformResourceLocatorW")
}

fn html() -> u32 {
    format("HTML Format")
}

fn valid_custom(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub(super) fn supported(format: &DragFormat) -> bool {
    match format {
        DragFormat::Custom(name) => valid_custom(name),
        _ => true,
    }
}

fn kinds(wanted: &DragFormat) -> Vec<u32> {
    match wanted {
        DragFormat::Text => vec![CF_UNICODETEXT],
        DragFormat::Files => vec![CF_HDROP],
        DragFormat::Image => vec![png(), CF_DIB],
        DragFormat::Url => vec![url()],
        DragFormat::Html => vec![html()],
        DragFormat::Custom(name) => vec![format(name)],
    }
}

pub(super) fn is_offered(wanted: &DragFormat, has: impl Fn(u32) -> bool) -> bool {
    kinds(wanted).into_iter().any(has)
}

pub(super) fn read(wanted: &[DragFormat], fetch: impl Fn(u32) -> Option<Vec<u8>>) -> Vec<DragItem> {
    wanted
        .iter()
        .filter_map(|format| {
            kinds(format)
                .into_iter()
                .find_map(|kind| decode(format, kind, fetch(kind)?))
        })
        .collect()
}

fn decode(wanted: &DragFormat, kind: u32, bytes: Vec<u8>) -> Option<DragItem> {
    Some(match wanted {
        DragFormat::Text => DragItem::Text(text(&bytes)?),
        DragFormat::Url => DragItem::Url(text(&bytes).filter(|url| !url.is_empty())?),
        DragFormat::Html => DragItem::Html(fragment(&bytes)?),
        DragFormat::Files => DragItem::Files(dropped_files(&bytes)?),
        DragFormat::Image if kind == CF_DIB => {
            DragItem::Image(encode_png(&decode_image(&bitmap_file(&bytes)?).ok()?).ok()?)
        }
        DragFormat::Image => DragItem::Image(bytes),
        DragFormat::Custom(name) => DragItem::Custom {
            format: name.clone(),
            bytes,
        },
    })
}

pub(super) fn encode(items: &[DragItem]) -> Result<Payload, Error> {
    let mut payload = Payload::new();
    for item in items {
        match item {
            DragItem::Text(text) => payload.push((CF_UNICODETEXT, text_bytes(text)?)),
            DragItem::Url(text) if text.contains('\n') => {
                return Err(Error::InvalidClipboardText);
            }
            DragItem::Url(text) => payload.push((url(), text_bytes(text)?)),
            DragItem::Html(text) if text.contains('\0') => {
                return Err(Error::InvalidClipboardText);
            }
            DragItem::Html(text) => payload.push((html(), html_document(text))),
            DragItem::Files(paths) => payload.push((CF_HDROP, drop_files(paths)?)),
            DragItem::Image(bytes) => {
                if !bytes.starts_with(PNG_SIGNATURE) {
                    return Err(Error::UnsupportedFormat);
                }
                payload.push((png(), bytes.clone()));
                if let Ok(image) = decode_image(bytes) {
                    payload.push((CF_DIB, bitmap(&image)));
                }
            }
            DragItem::Custom { format: name, .. } if !valid_custom(name) => {
                return Err(Error::UnsupportedFormat);
            }
            DragItem::Custom {
                format: name,
                bytes,
            } => payload.push((format(name), bytes.clone())),
        }
    }
    Ok(payload)
}

fn units(bytes: &[u8]) -> impl Iterator<Item = u16> + '_ {
    (bytes.as_chunks::<2>().0.iter()).map(|pair| u16::from_le_bytes(*pair))
}

fn text(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = units(bytes).take_while(|unit| *unit != 0).collect();
    String::from_utf16(&units).ok()
}

fn text_bytes(text: &str) -> Result<Vec<u8>, Error> {
    if text.contains('\0') {
        return Err(Error::InvalidClipboardText);
    }
    Ok(text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect())
}

fn drop_files(paths: &[PathBuf]) -> Result<Vec<u8>, Error> {
    if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
        return Err(Error::InvalidClipboardText);
    }
    let wide = 1_u32;
    let mut bytes = (DROP_HEADER as u32).to_le_bytes().to_vec();
    bytes.extend([0; 12]);
    bytes.extend(wide.to_le_bytes());
    let names = paths.iter().flat_map(|path| path_units(path));
    bytes.extend(names.chain([0]).flat_map(u16::to_le_bytes));
    Ok(bytes)
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let number = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(number))
}

fn dropped_files(bytes: &[u8]) -> Option<Vec<PathBuf>> {
    if number(bytes, 16)? == 0 {
        return None;
    }
    let names: Vec<u16> = units(bytes.get(number(bytes, 0)? as usize..)?).collect();
    let paths: Vec<PathBuf> = names
        .split(|unit| *unit == 0)
        .take_while(|name| !name.is_empty())
        .map(path_from_units)
        .collect();
    (!paths.is_empty()).then_some(paths)
}

fn html_document(fragment: &str) -> Vec<u8> {
    let header = |start: usize, end: usize, from: usize, to: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\n\
             StartFragment:{from:010}\r\nEndFragment:{to:010}\r\n"
        )
    };
    let start = header(0, 0, 0, 0).len();
    let before = format!("<html><body>{START}");
    let after = format!("{END}</body></html>");
    let from = start + before.len();
    let to = from + fragment.len();
    let header = header(start, to + after.len(), from, to);
    format!("{header}{before}{fragment}{after}\0").into_bytes()
}

fn fragment(bytes: &[u8]) -> Option<String> {
    let header = String::from_utf8_lossy(bytes);
    let offset = |name: &str| -> Option<usize> {
        let line = header.lines().find_map(|line| line.strip_prefix(name))?;
        line.trim().parse().ok()
    };
    let (from, to) = (offset("StartFragment:")?, offset("EndFragment:")?);
    String::from_utf8(bytes.get(from..to)?.to_vec()).ok()
}

fn bitmap(image: &Image) -> Vec<u8> {
    let (width, height) = (image.width(), image.height());
    let (planes, depth) = (1_u16, 32_u16);
    let mut bytes = Vec::with_capacity(BITMAP_HEADER + image.pixels().len());
    for number in [BITMAP_HEADER as u32, width, height] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(planes.to_le_bytes());
    bytes.extend(depth.to_le_bytes());
    bytes.resize(BITMAP_HEADER, 0);
    for row in bgra(image).chunks_exact(width as usize * 4).rev() {
        bytes.extend(row);
    }
    bytes
}

fn bitmap_file(bitmap: &[u8]) -> Option<Vec<u8>> {
    const BIT_FIELDS: u32 = 3;
    let header = number(bitmap, 0)?;
    let depth = u32::from(u16::from_le_bytes(bitmap.get(14..16)?.try_into().ok()?));
    let colors = match number(bitmap, 32)? {
        0 if depth <= 8 => 1 << depth,
        used => used,
    };
    let masks = if header == BITMAP_HEADER as u32 && number(bitmap, 16)? == BIT_FIELDS {
        12
    } else {
        0
    };
    let pixels = header
        .checked_add(FILE_HEADER + masks)?
        .checked_add(colors.checked_mul(4)?)?;
    let length = u32::try_from(bitmap.len()).ok()?.checked_add(FILE_HEADER)?;
    let mut file = b"BM".to_vec();
    for number in [length, 0, pixels] {
        file.extend(number.to_le_bytes());
    }
    file.extend(bitmap);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(item: DragItem) {
        let payload = encode(std::slice::from_ref(&item)).unwrap();
        let fetch = |kind: u32| {
            let (_, bytes) = payload.iter().find(|(offered, _)| *offered == kind)?;
            Some(bytes.clone())
        };
        assert_eq!(read(&[item.format()], fetch), [item]);
    }

    #[test]
    fn each_kind_of_item_keeps_its_content() {
        round_trip(DragItem::Text("Xin chào 👩‍💻".into()));
        round_trip(DragItem::Url("https://example.com/a?b=c".into()));
        round_trip(DragItem::Html("<b>Xin chào</b>".into()));
        round_trip(DragItem::Files(vec![
            PathBuf::from("C:\\choscorui a.txt"),
            PathBuf::from("D:\\Tiếng Việt.pdf"),
        ]));
        round_trip(DragItem::Custom {
            format: "row-keys".into(),
            bytes: vec![1, 0, 3],
        });
    }

    #[test]
    fn html_offsets_name_the_bytes_of_the_fragment() {
        let document = html_document("<i>é</i>");
        let text = String::from_utf8(document.clone()).unwrap();
        let from = text.find(START).unwrap() + START.len();
        assert!(text.contains(&format!("StartFragment:{from:010}")));
        assert_eq!(fragment(&document).as_deref(), Some("<i>é</i>"));
        assert_eq!(fragment(b"StartFragment:9\r\nEndFragment:999999"), None);
    }

    #[test]
    fn an_image_also_reads_from_a_bitmap_of_another_app() {
        let image = Image::from_fn(3, 2, |x, y| [x as u8 * 90, y as u8 * 200, 30, 255]);
        let bitmap = bitmap(&image);
        let items = read(&[DragFormat::Image], |kind| {
            (kind == CF_DIB).then(|| bitmap.clone())
        });
        let [DragItem::Image(png)] = &items[..] else {
            panic!("one image")
        };
        assert_eq!(decode_image(png).unwrap().pixels(), image.pixels());
    }

    #[test]
    fn bad_items_are_refused() {
        for (item, text) in [
            (DragItem::Text("a\0b".into()), true),
            (DragItem::Files(vec![PathBuf::from("relative.txt")]), true),
            (DragItem::Image(vec![1, 2, 3]), false),
            (
                DragItem::Custom {
                    format: "bad/name".into(),
                    bytes: Vec::new(),
                },
                false,
            ),
        ] {
            let error = encode(&[item]).unwrap_err();
            assert_eq!(matches!(error, Error::InvalidClipboardText), text);
        }
        assert_eq!(dropped_files(&[0; 20]), None);
        assert_eq!(bitmap_file(&[40, 0, 0, 0]), None);
    }
}
