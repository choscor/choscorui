use crate::custom::{
    ControlContext, ControlEvent, ControlMessage, ControlValue, CustomControl, MeasureContext,
};
use crate::form::input::default_width;
use crate::style::{Content, ControlKind, PaintContext, Slot, StyleQuery, TextAlign, VisualState};
use crate::{Shortcut, ShortcutModifiers};
use choscorui_core::{
    Catalog, EventPhase, EventReply, Icon, Key, KeyConvention, KeyEvent, Locale, Localizer,
    Measured, PointerButton, PointerEvent, Rect, SemanticAction, SemanticNode, SemanticRole,
    SemanticState, Size,
};

const PAUSE: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct KeySequenceEdit {
    committed: Vec<Shortcut>,
    recording: Option<Vec<Shortcut>>,
    max_chords: usize,
    name: String,
    placeholder: String,
    deadline: Option<f64>,
    clear_button: bool,
    rtl: bool,
    key_convention: KeyConvention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeySequenceChange {
    None,
    Recording,
    Committed,
    Cancelled,
    Cleared,
    Rejected,
}

impl KeySequenceEdit {
    pub fn new(max_chords: usize) -> Self {
        Self {
            committed: Vec::new(),
            recording: None,
            max_chords: max_chords.clamp(1, 4),
            name: String::new(),
            placeholder: String::new(),
            deadline: None,
            clear_button: false,
            rtl: false,
            key_convention: KeyConvention::Mac,
        }
    }

    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    #[must_use]
    pub fn with_clear_button(mut self, clear_button: bool) -> Self {
        self.clear_button = clear_button;
        self
    }
    pub fn sequence(&self) -> &[Shortcut] {
        &self.committed
    }
    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }
    pub fn start(&mut self) {
        self.recording = Some(Vec::new());
    }
    pub fn press(&mut self, key: Key, modifiers: ShortcutModifiers) -> KeySequenceChange {
        let Some(recording) = &mut self.recording else {
            return KeySequenceChange::None;
        };
        let plain = modifiers == ShortcutModifiers::default();
        let unmodified = !(modifiers.command || modifiers.control || modifiers.option);
        match key {
            Key::Escape if plain => {
                self.recording = None;
                KeySequenceChange::Cancelled
            }
            Key::Backspace | Key::Delete if plain && recording.is_empty() => self.clear(),
            Key::Enter if plain && recording.is_empty() => KeySequenceChange::None,
            Key::Enter if plain => self.finish(),
            Key::Tab if unmodified => self.finish(),
            Key::Other(_) => KeySequenceChange::None,
            Key::F(_) => self.push(Shortcut { key, modifiers }),
            _ if unmodified && recording.is_empty() => KeySequenceChange::Rejected,
            _ => self.push(Shortcut { key, modifiers }),
        }
    }

    fn push(&mut self, chord: Shortcut) -> KeySequenceChange {
        let Some(recording) = &mut self.recording else {
            return KeySequenceChange::None;
        };
        recording.push(chord);
        if recording.len() >= self.max_chords {
            self.finish()
        } else {
            KeySequenceChange::Recording
        }
    }

    fn clear(&mut self) -> KeySequenceChange {
        self.committed.clear();
        self.recording = None;
        KeySequenceChange::Cleared
    }

    pub fn finish(&mut self) -> KeySequenceChange {
        match self.recording.take() {
            Some(recording) if !recording.is_empty() => {
                self.committed = recording;
                KeySequenceChange::Committed
            }
            Some(_) => KeySequenceChange::Cancelled,
            None => KeySequenceChange::None,
        }
    }
    pub fn text(&self) -> String {
        self.committed
            .iter()
            .map(|shortcut| shortcut_text(*shortcut))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn localized_text(&self, strings: &Localizer) -> String {
        self.committed
            .iter()
            .map(|shortcut| compose_label(*shortcut, self.key_convention, Some(strings)))
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn semantics(&self, name: &str, strings: &Localizer) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::TextField,
            name: name.to_owned(),
            description: if self.is_recording() {
                strings.message("choscorui.shortcut.recording", &[])
            } else {
                String::new()
            },
            value: Some(self.localized_text(strings)),
            state: SemanticState {
                read_only: true,
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions: vec![SemanticAction::Activate, SemanticAction::Focus],
            text: None,
        }
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, host: VisualState, placeholder: &str) {
        let input = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root).state(host));
        let muted = cx.style(StyleQuery::new(ControlKind::Input, Slot::Placeholder));
        let cap = cx.style(StyleQuery::new(ControlKind::Kbd, Slot::Root));
        let group = cx.style(StyleQuery::new(ControlKind::Kbd, Slot::Group));
        let chords = self.recording.as_ref().unwrap_or(&self.committed);
        let bounds = cx.bounds;
        let prompt = cx.strings.message("choscorui.shortcut.prompt", &[]);
        cx.slot(bounds, &input, |cx, inner| {
            if chords.is_empty() {
                let text = if self.is_recording() {
                    &prompt
                } else {
                    placeholder
                };
                cx.label(inner, text, &muted, TextAlign::Start);
                return;
            }
            let mut x = if cx.rtl {
                inner.max_x()
            } else {
                inner.origin.x
            };
            let height = cap.min_height.min(inner.size.height);
            let y = inner.origin.y + (inner.size.height - height) / 2.0;
            for chord in chords {
                let text = compose_label(*chord, cx.key_convention, Some(cx.strings));
                let width = Content::label(&text).size(&cap, cx.text).width;
                let left = if cx.rtl { x - width } else { x };
                let rect = Rect::from_xywh(left, y, width, height);
                cx.slot(rect, &cap, |cx, inner| {
                    cx.label(inner, &text, &cap, TextAlign::Center);
                });
                x = if cx.rtl {
                    x - width - group.gap
                } else {
                    x + width + group.gap
                };
            }
        });
    }
}

