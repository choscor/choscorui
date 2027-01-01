use choscorui_controls::{
    ControlKind, CustomControl, EstimatedText, PaintContext, Recipe, ResolvedStyle,
    ShortcutModifiers, StyleQuery, Styles, TextField, TextFieldChange, TextFieldInput,
    TextFieldSemanticAction, ValidationKind, ValidationState,
};
use choscorui_core::{
    Color, ColorRole, DesignTokens, Dirty, DisplayCommand, DisplayList, Key, KeyEvent, Point,
    RecipeSet, Rect, Size, Tree,
};
use choscorui_core::{SemanticAction as CoreSemanticAction, SemanticRole};
use std::rc::Rc;

fn setup() -> (Tree, choscorui_core::NodeId, TextField) {
    let mut tree = Tree::new(Rect::new(Point::new(0.0, 0.0), Size::new(240.0, 80.0)));
    let id = tree
        .attach(
            tree.root(),
            Rect::new(Point::new(10.0, 10.0), Size::new(180.0, 32.0)),
        )
        .unwrap();
    tree.set_focusable(id, true).unwrap();
    (tree, id, TextField::new("Name", ""))
}

#[test]
fn inserted_text_and_backspace_edit_whole_graphemes_and_invalidate() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    tree.take_dirty(id).unwrap();
    tree.take_dirty(tree.root()).unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::Text("e\u{301}👩‍💻".into()))
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "e\u{301}👩‍💻");
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::Key {
                    event: KeyEvent::Down {
                        key: Key::Backspace,
                        repeat: false
                    },
                    modifiers: ShortcutModifiers::default()
                }
            )
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "e\u{301}");
    let dirty = tree.take_dirty(tree.root()).unwrap();
    assert!(dirty.contains(Dirty::PAINT));
    assert!(dirty.contains(Dirty::SEMANTICS));
    assert!(!dirty.contains(Dirty::LAYOUT));
}

#[test]
fn keyboard_navigation_commit_and_undo_are_separate_events() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::SetValue("A👩‍💻B".into()))
        .unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::Key {
                event: KeyEvent::Down {
                    key: Key::Home,
                    repeat: false,
                },
                modifiers: ShortcutModifiers::default(),
            },
        )
        .unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::Key {
                event: KeyEvent::Down {
                    key: Key::ArrowRight,
                    repeat: false,
                },
                modifiers: ShortcutModifiers {
                    shift: true,
                    ..ShortcutModifiers::default()
                },
            },
        )
        .unwrap();
    assert_eq!(field.selection(), 0..1);
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::Text("Z".into()))
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "Z👩‍💻B");
    assert_eq!(
        field.handle(&mut tree, id, TextFieldInput::Undo).unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "A👩‍💻B");
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::Key {
                    event: KeyEvent::Down {
                        key: Key::Enter,
                        repeat: false
                    },
                    modifiers: ShortcutModifiers::default()
                }
            )
            .unwrap(),
        TextFieldChange::Committed
    );
}

#[test]
fn semantic_value_setting_is_focus_independent_and_disabled_state_blocks_input() {
    let (mut tree, id, mut field) = setup();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::SetValue("Xin chào".into()))
            .unwrap(),
        TextFieldChange::Edited
    );
    let semantics = field.semantics(&tree, id);
    assert_eq!(semantics.role, "text field");
    assert_eq!(semantics.name, "Name");
    assert_eq!(semantics.value, "Xin chào");
    assert_eq!(semantics.actions, &[TextFieldSemanticAction::SetValue]);
    let shared = semantics.shared();
    assert_eq!(shared.role, SemanticRole::TextField);
    assert_eq!(shared.value.as_deref(), Some("Xin chào"));
    assert_eq!(
        shared.actions,
        vec![CoreSemanticAction::SetValue, CoreSemanticAction::Focus]
    );
    field.set_enabled(&mut tree, id, false).unwrap();
    tree.set_focus(Some(id)).unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::Text("!".into()))
            .unwrap(),
        TextFieldChange::None
    );
    assert_eq!(field.value(), "Xin chào");
    assert!(field.semantics(&tree, id).actions.is_empty());
}

