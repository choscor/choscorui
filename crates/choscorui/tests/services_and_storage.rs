use choscorui::Condition;
use choscorui::compose::Runtime;
use choscorui::compose::view::*;
use choscorui::compose::view::{Storage, StorageError};
use choscorui::controls::EstimatedText;
use choscorui::core::{
    Attention, BackendCapabilities, DesignTokens, DesktopEvent, DesktopListener, FileDialogKind,
    FileDialogRequest, Log, LogLevel, MenuCommandId, NotificationDelivery, NotificationPermission,
    SemanticAction, Service, ServiceBackend, ServiceError, Services, SettingValue, SettingsSchema,
    Size, StatusItemSpec, Support, SystemNotification,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

struct Guarded(BackendCapabilities);

impl ServiceBackend for Guarded {
    fn capabilities(&self) -> BackendCapabilities {
        self.0
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        panic!("the capability check must stop the call");
    }

    fn post_notification(&self, _: &SystemNotification) -> Result<(), ServiceError> {
        panic!("the capability check must stop the call");
    }

    fn set_status_items(&self, _: &[StatusItemSpec]) -> Result<(), ServiceError> {
        panic!("the capability check must stop the call");
    }
}

fn unsupported<T>(service: Service) -> Result<T, ServiceError> {
    Err(ServiceError::Unsupported(service))
}

#[test]
fn every_service_reports_its_error_when_the_backend_lacks_it() {
    let services = Services::new(Rc::new(Guarded(BackendCapabilities::none("headless"))));
    assert_eq!(services.clipboard_text(), unsupported(Service::Clipboard));
    assert_eq!(
        services.set_clipboard_text("text"),
        unsupported(Service::Clipboard)
    );
    assert_eq!(
        services.notification_permission(),
        unsupported(Service::Notifications)
    );
    assert_eq!(
        services.request_notification_permission(),
        unsupported(Service::Notifications)
    );
    let notification = SystemNotification::new("id", "Title", "Body");
    assert_eq!(
        services.post_notification(&notification),
        unsupported(Service::Notifications)
    );
    assert_eq!(
        services.url_handler("https://example.com"),
        unsupported(Service::OpenUrls)
    );
    assert_eq!(
        services.set_status_item(Some(StatusItemSpec::new("App"))),
        unsupported(Service::StatusItem)
    );
    assert_eq!(services.status_item(), None);
    let icon = unsupported(Service::AppIcon);
    assert_eq!(services.set_badge(Some("1")), icon);
    assert_eq!(services.set_progress(Some(0.5)), icon);
    assert_eq!(services.request_attention(Attention::Once), icon);
    assert_eq!(services.set_dock_menu(None), icon);
    assert_eq!(services.set_dock_visible(false), icon);
    let request = FileDialogRequest::new(FileDialogKind::Open);
    assert_eq!(
        services.choose_files(&request),
        unsupported(Service::FileDialogs)
    );
    assert_eq!(
        ServiceError::Unsupported(Service::FileDialogs).to_string(),
        "this backend does not support file dialogs"
    );
}

#[test]
fn a_conditional_service_names_its_condition() {
    let mut capabilities = BackendCapabilities::none("test");
    capabilities.notifications = Support::Conditional(Condition::AppBundle);
    let services = Services::new(Rc::new(Guarded(capabilities)));
    let error = services
        .post_notification(&SystemNotification::new("id", "Title", "Body"))
        .unwrap_err();
    assert_eq!(
        error,
        ServiceError::Unavailable {
            service: Service::Notifications,
            condition: Condition::AppBundle,
        }
    );
    assert_eq!(
        error.to_string(),
        "Needs an app bundle with a bundle identifier for notifications"
    );
}

#[test]
fn a_status_item_without_a_host_names_the_status_notifier_host() {
    let mut capabilities = BackendCapabilities::none("test");
    capabilities.status_items = Support::Conditional(Condition::StatusNotifierHost);
    let services = Services::new(Rc::new(Guarded(capabilities)));
    let error = services
        .set_status_item(Some(StatusItemSpec::new("App")))
        .unwrap_err();
    assert_eq!(
        error,
        ServiceError::Unavailable {
            service: Service::StatusItem,
            condition: Condition::StatusNotifierHost,
        }
    );
    assert_eq!(services.status_item(), None);
    assert_eq!(
        Condition::StatusNotifierHost.message_id(),
        "choscorui.condition.status_notifier_host"
    );
    assert_eq!(
        error.to_string(),
        "Needs a status notifier host for the status item"
    );
}

#[derive(Default)]
struct Desk {
    progress: RefCell<Vec<Option<f64>>>,
    removed: RefCell<Vec<String>>,
    permission: RefCell<Option<NotificationPermission>>,
    posted: RefCell<Vec<String>>,
    events: RefCell<Vec<DesktopEvent>>,
}

impl ServiceBackend for Desk {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("test");
        capabilities.notifications = Support::Supported;
        capabilities.status_items = Support::Supported;
        capabilities.app_icon = Support::Supported;
        capabilities
    }

    fn set_progress(&self, fraction: Option<f64>) -> Result<(), ServiceError> {
        self.progress.borrow_mut().push(fraction);
        Ok(())
    }

    fn remove_notification(&self, identifier: &str) -> Result<(), ServiceError> {
        self.removed.borrow_mut().push(identifier.to_owned());
        Ok(())
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        Ok(self
            .permission
            .borrow()
            .unwrap_or(NotificationPermission::NotRequested))
    }

    fn request_notification_permission(&self) -> Result<(), ServiceError> {
        *self.permission.borrow_mut() = Some(NotificationPermission::Pending);
        Ok(())
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        self.posted
            .borrow_mut()
            .push(notification.identifier.clone());
        Ok(())
    }

    fn set_status_items(&self, _: &[StatusItemSpec]) -> Result<(), ServiceError> {
        Ok(())
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.events.borrow_mut().drain(..).collect()
    }
}

