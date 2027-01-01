#![cfg(target_os = "linux")]

#[allow(dead_code, reason = "each test binary uses a part of the shared fakes")]
mod support;

use choscorui_core::{
    Awake, Color, ColorScheme, Condition, DesktopEvent, DisplayList, FileDialogKind,
    FileDialogRequest, Image, MenuCommandId, MenuEntry, MenuItemState, MenuSpec,
    NotificationAction, NotificationSound, Point, PrintJob, Rect, Service, ServiceBackend,
    ServiceError, Size, StatusItemSpec, Support, SystemNotification, TextShaper, TextStyle,
    user_settings_path,
};
use choscorui_linux::LinuxTextShaper;
use choscorui_linux::dbus::{Connection, Error, Message, Reply, Value};
use choscorui_linux::services::{
    FileDialogResponse, NativeServices, NotificationRoute, ServiceOptions,
};
use std::cell::Cell;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use support::bus::TestBus;
use support::fake::{Emit, FakeService, Object};
use support::notifications::FakeNotifications;
use support::portal::{FakePortal, PortalScript};
use support::watcher::FakeWatcher;
use support::{in_child, pump_until, run_child};

const APP_ID: &str = "org.choscorui.ServicesTest";

fn options(flatpak: bool) -> ServiceOptions {
    ServiceOptions {
        app_id: APP_ID.to_owned(),
        flatpak,
    }
}

fn services(bus: &TestBus, flatpak: bool) -> NativeServices {
    NativeServices::with_connection(Some(bus.connect()), options(flatpak))
}

fn desktop_call(
    services: &NativeServices,
    desktop: &Connection,
    destination: &str,
    path: &str,
    interface: &str,
    member: &str,
    args: &[Value],
) -> Result<Message, Error> {
    let message = Message::method_call(Some(destination), path, Some(interface), member)
        .unwrap()
        .with(args)
        .unwrap();
    let pending = desktop.call_async(message, Duration::from_secs(5)).unwrap();
    let connection = services.connection().unwrap();
    pump_until(&[connection, desktop], || desktop.take_reply(pending))
}

fn next_events(services: &NativeServices) -> Vec<DesktopEvent> {
    let connection = services.connection().unwrap();
    pump_until(&[connection], || {
        let events = services.take_events();
        (!events.is_empty()).then_some(events)
    })
}

fn settings() -> Vec<(String, String, Value)> {
    let appearance = "org.freedesktop.appearance";
    let gnome = "org.gnome.desktop.interface";
    vec![
        (appearance.into(), "color-scheme".into(), Value::from(1u32)),
        (appearance.into(), "contrast".into(), Value::from(0u32)),
        (
            gnome.into(),
            "text-scaling-factor".into(),
            Value::Double(1.25),
        ),
        (gnome.into(), "enable-animations".into(), Value::from(false)),
        (
            gnome.into(),
            "font-name".into(),
            Value::from("Cantarell 11"),
        ),
    ]
}

#[test]
fn without_a_bus_every_bus_service_is_unsupported() {
    let services = NativeServices::with_connection(None, options(false));
    let capabilities = services.capabilities();
    assert_eq!(capabilities.notifications, Support::Unsupported);
    assert_eq!(capabilities.status_items, Support::Unsupported);
    assert_eq!(capabilities.system_appearance, Support::Unsupported);
    assert_eq!(capabilities.native_dialogs, Support::Unsupported);
    assert_eq!(capabilities.clipboard, Support::Unsupported);
    assert_eq!(capabilities.open_urls, Support::Supported);
    let notification = SystemNotification::new("a", "Title", "Body");
    assert_eq!(
        services.post_notification(&notification),
        Err(ServiceError::Unsupported(Service::Notifications))
    );
    assert_eq!(
        services.set_status_items(&[StatusItemSpec::new("Item")]),
        Err(ServiceError::Unsupported(Service::StatusItem))
    );
    assert_eq!(
        services.choose_files(&FileDialogRequest::new(FileDialogKind::Open)),
        Err(ServiceError::Unsupported(Service::FileDialogs))
    );
    assert_eq!(services.is_primary_instance(), None);
    assert!(!services.system_prefers_dark());
    assert!(services.take_events().is_empty());
}

