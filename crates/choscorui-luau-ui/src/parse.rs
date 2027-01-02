use crate::problem::unknown;
use choscorui::compose::view::{Alignment, HorizontalAlignment, VerticalAlignment};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Axis, Color, FontFamily, FontWeight, Icon, Key, ShadowScale, TextPreset};
use choscorui_luau::mlua::{Function, Table, Value};

pub(crate) type Parsed<T> = Result<T, String>;

pub(crate) fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Table(table) if crate::script::is_ref(table) => "state",
        Value::Table(table) if table.contains_key("__node").unwrap_or(false) => "view",
        Value::Integer(_) | Value::Number(_) => "number",
        value => value.type_name(),
    }
}

fn expected(what: &str, value: &Value) -> String {
    format!("expected {what}, got a {}", kind_of(value))
}

pub(crate) fn text(value: &Value) -> Parsed<String> {
    match value {
        Value::String(text) => Ok(text.to_string_lossy()),
        Value::Integer(number) => Ok(number.to_string()),
        Value::Number(number) => Ok(number.to_string()),
        value => Err(expected("text", value)),
    }
}

pub(crate) fn number(value: &Value) -> Parsed<f64> {
    let number = match value {
        Value::Integer(number) => *number as f64,
        Value::Number(number) => *number,
        value => return Err(expected("a number", value)),
    };
    if number.is_nan() {
        return Err("expected a number, got nan".to_owned());
    }
    Ok(number)
}

pub(crate) fn length(value: &Value) -> Parsed<f64> {
    let number = number(value)?;
    if number < 0.0 {
        return Err(format!("expected a size of 0 or more, got {number}"));
    }
    Ok(number)
}

pub(crate) fn count(value: &Value) -> Parsed<usize> {
    let count = length(value)?;
    if count < 1.0 || count.fract() != 0.0 || count > f64::from(u16::MAX) {
        return Err(format!("expected a whole number of 1 or more, got {count}"));
    }
    Ok(count as usize)
}

pub(crate) fn digits(value: &Value) -> Parsed<usize> {
    let digits = number(value)?;
    if !(0.0..=9.0).contains(&digits) || digits.fract() != 0.0 {
        return Err(format!("expected a whole number from 0 to 9, got {digits}"));
    }
    Ok(digits as usize)
}

pub(crate) fn share(value: &Value) -> Parsed<f64> {
    let share = number(value)?;
    if !(0.0..=1.0).contains(&share) {
        return Err(format!("expected a number from 0 to 1, got {share}"));
    }
    Ok(share)
}

pub(crate) fn list<T>(value: &Value, parse: impl Fn(&Value) -> Parsed<T>) -> Parsed<Vec<T>> {
    let Value::Table(items) = value else {
        return Err(expected("a list", value));
    };
    items
        .sequence_values::<Value>()
        .flatten()
        .map(|item| parse(&item))
        .collect()
}

pub(crate) fn only(table: &Table, known: &[&str]) -> Parsed<()> {
    check_fields("option", table, known)
        .into_iter()
        .next()
        .map_or(Ok(()), Err)
}

pub(crate) fn boolean(value: &Value) -> Parsed<bool> {
    match value {
        Value::Boolean(value) => Ok(*value),
        value => Err(expected("true or false", value)),
    }
}

pub(crate) fn function(value: &Value) -> Parsed<Function> {
    match value {
        Value::Function(function) => Ok(function.clone()),
        value => Err(expected("a function", value)),
    }
}

pub(crate) fn truthy(value: &Value) -> Parsed<bool> {
    Ok(!matches!(value, Value::Nil | Value::Boolean(false)))
}

pub(crate) fn name<T: Copy>(what: &str, value: &Value, names: &[(&str, T)]) -> Parsed<T> {
    let Value::String(given) = value else {
        return Err(expected(&format!("a {what} name"), value));
    };
    let given = given.to_string_lossy();
    names
        .iter()
        .find(|(name, _)| *name == given)
        .map(|(_, value)| *value)
        .ok_or_else(|| unknown(what, &given, names.iter().map(|(name, _)| *name)))
}

pub(crate) fn font(value: &Value) -> Parsed<TextPreset> {
    name(
        "font",
        value,
        &[
            ("largeTitle", TextPreset::H1),
            ("title", TextPreset::H2),
            ("title2", TextPreset::H3),
            ("title3", TextPreset::H4),
            ("headline", TextPreset::Large),
            ("body", TextPreset::Paragraph),
            ("lead", TextPreset::Lead),
            ("footnote", TextPreset::Small),
            ("caption", TextPreset::Muted),
            ("quote", TextPreset::Blockquote),
            ("code", TextPreset::InlineCode),
        ],
    )
}

