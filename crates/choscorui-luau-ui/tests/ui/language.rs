use crate::harness::{Folder, PRELUDE, open, open_in, run};
use choscorui::compose::view::{Env, Storage};
use choscorui::core::{LayoutDirection, SettingValue, SettingsSchema};

const SHOP: &str = r#"
local language, files = ui.state("default"), ui.state(1)
return App(function()
	return VStack({
		Text(ui.translated("greeting", { name = "Lan" })),
		Text(ui.translated("files", { count = files })),
		Text(function() return `{ui.formatNumber(1234.5)} {ui.formatNumber(2, 2)}` end),
		Text(function() return `{ui.formatDate("2026-10-12")} {ui.formatDate("2026-10-12", "long")}` end),
		Text(function() return ui.formatTime("15:30") end),
		Button(ui.translated("choscorui.cancel"), function() files.value = 2500 end),
		Button("Vietnamese", function() language.value = "vi" end),
		Button("Arabic", function() language.value = "ar" end),
	})
end, {
	locale = language,
	translations = {
		default = {
			greeting = "Hello {name}",
			files = { one = "{count} file", other = "{count} files" },
		},
		vi = {
			greeting = "Chào {name}",
			files = { other = "{count} tệp" },
			["choscorui.cancel"] = "Thôi",
		},
	},
})"#;

#[test]
fn a_change_of_language_changes_texts_numbers_dates_and_the_direction() {
    let mut app = run(SHOP);
    assert_eq!(
        app.texts(),
        [
            "Hello Lan",
            "1 file",
            "1,234.5 2.00",
            "2026-10-12 2026-10-12",
            "15:30"
        ]
    );
    app.press("Cancel");
    assert_eq!(app.texts()[1], "2,500 files");
    app.press("Vietnamese");
    assert_eq!(
        app.texts(),
        [
            "Chào Lan",
            "2.500 tệp",
            "1.234,5 2,00",
            "12/10/2026 12 tháng 10, 2026",
            "15:30"
        ]
    );
    app.node("Thôi");
    app.press("Arabic");
    assert_eq!(app.host().env().direction(), LayoutDirection::Rtl);
    assert_eq!(app.texts()[0], "Hello Lan", "the default fills the gaps");
}

#[test]
fn wrong_translations_say_what_is_missing() {
    let app = run(r#"
return App(function()
	return VStack({
		Text(ui.translated("nothing")),
		Text(ui.translated("hello")),
	})
end, {
	translations = {
		default = { hello = "Hi {name}", bye = "Bye" },
		vi = { hello = "Chào {nme}" },
	},
})"#);
    let warnings = app.warnings().join("\n");
    for part in [
        "vi has no \"bye\"",
        "\"hello\" has other names in braces",
        "no translation has the key \"nothing\"",
        "the text \"hello\" needs a value for \"name\"",
    ] {
        assert!(warnings.contains(part), "{part}: {warnings}");
    }
    let source = format!(
        "{PRELUDE}return App(print, {{ translations = {{ vi = {{ files = {{ one = \"a\" }} }} }} }})"
    );
    let failed = open(Folder::with(&[("main.luau", &source)])).err();
    let message = failed.expect("the app does not open").to_string();
    assert!(message.contains("vi: files: the plural forms need \"other\""));
}

const PREFERENCES: &str = r#"
local size = ui.stored("size", 12)
local recent = ui.stored("recent", { names = { "a" } })
return App(function()
	local dark = ui.stored("dark", false)
	return VStack({
		Text(function() return `{size.value} {#recent.value.names} {dark.value}` end),
		Button("Change", function()
			size.value += 1
			dark.value = not dark.value
			recent:update(function(draft) draft.names = { "a", "b" } end)
		end),
		Button("Break", function() size.value = "big" end),
	})
end)"#;

#[test]
fn stored_states_come_back_when_the_app_opens_again() {
    let folder = Folder::with(&[]);
    let path = folder.0.join("settings");
    let start = |storage: &Storage| {
        let source = format!("{PRELUDE}{PREFERENCES}");
        let mut env = Env::default();
        env.set_storage(storage.clone());
        open_in(Folder::with(&[("main.luau", &source)]), |app| app, env).expect("the app opens")
    };
    let storage = Storage::open(SettingsSchema::new(1), path.clone());
    let mut app = start(&storage);
    assert_eq!(app.texts(), ["12 1 false"]);
    app.press("Change");
    assert_eq!(app.texts(), ["13 2 true"]);
    app.assert_clean();
    app.press("Break");
    assert!(app.errors()[0].contains("holds a number, got a string"));
    assert_eq!(storage.save(), Ok(true));
    drop(app);

    let storage = Storage::open(SettingsSchema::new(1), path);
    assert_eq!(start(&storage).texts(), ["13 2 true"]);
    let text = SettingValue::Text("wide".to_owned());
    storage.set("app.size", text).expect("the key is valid");
    let mut app = start(&storage);
    assert_eq!(app.texts(), ["12 2 true"]);
    assert!(app.warnings()[0].contains("the stored value is a string"));
}