#[test]
fn focus_changes_and_launch_arguments_become_desktop_events() {
    let services = NativeServices::with_connection(None, options(false));
    services
        .open_launch_arguments(["--flag", "/tmp/a.txt", "https://example.com/"].map(Into::into));
    services.set_active(true);
    services.set_active(true);
    services.set_active(false);
    assert_eq!(
        services.take_events(),
        vec![
            DesktopEvent::OpenFiles(vec![PathBuf::from("/tmp/a.txt")]),
            DesktopEvent::OpenUrls(vec!["https://example.com/".to_owned()]),
            DesktopEvent::Activated,
            DesktopEvent::Deactivated,
        ]
    );
}

#[test]
fn an_empty_bus_offers_only_the_conditional_status_item() {
    let bus = TestBus::start();
    let services = services(&bus, false);
    let capabilities = services.capabilities();
    assert_eq!(capabilities.notifications, Support::Unsupported);
    assert_eq!(
        capabilities.status_items,
        Support::Conditional(Condition::StatusNotifierHost)
    );
    assert_eq!(capabilities.system_appearance, Support::Unsupported);
    assert_eq!(capabilities.native_dialogs, Support::Unsupported);
    assert_eq!(services.notification_route(), None);
    assert_eq!(services.is_primary_instance(), Some(true));
}

#[test]
fn server_notifications_replace_by_identifier_and_report_clicks() {
    let bus = TestBus::start();
    let server = FakeNotifications::start(bus.address());
    let services = services(&bus, false);
    assert_eq!(services.capabilities().notifications, Support::Supported);
    assert_eq!(
        services.notification_route(),
        Some(NotificationRoute::Server)
    );
    let first = SystemNotification::new("build", "Build", "Running");
    services.post_notification(&first).unwrap();
    let again = SystemNotification::new("build", "Build", "Done");
    services.post_notification(&again).unwrap();
    services
        .post_notification(&SystemNotification::new("other", "Other", ""))
        .unwrap();
    let notifies = server.service.calls_of("Notify");
    assert_eq!(notifies.len(), 3);
    assert_eq!(notifies[0].arg(0).as_str(), Some(APP_ID));
    assert_eq!(notifies[0].arg(1).as_u32(), Some(0));
    assert_eq!(notifies[0].arg(3).as_str(), Some("Build"));
    assert_eq!(notifies[1].arg(1).as_u32(), Some(1), "the same id replaces");
    assert_eq!(notifies[1].arg(4).as_str(), Some("Done"));
    assert_eq!(notifies[2].arg(1).as_u32(), Some(0));
    assert_eq!(
        notifies[0]
            .arg(6)
            .get("desktop-entry")
            .and_then(Value::as_str),
        Some(APP_ID)
    );
    server.invoke(1, "default");
    assert_eq!(
        next_events(&services),
        [DesktopEvent::NotificationActivated {
            identifier: "build".to_owned(),
            action: SystemNotification::OPENED.to_owned(),
            reply: None,
        }]
    );
}

#[test]
fn a_notification_body_is_plain_text_on_a_server_with_markup() {
    let bus = TestBus::start();
    let server = FakeNotifications::with_capabilities(bus.address(), &["body", "body-markup"]);
    let services = services(&bus, false);
    services
        .post_notification(&SystemNotification::new(
            "a",
            "1 < 2 & 3",
            "<b>1 < 2 & 3</b>",
        ))
        .unwrap();
    let notify = server.service.wait_for("Notify");
    assert_eq!(notify.arg(3).as_str(), Some("1 < 2 & 3"));
    assert_eq!(
        notify.arg(4).as_str(),
        Some("&lt;b&gt;1 &lt; 2 &amp; 3&lt;/b&gt;")
    );
}