#[test]
fn single_line_text_normalizes_line_breaks_and_delete_is_grapheme_safe() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::Text("A\r\n👩‍💻B".into()))
        .unwrap();
    assert_eq!(field.value(), "A👩‍💻B");
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::Key {
                event: KeyEvent::Down {
                    key: Key::Home,
                    repeat: false,
                },
                modifiers: ShortcutModifiers::default(),
            },
        )
        .unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::Key {
                event: KeyEvent::Down {
                    key: Key::ArrowRight,
                    repeat: false,
                },
                modifiers: ShortcutModifiers::default(),
            },
        )
        .unwrap();
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::Key {
                    event: KeyEvent::Down {
                        key: Key::Delete,
                        repeat: false
                    },
                    modifiers: ShortcutModifiers::default()
                }
            )
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "AB");
}

#[test]
fn visual_recipe_is_swappable_without_changing_text_behavior() {
    struct Flat;
    impl Recipe for Flat {
        fn resolve(&self, _: &StyleQuery, tokens: &DesignTokens) -> Option<ResolvedStyle> {
            Some(ResolvedStyle {
                background: Color::rgba8(100, 110, 120, 255).into(),
                ..ResolvedStyle::new(tokens)
            })
        }
    }
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    let tokens = DesignTokens::light();
    let mut custom = Styles::new();
    custom.set_recipe(RecipeSet::DEFAULT, ControlKind::Input, Rc::new(Flat));
    let paint = |styles: &Styles, field: &TextField, tree: &Tree| {
        let mut list = DisplayList::new();
        let bounds = tree.bounds(id).unwrap();
        field.paint(
            &mut PaintContext::new(&mut list, bounds, &tokens, styles, &EstimatedText),
            tree,
            id,
        );
        list
    };
    let before = paint(&Styles::new(), &field, &tree);
    let after = paint(&custom, &field, &tree);
    assert_ne!(before.commands(), after.commands());
    assert!(after.commands().iter().any(|command| matches!(
        command,
        DisplayCommand::FillRect { color, .. } if *color == Color::rgba8(100, 110, 120, 255)
    )));
    field
        .handle(&mut tree, id, TextFieldInput::Text("é".into()))
        .unwrap();
    assert_eq!(field.value(), "é");
}

#[test]
fn field_paints_placeholder_text_caret_and_invalid_edge_with_focus() {
    let (mut tree, id, field) = setup();
    let mut field = field.with_placeholder("Your name");
    let tokens = DesignTokens::light();
    let styles = Styles::new();
    let paint = |field: &TextField, tree: &Tree| {
        let mut list = DisplayList::new();
        let bounds = tree.bounds(id).unwrap();
        field.paint(
            &mut PaintContext::new(&mut list, bounds, &tokens, &styles, &EstimatedText),
            tree,
            id,
        );
        list
    };
    let muted = tokens.color(ColorRole::MutedForeground);
    let empty = paint(&field, &tree);
    assert!(empty.commands().iter().any(|command| matches!(
        command,
        DisplayCommand::DrawText { text, color, .. } if text == "Your name" && *color == muted
    )));

    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::Text("Ana".into()))
        .unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetValidation(ValidationState::Invalid("Too short".into())),
        )
        .unwrap();
    let state = field.visual_state(&tree, id);
    assert!(state.focused() && state.focus_visible() && state.invalid());
    let typed = paint(&field, &tree);
    let foreground = tokens.color(ColorRole::Foreground);
    assert!(typed.commands().iter().any(|command| matches!(
        command,
        DisplayCommand::DrawText { text, .. } if text == "Ana"
    )));
    assert!(
        typed.commands().iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color } if *color == foreground && rect.size.width == 1.0
        )),
        "the caret shows while focused"
    );
    let ring = tokens.ring_color(tokens.color(ColorRole::Ring));
    for color in [tokens.color(ColorRole::Destructive), ring] {
        assert!(typed.commands().iter().any(|command| matches!(
            command,
            DisplayCommand::StrokeRoundedRect { color: stroke, .. } if *stroke == color
        )));
    }
    assert!(typed.is_balanced());
}

