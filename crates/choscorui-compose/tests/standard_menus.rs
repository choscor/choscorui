use choscorui_compose::view::{
    AppAction, AppActions, Binding, CommandMenu, Env, Input, MenuChoice, Text, View, ViewExt,
    ViewHost,
};
use choscorui_compose::{LoweredMenus, Runtime};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BaseColor, Catalog, ColorScheme, DesignTokens, KeyConvention, Locale, MenuEntry, MenuRole,
    SemanticAction, Size,
};
use std::cell::Cell;
use std::rc::Rc;

fn host(runtime: &Runtime, env: Env, view: impl View) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(400.0, 300.0),
        DesignTokens::new(BaseColor::default(), ColorScheme::Light),
        env,
        runtime.clone(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    host
}

#[test]
fn standard_menus_name_the_app_and_follow_the_language() {
    let mut env = Env::new(Rc::new(Catalog::new()), Locale::parse("vi").unwrap());
    env.set_app(AppActions::new("Notes"));
    let lowered = LoweredMenus::lower(&CommandMenu::standard(), &env).unwrap();
    let menus = lowered.model().menus();
    let titles: Vec<_> = menus.iter().map(|menu| menu.title.as_str()).collect();
    assert_eq!(titles, ["Notes", "Sửa", "Cửa sổ"]);
    assert_eq!(
        menus[0].entries.last(),
        Some(&MenuEntry::role(MenuRole::Quit, "Thoát Notes"))
    );
    let mut roles: Vec<_> = menus
        .iter()
        .flat_map(|menu| &menu.entries)
        .filter_map(|entry| match entry {
            MenuEntry::Role { role, .. } => Some(*role),
            _ => None,
        })
        .collect();
    assert_eq!(roles.len(), MenuRole::ALL.len());
    roles.retain(|role| !MenuRole::ALL.contains(role));
    assert!(roles.is_empty());
}

#[test]
fn an_edit_item_serves_the_focused_field_before_the_app_shortcut() {
    for convention in [KeyConvention::Mac, KeyConvention::Pc] {
        edit_items_serve_the_focused_field(convention);
    }
}

fn edit_items_serve_the_focused_field(convention: KeyConvention) {
    let runtime = Runtime::new();
    let text = runtime.property("note".to_owned());
    let undone = Rc::new(Cell::new(0));
    let (count, field) = (undone.clone(), text.clone());
    let command = ShortcutModifiers {
        command: true,
        ..ShortcutModifiers::default()
    };
    let value = Binding::new(
        {
            let text = text.clone();
            move || text.get()
        },
        move |value| field.set(value),
    );
    let view = Input::new("note", value).keyboard_shortcut(
        choscorui_core::Key::Character('z'),
        command,
        move || count.set(count.get() + 1),
    );
    let mut host = host(&runtime, Env::default(), view);
    host.set_key_convention(convention);

    assert!(host.choose_role(MenuRole::Undo));
    assert_eq!(undone.get(), 1, "no field has focus");

    let node = host.find("note").unwrap();
    assert!(host.perform(node, SemanticAction::Focus, None));
    assert!(host.choose_role(MenuRole::SelectAll));
    host.text("list");
    assert_eq!(text.get(), "list");
    assert!(host.choose_role(MenuRole::Undo));
    assert_eq!((text.get().as_str(), undone.get()), ("note", 1));
    assert!(!host.choose_role(MenuRole::Hide));
}

#[test]
fn a_standard_item_in_a_dropdown_asks_the_app() {
    let runtime = Runtime::new();
    let app = AppActions::new("Notes");
    let mut env = Env::default();
    env.set_app(app.clone());
    let open = runtime.property(true);
    let view = Text::new("File").dropdown_menu(
        Binding::new(
            {
                let open = open.clone();
                move || open.get()
            },
            move |shown| open.set(shown),
        ),
        vec![MenuChoice::role(MenuRole::Quit)],
    );
    let mut host = host(&runtime, env, view);
    let item = host.find("Quit Notes").unwrap();
    assert!(host.perform(item, SemanticAction::Activate, None));
    assert_eq!(app.take(), [AppAction::Perform(MenuRole::Quit)]);
    assert!(app.take().is_empty());
}
