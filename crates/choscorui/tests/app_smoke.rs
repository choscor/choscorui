#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn main() {
    let gate = if cfg!(target_os = "macos") {
        "CHOSCORUI_RUN_MACOS_SMOKE"
    } else if cfg!(windows) {
        "CHOSCORUI_RUN_WINDOWS_SMOKE"
    } else {
        "CHOSCORUI_RUN_LINUX_SMOKE"
    };
    if std::env::var_os(gate).is_none() {
        return;
    }
    if let Some(runs) = std::env::var_os(RUNS) {
        return smoke::run_again(runs.as_ref());
    }
    if let Some(log) = std::env::var_os(CRASH) {
        smoke::abort(log.as_ref());
    }
    let settings = std::env::temp_dir().join(format!(
        "choscorui-app-smoke-{}/settings.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&settings);
    smoke::counter(&settings);
    smoke::commands(&settings);
    smoke::close_questions(&settings);
    #[cfg(target_os = "linux")]
    smoke::system_theme(&settings);
    windows::run(&settings);
    smoke::restore(&settings);
    smoke::recovery_and_services(&settings);
    smoke::relaunch(settings.parent().unwrap());
    smoke::crash(settings.parent().unwrap());
    let _ = std::fs::remove_dir_all(settings.parent().unwrap());
    println!("app smoke: ok");
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
const RUNS: &str = "CHOSCORUI_SMOKE_RUNS";

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
const CRASH: &str = "CHOSCORUI_SMOKE_CRASH";

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[path = "app_smoke/windows.rs"]
mod windows;

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod smoke {
    use choscorui::compose::view::StorageError;
    use choscorui::compose::view::*;
    use choscorui::controls::ShortcutModifiers;
    #[cfg(target_os = "macos")]
    use choscorui::core::Service;
    #[cfg(target_os = "linux")]
    use choscorui::core::{ColorScheme, SystemAppearance};
    use choscorui::core::{
        Log, LogBuffer, LogFile, LogFileOptions, LogLevel, LogSink, LogValue,
        MenuShortcutModifiers, Point, Rect, SemanticAction, Size, WindowGeometry, WindowOptions,
    };
    #[cfg(target_os = "macos")]
    use choscorui::core::{ServiceError, SystemNotification};
    use choscorui::platform::NativeAccess;
    use choscorui::{App, AppContext, CloseReply, Scene, WindowId};
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    struct Counter;

    impl View for Counter {
        fn body(&self, cx: &mut Cx) -> impl View {
            let count = cx.state(0);
            VStack::new((
                Text::new(move || format!("count {}", count.get())),
                Button::new("increment", move || count.update(|n| *n += 1)),
            ))
        }
    }

    pub fn counter(settings: &Path) {
        let app = App::new().settings_path(settings);
        let clicks = app.runtime().property(0_u32);
        let title = clicks.clone();
        let mut running = app
            .scene(
                Scene::new(WindowOptions::new("counter", 320.0, 240.0), || Counter)
                    .title(move || format!("clicks {}", title.get())),
            )
            .start()
            .expect("the app must start on the main thread");
        let window = running.windows()[0];
        assert!(running.pump());
        let host = running.host(window).unwrap();
        let button = host
            .find("increment")
            .expect("the button is in the semantic tree");
        assert!(host.perform(button, SemanticAction::Activate, None));
        assert!(host.find("count 1").is_some());
        clicks.set(3);
        assert!(running.pump());
        assert_eq!(running.title(window).as_deref(), Some("clicks 3"));
        running.close(window);
        assert!(!running.pump());
    }

    pub fn commands(settings: &Path) {
        let app = App::new().settings_path(settings);
        let runtime = app.runtime().clone();
        let count = runtime.property(0_u32);
        let checked = runtime.property(false);
        let command = ShortcutModifiers {
            command: true,
            ..ShortcutModifiers::default()
        };
        let (counted, label, check) = (count.clone(), count.clone(), checked.clone());
        let menu = CommandMenu::new("Smoke", move |_: &Env| {
            let (counted, label, get, set) =
                (counted.clone(), label.clone(), check.clone(), check.clone());
            vec![
                MenuChoice::action(
                    move || format!("Count {}", label.get()),
                    move || {
                        counted.set(counted.get() + 1);
                    },
                )
                .keyboard_shortcut('k', command),
                MenuChoice::separator(),
                MenuChoice::checkbox(
                    "Checked",
                    Binding::new(move || get.get(), move |on| set.set(on)),
                ),
                MenuChoice::submenu(
                    "More",
                    vec![MenuChoice::action("Panic", || panic!("menu action panic"))],
                ),
            ]
        });
        let mut running = app
            .commands(move || vec![menu.clone()])
            .window(WindowOptions::new("commands", 320.0, 240.0), || {
                Text::new("commands")
            })
            .start()
            .expect("the app must start on the main thread");
        assert!(running.pump());
        let model = running.menu_bar().expect("the command menu installs");
        assert_eq!(model.menus()[0].title, "Smoke");
        let item = model.find("Count 0").expect("the live label shows");
        #[cfg(any(target_os = "linux", windows))]
        {
            let window = running.windows()[0];
            let host = running.host(window).unwrap();
            assert!(host.find("Menu bar").is_some(), "the window draws the bar");
            assert!(host.find("Smoke").is_some(), "the bar shows the menu");
        }

        assert!(running.choose(item), "the item is enabled");
        assert_eq!(count.get(), 1, "choosing the item runs its closure");
        assert!(running.pump());
        let model = running.menu_bar().unwrap();
        assert!(model.find("Count 1").is_some(), "the label follows state");

        let checkbox = model.find("Checked").unwrap();
        assert!(!model.state(checkbox).unwrap().checked);
        checked.set(true);
        assert!(running.pump());
        let model = running.menu_bar().unwrap();
        let checkbox = model.find("Checked").unwrap();
        assert!(
            model.state(checkbox).unwrap().checked,
            "the check mark follows state"
        );
        assert!(running.choose(checkbox));
        assert!(!checked.get(), "choosing a checkbox row flips its binding");

        let pressed = running
            .native_menu()
            .unwrap()
            .perform_key_equivalent(
                "k",
                MenuShortcutModifiers {
                    command: true,
                    ..MenuShortcutModifiers::default()
                },
            )
            .unwrap();
        assert!(pressed, "the menu bar takes the shortcut");
        assert!(running.pump());
        assert_eq!(count.get(), 2, "the shortcut runs the action");

        let panicking = running.menu_bar().unwrap().find("Panic").unwrap();
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        assert!(running.choose(panicking));
        assert!(running.choose(panicking));
        std::panic::set_hook(hook);
        assert_eq!(running.menu_panic_count(), 2, "the item stays usable");
        assert_eq!(running.native_menu().unwrap().callback_panic_count(), 0);

        for id in running.windows() {
            running.close(id);
        }
        assert!(!running.pump());
    }

    struct Draft(Rc<RefCell<Option<WindowActions>>>);

    impl View for Draft {
        fn body(&self, cx: &mut Cx) -> impl View {
            *self.0.borrow_mut() = Some(cx.env().window().clone());
            Text::new("draft")
        }
    }

    pub fn close_questions(settings: &Path) {
        let reply = Rc::new(Cell::new(CloseReply::Keep));
        let asked = Rc::new(Cell::new(0));
        let actions: Rc<RefCell<Option<WindowActions>>> = Rc::default();
        let (answer, count, slot) = (reply.clone(), asked.clone(), actions.clone());
        let options = WindowOptions::new("draft", 320.0, 240.0);
        let app = App::new().settings_path(settings).scene(
            Scene::new(options.clone(), move || Draft(slot.clone())).on_close_request(move || {
                count.set(count.get() + 1);
                answer.get()
            }),
        );
        let quit = app.actions();
        let mut running = app
            .window(options, || Text::new("other"))
            .start()
            .expect("the app must start on the main thread");
        let [draft, other] = running.windows()[..] else {
            panic!("two windows")
        };
        let window = actions.borrow().clone().unwrap();

        window.request_close();
        quit.request_quit();
        assert!(running.pump());
        assert_eq!((running.windows().len(), asked.get()), (2, 2));
        running.request_close(other);
        assert_eq!(running.windows(), [draft], "no handler keeps the window");

        reply.set(CloseReply::Close);
        window.request_close();
        window.request_close();
        assert!(!running.pump());
        assert_eq!(asked.get(), 3);

        let app = App::new().settings_path(settings);
        let actions = app.actions();
        let mut running = app
            .window(WindowOptions::new("quit", 320.0, 240.0), || {
                Text::new("quit")
            })
            .start()
            .unwrap();
        assert!(
            running
                .menu_bar()
                .is_some_and(|menu| menu.menus().len() == 3)
        );
        #[cfg(any(target_os = "linux", windows))]
        {
            let window = running.windows()[0];
            let bar = running.host(window).unwrap().find("Menu bar");
            assert!(bar.is_none(), "standard items alone draw no bar");
        }
        actions.request_quit();
        assert!(!running.pump());
    }

    #[cfg(target_os = "linux")]
    pub fn system_theme(settings: &Path) {
        let app = App::new()
            .settings_path(settings)
            .window(WindowOptions::new("theme", 320.0, 240.0), || {
                Text::new("theme")
            });
        let system = app.system_appearance();
        let mut running = app.start().unwrap();
        if running.services().system_appearance().is_ok() {
            return;
        }
        assert_eq!(running.tokens().scheme, ColorScheme::Light);
        system.set(SystemAppearance {
            scheme: ColorScheme::Dark,
            ..SystemAppearance::default()
        });
        assert!(running.pump());
        assert_eq!(running.tokens().scheme, ColorScheme::Dark);
    }

    fn restored_frame(settings: &Path, saved: Option<Rect>) -> (Rect, Rect) {
        let mut running = App::new()
            .settings_path(settings)
            .scene(
                Scene::new(
                    WindowOptions::new("restore", 400.0, 300.0)
                        .minimum_size(Size::new(200.0, 150.0)),
                    || Text::new("restore"),
                )
                .restore_geometry("window.smoke"),
            )
            .start()
            .expect("the app must start on the main thread");
        let window = running.windows()[0];
        assert!(running.pump());
        let opened = running.native_window(window).unwrap().geometry().frame;
        if let Some(frame) = saved {
            let geometry = WindowGeometry {
                frame,
                zoomed: false,
                full_screen: false,
            };
            running
                .native_window(window)
                .unwrap()
                .set_geometry(&geometry)
                .unwrap();
        }
        let closed = running.native_window(window).unwrap().geometry().frame;
        running.close(window);
        assert!(!running.pump());
        (opened, closed)
    }

    fn near(a: Rect, b: Rect) -> bool {
        let positioned = choscorui::capabilities().backend != "wayland";
        (!positioned
            || ((a.origin.x - b.origin.x).abs() < 1.0 && (a.origin.y - b.origin.y).abs() < 1.0))
            && (a.size.width - b.size.width).abs() < 1.0
            && (a.size.height - b.size.height).abs() < 1.0
    }

    type Reported = (Option<WindowId>, ViewError);

    pub fn recovery_and_services(settings: &Path) {
        std::fs::write(settings, "not a settings file\n").unwrap();
        let errors: Rc<RefCell<Vec<Reported>>> = Rc::default();
        let seen = errors.clone();
        let logged = LogBuffer::new(4096);
        let mut running = App::new()
            .log(Log::new([(
                LogLevel::Trace,
                Box::new(logged.clone()) as Box<dyn LogSink>,
            )]))
            .settings_path(settings)
            .on_error(move |window, error| seen.borrow_mut().push((window, error.clone())))
            .window(WindowOptions::new("services", 320.0, 240.0), || {
                Text::new("services")
            })
            .start()
            .expect("the app must start on the main thread");
        assert!(running.pump());
        assert!(
            matches!(
                &errors.borrow()[..],
                [(None, ViewError::Storage(StorageError::Recovered { .. }))]
            ),
            "{:?}",
            errors.borrow()
        );
        let services = running.services().clone();
        #[cfg(target_os = "macos")]
        {
            let posted = services.post_notification(&SystemNotification::new(
                "com.choscor.smoke",
                "Smoke",
                "app smoke",
            ));
            if !choscorui::capabilities().notifications.is_supported() {
                assert!(
                    matches!(
                        posted,
                        Err(ServiceError::Unavailable {
                            service: Service::Notifications,
                            ..
                        })
                    ),
                    "{posted:?}"
                );
            }
        }
        if std::env::var_os("CHOSCORUI_RUN_MACOS_CLIPBOARD").is_some() {
            services.set_clipboard_text("choscorui app smoke").unwrap();
            assert_eq!(
                services.clipboard_text().unwrap().as_deref(),
                Some("choscorui app smoke")
            );
        }
        assert!(services.url_handler("not a url").is_err());
        #[cfg(target_os = "macos")]
        {
            let system = services.system_appearance().unwrap();
            assert_eq!(running.tokens().scheme, system.scheme);
            let window = running.windows()[0];
            let shown = running.native_window(window).unwrap().color_scheme();
            assert_eq!(shown, system.scheme);
        }
        for id in running.windows() {
            running.close(id);
        }
        assert!(!running.pump());
        drop(running);
        let records = logged.records();
        let messages: Vec<_> = records.iter().map(|r| r.message.as_str()).collect();
        assert_eq!(messages.first(), Some(&"app started"));
        assert_eq!(messages.last(), Some(&"app stopped"));
        let find = |message: &str| {
            let found = records.iter().find(|record| record.message == message);
            found.unwrap_or_else(|| panic!("no record {message}: {messages:?}"))
        };
        assert!(find("window opened").value("first_frame_ms").is_some());
        assert!(find("frame drawn").value("layout_ms").is_some());
        assert!(matches!(
            find("window closed").value("frames"),
            Some(LogValue::Integer(1..))
        ));
        assert!(records.iter().any(|r| r.target == "choscorui.view"));
    }

    fn runs(path: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    pub fn run_again(path: &Path) {
        let app = App::new().window(WindowOptions::new("Again", 200.0, 100.0), || Text::new("a"));
        let mut running = app.start().expect("the app must start");
        running.pump();
        let mut all = runs(path);
        let argument = std::env::args().nth(1).unwrap_or_default();
        all.push(format!("{} {argument}", std::process::id()));
        if all.len() == 1 {
            running.relaunch();
        } else {
            running.quit();
        }
        assert!(!running.pump());
        let whole = path.with_extension("part");
        std::fs::write(&whole, all.join("\n")).unwrap();
        std::fs::rename(whole, path).unwrap();
        running.finish().unwrap();
    }

    pub fn relaunch(folder: &Path) {
        let path = folder.join("runs.txt");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--kept")
            .env(super::RUNS, &path)
            .status()
            .unwrap();
        assert!(status.success());
        let deadline = Instant::now() + Duration::from_secs(20);
        while runs(&path).len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let all = runs(&path);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_ne!(all[0], all[1], "another process");
        assert!(all.iter().all(|run| run.ends_with(" --kept")), "{all:?}");
    }

    fn logged(path: &Path) -> AppContext {
        let file = LogFile::open(path, LogFileOptions::default()).unwrap();
        App::new()
            .log(Log::new([(
                LogLevel::Info,
                Box::new(file) as Box<dyn LogSink>,
            )]))
            .window(WindowOptions::new("Log", 200.0, 100.0), || Text::new("a"))
            .start()
            .expect("the app must start")
    }

    pub fn abort(path: &Path) -> ! {
        let mut running = logged(path);
        running.pump();
        std::process::abort();
    }

    pub fn crash(folder: &Path) {
        let path = folder.join("crash.log");
        assert_eq!(logged(&path).last_crash(), None);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env(super::CRASH, &path)
            .status()
            .unwrap();
        assert!(!status.success());
        let running = logged(&path);
        let crash = running.last_crash().expect("the last run crashed");
        assert_eq!(crash.panic, None);
        assert!(crash.records[0].contains("app started"), "{crash:?}");
        let usage = running
            .services()
            .app_usage()
            .expect("the system measures it");
        assert!(usage.memory > 1 << 20 && !usage.cpu.is_zero(), "{usage:?}");
        drop(running);
        assert_eq!(logged(&path).last_crash(), None, "it is reported once");
    }

    pub fn restore(settings: &Path) {
        let screens = screens();
        let main = screens[0];
        let placed = Rect::new(
            Point::new(main.origin.x + 40.0, main.origin.y + 60.0),
            Size::new(420.0, 310.0),
        );
        let (_, closed) = restored_frame(settings, Some(placed));
        let (reopened, _) = restored_frame(settings, None);
        assert!(near(reopened, closed), "{reopened:?} != {closed:?}");

        let away = Rect::new(Point::new(-100_000.0, -100_000.0), Size::new(420.0, 310.0));
        let (_, _) = restored_frame(settings, Some(away));
        let (fitted, _) = restored_frame(settings, None);
        assert!(
            screens
                .iter()
                .any(|screen| screen.intersection(fitted).is_some()),
            "{fitted:?} is on no screen of {screens:?}"
        );
    }

    fn screens() -> Vec<Rect> {
        let running = App::new().start().expect("the app must start");
        let screens = running.services().screens();
        screens.into_iter().map(|screen| screen.usable).collect()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn main() {}