#[test]
fn a_notification_waits_for_permission_and_events_reach_the_listeners() {
    let desk = Rc::new(Desk::default());
    let services = Services::new(desk.clone());
    let heard = Rc::new(RefCell::new(Vec::new()));
    let listener: DesktopListener = {
        let heard = heard.clone();
        Rc::new(move |event: &DesktopEvent| heard.borrow_mut().push(event.clone()))
    };
    services.listen(&listener);
    for identifier in ["a", "b", "a"] {
        let notification = SystemNotification::new(identifier, "Title", "Body");
        assert_eq!(
            services.post_notification(&notification),
            Ok(NotificationDelivery::AwaitingPermission)
        );
    }
    services.poll();
    assert!(
        desk.posted.borrow().is_empty(),
        "nothing posts before the answer"
    );
    *desk.permission.borrow_mut() = Some(NotificationPermission::Granted);
    desk.events
        .borrow_mut()
        .push(DesktopEvent::StatusMenu(MenuCommandId(7)));
    services.poll();
    assert_eq!(
        *desk.posted.borrow(),
        ["b", "a"],
        "a newer one replaces its id"
    );
    let posted = |identifier: &str| DesktopEvent::NotificationPosted {
        identifier: identifier.into(),
        result: Ok(()),
    };
    assert_eq!(
        *heard.borrow(),
        [
            posted("b"),
            posted("a"),
            DesktopEvent::StatusMenu(MenuCommandId(7))
        ]
    );
    assert_eq!(
        services.post_notification(&SystemNotification::new("c", "Title", "Body")),
        Ok(NotificationDelivery::Posted)
    );

    drop(listener);
    desk.events.borrow_mut().push(DesktopEvent::Activated);
    services.poll();
    assert_eq!(heard.borrow().len(), 3);
    assert!(desk.events.borrow().is_empty());

    *desk.permission.borrow_mut() = Some(NotificationPermission::Pending);
    let late = SystemNotification::new("d", "Title", "Body");
    assert!(services.post_notification(&late).is_ok());
    *desk.permission.borrow_mut() = Some(NotificationPermission::Denied);
    let refused = Rc::new(RefCell::new(None));
    let listener: DesktopListener = {
        let refused = refused.clone();
        Rc::new(move |event: &DesktopEvent| *refused.borrow_mut() = Some(event.clone()))
    };
    services.listen(&listener);
    services.poll();
    assert_eq!(
        *refused.borrow(),
        Some(DesktopEvent::NotificationPosted {
            identifier: "d".into(),
            result: Err(ServiceError::PermissionDenied),
        })
    );
}

fn host(env: Env, view: impl View) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(400.0, 300.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    host
}

type Imported = Result<Vec<PathBuf>, ServiceError>;