pub(crate) fn family(value: &Value) -> Parsed<FontFamily> {
    Ok(match text(value)?.as_str() {
        "" => return Err("the font family needs a name".into()),
        "system" => FontFamily::SYSTEM_UI,
        "mono" => FontFamily::SYSTEM_MONO,
        name => FontFamily::named(name),
    })
}

pub(crate) fn weight(value: &Value) -> Parsed<FontWeight> {
    name(
        "weight",
        value,
        &[
            ("light", FontWeight::LIGHT),
            ("regular", FontWeight::REGULAR),
            ("medium", FontWeight::MEDIUM),
            ("semibold", FontWeight::SEMIBOLD),
            ("bold", FontWeight::BOLD),
            ("extrabold", FontWeight::EXTRABOLD),
        ],
    )
}

pub(crate) fn shadow(value: &Value) -> Parsed<ShadowScale> {
    name(
        "shadow",
        value,
        &[
            ("none", ShadowScale::None),
            ("small", ShadowScale::Sm),
            ("medium", ShadowScale::Md),
            ("large", ShadowScale::Lg),
        ],
    )
}

pub(crate) fn horizontal(value: &Value) -> Parsed<HorizontalAlignment> {
    name(
        "alignment",
        value,
        &[
            ("leading", HorizontalAlignment::Leading),
            ("center", HorizontalAlignment::Center),
            ("trailing", HorizontalAlignment::Trailing),
            ("fill", HorizontalAlignment::Fill),
        ],
    )
}

pub(crate) fn vertical(value: &Value) -> Parsed<VerticalAlignment> {
    name(
        "alignment",
        value,
        &[
            ("top", VerticalAlignment::Top),
            ("center", VerticalAlignment::Center),
            ("bottom", VerticalAlignment::Bottom),
            ("baseline", VerticalAlignment::FirstBaseline),
            ("fill", VerticalAlignment::Fill),
        ],
    )
}

pub(crate) fn alignment(value: &Value) -> Parsed<Alignment> {
    name(
        "alignment",
        value,
        &[
            ("center", Alignment::CENTER),
            ("leading", Alignment::LEADING),
            ("trailing", Alignment::TRAILING),
            ("top", Alignment::TOP),
            ("bottom", Alignment::BOTTOM),
            ("topLeading", Alignment::TOP_LEADING),
            ("topTrailing", Alignment::TOP_TRAILING),
            ("bottomLeading", Alignment::BOTTOM_LEADING),
            ("bottomTrailing", Alignment::BOTTOM_TRAILING),
        ],
    )
}

pub(crate) fn icon(value: &Value) -> Parsed<Icon> {
    let names: Vec<(String, Icon)> = Icon::ALL
        .iter()
        .map(|icon| {
            let name = format!("{icon:?}");
            let mut characters = name.chars();
            let first = characters.next().map(|first| first.to_ascii_lowercase());
            (first.into_iter().chain(characters).collect(), *icon)
        })
        .collect();
    let names: Vec<(&str, Icon)> = names
        .iter()
        .map(|(name, icon)| (name.as_str(), *icon))
        .collect();
    name("icon", value, &names)
}

pub(crate) fn hex(text: &str) -> Parsed<Color> {
    let digits: Option<Vec<u8>> = text
        .strip_prefix('#')
        .unwrap_or_default()
        .chars()
        .map(|digit| digit.to_digit(16).map(|digit| digit as u8))
        .collect();
    let pair = |digits: &[u8], index: usize| digits[index] * 16 + digits[index + 1];
    match digits.as_deref() {
        Some([red, green, blue]) => Ok(Color::rgb8(red * 17, green * 17, blue * 17)),
        Some(digits) if digits.len() == 6 => Ok(Color::rgb8(
            pair(digits, 0),
            pair(digits, 2),
            pair(digits, 4),
        )),
        Some(digits) if digits.len() == 8 => Ok(Color::rgba8(
            pair(digits, 0),
            pair(digits, 2),
            pair(digits, 4),
            pair(digits, 6),
        )),
        _ => Err(format!(
            "\"{text}\" is not a color; write #RGB, #RRGGBB or #RRGGBBAA"
        )),
    }
}

pub(crate) fn shortcut(text: &str) -> Parsed<(Key, ShortcutModifiers)> {
    let mut modifiers = ShortcutModifiers::default();
    let mut key = None;
    let (named, plus) = match text.strip_suffix('+') {
        Some("") => ("", true),
        Some(rest) if rest.ends_with('+') => (&rest[..rest.len() - 1], true),
        _ => (text, false),
    };
    if plus {
        key = Some(Key::Character('+'));
    }
    let parts = named.split('+').map(str::trim);
    for part in parts.filter(|part| !(plus && part.is_empty())) {
        let lower = part.to_lowercase();
        match lower.as_str() {
            "cmd" => modifiers.command = true,
            "ctrl" => modifiers.control = true,
            "alt" => modifiers.option = true,
            "shift" => modifiers.shift = true,
            _ if key.is_some() => {
                return Err(format!("the shortcut \"{text}\" names more than one key"));
            }
            _ => key = Some(named_key(&lower).ok_or_else(|| {
                format!("the shortcut \"{text}\" has an unknown key \"{part}\"; write it like \"cmd+n\" or \"ctrl+shift+enter\"")
            })?),
        }
    }
    key.map(|key| (key, modifiers))
        .ok_or_else(|| format!("the shortcut \"{text}\" names no key"))
}