#[test]
fn portal_notifications_carry_their_identifier() {
    let bus = TestBus::start();
    let portal = FakePortal::start(bus.address(), PortalScript::default());
    let services = services(&bus, true);
    assert_eq!(
        services.notification_route(),
        Some(NotificationRoute::Portal)
    );
    services
        .post_notification(&SystemNotification::new("mail-7", "Mail", "Hello"))
        .unwrap();
    let call = portal.service.wait_for("AddNotification");
    assert_eq!(call.arg(0).as_str(), Some("mail-7"));
    assert_eq!(
        call.arg(1).get("title").and_then(Value::as_str),
        Some("Mail")
    );
    assert_eq!(
        call.arg(1).get("default-action").and_then(Value::as_str),
        Some("default")
    );
    portal.invoke_notification("mail-7", "default");
    assert_eq!(
        next_events(&services),
        [DesktopEvent::NotificationActivated {
            identifier: "mail-7".to_owned(),
            action: SystemNotification::OPENED.to_owned(),
            reply: None,
        }]
    );
}

#[test]
fn a_notification_carries_its_actions_sound_image_and_delay() {
    let bus = TestBus::start();
    let server = FakeNotifications::start(bus.address());
    let services = services(&bus, false);
    let notification = SystemNotification::new("mail", "Mail", "Hello")
        .subtitle("From Ann")
        .sound(NotificationSound::Silent)
        .image("/tmp/a b.png")
        .action(NotificationAction::new("archive", "Archive"));
    services.post_notification(&notification).unwrap();
    let notify = server.service.wait_for("Notify");
    assert_eq!(notify.arg(4).as_str(), Some("From Ann\nHello"));
    assert_eq!(
        notify.arg(5).as_strings().unwrap(),
        ["default", "", "archive", "Archive"]
    );
    let hint = |name: &str| notify.arg(6).get(name).cloned();
    assert_eq!(hint("suppress-sound").unwrap().as_bool(), Some(true));
    assert_eq!(
        hint("image-path").unwrap().as_str(),
        Some("file:///tmp/a%20b.png")
    );

    server.close(1);
    assert_eq!(
        next_events(&services),
        [DesktopEvent::NotificationActivated {
            identifier: "mail".to_owned(),
            action: SystemNotification::DISMISSED.to_owned(),
            reply: None,
        }]
    );

    let later = |identifier: &str, milliseconds| {
        SystemNotification::new(identifier, "Later", "").after(Duration::from_millis(milliseconds))
    };
    services.post_notification(&later("removed", 1)).unwrap();
    services.remove_notification("removed").unwrap();
    services.post_notification(&later("kept", 20)).unwrap();
    assert!(services.take_events().is_empty());
    assert_eq!(server.service.calls_of("Notify").len(), 1);
    std::thread::sleep(Duration::from_millis(30));
    assert!(services.take_events().is_empty());
    assert_eq!(server.service.calls_of("Notify").len(), 2);
    services.remove_notification("kept").unwrap();
    let closed = server.service.wait_for("CloseNotification");
    assert_eq!(closed.arg(0).as_u32(), Some(2));
}

