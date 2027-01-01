use crate::harness::{App, Folder};
use crate::server::{Server, respond};
use choscorui_luau::{Feature, Kind, Permissions, Runtime};
use minisign::{KeyAlgorithm, KeyPair};
use std::path::Path;
use std::process::Command;

const LIBRARIES: &str = r#"
local instance = require("@choscorui/instance")
local log = require("@choscorui/log")
local shortcuts = require("@choscorui/shortcuts")
local startup = require("@choscorui/startup")
local task = require("@choscorui/task")
local updater = require("@choscorui/updater")
"#;

const HOME: &str = "CHOSCORUI_TEST_HOME";

fn app(permissions: Permissions) -> App {
    App::build(
        Runtime::builder()
            .identifier("com.choscorui.test")
            .permissions(permissions),
    )
}

fn body(text: &str) -> String {
    format!("{LIBRARIES}{text}")
}

fn at_home(test: &str, work: impl FnOnce(&Path)) {
    if let Some(home) = std::env::var_os(HOME) {
        return work(Path::new(&home));
    }
    let home = Folder::with(&[("App.AppImage", "version 1"), ("Library/app", "")]);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture", &format!("desktop::{test}")])
        .env(HOME, home.path())
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("APPIMAGE", home.path().join("App.AppImage"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn desktop_features_need_their_own_permission() {
    let app = app(Permissions::none());
    for call in [
        "startup.enable()",
        "startup.isEnabled()",
        "shortcuts.register('Ctrl+K')",
    ] {
        let failure = app.run::<()>(&body(call)).unwrap_err();
        assert_eq!(failure.kind, Kind::Permission, "{call}");
    }
}

#[test]
fn a_second_instance_hands_over_its_arguments_and_gives_up() {
    at_home(
        "a_second_instance_hands_over_its_arguments_and_gives_up",
        |_| {
            let first = app(Permissions::none());
            let second = app(Permissions::none());
            first
                .run::<()>(&body("assert(instance.claim() ~= nil)"))
                .unwrap();
            let refused: bool = second
                .run(&body(
                    "return instance.claim({ 'open', 'a b.txt' }) == nil and instance.claim({}) == nil",
                ))
                .unwrap();
            assert!(refused);
            let received: Vec<String> = first.run(&body("return instance.claim():next()")).unwrap();
            assert_eq!(received, ["open", "a b.txt"]);
            drop(first);
            second
                .run::<()>(&body("assert(instance.claim() ~= nil)"))
                .unwrap();
        },
    );
}

#[test]
fn the_login_item_is_added_once_and_removed() {
    at_home("the_login_item_is_added_once_and_removed", |_| {
        let states: Vec<bool> = app(Permissions::none().allow(Feature::Startup))
            .run(&body(
                r#"
                local states = { startup.isEnabled() }
                startup.enable({ "--hidden" })
                startup.enable()
                table.insert(states, startup.isEnabled())
                startup.disable()
                startup.disable()
                table.insert(states, startup.isEnabled())
                return states
                "#,
            ))
            .unwrap();
        assert_eq!(states, [false, true, false]);
    });
}

const WRONG_HASH: &str = "00";

fn serve(keys: &KeyPair, version: &str, hash: &str) -> Server {
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let (secret, version, hash) = (keys.sk.clone(), version.to_owned(), hash.to_owned());
    Server::start(move |request, stream| {
        let host = request.header("host").unwrap_or_default();
        let manifest = serde_json::json!({
            "version": version,
            "notes": "Faster",
            "platforms": {
                &platform: { "url": format!("http://{host}/app.AppImage"), "sha256": hash },
            },
        })
        .to_string();
        let file = match request.line.split(' ').nth(1).unwrap_or_default() {
            "/latest.json" => manifest.into_bytes(),
            "/latest.json.minisig" => {
                minisign::sign(None, &secret, manifest.as_bytes(), None, None)
                    .unwrap()
                    .into_string()
                    .into_bytes()
            }
            _ => b"version 2".to_vec(),
        };
        respond(stream, "200 OK", &[], &file);
    })
}

fn update(server: &Server, key: &str, text: &str) -> Result<String, Kind> {
    let allowed = Permissions::none()
        .allow_host("127.0.0.1")
        .allow(Feature::Updates);
    app(allowed)
        .run(&body(&format!(
            r#"
            local update = updater.check({{
                url = "http://127.0.0.1:{}/latest.json",
                publicKey = "{key}",
                currentVersion = "1.9.0",
            }})
            {text}"#,
            server.port
        )))
        .map_err(|failure| failure.kind)
}

#[test]
fn an_update_is_offered_only_if_it_is_newer_and_signed() {
    let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let key = keys.pk.to_base64();
    let describe = "return if update then update.version .. ' ' .. update.notes else 'none'";
    let newer = serve(&keys, "1.10.0", WRONG_HASH);
    assert_eq!(update(&newer, &key, describe).unwrap(), "1.10.0 Faster");
    for version in ["1.9.0", "1.8.9", "1.9.0-beta.1"] {
        let server = serve(&keys, version, WRONG_HASH);
        assert_eq!(
            update(&server, &key, describe).unwrap(),
            "none",
            "{version}"
        );
    }
    let forged = serve(&other, "9.0.0", WRONG_HASH);
    assert_eq!(update(&forged, &key, describe), Err(Kind::Permission));
}

#[cfg(target_os = "linux")]
#[test]
fn an_update_replaces_the_app_only_if_its_hash_matches() {
    at_home(
        "an_update_replaces_the_app_only_if_its_hash_matches",
        |home| {
            use std::fs;
            use std::os::unix::fs::PermissionsExt;
            let image = home.join("App.AppImage");
            let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
            let key = keys.pk.to_base64();
            let install = "update:install() return 'installed'";
            let wrong = serve(&keys, "2.0.0", WRONG_HASH);
            assert_eq!(update(&wrong, &key, install), Err(Kind::Permission));
            assert_eq!(fs::read(&image).unwrap(), b"version 1");
            let hash: String = App::new()
                .run("return require('@choscorui/crypto').hash('sha256', 'version 2')")
                .unwrap();
            let right = serve(&keys, "2.0.0", &hash);
            assert_eq!(update(&right, &key, install).unwrap(), "installed");
            assert_eq!(fs::read(&image).unwrap(), b"version 2");
            let mode = fs::metadata(&image).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        },
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_global_shortcut_reports_presses_on_x11_and_is_refused_elsewhere() {
    use std::cell::Cell;
    use std::rc::Rc;

    let ready = Rc::new(Cell::new(false));
    let seen = ready.clone();
    let app = App::build(
        Runtime::builder()
            .permissions(Permissions::none().allow(Feature::Shortcuts))
            .on_log(move |_| seen.set(true)),
    );
    let invalid = app
        .run::<()>(&body("shortcuts.register('Ctrl+Nothing')"))
        .unwrap_err();
    assert_eq!(invalid.kind, Kind::Invalid);
    let set = |name| std::env::var_os(name).is_some();
    if set("WAYLAND_DISPLAY") || !set("DISPLAY") {
        let failure = app
            .run::<()>(&body("shortcuts.register('Ctrl+Shift+F9')"))
            .unwrap_err();
        assert_eq!(failure.kind, Kind::Unsupported);
        return;
    }
    let task = app.start(&body(
        r#"
        local shortcut = shortcuts.register("Ctrl+Shift+F9")
        local ok, failure = pcall(shortcuts.register, "Shift+Ctrl+F9")
        assert(not ok and failure.kind == "alreadyExists")
        log.info("ready")
        local pressed = shortcut:next()
        local waiting = task.spawn(function()
            return shortcut:next()
        end)
        shortcut:remove()
        return { pressed, waiting:await() }
        "#,
    ));
    while !ready.get() {
        app.wait();
    }
    press(&[0xffe3, 0xffe1, 0xffc6]);
    assert_eq!(app.finish::<Vec<bool>>(&task).unwrap(), [true, false]);
}

#[cfg(target_os = "linux")]
fn press(symbols: &[u32]) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::protocol::xtest::ConnectionExt as _;
    let (display, _) = x11rb::connect(None).unwrap();
    let (low, high) = (display.setup().min_keycode, display.setup().max_keycode);
    let map = display
        .get_keyboard_mapping(low, high - low + 1)
        .unwrap()
        .reply()
        .unwrap();
    let codes: Vec<u8> = symbols
        .iter()
        .map(|symbol| {
            let row = map
                .keysyms
                .chunks(usize::from(map.keysyms_per_keycode))
                .position(|row| row.contains(symbol))
                .unwrap();
            low + u8::try_from(row).unwrap()
        })
        .collect();
    let presses = codes.iter().map(|code| (KEY_PRESS_EVENT, *code));
    let releases = codes.iter().rev().map(|code| (KEY_RELEASE_EVENT, *code));
    for (kind, code) in presses.chain(releases) {
        display
            .xtest_fake_input(kind, code, 0, x11rb::NONE, 0, 0, 0)
            .unwrap()
            .check()
            .unwrap();
    }
}