const KEYS: [(&str, Key); 15] = [
    ("tab", Key::Tab),
    ("enter", Key::Enter),
    ("space", Key::Space),
    ("escape", Key::Escape),
    ("up", Key::ArrowUp),
    ("down", Key::ArrowDown),
    ("left", Key::ArrowLeft),
    ("right", Key::ArrowRight),
    ("home", Key::Home),
    ("end", Key::End),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("menu", Key::ContextMenu),
];

pub(crate) fn shortcut_name(key: Key, modifiers: ShortcutModifiers) -> String {
    let named = KEYS.iter().find(|(_, known)| *known == key);
    let key = match (key, named) {
        (_, Some((name, _))) => (*name).to_owned(),
        (Key::Character(character), None) => character.to_lowercase().collect(),
        (Key::F(number), None) => format!("f{number}"),
        _ => String::new(),
    };
    [
        (modifiers.command, "cmd"),
        (modifiers.control, "ctrl"),
        (modifiers.option, "alt"),
        (modifiers.shift, "shift"),
    ]
    .into_iter()
    .filter_map(|(held, name)| held.then_some(name))
    .chain([key.as_str()])
    .collect::<Vec<_>>()
    .join("+")
}

fn named_key(name: &str) -> Option<Key> {
    let mut characters = name.chars();
    if let (Some(character), None) = (characters.next(), characters.next()) {
        return Some(Key::Character(character));
    }
    if let Some(number) = name.strip_prefix('f').and_then(|rest| rest.parse().ok()) {
        return (1..=24).contains(&number).then_some(Key::F(number));
    }
    KEYS.iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| *key)
}

pub(crate) fn check_fields(what: &str, table: &Table, known: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    for (key, _) in table.pairs::<Value, Value>().flatten() {
        if let Value::String(key) = key {
            let key = key.to_string_lossy();
            if !known.contains(&key.as_str()) {
                problems.push(unknown(what, &key, known.iter().copied()));
            }
        }
    }
    problems.sort();
    problems
}

pub(crate) fn field<T>(
    table: &Table,
    name: &str,
    parse: impl Fn(&Value) -> Parsed<T>,
) -> Parsed<Option<T>> {
    match table.raw_get::<Value>(name) {
        Ok(Value::Nil) | Err(_) => Ok(None),
        Ok(value) => parse(&value)
            .map(Some)
            .map_err(|error| format!("{name}: {error}")),
    }
}

pub(crate) fn axis(value: &Value) -> Parsed<Axis> {
    let axes = [
        ("vertical", Axis::Vertical),
        ("horizontal", Axis::Horizontal),
    ];
    name("axis", value, &axes)
}

#[cfg(test)]
mod tests {
    use super::{hex, shortcut, shortcut_name};
    use choscorui::core::{Color, Key};

    #[test]
    fn hex_colors_take_three_six_or_eight_digits() {
        assert_eq!(hex("#d33"), Ok(Color::rgb8(0xdd, 0x33, 0x33)));
        assert_eq!(hex("#102030"), Ok(Color::rgb8(0x10, 0x20, 0x30)));
        assert_eq!(hex("#10203040"), Ok(Color::rgba8(0x10, 0x20, 0x30, 0x40)));
        for bad in ["", "#", "#12", "red", "#12345g", "#é33"] {
            assert!(hex(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn shortcuts_name_one_key() {
        let (key, modifiers) = shortcut("cmd+Shift+n").expect("valid");
        assert_eq!(key, Key::Character('n'));
        assert!(modifiers.command && modifiers.shift && !modifiers.control);
        assert_eq!(shortcut("f5").map(|(key, _)| key), Ok(Key::F(5)));
        for bad in ["cmd", "a+b", "cmd+foo", "", "a++", "cmd+"] {
            assert!(shortcut(bad).is_err(), "{bad}");
        }
        for text in [
            "cmd+k",
            "ctrl+alt+shift+f12",
            "cmd++",
            "+",
            "cmd+,",
            "shift+pageup",
        ] {
            let (key, modifiers) = shortcut(text).expect("valid");
            assert_eq!(shortcut_name(key, modifiers), text);
        }
    }
}
