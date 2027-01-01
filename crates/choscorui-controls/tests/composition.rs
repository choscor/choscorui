mod hosted;

use choscorui_controls::{
    ComboItem, Combobox, Command, CommandItem, CustomControl, DataTable, EditCommand, Input,
    InputGroup, Question, Questionnaire, QuestionnaireLabels, TextEditor, TextField, Textarea,
};
use choscorui_core::{
    CompositionEvent, DisplayCommand, ItemData, ItemKey, Key, ListStore, Role, SemanticAction,
    TextInputInfo, Value,
};
use hosted::{FakeClipboard, Harness};

struct Row(&'static str);

impl ItemData for Row {
    fn data(&self, _: usize, role: Role) -> Value {
        match role {
            Role::Display | Role::Sort => Value::Text(self.0.into()),
            _ => Value::None,
        }
    }
}

fn table() -> DataTable {
    let mut rows = ListStore::new(1);
    rows.set_headers(["City"]);
    rows.insert(None, 0, vec![Row("日本"), Row("Huế")]).unwrap();
    DataTable::new("Cities", Box::new(rows), "Previous", "Next").with_filter("Filter", Some(0))
}

fn questionnaire() -> Questionnaire {
    Questionnaire::new(
        "Survey",
        vec![Question::freeform("Why?", "Type here")],
        QuestionnaireLabels {
            previous: "Back".into(),
            skip: "Skip".into(),
            next: "Next".into(),
            submit: "Submit".into(),
            required: "Required".into(),
        },
    )
}

fn command() -> Command {
    let items = vec![CommandItem::new("日本"), CommandItem::new("Billing")];
    Command::new("Commands", "Search", vec![("Go".into(), items)])
}

fn combobox() -> Combobox {
    let mut combobox = Combobox::new("City", true);
    combobox.set_items(vec![ComboItem {
        key: ItemKey(1),
        text: "Thành phố Hồ Chí Minh".into(),
    }]);
    combobox
}

fn editors() -> Vec<(&'static str, Box<dyn CustomControl>)> {
    vec![
        ("text field", Box::new(TextField::new("Name", ""))),
        ("text editor", Box::new(TextEditor::new("Notes", ""))),
        ("input", Box::new(Input::new("Name", ""))),
        ("textarea", Box::new(Textarea::new("Notes", ""))),
        (
            "input group",
            Box::new(InputGroup::new(TextField::new("Site", ""), Vec::new())),
        ),
        ("combobox", Box::new(combobox())),
        ("command", Box::new(command())),
        ("data table filter", Box::new(table())),
        ("questionnaire answer", Box::new(questionnaire())),
    ]
}

fn open(control: Box<dyn CustomControl>) -> Harness {
    let mut h = Harness::mount(
        control,
        choscorui_core::ThemeResolver::new(choscorui_core::DesignTokens::light()),
        choscorui_controls::Styles::new(),
        choscorui_core::LayoutDirection::Ltr,
    );
    h.focus();
    h.paint();
    h
}

fn compose(h: &mut Harness, event: CompositionEvent) -> TextInputInfo {
    assert!(h.host.dispatch_composition(&mut h.tree, event));
    h.paint();
    input(h)
}

fn input(h: &Harness) -> TextInputInfo {
    h.host
        .text_input(&h.tree)
        .expect("the focused editor takes text input")
}

fn mark(text: &str) -> CompositionEvent {
    let end = text.encode_utf16().count();
    CompositionEvent::Mark {
        text: text.into(),
        selected_utf16: end..end,
        replacement_utf16: None,
    }
}

fn commit(text: &str) -> CompositionEvent {
    CompositionEvent::Commit {
        text: text.into(),
        replacement_utf16: None,
    }
}

#[test]
fn every_text_control_takes_marked_text_and_reports_the_caret_to_the_input_method() {
    for (name, control) in editors() {
        let mut h = open(control);
        let empty = input(&h);
        assert_eq!(empty.marked_utf16, None, "{name}");

        let marked = compose(&mut h, mark("に"));
        assert_eq!(marked.marked_utf16, Some(0..1), "{name}");
        assert!(h.messages().is_empty(), "{name}: marked text is no edit");
        let longer = compose(&mut h, mark("にほん"));
        assert_eq!(longer.marked_utf16, Some(0..3), "{name}");
        assert!(longer.caret.origin.x > marked.caret.origin.x, "{name}");
        assert!(
            h.bounds().intersection(longer.caret).is_some(),
            "{name}: the candidate window opens at {:?}",
            longer.caret
        );

        let done = compose(&mut h, commit("日本"));
        assert_eq!(done.marked_utf16, None, "{name}");
        assert_eq!(done.selected_utf16, 2..2, "{name}");
        assert!(done.caret.origin.x > empty.caret.origin.x, "{name}");
    }
}

#[test]
fn marked_text_scrolls_into_view_in_a_full_field() {
    let mut h = open(Box::new(TextField::new("Name", "a".repeat(80))));
    h.key(Key::End);
    h.paint();
    let full = input(&h).caret;
    let text = "đường".repeat(4);
    let marked = compose(&mut h, mark(&text));
    assert_eq!(
        marked.caret, full,
        "the caret stays at the edge while the text scrolls"
    );
    let painted = h.paint();
    assert!(painted.commands().iter().any(|command| matches!(
        command,
        DisplayCommand::FillRect { rect, .. }
            if rect.size.width == 1.0 && rect.origin.x == full.origin.x
    )));
    let inside = compose(
        &mut h,
        CompositionEvent::Mark {
            text,
            selected_utf16: 18..18,
            replacement_utf16: None,
        },
    );
    assert_eq!(inside.caret, full, "the caret follows the input method");
}

#[test]
fn a_disabled_control_offers_no_text_input() {
    for (name, control) in editors() {
        let mut h = open(control);
        h.set_enabled(false);
        assert_eq!(h.host.text_input(&h.tree), None, "{name}");
    }
}

#[test]
fn a_focus_stop_beside_the_text_offers_no_text_input() {
    for control in [
        Box::new(table()) as Box<dyn CustomControl>,
        Box::new(questionnaire()),
    ] {
        let mut h = open(control);
        h.key(Key::Tab);
        assert_eq!(h.host.text_input(&h.tree), None);
    }
}

#[test]
fn menu_edit_commands_reach_every_text_control() {
    for (name, control) in editors() {
        let mut h = open(control);
        let clipboard = FakeClipboard::with("");
        h.clipboard(&clipboard);
        assert!(h.text("日本"), "{name}");
        for command in [
            EditCommand::SelectAll,
            EditCommand::Copy,
            EditCommand::Cut,
            EditCommand::Undo,
        ] {
            assert!(
                h.host.dispatch_edit(&mut h.tree, command),
                "{name} {command:?}"
            );
            h.paint();
        }
        assert_eq!(clipboard.get().as_deref(), Some("日本"), "{name}");
        assert!(h.host.dispatch_edit(&mut h.tree, EditCommand::SelectAll));
        h.paint();
        assert_eq!(input(&h).selected_utf16, 0..2, "{name}: undo restores");
        assert!(h.perform(SemanticAction::Focus, None), "{name}");
    }
}