#[test]
fn setting_the_same_semantic_value_is_idempotent() {
    let (mut tree, id, mut field) = setup();
    field
        .handle(&mut tree, id, TextFieldInput::SetValue("same".into()))
        .unwrap();
    tree.take_dirty(id).unwrap();
    tree.take_dirty(tree.root()).unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::SetValue("same".into()))
            .unwrap(),
        TextFieldChange::None
    );
    assert_eq!(tree.take_dirty(tree.root()).unwrap(), Dirty::NONE);
    tree.set_focus(Some(id)).unwrap();
    assert_eq!(
        field.handle(&mut tree, id, TextFieldInput::Undo).unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "");
}

#[test]
fn ime_marked_text_is_provisional_and_commit_is_one_undoable_edit() {
    let (mut tree, id, _) = setup();
    let mut field = TextField::new("Greeting", "Xin ");
    tree.set_focus(Some(id)).unwrap();

    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetMarkedText {
                    text: "cha".into(),
                    selected_utf16: 3..3,
                    replacement_utf16: None,
                }
            )
            .unwrap(),
        TextFieldChange::Composition
    );
    assert_eq!(field.value(), "Xin ");
    assert_eq!(field.composition().unwrap().text, "cha");

    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetMarkedText {
                text: "chào".into(),
                selected_utf16: 4..4,
                replacement_utf16: None,
            },
        )
        .unwrap();
    assert_eq!(field.value(), "Xin ");
    assert_eq!(field.composition().unwrap().text, "chào");

    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::CommitMarkedText {
                    text: "chào".into(),
                    replacement_utf16: None,
                }
            )
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "Xin chào");
    assert!(field.composition().is_none());
    field.handle(&mut tree, id, TextFieldInput::Undo).unwrap();
    assert_eq!(field.value(), "Xin ");
}

#[test]
fn ime_cancel_discards_marked_text_without_an_edit() {
    let (mut tree, id, _) = setup();
    let mut field = TextField::new("Name", "A");
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetMarkedText {
                text: "候補".into(),
                selected_utf16: 0..2,
                replacement_utf16: None,
            },
        )
        .unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::CancelMarkedText)
            .unwrap(),
        TextFieldChange::Composition
    );
    assert_eq!(field.value(), "A");
    assert!(field.composition().is_none());
}

#[test]
fn ime_utf16_replacement_range_replaces_whole_emoji_cluster() {
    let (mut tree, id, _) = setup();
    let mut field = TextField::new("Value", "A😀B");
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetMarkedText {
                text: "候補".into(),
                selected_utf16: 2..2,
                replacement_utf16: Some(1..3),
            },
        )
        .unwrap();
    assert_eq!(field.display_value(), "A候補B");
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::CommitMarkedText {
                text: "仮".into(),
                replacement_utf16: Some(1..3),
            },
        )
        .unwrap();
    assert_eq!(field.value(), "A仮B");
    field.handle(&mut tree, id, TextFieldInput::Undo).unwrap();
    assert_eq!(field.value(), "A😀B");
}

#[test]
fn ime_unmark_finalizes_the_current_marked_text() {
    let (mut tree, id, _) = setup();
    let mut field = TextField::new("Name", "");
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetMarkedText {
                text: "中文".into(),
                selected_utf16: 2..2,
                replacement_utf16: None,
            },
        )
        .unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::UnmarkMarkedText)
            .unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "中文");
    assert!(field.composition().is_none());
}

