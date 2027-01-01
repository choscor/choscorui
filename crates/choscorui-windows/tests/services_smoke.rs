#![cfg(windows)]

use choscorui_core::{
    Awake, DesktopEvent, FileDialogKind, FileDialogRequest, ServiceBackend, ServiceError,
    WindowOptions,
};
use choscorui_windows::services::{NativeServices, ServiceOptions, capabilities};
use choscorui_windows::{Application, Window};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const SCHEME: &str = "x-choscorui-test";

const COMMAND: u32 = 0x111;

#[link(name = "user32")]
#[allow(
    unsafe_code,
    reason = "the test presses the buttons of a system dialog"
)]
unsafe extern "system" {
    safe fn FindWindowW(class: Option<&u16>, title: Option<&u16>) -> usize;
    safe fn PostMessageW(window: usize, message: u32, wparam: usize, lparam: isize) -> i32;
}

#[derive(Clone, Copy)]
enum Answer {
    Accept = 1,
    Cancel = 2,
}

fn answer_dialog(title: &str, answer: Answer) -> std::thread::JoinHandle<()> {
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(20);
        let mut window = 0;
        while window == 0 {
            assert!(Instant::now() < end, "the dialog did not open");
            std::thread::sleep(Duration::from_millis(50));
            window = FindWindowW(None, title.first());
        }
        while FindWindowW(None, title.first()) == window {
            assert!(Instant::now() < end, "the dialog did not close");
            PostMessageW(window, COMMAND, answer as usize, 0);
            std::thread::sleep(Duration::from_millis(250));
        }
    })
}

fn enabled() -> bool {
    std::env::var("CHOSCORUI_RUN_WINDOWS_SMOKE").is_ok_and(|value| value == "1")
}

fn services(application: &Application) -> NativeServices {
    NativeServices::new(ServiceOptions {
        app_id: "com.choscor.services-smoke".into(),
        capabilities: capabilities(choscorui_windows::capabilities()),
        clipboard: application.clipboard(),
        screens: Box::new(application.screen_source()),
        alerts: Box::new(|_| Ok(0)),
    })
}

fn open_window(application: &Application) -> Window {
    let window = application
        .create_window(WindowOptions::new("Services", 320.0, 200.0))
        .unwrap();
    window.show();
    for _ in 0..20 {
        application
            .dispatch_next_event(Duration::from_millis(10))
            .unwrap();
    }
    window
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("choscorui-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::canonicalize(&folder)
        .map(|path| PathBuf::from(path.to_str().unwrap().trim_start_matches(r"\\?\")))
        .unwrap()
}

#[test]
fn a_file_dialog_returns_the_chosen_path_or_nothing() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let _window = open_window(&application);
    let services = services(&application);
    let folder = folder("dialogs");
    std::fs::write(folder.join("có sẵn.txt"), "x").unwrap();
    let ask = |kind, title: &str, name: Option<&str>, answer| {
        let helper = answer_dialog(title, answer);
        let mut request = FileDialogRequest::new(kind).folder(&folder);
        request.title = Some(title.into());
        request.suggested_name = name.map(Into::into);
        request.allowed_types = vec!["txt".into()];
        let chosen = services.choose_files(&request);
        helper.join().unwrap();
        chosen.unwrap()
    };
    let current = std::env::current_dir().unwrap();
    assert_eq!(
        ask(
            FileDialogKind::Save,
            "Choscor save",
            Some("mới"),
            Answer::Accept
        ),
        [folder.join("mới.txt")]
    );
    for (kind, title) in [
        (FileDialogKind::Open, "Choscor open"),
        (FileDialogKind::OpenMany, "Choscor open many"),
    ] {
        assert_eq!(
            ask(kind, title, Some("có sẵn.txt"), Answer::Accept),
            [folder.join("có sẵn.txt")]
        );
    }
    assert!(
        ask(
            FileDialogKind::Directory,
            "Choscor cancel",
            None,
            Answer::Cancel
        )
        .is_empty()
    );
    assert_eq!(std::env::current_dir().unwrap(), current);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_in_the_trash_leaves_its_folder() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let services = services(&application);
    let folder = folder("trash");
    let file = folder.join("bỏ.txt");
    std::fs::write(&file, "x").unwrap();
    services.trash(&file).unwrap();
    assert!(!file.exists());
    assert!(services.trash(&file).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_app_claims_the_links_of_its_own_scheme() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let services = services(&application);
    let link = format!("{SCHEME}:open");
    assert_eq!(services.claims_links(SCHEME), Ok(false));
    assert_eq!(services.url_handler(&link), Ok(None));
    assert_eq!(services.open_url(&link), Err(ServiceError::NoHandler));
    services.claim_links(SCHEME).unwrap();
    let claimed = services.claims_links(SCHEME);
    let handler = services.url_handler(&link);
    let removed = Command::new("reg")
        .args([
            "delete",
            &format!("HKCU\\Software\\Classes\\{SCHEME}"),
            "/f",
        ])
        .status()
        .unwrap();
    assert!(removed.success());
    assert_eq!(claimed, Ok(true));
    assert!(handler.unwrap().is_some());
    for scheme in ["https", "not a scheme"] {
        assert!(services.claim_links(scheme).is_err(), "{scheme}");
    }
    assert_eq!(
        services.open_url("not a url"),
        Err(ServiceError::InvalidUrl)
    );
    assert_eq!(
        services.open_path(&folder("links").join("missing")),
        Err(ServiceError::NoHandler)
    );
}

#[test]
fn power_requests_and_activation_reach_the_system_and_the_app() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let services = services(&application);
    let power = services.power().unwrap();
    assert!(
        power
            .charge
            .is_none_or(|charge| (0.0..=1.0).contains(&charge))
    );
    services.idle_time().unwrap();
    for awake in [Awake::System, Awake::Display] {
        drop(services.keep_awake(awake, "Xuất phim").unwrap());
    }
    services.open_launch_arguments([OsString::from("https://example.com/x")]);
    services.set_active(true);
    services.set_active(true);
    services.set_active(false);
    assert_eq!(
        services.take_events(),
        [
            DesktopEvent::OpenUrls(vec!["https://example.com/x".into()]),
            DesktopEvent::Activated,
            DesktopEvent::Deactivated,
        ]
    );
    assert!(services.take_events().is_empty());
}