#[test]
fn status_items_live_side_by_side_with_their_own_icons() {
    let bus = TestBus::start();
    let _watcher = FakeWatcher::start(bus.address(), true);
    let services = services(&bus, false);
    let red = Image::from_fn(2, 1, |_, _| [255, 0, 0, 128]);
    let items = [
        StatusItemSpec::new("A").identifier("a"),
        StatusItemSpec::new("B").identifier("b").image(red),
    ];
    services.set_status_items(&items).unwrap();
    let [second] = &services.item_connections()[..] else {
        panic!("the second item has its own connection")
    };
    let name = second.unique_name().unwrap();
    let desktop = bus.connect();
    let call = |interface: &str, member: &str, args: &[Value]| {
        let message =
            Message::method_call(Some(&name), "/StatusNotifierItem", Some(interface), member);
        let message = message.unwrap().with(args).unwrap();
        let id = desktop.call_async(message, Duration::from_secs(5)).unwrap();
        pump_until(&[second, &desktop], || desktop.take_reply(id)).unwrap()
    };
    let interface = "org.kde.StatusNotifierItem";
    let icon = call(
        "org.freedesktop.DBus.Properties",
        "Get",
        &[Value::from(interface), Value::from("IconPixmap")],
    );
    let bytes = [128, 255, 0, 0, 128, 255, 0, 0].map(Value::Byte).to_vec();
    assert_eq!(
        icon.args().unwrap()[0].unvariant().as_array().unwrap(),
        [Value::Struct(vec![
            Value::Int32(2),
            Value::Int32(1),
            Value::array("y", bytes),
        ])]
    );
    call(interface, "Activate", &[Value::Int32(7), Value::Int32(8)]);
    assert_eq!(
        services.take_events(),
        [DesktopEvent::StatusClicked {
            identifier: "b".to_owned(),
            frame: Rect::new(Point::new(7.0, 8.0), Size::ZERO),
        }]
    );
    services.set_status_items(&items[..1]).unwrap();
    assert!(services.item_connections().is_empty());
}

fn status_spec() -> StatusItemSpec {
    StatusItemSpec::new("Choscor")
        .tooltip("Ready")
        .menu(MenuSpec::new(
            "Status",
            vec![MenuEntry::command(
                MenuCommandId(9),
                MenuItemState::new("Open"),
            )],
        ))
}

#[test]
fn a_status_item_without_a_host_stays_conditional() {
    let bus = TestBus::start();
    let _watcher = FakeWatcher::start(bus.address(), false);
    let services = services(&bus, false);
    assert_eq!(
        services.capabilities().status_items,
        Support::Conditional(Condition::StatusNotifierHost)
    );
}

#[test]
fn a_status_item_registers_and_its_menu_clicks() {
    let bus = TestBus::start();
    let watcher = FakeWatcher::start(bus.address(), true);
    let services = services(&bus, false);
    assert_eq!(services.capabilities().status_items, Support::Supported);
    services.set_status_items(&[status_spec()]).unwrap();
    let name = services.status_item_name().expect("the item shows");
    let register = watcher.service.wait_for("RegisterStatusNotifierItem");
    assert_eq!(register.arg(0).as_str(), Some(name.as_str()));

    let desktop = bus.connect();
    let title = desktop_call(
        &services,
        &desktop,
        &name,
        "/StatusNotifierItem",
        "org.freedesktop.DBus.Properties",
        "Get",
        &[
            Value::from("org.kde.StatusNotifierItem"),
            Value::from("Title"),
        ],
    )
    .unwrap();
    assert_eq!(
        title.args().unwrap()[0].unvariant().as_str(),
        Some("Choscor")
    );
    let event = desktop_call(
        &services,
        &desktop,
        &name,
        "/MenuBar",
        "com.canonical.dbusmenu",
        "Event",
        &[
            Value::from(1i32),
            Value::from("clicked"),
            Value::variant(Value::from(0i32)),
            Value::from(0u32),
        ],
    );
    assert!(event.is_ok());
    assert_eq!(
        services.take_events(),
        [DesktopEvent::StatusMenu(MenuCommandId(9))]
    );
    services.set_status_items(&[]).unwrap();
    assert_eq!(services.status_item_name(), None);
}

#[test]
fn urls_open_through_the_portal() {
    let bus = TestBus::start();
    let portal = FakePortal::start(bus.address(), PortalScript::default());
    let services = services(&bus, false);
    services.set_parent_window("x11:2a");
    services.open_url("https://example.com/a?b=c").unwrap();
    let call = portal.service.wait_for("OpenURI");
    assert_eq!(call.arg(0).as_str(), Some("x11:2a"));
    assert_eq!(call.arg(1).as_str(), Some("https://example.com/a?b=c"));
    assert!(call.arg(2).get("handle_token").is_some());
    assert_eq!(
        services.open_url("not a url"),
        Err(choscorui_linux::services::DesktopError::InvalidUrl)
    );
}

