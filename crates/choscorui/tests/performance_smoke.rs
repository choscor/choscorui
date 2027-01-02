#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn main() {}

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
    let settings = std::env::temp_dir().join(format!(
        "choscorui-performance-smoke-{}.txt",
        std::process::id()
    ));
    smoke::each_change_reaches_the_screen_and_then_the_app_rests(&settings);
    smoke::closed_windows_leave_nothing_behind(&settings);
    let _ = std::fs::remove_file(settings);
    println!("performance smoke: ok");
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod smoke {
    use choscorui::compose::view::*;
    use choscorui::controls::ShortcutModifiers;
    use choscorui::core::{
        DesignTokens, ItemModel, Point, PointerEvent, SemanticAction, Size, StringListModel,
        WheelUnit, WindowOptions,
    };
    use choscorui::platform::NativeAccess;
    use choscorui::{App, AppContext, Scene, WindowId};
    use std::path::Path;
    use std::time::{Duration, Instant};

    const PATIENCE: Duration = Duration::from_secs(5);
    const ROWS: usize = 100_000;
    const LINES: usize = 200;
    const STEPS: usize = 20;
    const WINDOWS: usize = 10;
    const REST: Duration = Duration::from_secs(4);
    const IDLE_CPU_PERCENT: f64 = 1.0;

    struct Workspace;

    impl View for Workspace {
        fn body(&self, cx: &mut Cx) -> impl View {
            let rows = || {
                let names = (0..ROWS).map(|row| format!("Record {row:06} · Hà Nội"));
                Box::new(StringListModel::from_strings(names.collect::<Vec<_>>()))
                    as Box<dyn ItemModel>
            };
            let document = "Tiếng Việt, 中文, and English\n".repeat(LINES);
            let fill = || Frame::new().max_width(f64::INFINITY).height(240.0);
            VStack::new((
                List::new("Records", rows, cx.state(Vec::new()).binding()).frame(fill()),
                TextEditor::new("Document", cx.state(document).binding()).frame(fill()),
            ))
        }
    }

    fn paints(app: &mut AppContext, window: WindowId) -> usize {
        app.native_window(window).unwrap().paint_count()
    }

    fn painted(app: &mut AppContext, window: WindowId, before: usize, what: &str) {
        let deadline = Instant::now() + PATIENCE;
        while paints(app, window) <= before {
            assert!(Instant::now() < deadline, "{what} did not paint");
            assert!(app.pump(), "{what} keeps the app open");
        }
    }

    fn rest(app: &mut AppContext, duration: Duration) -> usize {
        let deadline = Instant::now() + duration;
        let mut wakes = 0;
        while Instant::now() < deadline {
            assert!(app.pump());
            wakes += 1;
        }
        wakes
    }

    fn measure(
        app: &mut AppContext,
        window: WindowId,
        what: &str,
        mut change: impl FnMut(&mut AppContext, usize),
    ) {
        let mut times = Vec::new();
        for step in 0..STEPS {
            let before = paints(app, window);
            let started = Instant::now();
            change(app, step);
            painted(app, window, before, what);
            times.push(started.elapsed());
        }
        times.sort();
        println!(
            "{what}: median {:?}, slowest {:?}",
            times[STEPS / 2],
            times[STEPS - 1]
        );
    }

    pub fn each_change_reaches_the_screen_and_then_the_app_rests(settings: &Path) {
        let app = App::new().settings_path(settings);
        let dark = app.runtime().property(false);
        let scheme = dark.clone();
        let mut app = app
            .tokens(move || {
                if scheme.get() {
                    DesignTokens::dark()
                } else {
                    DesignTokens::light()
                }
            })
            .on_error(|_, error| panic!("{error}"))
            .window(WindowOptions::new("Performance", 800.0, 600.0), || {
                Workspace
            })
            .start()
            .expect("the app must start on the main thread");
        let window = app.windows()[0];
        painted(&mut app, window, 0, "the first frame");

        let list = app.host(window).unwrap().find("Records").unwrap();
        let over = app.host(window).unwrap().tree().bounds(list).unwrap();
        measure(&mut app, window, "scroll", |app, _| {
            let event = PointerEvent::Wheel {
                position: over.center(),
                delta: Point::new(0.0, 50.0),
                unit: WheelUnit::Points,
            };
            let host = app.host(window).unwrap();
            host.pointer(event, ShortcutModifiers::default());
        });
        measure(&mut app, window, "theme", |app, step| {
            let tokens = if step % 2 == 0 {
                DesignTokens::dark()
            } else {
                DesignTokens::light()
            };
            dark.set(step % 2 == 0);
            let deadline = Instant::now() + PATIENCE;
            while app.tokens() != tokens {
                assert!(Instant::now() < deadline, "the theme did not change");
                assert!(app.pump());
            }
        });
        let actions = app.actions(window).unwrap();
        measure(&mut app, window, "resize", |_, step| {
            actions.resize(Size::new(700.0 + step as f64, 600.0));
        });
        let host = app.host(window).unwrap();
        let editor = host.find("Document").unwrap();
        assert!(host.perform(editor, SemanticAction::Focus, None));
        measure(&mut app, window, "type", |app, _| {
            assert!(app.host(window).unwrap().text("ă"));
        });

        assert!(
            app.host(window)
                .unwrap()
                .perform(list, SemanticAction::Focus, None)
        );
        rest(&mut app, Duration::from_secs(2));
        let (before, used) = (paints(&mut app, window), cpu(&app));
        for second in 1..=REST.as_secs() {
            let earlier = cpu(&app);
            let wakes = rest(&mut app, Duration::from_secs(1));
            let busy = cpu(&app) - earlier;
            println!("idle second {second}: {wakes} wakes, {busy:?} of processor time");
        }
        assert_eq!(paints(&mut app, window), before, "an idle window paints");
        let percent = 100.0 * (cpu(&app) - used).as_secs_f64() / REST.as_secs_f64();
        println!("idle: {percent:.2}% of a processor");
        assert!(percent <= IDLE_CPU_PERCENT, "idle use is {percent:.2}%");
    }

    fn cpu(app: &AppContext) -> Duration {
        app.services()
            .app_usage()
            .expect("the system measures it")
            .cpu
    }

    pub fn closed_windows_leave_nothing_behind(settings: &Path) {
        let mut app = App::new()
            .settings_path(settings)
            .stay_open()
            .start()
            .expect("the app must start on the main thread");
        for round in 0..2 {
            for index in 0..WINDOWS {
                let title = format!("Window {round}.{index}");
                let scene = Scene::new(WindowOptions::new(&title, 320.0, 200.0), || {
                    Text::new("Xin chào 世界")
                });
                let window = app.open(scene).unwrap();
                painted(&mut app, window, 0, &title);
            }
            assert_eq!(app.native_application().window_count(), WINDOWS);
            for window in app.windows() {
                app.close(window);
            }
            let deadline = Instant::now() + PATIENCE;
            while app.native_application().window_count() > 0 {
                assert!(Instant::now() < deadline, "a closed window is still open");
                assert!(app.pump());
            }
        }
    }
}