impl KeySequenceEdit {
    fn report(&mut self, cx: &mut ControlContext<'_>, change: KeySequenceChange) {
        match change {
            KeySequenceChange::Committed | KeySequenceChange::Cleared => {
                cx.emit(ControlMessage::Changed(ControlValue::Text(self.text())));
            }
            KeySequenceChange::Rejected => cx.beep(),
            _ => {}
        }
        self.deadline = (change == KeySequenceChange::Recording).then(|| cx.time() + PAUSE);
        cx.request_paint();
        cx.request_semantics();
    }

    fn start_recording(&mut self, cx: &mut ControlContext<'_>) {
        if !self.is_recording() {
            self.start();
            cx.request_paint();
            cx.request_semantics();
        }
    }

    fn clear_rect(&self, bounds: Rect) -> Option<Rect> {
        if !self.clear_button || self.is_recording() || self.committed.is_empty() {
            return None;
        }
        let side = bounds.size.height.min(bounds.size.width);
        let x = if self.rtl {
            bounds.origin.x
        } else {
            bounds.max_x() - side
        };
        Some(Rect::from_xywh(
            x,
            bounds.origin.y,
            side,
            bounds.size.height,
        ))
    }
}

impl CustomControl for KeySequenceEdit {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root));
        let height = (style.text.line_height + style.padding.vertical()).max(style.min_height);
        Measured::new(Size::new(default_width(cx, &style), height))
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, _bounds: Rect) {
        self.rtl = cx.rtl();
        self.key_convention = cx.key_convention;
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if cx.bounds().contains(*position) => {
                if self
                    .clear_rect(cx.bounds())
                    .is_some_and(|clear| clear.contains(*position))
                {
                    let change = self.clear();
                    self.report(cx, change);
                } else {
                    self.start_recording(cx);
                }
                EventReply::Stop
            }
            ControlEvent::Key(KeyEvent::Down { key, repeat: false }) if self.is_recording() => {
                let change = self.press(*key, cx.modifiers());
                self.report(cx, change);
                if *key == Key::Tab && !self.is_recording() {
                    EventReply::Continue
                } else {
                    EventReply::Stop
                }
            }
            ControlEvent::Key(_) if self.is_recording() => EventReply::Stop,
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Space | Key::Enter,
                repeat: false,
            }) => {
                self.start_recording(cx);
                EventReply::Stop
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Backspace | Key::Delete,
                ..
            }) if !self.committed.is_empty() && cx.modifiers() == ShortcutModifiers::default() => {
                let change = self.clear();
                self.report(cx, change);
                EventReply::Stop
            }
            ControlEvent::Timer => {
                let change = self.finish();
                self.report(cx, change);
                EventReply::Stop
            }
            ControlEvent::FocusChanged(false) => {
                let change = self.finish();
                self.report(cx, change);
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let host = cx.state;
        KeySequenceEdit::paint(self, cx, host, &self.placeholder);
        if let Some(clear) = self.clear_rect(cx.bounds) {
            let icon = cx.style(StyleQuery::new(ControlKind::Input, Slot::Icon).state(host));
            cx.icon(clear, Icon::X, &icon);
        }
    }

    fn semantics(&self) -> SemanticNode {
        self.semantics_in(Localizer::builtin())
    }

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        KeySequenceEdit::semantics(self, &self.name, strings)
    }

    fn deadline(&self) -> Option<f64> {
        self.deadline.filter(|_| self.is_recording())
    }

    fn captures_keys(&self) -> bool {
        self.is_recording()
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        match action {
            SemanticAction::Activate => self.start_recording(cx),
            SemanticAction::Focus => cx.request_focus(),
            _ => return false,
        }
        true
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.recording = None;
        }
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        let ControlValue::Text(text) = value else {
            return false;
        };
        let Some(sequence) = parse_sequence(text).filter(|chords| chords.len() <= self.max_chords)
        else {
            return false;
        };
        self.committed = sequence;
        self.recording = None;
        true
    }
}

