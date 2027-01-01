use super::window::WindowShared;
use crate::ffi::input::{
    VK_APPS, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F4,
    VK_F24, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PACKET, VK_PRIOR,
    VK_PROCESSKEY, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    is_down, is_locked, key_character,
};
use crate::ffi::window::{
    Message, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use choscorui_core::{ImeEvent, Key, KeyEvent, Modifiers, WindowEvent};

const REPEATED: isize = 1 << 30;

pub(super) fn modifiers() -> Modifiers {
    let alt_graph = is_down(VK_RMENU) && is_down(VK_LCONTROL);
    Modifiers {
        shift: is_down(VK_SHIFT),
        control: is_down(VK_CONTROL) && !alt_graph,
        option: is_down(VK_MENU) && !alt_graph,
        command: is_down(VK_LWIN) || is_down(VK_RWIN),
        caps_lock: is_locked(VK_CAPITAL),
    }
}

fn named_key(code: u32) -> Option<Key> {
    Some(match code {
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_ESCAPE => Key::Escape,
        VK_UP => Key::ArrowUp,
        VK_DOWN => Key::ArrowDown,
        VK_LEFT => Key::ArrowLeft,
        VK_RIGHT => Key::ArrowRight,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_APPS => Key::ContextMenu,
        VK_F1..=VK_F24 => Key::F((code - VK_F1 + 1) as u8),
        _ => return None,
    })
}

fn key(code: u32) -> Key {
    named_key(code).unwrap_or_else(|| match key_character(code) {
        Some(character) => Key::Character(character.to_lowercase().next().unwrap_or(character)),
        None => Key::Other(code),
    })
}

#[derive(Debug, Default)]
pub(super) struct Units {
    high: Option<u16>,
}

impl Units {
    pub(super) fn feed(&mut self, unit: u16) -> Option<char> {
        let units = match self.high.take() {
            Some(high) => vec![high, unit],
            None if (0xD800..0xDC00).contains(&unit) => {
                self.high = Some(unit);
                return None;
            }
            None => vec![unit],
        };
        char::decode_utf16(units)
            .filter_map(Result::ok)
            .last()
            .filter(|character| !character.is_control())
    }
}

impl WindowShared {
    pub(super) fn keyboard(&self, message: &Message) -> Option<isize> {
        let code = Message::low_word(message.wparam);
        match message.id {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if matches!(code, VK_PROCESSKEY | VK_PACKET) {
                    return None;
                }
                let modifiers = modifiers();
                self.push(WindowEvent::Key {
                    event: KeyEvent::Down {
                        key: key(code),
                        repeat: message.lparam & REPEATED != 0,
                    },
                    modifiers,
                });
                let closes = modifiers.option && code == VK_F4;
                (!closes).then_some(0)
            }
            WM_KEYUP | WM_SYSKEYUP => {
                if !matches!(code, VK_PROCESSKEY | VK_PACKET) {
                    self.push(WindowEvent::Key {
                        event: KeyEvent::Up { key: key(code) },
                        modifiers: modifiers(),
                    });
                }
                Some(0)
            }
            WM_CHAR => {
                let character = self.units.borrow_mut().feed(code as u16);
                let modifiers = modifiers();
                let chord = modifiers.control || modifiers.option || modifiers.command;
                if let Some(character) = character.filter(|_| !chord) {
                    self.push(WindowEvent::Ime(ImeEvent::CommitText {
                        text: character.to_string(),
                        replacement_utf16: None,
                    }));
                }
                Some(0)
            }
            WM_SYSCHAR => (code != VK_SPACE).then_some(0),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_keep_their_names_and_numbers() {
        assert_eq!(named_key(VK_F1 + 9), Some(Key::F(10)));
        assert_eq!(named_key(VK_APPS), Some(Key::ContextMenu));
        assert_eq!(named_key(VK_SHIFT), None);
        assert_eq!(key(VK_SHIFT), Key::Other(VK_SHIFT));
        assert_eq!(key(0x41), Key::Character('a'));
    }

    #[test]
    fn code_units_join_into_characters() {
        let mut units = Units::default();
        assert_eq!(units.feed(0x61), Some('a'));
        assert_eq!(units.feed(0x03), None, "a control character is no text");
        assert_eq!(units.feed(0xD83D), None);
        assert_eq!(units.feed(0xDE00), Some('😀'));
        assert_eq!(units.feed(0xD83D), None);
        assert_eq!(units.feed(0x62), Some('b'), "a lone half disappears");
    }
}
