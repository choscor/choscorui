use crate::harness::{Folder, open};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::Key;

#[test]
fn the_todos_example_adds_and_completes_todos() {
    let source = include_str!("../../examples/todos.luau");
    let mut app = open(Folder::with(&[("main.luau", source)])).expect("the example opens");
    app.type_into("New todo", "Ship it");
    app.key(Key::Enter, ShortcutModifiers::default());
    assert_eq!(app.texts(), ["2 todos"]);
    app.type_into("New todo", "Again");
    app.press("Add");
    app.press("Ship it");
    assert_eq!(app.texts(), ["3 todos"]);
    let done = app.node("Ship it");
    let state = app.host().semantic(done).expect("a semantic node").state;
    assert_eq!(state.checked, Some(true));
    app.assert_clean();
}