#[test]
fn password_field_masks_rendering_and_semantics_and_blocks_copy_cut() {
    let (mut tree, id, _) = setup();
    let mut field = TextField::password("Password", "a👩‍💻b");
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::SelectAll)
        .unwrap();

    assert_eq!(field.value(), "a👩‍💻b");
    assert_eq!(field.display_value(), "•••");
    assert_eq!(field.selected_text(), "");
    let semantics = field.semantics(&tree, id).shared();
    assert_eq!(semantics.role, SemanticRole::PasswordField);
    assert_eq!(semantics.value.as_deref(), Some("•••"));

    assert_eq!(
        field.handle(&mut tree, id, TextFieldInput::Cut).unwrap(),
        TextFieldChange::None
    );
    assert_eq!(field.value(), "a👩‍💻b");
}

#[test]
fn layout_hit_test_can_place_or_extend_the_caret() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::SetValue("abcd".into()))
        .unwrap();
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetCaret {
                    caret: 1,
                    extend: false
                }
            )
            .unwrap(),
        TextFieldChange::Selection
    );
    assert_eq!(field.selection(), 1..1);
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetCaret {
                caret: 3,
                extend: true,
            },
        )
        .unwrap();
    assert_eq!(field.selection(), 1..3);
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetCaret {
                    caret: 9,
                    extend: false
                }
            )
            .unwrap(),
        TextFieldChange::None
    );
    assert_eq!(field.selection(), 1..3);
}

#[test]
fn validation_state_is_separate_and_only_valid_value_commits() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetValidation(ValidationState::Intermediate)
            )
            .unwrap(),
        TextFieldChange::ValidationChanged
    );
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::Key {
                    event: KeyEvent::Down {
                        key: Key::Enter,
                        repeat: false
                    },
                    modifiers: ShortcutModifiers::default()
                }
            )
            .unwrap(),
        TextFieldChange::CommitRejected
    );
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetValidation(ValidationState::Invalid("Name is required".into()))
            )
            .unwrap(),
        TextFieldChange::ValidationChanged
    );
    let semantics = field.semantics(&tree, id);
    assert_eq!(semantics.validation, ValidationKind::Invalid);
    assert_eq!(semantics.announcement.as_deref(), Some("Name is required"));
    assert!(field.visual_state(&tree, id).invalid());
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::SetValidation(ValidationState::Valid)
            )
            .unwrap(),
        TextFieldChange::ValidationChanged
    );
    assert_eq!(
        field
            .handle(
                &mut tree,
                id,
                TextFieldInput::Key {
                    event: KeyEvent::Down {
                        key: Key::Enter,
                        repeat: false
                    },
                    modifiers: ShortcutModifiers::default()
                }
            )
            .unwrap(),
        TextFieldChange::Committed
    );
}

#[test]
fn select_all_and_cut_expose_clipboard_command_seams() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetValue("Xin chào 👩‍💻".into()),
        )
        .unwrap();
    assert_eq!(
        field
            .handle(&mut tree, id, TextFieldInput::SelectAll)
            .unwrap(),
        TextFieldChange::Selection
    );
    assert_eq!(field.selected_text(), "Xin chào 👩‍💻");
    assert_eq!(
        field.handle(&mut tree, id, TextFieldInput::Cut).unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "");
    assert_eq!(
        field.handle(&mut tree, id, TextFieldInput::Undo).unwrap(),
        TextFieldChange::Edited
    );
    assert_eq!(field.value(), "Xin chào 👩‍💻");
}

fn edit_key(
    tree: &mut Tree,
    id: choscorui_core::NodeId,
    field: &mut TextField,
    key: Key,
    modifiers: ShortcutModifiers,
) {
    let event = KeyEvent::Down { key, repeat: false };
    field
        .handle(tree, id, TextFieldInput::Key { event, modifiers })
        .unwrap();
}

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: false,
    command: true,
};
const OPTION: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: true,
    command: false,
};

fn shifted(modifiers: ShortcutModifiers) -> ShortcutModifiers {
    ShortcutModifiers {
        shift: true,
        ..modifiers
    }
}

