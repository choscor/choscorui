#![cfg(target_os = "macos")]

use choscorui_core::{Awake, DesignTokens, Point, Rect, Size, ThemeResolver, Tree};
use choscorui_macos::{
    idle_time, keep_awake, move_to_trash, power_state, system_accent,
    system_accessibility_preferences, system_prefers_dark,
};
use std::process::Command;
use std::time::Duration;

#[test]
fn system_preferences_feed_the_theme_resolver() {
    let preferences = system_accessibility_preferences().unwrap();
    assert_eq!(preferences.text_scale, 1.0);
    let dark = system_prefers_dark().unwrap();
    let mut tree = Tree::new(Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)));
    let mut themes = ThemeResolver::new(if dark {
        DesignTokens::dark()
    } else {
        DesignTokens::light()
    });
    themes
        .set_accessibility_preferences(&mut tree, preferences)
        .unwrap();
    let tokens = themes.resolve(&tree, tree.root()).unwrap();
    assert_eq!(tokens.motion.reduced, preferences.reduced_motion);
}

#[test]
fn the_battery_reading_agrees_with_the_system_tool() {
    let power = power_state().unwrap();
    let output = Command::new("/usr/bin/pmset").args(["-g", "batt"]).output();
    let text = String::from_utf8(output.unwrap().stdout).unwrap();
    assert_eq!(power.on_battery, text.contains("'Battery Power'"), "{text}");
    assert_eq!(power.charge.is_some(), text.contains("InternalBattery"));
    assert!(
        power
            .charge
            .is_none_or(|charge| (0.0..=1.0).contains(&charge))
    );
}

#[test]
fn the_system_lists_the_app_while_it_keeps_the_computer_awake() {
    let reason = format!("choscorui test {}", std::process::id());
    let listed = || {
        let output = Command::new("/usr/bin/pmset")
            .args(["-g", "assertions"])
            .output();
        String::from_utf8_lossy(&output.unwrap().stdout).contains(&reason)
    };
    let awake = keep_awake(Awake::Display, &reason).unwrap();
    assert!(listed());
    drop(awake);
    assert!(!listed());
}

#[test]
fn a_file_in_the_trash_leaves_its_folder() {
    let path = std::env::temp_dir().join(format!("choscorui trash {}.txt", std::process::id()));
    std::fs::write(&path, "test").unwrap();
    move_to_trash(&path).unwrap();
    assert!(!path.exists());
    assert!(move_to_trash(&path).is_err());
}

#[test]
fn the_accent_color_and_idle_time_are_readable() {
    assert!(system_accent().is_some_and(|accent| accent.alpha == 255));
    assert!(idle_time() < Duration::from_secs(60 * 60 * 24 * 365));
}