const PC_KEY_NAMES: [(Key, &str); 15] = [
    (Key::Enter, "Enter"),
    (Key::Tab, "Tab"),
    (Key::Space, "Space"),
    (Key::Escape, "Esc"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::ArrowUp, "Up"),
    (Key::ArrowDown, "Down"),
    (Key::ArrowLeft, "Left"),
    (Key::ArrowRight, "Right"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "Page Up"),
    (Key::PageDown, "Page Down"),
    (Key::ContextMenu, "Menu"),
];

const MODIFIER_GLYPHS: [char; 4] = ['⌃', '⌥', '⇧', '⌘'];

const KEY_NAMES: [(Key, &str); 15] = [
    (Key::Enter, "↩"),
    (Key::Tab, "⇥"),
    (Key::Space, "Space"),
    (Key::Escape, "⎋"),
    (Key::Backspace, "⌫"),
    (Key::Delete, "⌦"),
    (Key::ArrowUp, "↑"),
    (Key::ArrowDown, "↓"),
    (Key::ArrowLeft, "←"),
    (Key::ArrowRight, "→"),
    (Key::Home, "↖"),
    (Key::End, "↘"),
    (Key::PageUp, "⇞"),
    (Key::PageDown, "⇟"),
    (Key::ContextMenu, "Menu"),
];

const KEY_MESSAGES: [(Key, &str); 2] = [
    (Key::Space, "choscorui.key.space"),
    (Key::ContextMenu, "choscorui.key.menu"),
];

pub fn shortcut_text(shortcut: Shortcut) -> String {
    compose_text(shortcut, None)
}

pub fn shortcut_label(shortcut: Shortcut, convention: KeyConvention) -> String {
    compose_label(shortcut, convention, None)
}

pub(crate) fn display_shortcut(text: &str, convention: KeyConvention) -> std::borrow::Cow<'_, str> {
    match parse_sequence(text) {
        Some(chords) if convention == KeyConvention::Pc && !chords.is_empty() => chords
            .iter()
            .map(|chord| shortcut_label(*chord, convention))
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
        _ => text.into(),
    }
}