#[test]
fn a_file_importer_without_dialogs_returns_the_service_error() {
    let results: Rc<RefCell<Vec<Imported>>> = Rc::default();
    let seen = results.clone();
    let view = move || {
        let seen = seen.clone();
        Stateful(move |cx: &mut Cx| {
            let open = cx.state(false);
            let seen = seen.clone();
            Button::new("Import", move || open.set(true)).file_importer(
                open.binding(),
                &["txt"],
                move |result| seen.borrow_mut().push(result),
            )
        })
    };
    let mut host = host(Env::default(), view());
    let button = host.find("Import").unwrap();
    assert!(host.perform(button, SemanticAction::Activate, None));
    host.flush();
    assert_eq!(
        *results.borrow(),
        [Err(ServiceError::Unsupported(Service::FileDialogs))]
    );
    assert!(host.perform(button, SemanticAction::Activate, None));
    host.flush();
    assert_eq!(results.borrow().len(), 2);
}

struct Stateful<F>(F);

impl<F, V> View for Stateful<F>
where
    F: Fn(&mut Cx) -> V + 'static,
    V: View,
{
    fn body(&self, cx: &mut Cx) -> impl View {
        (self.0)(cx)
    }
}

fn counter() -> impl View {
    Stateful(|cx: &mut Cx| {
        let count = cx.stored("demo.count", 0_i64);
        VStack::new((
            Text::new(move || format!("count {}", count.get())),
            Button::new("Add", move || count.update(|n| *n += 1)),
        ))
    })
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("choscorui-stored-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("settings.txt")
}

fn with_storage(storage: &Storage) -> Env {
    let mut env = Env::default();
    env.set_storage(storage.clone());
    env
}

#[test]
fn stored_state_loads_the_default_saves_a_change_and_reloads_it() {
    let path = scratch("roundtrip");
    let storage = Storage::open(SettingsSchema::new(1), path.clone());
    assert_eq!(storage.take_errors(), []);
    let mut first = host(with_storage(&storage), counter());
    assert!(first.find("count 0").is_some(), "the default loads");
    assert_eq!(
        storage.save(),
        Ok(false),
        "an unchanged default is not saved"
    );
    let add = first.find("Add").unwrap();
    assert!(first.perform(add, SemanticAction::Activate, None));
    first.flush();
    assert_eq!(storage.get("demo.count"), Some(SettingValue::Integer(1)));
    assert_eq!(storage.save(), Ok(true));
    assert_eq!(storage.save(), Ok(false), "one change saves once");

    let reloaded = Storage::open(SettingsSchema::new(1), path);
    let mut second = host(with_storage(&reloaded), counter());
    assert!(
        second.find("count 1").is_some(),
        "a new mount reads the saved value"
    );
    assert_eq!(second.take_errors(), []);
}

#[test]
fn a_corrupt_file_recovers_and_a_wrong_type_falls_back_to_the_default() {
    let path = scratch("corrupt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "not a settings file\n").unwrap();
    let storage = Storage::open(SettingsSchema::new(1), path.clone());
    let errors = storage.take_errors();
    assert!(
        matches!(&errors[..], [StorageError::Recovered { moved_to }] if moved_to.exists()),
        "{errors:?}"
    );
    let mut fresh = host(with_storage(&storage), counter());
    assert!(fresh.find("count 0").is_some());

    storage
        .set("demo.count", SettingValue::Text("seven".into()))
        .unwrap();
    let mut mismatched = host(with_storage(&storage), counter());
    assert!(mismatched.find("count 0").is_some(), "the default applies");
    assert_eq!(
        mismatched.take_errors(),
        [ViewError::Storage(StorageError::TypeMismatch {
            key: "demo.count".into()
        })]
    );
}

#[test]
fn stored_state_without_a_storage_is_plain_state() {
    let mut plain = host(Env::default(), counter());
    let add = plain.find("Add").unwrap();
    assert!(plain.perform(add, SemanticAction::Activate, None));
    plain.flush();
    assert!(plain.find("count 1").is_some());
    assert_eq!(plain.take_errors(), []);
}

#[derive(Default)]
struct Opener {
    opened: RefCell<Vec<String>>,
}

impl ServiceBackend for Opener {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("opener");
        capabilities.open_urls = Support::Supported;
        capabilities
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        self.opened.borrow_mut().push(url.to_owned());
        if url.starts_with("https:") {
            Ok(())
        } else {
            Err(ServiceError::NoHandler)
        }
    }
}

#[test]
fn a_link_opens_its_url_and_logs_a_refusal() {
    use choscorui::core::{LogBuffer, LogSink, SemanticRole};
    let backend = Rc::new(Opener::default());
    let logged = LogBuffer::new(4);
    let mut env = Env::default();
    env.set_services(Services::new(backend.clone()));
    env.set_log(Log::new([(
        LogLevel::Warn,
        Box::new(logged.clone()) as Box<dyn LogSink>,
    )]));
    let mut host = ViewHost::new(
        Size::new(320.0, 200.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(VStack::new((
        Link::new("Site", "https://example.com/"),
        Link::new("Odd", "odd://example"),
    )));
    host.layout();
    for name in ["Site", "Odd"] {
        let link = host.find(name).unwrap();
        assert_eq!(host.semantic(link).unwrap().role, SemanticRole::Link);
        host.perform(link, SemanticAction::Activate, None);
    }
    assert_eq!(
        *backend.opened.borrow(),
        ["https://example.com/", "odd://example"]
    );
    let records = logged.records();
    assert_eq!(records.len(), 1);
    assert!(
        records[0]
            .message
            .contains("no application opens this item")
    );
}

#[test]
fn several_status_items_live_side_by_side() {
    let services = Services::new(Rc::new(Desk::default()));
    let item = |id: &str, title: &str| StatusItemSpec::new(title).identifier(id);
    for spec in [item("a", "A"), item("b", "B"), item("a", "A2")] {
        services.set_status_item(Some(spec)).unwrap();
    }
    let titles = || {
        let items = services.status_items().into_iter();
        items.map(|item| item.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(), ["A2", "B"]);
    services.remove_status_item("a").unwrap();
    assert_eq!(titles(), ["B"]);
    services.set_status_item(None).unwrap();
    assert!(titles().is_empty());
}

#[test]
fn progress_stays_between_empty_and_full() {
    let desk = Rc::new(Desk::default());
    let services = Services::new(desk.clone());
    for value in [Some(-1.0), Some(f64::NAN), Some(0.4), Some(9.0), None] {
        services.set_progress(value).unwrap();
    }
    assert_eq!(
        *desk.progress.borrow(),
        [Some(0.0), Some(0.0), Some(0.4), Some(1.0), None]
    );
}

#[test]
fn a_removed_notification_does_not_post_after_the_permission() {
    let desk = Rc::new(Desk::default());
    let services = Services::new(desk.clone());
    let notification = SystemNotification::new("late", "Title", "Body");
    services.post_notification(&notification).unwrap();
    services.remove_notification("late").unwrap();
    *desk.permission.borrow_mut() = Some(NotificationPermission::Granted);
    services.poll();
    assert!(desk.posted.borrow().is_empty());
    assert_eq!(*desk.removed.borrow(), ["late"]);
}

#[cfg(target_os = "linux")]
#[path = "../../choscorui-linux/tests/support/mod.rs"]
#[allow(dead_code, reason = "the facade tests use a part of the shared fakes")]
mod support;

#[cfg(target_os = "linux")]
mod linux {
    use super::support::bus::TestBus;
    use super::support::notifications::FakeNotifications;
    use super::support::portal::{FakePortal, PortalScript};
    use super::support::watcher::FakeWatcher;
    use super::support::{in_child, pump_until, run_child};
    use choscorui::Condition;
    use choscorui::compose::view::*;
    use choscorui::core::{
        DesktopEvent, DesktopListener, NotificationDelivery, NotificationPermission, ServiceError,
        Services, StatusItemSpec, SystemNotification,
    };
    use choscorui::core::{Service, SettingValue, SettingsSchema, Support, user_settings_path};
    use choscorui::platform::services::{DesktopError, NativeServices, ServiceOptions};
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    const APP_ID: &str = "org.choscorui.FacadeServicesTest";

    fn services(bus: &TestBus) -> (Rc<NativeServices>, Services) {
        let native = Rc::new(NativeServices::with_connection(
            Some(bus.connect()),
            ServiceOptions {
                app_id: APP_ID.to_owned(),
                flatpak: false,
            },
        ));
        let services = Services::new(native.clone());
        (native, services)
    }

    #[test]
    fn notifications_post_and_a_click_reaches_the_listeners() {
        let bus = TestBus::start();
        let server = FakeNotifications::start(bus.address());
        let (native, services) = services(&bus);
        assert_eq!(services.capabilities().notifications, Support::Supported);
        assert_eq!(
            services.notification_permission(),
            Ok(NotificationPermission::Granted)
        );
        let notification = SystemNotification::new("build", "Build", "Done");
        assert_eq!(
            services.post_notification(&notification),
            Ok(NotificationDelivery::Posted)
        );
        let notify = server.service.wait_for("Notify");
        assert_eq!(notify.arg(0).as_str(), Some(APP_ID));
        assert_eq!(notify.arg(3).as_str(), Some("Build"));
        assert_eq!(notify.arg(4).as_str(), Some("Done"));

        let heard = Rc::new(RefCell::new(Vec::new()));
        let listener: DesktopListener = {
            let heard = heard.clone();
            Rc::new(move |event: &DesktopEvent| heard.borrow_mut().push(event.clone()))
        };
        services.listen(&listener);
        server.invoke(1, "default");
        let connection = native.connection().unwrap();
        pump_until(&[connection], || {
            services.poll();
            (!heard.borrow().is_empty()).then_some(())
        });
        assert_eq!(
            *heard.borrow(),
            [DesktopEvent::NotificationActivated {
                identifier: "build".to_owned(),
                action: SystemNotification::OPENED.to_owned(),
                reply: None,
            }]
        );
    }

    #[test]
    fn a_status_item_without_a_watcher_names_its_condition() {
        let bus = TestBus::start();
        let (_native, services) = services(&bus);
        let condition = Condition::StatusNotifierHost;
        assert_eq!(
            services.capabilities().status_items,
            Support::Conditional(condition)
        );
        assert_eq!(
            services.set_status_item(Some(StatusItemSpec::new("Choscor"))),
            Err(ServiceError::Unavailable {
                service: Service::StatusItem,
                condition,
            })
        );
        assert_eq!(services.status_item(), None);
    }

    #[test]
    fn a_status_item_shows_when_a_host_watches() {
        let bus = TestBus::start();
        let watcher = FakeWatcher::start(bus.address(), true);
        let (native, services) = services(&bus);
        assert_eq!(services.capabilities().status_items, Support::Supported);
        let item = StatusItemSpec::new("Choscor").tooltip("Ready");
        services.set_status_item(Some(item.clone())).unwrap();
        assert_eq!(services.status_item(), Some(item));
        let register = watcher.service.wait_for("RegisterStatusNotifierItem");
        assert_eq!(
            register.arg(0).as_str(),
            native.status_item_name().as_deref()
        );
        services.set_status_item(None).unwrap();
        assert_eq!(services.status_item(), None);
    }

    #[test]
    fn urls_open_through_the_portal() {
        let bus = TestBus::start();
        let portal = FakePortal::start(bus.address(), PortalScript::default());
        let (native, services) = services(&bus);
        assert_eq!(services.capabilities().open_urls, Support::Supported);
        native.open_url("https://example.com/a?b=c").unwrap();
        let call = portal.service.wait_for("OpenURI");
        assert_eq!(call.arg(1).as_str(), Some("https://example.com/a?b=c"));
        assert_eq!(native.open_url("not a url"), Err(DesktopError::InvalidUrl));
        assert_eq!(
            services.url_handler("not a url"),
            Err(ServiceError::InvalidUrl)
        );
    }

    #[test]
    fn the_settings_path_follows_xdg_config_home() {
        if in_child() {
            let config = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
            let path = user_settings_path(APP_ID).unwrap();
            assert_eq!(path, config.join(APP_ID).join("settings.txt"));
            let storage = Storage::open(SettingsSchema::new(1), path.clone());
            storage
                .update(|settings| settings.set("window.width", SettingValue::Integer(640)))
                .unwrap();
            assert!(storage.save().unwrap());
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("window.width"), "{text}");
            return;
        }
        let config =
            std::env::temp_dir().join(format!("choscorui-facade-xdg-{}", std::process::id()));
        let value = config.display().to_string();
        run_child(
            "linux::the_settings_path_follows_xdg_config_home",
            &[("XDG_CONFIG_HOME", Some(value.as_str()))],
        );
        std::fs::remove_dir_all(&config).unwrap();
    }
}