#[test]
fn command_arrows_go_to_the_line_ends_and_shift_extends() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::SetValue("one two".into()))
        .unwrap();
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, COMMAND);
    assert_eq!(field.selection(), 0..0);
    edit_key(&mut tree, id, &mut field, Key::ArrowRight, COMMAND);
    assert_eq!(field.selection(), 7..7);
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, shifted(COMMAND));
    assert_eq!(
        field.selection(),
        0..7,
        "Shift+Command+Left selects to the start"
    );
    edit_key(&mut tree, id, &mut field, Key::ArrowUp, COMMAND);
    assert_eq!(field.selection(), 0..0, "Command+Up goes to the start");
    edit_key(&mut tree, id, &mut field, Key::ArrowDown, shifted(COMMAND));
    assert_eq!(
        field.selection(),
        0..7,
        "Shift+Command+Down selects to the end"
    );
}

#[test]
fn option_arrows_move_by_word_and_shift_extends() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetValue("one two three".into()),
        )
        .unwrap();
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, OPTION);
    assert_eq!(field.selection(), 8..8);
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, shifted(OPTION));
    assert_eq!(field.selection(), 4..8);
    edit_key(&mut tree, id, &mut field, Key::ArrowRight, OPTION);
    assert_eq!(
        field.selection(),
        8..8,
        "a move collapses to the selection end"
    );
    edit_key(&mut tree, id, &mut field, Key::ArrowRight, shifted(OPTION));
    assert_eq!(field.selection(), 8..13);
}

#[test]
fn command_and_option_backspace_delete_to_the_line_start_and_by_word() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetValue("one two three".into()),
        )
        .unwrap();
    edit_key(&mut tree, id, &mut field, Key::Backspace, OPTION);
    assert_eq!(field.value(), "one two ");
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, COMMAND);
    edit_key(&mut tree, id, &mut field, Key::Delete, OPTION);
    assert_eq!(
        field.value(),
        " two ",
        "Option+Delete deletes the next word"
    );
    edit_key(&mut tree, id, &mut field, Key::ArrowRight, OPTION);
    edit_key(&mut tree, id, &mut field, Key::Backspace, COMMAND);
    assert_eq!(field.value(), " ", "Command+Backspace deletes to the start");
    field.handle(&mut tree, id, TextFieldInput::Undo).unwrap();
    assert_eq!(field.value(), " two ", "each deletion is one undo step");
    edit_key(&mut tree, id, &mut field, Key::ArrowLeft, COMMAND);
    edit_key(&mut tree, id, &mut field, Key::Delete, COMMAND);
    assert_eq!(field.value(), "", "Command+Delete deletes to the end");
}

#[test]
fn keys_wait_while_an_input_method_composes() {
    let (mut tree, id, mut field) = setup();
    tree.set_focus(Some(id)).unwrap();
    field
        .handle(&mut tree, id, TextFieldInput::SetValue("ab".into()))
        .unwrap();
    field
        .handle(
            &mut tree,
            id,
            TextFieldInput::SetMarkedText {
                text: "か".into(),
                selected_utf16: 1..1,
                replacement_utf16: None,
            },
        )
        .unwrap();
    edit_key(
        &mut tree,
        id,
        &mut field,
        Key::Backspace,
        ShortcutModifiers::default(),
    );
    assert_eq!(field.value(), "ab", "the input method owns Backspace");
    assert_eq!(field.display_value(), "abか");
}

#[test]
fn an_input_method_never_gets_the_text_of_a_password_field() {
    let password = TextField::password("Password", "hunter2").text_input();
    let password = password.expect("the field takes text");
    assert!(password.secure);
    assert_eq!(password.text, "");
    let name = TextField::new("Name", "Ada").text_input();
    let name = name.expect("the field takes text");
    assert!(!name.secure);
    assert_eq!(name.text, "Ada");
}