fn compose_label(
    shortcut: Shortcut,
    convention: KeyConvention,
    strings: Option<&Localizer>,
) -> String {
    match convention {
        KeyConvention::Mac => compose_text(shortcut, strings),
        KeyConvention::Pc => pc_label(shortcut, strings),
    }
}

fn pc_label(shortcut: Shortcut, strings: Option<&Localizer>) -> String {
    let modifiers = shortcut.modifiers;
    let mut words: Vec<String> = [
        (modifiers.command, "Ctrl"),
        (modifiers.control, "Super"),
        (modifiers.option, "Alt"),
        (modifiers.shift, "Shift"),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, word)| word.to_owned())
    .collect();
    let named = PC_KEY_NAMES.iter().find(|(key, _)| *key == shortcut.key);
    let message = KEY_MESSAGES.iter().find(|(key, _)| *key == shortcut.key);
    words.push(match (shortcut.key, named, message.zip(strings)) {
        (Key::Character(character), _, _) => character.to_uppercase().collect(),
        (Key::F(number), _, _) => format!("F{number}"),
        (_, _, Some(((_, id), strings))) => strings.message(id, &[]),
        (_, Some((_, name)), None) => (*name).to_owned(),
        (other, None, None) => format!("{other:?}"),
    });
    words.join("+")
}

fn compose_text(shortcut: Shortcut, strings: Option<&Localizer>) -> String {
    let modifiers = shortcut.modifiers;
    let held = [
        modifiers.control,
        modifiers.option,
        modifiers.shift,
        modifiers.command,
    ];
    let mut text: String = MODIFIER_GLYPHS
        .iter()
        .zip(held)
        .filter(|(_, held)| *held)
        .map(|(glyph, _)| *glyph)
        .collect();
    let named = KEY_NAMES.iter().find(|(key, _)| *key == shortcut.key);
    let message = KEY_MESSAGES.iter().find(|(key, _)| *key == shortcut.key);
    match (shortcut.key, named, message.zip(strings)) {
        (Key::Character(character), _, _) => text.extend(character.to_uppercase()),
        (Key::F(number), _, _) => text.push_str(&format!("F{number}")),
        (_, _, Some(((_, id), strings))) => text.push_str(&strings.message(id, &[])),
        (_, Some((_, name)), None) => text.push_str(name),
        (other, None, None) => text.push_str(&format!("{other:?}")),
    }
    text
}

fn localized_key(name: &str) -> Option<Key> {
    let catalog = Catalog::builtin();
    catalog
        .locales()
        .filter_map(|tag| Locale::parse(tag).ok())
        .find_map(|locale| {
            KEY_MESSAGES.iter().find_map(|(key, id)| {
                let text = catalog.text(&locale, id, &[]).ok()?;
                (text == name).then_some(*key)
            })
        })
}

pub fn parse_sequence(text: &str) -> Option<Vec<Shortcut>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    text.split(", ").map(parse_shortcut).collect()
}

fn parse_shortcut(text: &str) -> Option<Shortcut> {
    let key_text = text.trim_start_matches(MODIFIER_GLYPHS);
    let glyphs = &text[..text.len() - key_text.len()];
    let held = |glyph| glyphs.contains(glyph);
    let modifiers = ShortcutModifiers {
        control: held('⌃'),
        option: held('⌥'),
        shift: held('⇧'),
        command: held('⌘'),
    };
    let named = KEY_NAMES
        .iter()
        .find(|(_, name)| *name == key_text)
        .map(|(key, _)| *key)
        .or_else(|| localized_key(key_text));
    let mut characters = key_text.chars();
    let key = match (named, characters.next(), characters.next()) {
        (Some(key), _, _) => key,
        (None, Some('F'), Some(_)) => Key::F(key_text[1..].parse().ok().filter(|n| *n > 0)?),
        (None, Some(character), None) => Key::Character(character.to_lowercase().next()?),
        _ => return None,
    };
    Some(Shortcut { key, modifiers })
}
