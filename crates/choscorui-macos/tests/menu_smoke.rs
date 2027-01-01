use choscorui_macos::{
    AppEvent, Application, MenuBarModel, MenuCommandId, MenuEntry, MenuItemState, MenuRole,
    MenuShortcut, MenuShortcutModifiers, MenuSpec,
};
use std::time::{Duration, Instant};

fn main() {
    if std::env::var_os("CHOSCORUI_RUN_MACOS_SMOKE").is_none() {
        return;
    }

    let app = Application::new().expect("AppKit must initialize");
    let command = MenuCommandId(41);
    let model = MenuBarModel::new(vec![MenuSpec::new(
        "File",
        vec![MenuEntry::command(
            command,
            MenuItemState {
                title: "Open…".into(),
                enabled: true,
                checked: false,
                shortcut: Some(MenuShortcut {
                    key: "o".into(),
                    modifiers: MenuShortcutModifiers {
                        command: true,
                        ..MenuShortcutModifiers::default()
                    },
                }),
            },
        )],
    )])
    .unwrap();
    let mut menu = app
        .install_main_menu(model)
        .expect("main menu must install");

    assert!(
        menu.perform_action(command)
            .expect("native target/action must run")
    );
    assert_eq!(menu.take_activations(), vec![command]);
    assert!(menu.take_activations().is_empty());

    menu.set_state(
        command,
        MenuItemState {
            title: "Open Recent".into(),
            enabled: false,
            checked: true,
            shortcut: None,
        },
    )
    .expect("native state update must succeed");
    let state = menu.model().state(command).unwrap();
    assert_eq!(state.title, "Open Recent");
    assert!(!state.enabled);
    assert!(state.checked);
    assert!(!menu.perform_action(command).unwrap());
    assert!(menu.take_activations().is_empty());
    assert_eq!(menu.callback_panic_count(), 0);
    drop(menu);

    let roles = MenuRole::ALL.map(|role| MenuEntry::role(role, format!("{role:?}")));
    let standard = MenuBarModel::new(vec![MenuSpec::new("Standard", roles.into())]).unwrap();
    let menu = app
        .install_main_menu(standard)
        .expect("the standard items must install");
    app.take_app_events();
    let pressed = menu.perform_key_equivalent(
        "q",
        MenuShortcutModifiers {
            command: true,
            ..MenuShortcutModifiers::default()
        },
    );
    assert_eq!(pressed, Ok(true));
    assert_eq!(app.take_app_events(), [AppEvent::QuitRequested]);
    quit_from_another_process(&app);
}

fn quit_from_another_process(app: &Application) {
    let script = format!(
        "ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({}).terminate",
        std::process::id()
    );
    let mut sender = std::process::Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", &script])
        .spawn()
        .expect("osascript must start");
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut events = Vec::new();
    while !events.contains(&AppEvent::QuitRequested) && Instant::now() < deadline {
        app.dispatch_next_event(Duration::from_millis(50));
        events.extend(app.take_app_events());
    }
    assert!(sender.wait().expect("osascript must finish").success());
    assert!(events.contains(&AppEvent::QuitRequested), "{events:?}");
}
