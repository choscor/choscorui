mod hosted;

use choscorui_controls::{
    ControlMessage, ControlValue, Input, ShortcutModifiers, TextEditor, Textarea,
};
use choscorui_core::{
    BackendCapabilities, Condition, DisplayCommand, Key, Point, PointerButton, PointerEvent,
    SemanticAction, Service, ServiceBackend, ServiceError, Services, Support,
};
use hosted::Harness;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: false,
    command: true,
};

#[derive(Default)]
struct Speller {
    starting: Cell<bool>,
    learned: RefCell<Vec<String>>,
    checks: Cell<usize>,
    clipboard: RefCell<String>,
}

impl ServiceBackend for Speller {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("test");
        capabilities.spelling = Support::Supported;
        capabilities.clipboard = Support::Supported;
        capabilities
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        Ok(Some(self.clipboard.borrow().clone()))
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        *self.clipboard.borrow_mut() = text.to_owned();
        Ok(())
    }

    fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, ServiceError> {
        self.checks.set(self.checks.get() + 1);
        if self.starting.get() {
            return Err(ServiceError::Unavailable {
                service: Service::Spelling,
                condition: Condition::Starting,
            });
        }
        if self.learned.borrow().iter().any(|word| word == "teh") {
            return Ok(Vec::new());
        }
        Ok(text
            .match_indices("teh")
            .map(|(at, word)| at..at + word.len())
            .collect())
    }

    fn spelling_suggestions(&self, _word: &str) -> Result<Vec<String>, ServiceError> {
        Ok(vec!["the".to_owned(), "tech".to_owned()])
    }

    fn learn_spelling(&self, word: &str) -> Result<(), ServiceError> {
        self.learned.borrow_mut().push(word.to_owned());
        Ok(())
    }
}

fn mount(control: impl choscorui_controls::CustomControl + 'static) -> (Harness, Rc<Speller>) {
    let speller = Rc::new(Speller::default());
    let mut h = Harness::new(control);
    h.host.set_services(Services::new(speller.clone()));
    h.focus();
    h.paint();
    (h, speller)
}

fn marks(h: &Harness) -> usize {
    h.paint()
        .commands()
        .iter()
        .filter(|command| {
            matches!(command, DisplayCommand::StrokePath { style, .. } if !style.dash.is_empty())
        })
        .count()
}

fn secondary(h: &mut Harness, position: Point) {
    let button = PointerButton::Secondary;
    h.host
        .dispatch_pointer(&mut h.tree, PointerEvent::Down { position, button });
    h.host
        .dispatch_pointer(&mut h.tree, PointerEvent::Up { position, button });
    h.place(h.bounds());
}

fn center_menu(h: &mut Harness) {
    let center = h.bounds().center();
    secondary(h, center);
}

fn rows(h: &Harness) -> Vec<String> {
    h.parts()
        .parts()
        .iter()
        .map(|part| part.node.name.clone())
        .filter(|name| !name.is_empty())
        .collect()
}

fn choose(h: &mut Harness, name: &str) {
    let bounds = h
        .parts()
        .parts()
        .iter()
        .find(|part| part.node.name == name)
        .unwrap_or_else(|| panic!("no {name} in {:?}", rows(h)))
        .bounds;
    h.click(bounds.center());
}

fn start(h: &Harness) -> Point {
    h.paint()
        .commands()
        .iter()
        .find_map(|command| match command {
            DisplayCommand::DrawText { baseline, .. } => Some(*baseline),
            _ => None,
        })
        .unwrap()
}

#[test]
fn only_a_changed_paragraph_is_checked_again_and_the_typed_word_waits() {
    let (mut h, speller) = mount(Textarea::new("Notes", "teh first\nsecond line"));
    assert_eq!((marks(&h), speller.checks.get()), (1, 2));

    h.chord(COMMAND, Key::ArrowDown);
    h.text(" teh");
    assert_eq!((marks(&h), speller.checks.get()), (1, 3));
    h.text(" ");
    assert_eq!((marks(&h), speller.checks.get()), (2, 4));

    let (plain, silent) = mount(Textarea::new("Notes", "teh").with_spell_check(false));
    assert_eq!((marks(&plain), silent.checks.get()), (0, 0));
}

#[test]
fn a_checker_that_starts_late_marks_the_text_without_an_edit() {
    let speller = Rc::new(Speller::default());
    speller.starting.set(true);
    let mut h = Harness::new(Textarea::new("Notes", "teh first\nsecond line"));
    h.host.set_services(Services::new(speller.clone()));
    h.focus();
    assert_eq!((marks(&h), speller.checks.get()), (0, 1));

    speller.starting.set(false);
    let position = h.bounds().center();
    h.host
        .dispatch_pointer(&mut h.tree, PointerEvent::Move { position });
    assert_eq!((marks(&h), speller.checks.get()), (1, 3));
    h.host
        .dispatch_pointer(&mut h.tree, PointerEvent::Move { position });
    assert_eq!(speller.checks.get(), 3);
}

#[test]
fn a_suggestion_replaces_the_word_as_one_edit() {
    let (mut h, _) = mount(Textarea::new("Notes", "teh first"));
    let at = start(&h);
    secondary(&mut h, Point::new(at.x + 4.0, at.y - 2.0));
    assert_eq!(
        rows(&h),
        [
            "the",
            "tech",
            "Learn Spelling",
            "Cut",
            "Copy",
            "Paste",
            "Select All"
        ]
    );
    h.messages();
    choose(&mut h, "the");
    assert_eq!(
        h.messages(),
        [ControlMessage::Changed(ControlValue::Text(
            "the first".into()
        ))]
    );
    assert_eq!(marks(&h), 0);
    assert!(h.parts().is_empty());
}

#[test]
fn a_learned_word_loses_every_mark() {
    let (mut h, speller) = mount(TextEditor::new("Notes", "teh one\nand teh two"));
    assert_eq!(marks(&h), 2);
    h.chord(COMMAND, Key::ArrowDown);
    assert!(h.perform(SemanticAction::ShowMenu, None));
    h.place(h.bounds());
    assert!(!rows(&h).contains(&"Learn Spelling".to_owned()));
    h.key(Key::Escape);

    h.chord(COMMAND, Key::ArrowUp);
    assert!(h.perform(SemanticAction::ShowMenu, None));
    h.place(h.bounds());
    choose(&mut h, "Learn Spelling");
    assert_eq!(*speller.learned.borrow(), ["teh"]);
    assert_eq!(marks(&h), 0);
}

#[test]
fn a_field_has_an_edit_menu_that_keeps_a_password_private() {
    let (mut h, speller) = mount(Input::new("City", "Hue"));
    center_menu(&mut h);
    assert_eq!(rows(&h), ["Cut", "Copy", "Paste", "Select All"]);
    choose(&mut h, "Select All");
    center_menu(&mut h);
    choose(&mut h, "Cut");
    assert_eq!(*speller.clipboard.borrow(), "Hue");
    assert_eq!(h.semantics().value.as_deref(), Some(""));
    center_menu(&mut h);
    choose(&mut h, "Paste");
    assert_eq!(h.semantics().value.as_deref(), Some("Hue"));

    let (mut h, speller) = mount(Input::password("Code", "secret"));
    center_menu(&mut h);
    choose(&mut h, "Select All");
    center_menu(&mut h);
    choose(&mut h, "Copy");
    assert_eq!(*speller.clipboard.borrow(), "");
}