#[test]
fn the_portal_keeps_the_computer_awake_until_the_guard_drops() {
    let bus = TestBus::start();
    let portal = FakePortal::start(bus.address(), PortalScript::default());
    let services = services(&bus, false);
    services.set_parent_window("x11:2a");
    let guard = services.keep_awake(Awake::Display, "A film plays").unwrap();
    let call = portal.service.wait_for("Inhibit");
    assert_eq!(call.arg(0).as_str(), Some("x11:2a"));
    assert_eq!(call.arg(1).as_u32(), Some(4 | 8));
    let reason = call.arg(2).get("reason").and_then(Value::as_str);
    assert_eq!(reason, Some("A film plays"));
    assert!(portal.service.calls_of("Close").is_empty());
    drop(guard);
    let close = portal.service.wait_for("Close");
    assert_eq!(close.path, support::portal::request_path(&call));
}

#[test]
fn a_desktop_without_the_portal_keeps_awake_through_its_screen_saver() {
    let bus = TestBus::start();
    let services = services(&bus, false);
    assert_eq!(
        services.keep_awake(Awake::System, "A copy runs").err(),
        Some(ServiceError::Failed(Service::Power))
    );
    let saver = FakeService::start(
        bus.address(),
        &["org.freedesktop.ScreenSaver"],
        vec![Object::new(
            "/org/freedesktop/ScreenSaver",
            Box::new(|call, _| {
                Reply::Return(if call.member == "Inhibit" {
                    vec![Value::from(77u32)]
                } else {
                    Vec::new()
                })
            }),
        )],
    );
    drop(services.keep_awake(Awake::System, "A copy runs").unwrap());
    assert_eq!(
        saver.wait_for("Inhibit").arg(1).as_str(),
        Some("A copy runs")
    );
    assert_eq!(saver.wait_for("UnInhibit").arg(0).as_u32(), Some(77));
}

fn letter(title: &str) -> PrintJob {
    let size = Size::new(612.0, 792.0);
    let mut page = DisplayList::new();
    page.fill_rect(
        Rect::from_xywh(36.0, 36.0, 540.0, 720.0),
        Color::rgb8(20, 40, 60),
    );
    PrintJob {
        title: title.to_owned(),
        size,
        pages: vec![page.clone(), page],
    }
}

#[test]
fn a_document_prints_through_the_portal_dialog() {
    let bus = TestBus::start();
    let portal = FakePortal::start(bus.address(), PortalScript::default());
    let services = services(&bus, false);
    assert_eq!(services.print(&letter("Báo cáo")), Ok(true));
    let prepare = portal.service.wait_for("PreparePrint");
    let width = prepare.arg(3).get("Width").and_then(Value::as_f64).unwrap();
    assert!((width - 215.9).abs() < 1e-6);
    let print = portal.service.wait_for("Print");
    assert_eq!(print.arg(1).as_str(), Some("Báo cáo"));
    assert_eq!(print.arg(3).get("token").and_then(Value::as_u32), Some(41));
    let file = print.arg(2).as_file().unwrap().descriptor();
    let mut text = Vec::new();
    std::fs::File::from(file.try_clone_to_owned().unwrap())
        .read_to_end(&mut text)
        .unwrap();
    assert!(text.starts_with(b"%PDF-"));
    assert!(text.trim_ascii_end().ends_with(b"%%EOF"));
}

#[test]
fn a_cancelled_print_dialog_prints_nothing() {
    let bus = TestBus::start();
    let script = PortalScript {
        print: 1,
        ..PortalScript::default()
    };
    let portal = FakePortal::start(bus.address(), script);
    let services = services(&bus, false);
    assert_eq!(services.print(&letter("Report")), Ok(false));
    assert!(portal.service.calls_of("Print").is_empty());
}

