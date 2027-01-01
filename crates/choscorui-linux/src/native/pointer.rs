use choscorui_core::PointerButton;

pub(crate) fn button(code: u32) -> PointerButton {
    match code {
        0x110 => PointerButton::Primary,
        0x111 => PointerButton::Secondary,
        0x112 => PointerButton::Middle,
        code => PointerButton::Other(usize::try_from(code.saturating_sub(0x110)).unwrap_or(3)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_codes_map_to_core_buttons() {
        assert_eq!(button(0x110), PointerButton::Primary);
        assert_eq!(button(0x111), PointerButton::Secondary);
        assert_eq!(button(0x112), PointerButton::Middle);
        assert_eq!(button(0x113), PointerButton::Other(3));
    }
}
