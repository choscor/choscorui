use super::{Bytes, Natives, invalid, utf8};
use crate::modules::Module;
use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use mlua::{BString, LuaString};
use std::fmt::Write;

const LENIENT: GeneralPurposeConfig =
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
const STANDARD: GeneralPurpose = GeneralPurpose::new(&alphabet::STANDARD, LENIENT);
const URL_SAFE: GeneralPurpose =
    GeneralPurpose::new(&alphabet::URL_SAFE, LENIENT.with_encode_padding(false));

pub(super) fn module() -> Module {
    Module::new(
        "encoding",
        include_str!("../../luau/encoding.luau"),
        |runtime| {
            Ok(Natives::new(runtime, "encoding")?
                .function("toBase64", |_, data: Bytes| Ok(STANDARD.encode(data.0)))?
                .function("toBase64Url", |_, data: Bytes| Ok(URL_SAFE.encode(data.0)))?
                .function("fromBase64", |_, text: LuaString| {
                    let bytes = text.as_bytes();
                    let engine = if bytes.contains(&b'-') || bytes.contains(&b'_') {
                        URL_SAFE
                    } else {
                        STANDARD
                    };
                    engine.decode(&*bytes).map(BString::from).map_err(invalid)
                })?
                .function("toHex", |_, data: Bytes| Ok(hex(&data.0)))?
                .function("fromHex", |_, text: LuaString| {
                    from_hex(&text.as_bytes())
                        .map(BString::from)
                        .ok_or_else(|| invalid("the text is not pairs of hexadecimal digits"))
                })?
                .function("percentEncode", |_, text: LuaString| {
                    Ok(percent_encode(&text.as_bytes()))
                })?
                .function("percentDecode", |_, text: LuaString| {
                    let text = utf8(&text, "the text")?;
                    percent_encoding::percent_decode_str(&text)
                        .decode_utf8()
                        .map(|text| text.into_owned())
                        .map_err(invalid)
                })?
                .finish())
        },
    )
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn from_hex(text: &[u8]) -> Option<Vec<u8>> {
    let digit = |byte: u8| (byte as char).to_digit(16);
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = text.as_chunks::<2>();
    pairs
        .iter()
        .map(|[high, low]| u8::try_from(digit(*high)? * 16 + digit(*low)?).ok())
        .collect()
}

fn percent_encode(bytes: &[u8]) -> String {
    const KEPT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    percent_encoding::percent_encode(bytes, KEPT).to_string()
}