#[test]
fn without_a_print_dialog_a_pdf_still_works() {
    let services = NativeServices::with_connection(None, options(false));
    assert_eq!(
        services.print(&letter("Report")),
        Err(ServiceError::Unsupported(Service::Printing))
    );
    assert!(services.pdf(&letter("Report")).is_ok());
    assert_eq!(
        services.pdf(&letter("a\0b")),
        Err(ServiceError::InvalidText)
    );
}

#[test]
fn the_idle_time_comes_from_the_compositor() {
    let bus = TestBus::start();
    let services = services(&bus, false);
    assert_eq!(
        services.idle_time(),
        Err(ServiceError::Unsupported(Service::Power))
    );
    let _monitor = FakeService::start(
        bus.address(),
        &["org.gnome.Mutter.IdleMonitor"],
        vec![Object::new(
            "/org/gnome/Mutter/IdleMonitor/Core",
            Box::new(|_, _| Reply::Return(vec![Value::from(1_500u64)])),
        )],
    );
    assert_eq!(services.idle_time(), Ok(Duration::from_millis(1_500)));
}

#[test]
fn sleep_and_wake_arrive_as_events() {
    let bus = TestBus::start();
    let login = FakeService::start(bus.address(), &["org.freedesktop.login1"], Vec::new());
    let mut services = services(&bus, false);
    let system_bus = bus.connect();
    services.watch_sleep(&system_bus).unwrap();
    for sleeping in [true, false] {
        login.emit(Emit::new(
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            vec![Value::from(sleeping)],
        ));
    }
    let connections = services.item_connections();
    let mut events = Vec::new();
    pump_until(&connections.iter().collect::<Vec<_>>(), || {
        events.extend(services.take_events());
        (events.len() == 2).then_some(())
    });
    assert_eq!(events, [DesktopEvent::Sleeping, DesktopEvent::Woke]);
}

#[test]
fn a_file_shows_in_the_file_manager() {
    let bus = TestBus::start();
    let manager = FakeService::start(
        bus.address(),
        &["org.freedesktop.FileManager1"],
        vec![Object::new(
            "/org/freedesktop/FileManager1",
            Box::new(|_, _| Reply::Return(Vec::new())),
        )],
    );
    let services = services(&bus, false);
    let file = std::env::temp_dir().join(format!("choscorui reveal {}", std::process::id()));
    std::fs::write(&file, "").unwrap();
    services.reveal_path(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let call = manager.wait_for("ShowItems");
    let uri = format!("file://{}", file.display()).replace(' ', "%20");
    assert_eq!(call.arg(0).as_strings().unwrap(), [uri]);
    assert_eq!(services.reveal_path(&file), Err(ServiceError::NoHandler));
    assert_eq!(services.open_path(&file), Err(ServiceError::NoHandler));
}

#[test]
fn the_appearance_follows_the_portal_settings() {
    let bus = TestBus::start();
    let portal = FakePortal::start(
        bus.address(),
        PortalScript {
            settings: Some(settings()),
            ..PortalScript::default()
        },
    );
    let services = services(&bus, false);
    assert_eq!(
        services.capabilities().system_appearance,
        Support::Supported
    );
    let appearance = services.appearance();
    assert!(appearance.prefers_dark);
    assert!(!appearance.accessibility.high_contrast);
    assert!(appearance.accessibility.reduced_motion);
    assert_eq!(appearance.accessibility.text_scale, 1.25);
    assert_eq!(appearance.font_name.as_deref(), Some("Cantarell 11"));
    assert!(!services.take_appearance_changed());
    let system = ServiceBackend::system_appearance(&services).unwrap();
    assert_eq!(system.scheme, ColorScheme::Dark);
    assert_eq!(system.accessibility, appearance.accessibility);

    portal.change_setting(
        "org.freedesktop.appearance",
        "color-scheme",
        Value::from(2u32),
    );
    let connection = services.connection().unwrap();
    pump_until(&[connection], || {
        services.take_appearance_changed().then_some(())
    });
    assert!(!services.system_prefers_dark());
    portal.change_setting("org.freedesktop.appearance", "contrast", Value::from(1u32));
    portal.change_setting(
        "org.gnome.desktop.interface",
        "text-scaling-factor",
        Value::Double(1.5),
    );
    pump_until(&[connection], || {
        let preferences = services.accessibility_preferences();
        (preferences.high_contrast && preferences.text_scale == 1.5).then_some(())
    });
    assert!(services.take_appearance_changed());
    assert!(!services.take_appearance_changed());
}

fn system_ui_is_monospace() -> bool {
    let style = TextStyle::new("system-ui", 12.0);
    let width = |text| {
        LinuxTextShaper
            .shape(text, &style, None)
            .unwrap()
            .size()
            .width
    };
    (width("iiii") - width("WWWW")).abs() < 1e-6
}

#[test]
fn system_ui_follows_the_desktop_font_name() {
    let bus = TestBus::start();
    let mut settings = settings();
    settings.retain(|(_, key, _)| key != "font-name");
    settings.push((
        "org.gnome.desktop.interface".into(),
        "font-name".into(),
        Value::from("Liberation Mono 11"),
    ));
    let portal = FakePortal::start(
        bus.address(),
        PortalScript {
            settings: Some(settings),
            ..PortalScript::default()
        },
    );
    let services = services(&bus, false);
    assert!(services.update_desktop_font());
    assert!(!services.update_desktop_font(), "the font did not change");
    assert!(system_ui_is_monospace());

    portal.change_setting(
        "org.gnome.desktop.interface",
        "font-name",
        Value::from("DejaVu Sans Bold 10"),
    );
    let connection = services.connection().unwrap();
    pump_until(&[connection], || {
        services.update_desktop_font().then_some(())
    });
    assert!(!system_ui_is_monospace());
}

#[test]
fn the_file_chooser_returns_the_chosen_paths() {
    let bus = TestBus::start();
    let portal = FakePortal::start(
        bus.address(),
        PortalScript {
            file_chooser: Some((
                0,
                vec![
                    "file:///tmp/a%20b.txt".to_owned(),
                    "file:///tmp/c.txt".to_owned(),
                ],
            )),
            ..PortalScript::default()
        },
    );
    let services = services(&bus, false);
    assert_eq!(services.capabilities().native_dialogs, Support::Supported);
    let mut request = FileDialogRequest::new(FileDialogKind::OpenMany);
    request.allowed_types = vec!["txt".to_owned()];
    request = request.folder("/srv").confirm("Import");
    assert_eq!(
        services.choose_files(&request).unwrap(),
        [PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/c.txt")]
    );
    let call = portal.service.wait_for("OpenFile");
    assert_eq!(
        call.arg(2).get("multiple").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        call.arg(2).get("accept_label").and_then(Value::as_str),
        Some("Import")
    );
    assert!(call.arg(2).get("current_folder").is_some());
}

#[test]
fn an_open_file_chooser_turns_the_event_loop_of_the_application() {
    let bus = TestBus::start();
    let portal = Rc::new(FakePortal::start(
        bus.address(),
        PortalScript {
            hold_response: true,
            ..PortalScript::default()
        },
    ));
    let services = services(&bus, false);
    let connection = services.connection().unwrap().clone();
    let turns = Rc::new(Cell::new(0));
    let session = Rc::new(());
    let (held, counted, chooser) = (session.clone(), turns.clone(), portal.clone());
    services.set_portal_session(Some(Box::new(move || {
        let (held, turns) = (held.clone(), counted.clone());
        let (portal, connection) = (chooser.clone(), connection.clone());
        Box::new(move || {
            let _ = &held;
            turns.set(turns.get() + 1);
            if turns.get() == 2 {
                portal.choose(&portal.service.wait_for("OpenFile"), "file:///tmp/a");
            }
            connection.turn(Some(Duration::from_millis(20)))
        })
    })));
    let request = FileDialogRequest::new(FileDialogKind::Open);
    assert_eq!(
        services.choose_files(&request).unwrap(),
        [PathBuf::from("/tmp/a")]
    );
    assert!(turns.get() >= 2);
    assert_eq!(Rc::strong_count(&session), 2, "the session ended");
}

#[test]
fn a_cancelled_file_chooser_returns_no_paths() {
    let bus = TestBus::start();
    let portal = FakePortal::start(bus.address(), PortalScript::default());
    let services = services(&bus, false);
    let mut request = FileDialogRequest::new(FileDialogKind::Save);
    request.suggested_name = Some("notes.txt".to_owned());
    assert_eq!(
        services.choose_files(&request).unwrap(),
        Vec::<PathBuf>::new()
    );
    let call = portal.service.wait_for("SaveFile");
    assert_eq!(
        call.arg(2).get("current_name").and_then(Value::as_str),
        Some("notes.txt")
    );
}

#[test]
fn without_a_portal_the_file_dialog_falls_back() {
    let bus = TestBus::start();
    let services = services(&bus, false);
    assert_eq!(services.capabilities().native_dialogs, Support::Unsupported);
    services.set_file_dialog_fallback(Some(Box::new(|request| {
        assert_eq!(request.kind, FileDialogKind::Directory);
        Ok(FileDialogResponse::Selected(vec![PathBuf::from("/srv")]))
    })));
    assert_eq!(services.capabilities().native_dialogs, Support::Supported);
    assert_eq!(
        services
            .choose_files(&FileDialogRequest::new(FileDialogKind::Directory))
            .unwrap(),
        [PathBuf::from("/srv")]
    );
}

#[test]
fn the_application_interface_opens_files_and_reopens() {
    let bus = TestBus::start();
    let services = services(&bus, false);
    assert_eq!(services.is_primary_instance(), Some(true));
    let second = NativeServices::with_connection(Some(bus.connect()), options(false));
    assert_eq!(second.is_primary_instance(), Some(false));

    let desktop = bus.connect();
    let path = "/org/choscorui/ServicesTest";
    let interface = "org.freedesktop.Application";
    let platform_data = || Value::vardict(Vec::<(String, Value)>::new());
    desktop_call(
        &services,
        &desktop,
        APP_ID,
        path,
        interface,
        "Open",
        &[
            Value::strings(["file:///tmp/x%20y.txt", "https://example.com"]),
            platform_data(),
        ],
    )
    .unwrap();
    assert_eq!(
        services.take_events(),
        [
            DesktopEvent::OpenFiles(vec![PathBuf::from("/tmp/x y.txt")]),
            DesktopEvent::OpenUrls(vec!["https://example.com".to_owned()]),
        ]
    );
    services.set_has_visible_windows(true);
    desktop_call(
        &services,
        &desktop,
        APP_ID,
        path,
        interface,
        "Activate",
        &[platform_data()],
    )
    .unwrap();
    assert_eq!(
        services.take_events(),
        [DesktopEvent::Reopen {
            has_visible_windows: true
        }]
    );
    let unknown =
        desktop_call(&services, &desktop, APP_ID, path, interface, "Quit", &[]).unwrap_err();
    assert_eq!(
        unknown.name(),
        Some("org.freedesktop.DBus.Error.UnknownMethod")
    );
}

#[test]
fn the_settings_path_follows_xdg_config_home() {
    if in_child() {
        assert_eq!(
            user_settings_path("org.example.App"),
            Some(PathBuf::from("/xdg/config/org.example.App/settings.txt"))
        );
        return;
    }
    run_child(
        "the_settings_path_follows_xdg_config_home",
        &[
            ("XDG_CONFIG_HOME", Some("/xdg/config")),
            ("HOME", Some("/home/u")),
        ],
    );
}

#[test]
fn the_settings_path_falls_back_to_the_home_config() {
    if in_child() {
        assert_eq!(
            user_settings_path("org.example.App"),
            Some(PathBuf::from(
                "/home/u/.config/org.example.App/settings.txt"
            ))
        );
        return;
    }
    run_child(
        "the_settings_path_falls_back_to_the_home_config",
        &[("XDG_CONFIG_HOME", None), ("HOME", Some("/home/u"))],
    );
}
