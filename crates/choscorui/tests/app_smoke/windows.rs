use choscorui::compose::view::*;
use choscorui::core::{SemanticAction, Size, WindowCommand, WindowOptions, WindowState};
use choscorui::{App, AppContext, AppError, Scene, WindowEnv, WindowId};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn options(title: &str) -> WindowOptions {
    WindowOptions::new(title, 320.0, 200.0)
}

fn start(settings: &Path, app: App) -> AppContext {
    app.settings_path(settings)
        .start()
        .expect("the app must start on the main thread")
}

fn until(app: &mut AppContext, what: &str, done: impl Fn(&AppContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(app) {
        assert!(Instant::now() < deadline, "timed out: {what}");
        assert!(app.pump(), "the app stays open: {what}");
    }
}

fn state(app: &AppContext, window: WindowId) -> WindowState {
    app.state(window).unwrap()
}

pub fn run(settings: &Path) {
    a_view_controls_its_window_and_sees_the_result(settings);
    a_view_opens_one_settings_window(settings);
    a_child_window_closes_with_its_parent(settings);
    a_tray_app_stays_open_without_windows(settings);
    a_window_with_limits_that_contradict_does_not_open(settings);
    #[cfg(any(target_os = "linux", windows))]
    a_window_shows_the_theme_background(settings);
}

#[cfg(any(target_os = "linux", windows))]
fn a_window_shows_the_theme_background(settings: &Path) {
    use choscorui::core::{Color, ColorRole, DesignTokens};
    use choscorui::platform::NativeAccess;

    fn bottom_middle(app: &mut AppContext, window: WindowId) -> [u8; 4] {
        let image = app.native_window(window).unwrap().capture().unwrap();
        let (width, height) = (image.width() as usize, image.height() as usize);
        let at = ((height - 10) * width + width / 2) * 4;
        image.pixels()[at..at + 4].try_into().unwrap()
    }

    let app = App::new();
    let background = app.runtime().property(Color::rgb8(10, 120, 200));
    let painted = background.clone();
    let app = app
        .tokens(move || {
            let mut tokens = DesignTokens::light();
            tokens.palette.set(ColorRole::Background, painted.get());
            tokens
        })
        .window(options("Filled"), || Text::new("Filled"));
    let mut app = start(settings, app);
    let window = app.active().unwrap();
    until(&mut app, "the window shows", |app| {
        state(app, window).visible
    });
    assert_eq!(bottom_middle(&mut app, window), [10, 120, 200, 255]);
    background.set(Color::rgb8(200, 90, 30));
    app.pump();
    assert_eq!(bottom_middle(&mut app, window), [200, 90, 30, 255]);
}

fn a_view_controls_its_window_and_sees_the_result(settings: &Path) {
    struct Page(Rc<RefCell<Vec<WindowState>>>);

    impl View for Page {
        fn body(&self, cx: &mut Cx) -> impl View {
            let (window, seen) = (cx.env().window().clone(), self.0.clone());
            cx.effect(move || seen.borrow_mut().push(window.state()));
            Text::new("Page")
        }
    }

    let seen: Rc<RefCell<Vec<WindowState>>> = Rc::default();
    let states = seen.clone();
    let limited = options("Page").maximum_size(Size::new(600.0, 500.0));
    let app = App::new().window(limited, move || Page(states.clone()));
    let mut app = start(settings, app);
    let page = app.active().unwrap();
    until(&mut app, "the window shows", |app| state(app, page).visible);
    let window = app.actions(page).unwrap();
    window.resize(Size::new(500.0, 400.0));
    until(&mut app, "the window resizes", |app| {
        state(app, page).content == Size::new(500.0, 400.0)
    });
    assert_eq!(seen.borrow().last(), app.state(page).as_ref());
    #[cfg(any(target_os = "linux", windows))]
    {
        window.resize(Size::new(900.0, 900.0));
        until(&mut app, "the maximum limits the size", |app| {
            state(app, page).content == Size::new(600.0, 500.0)
        });
        let steps: &[bool] = match choscorui::capabilities().backend {
            "wayland" | "windows" => &[true, false],
            _ => &[],
        };
        for &full_screen in steps {
            window.set_full_screen(full_screen);
            until(&mut app, "full screen follows", |app| {
                state(app, page).full_screen == full_screen
            });
        }
    }
    for command in [WindowCommand::Hide, WindowCommand::Show] {
        let visible = command == WindowCommand::Show;
        window.run(command);
        until(&mut app, "the window hides and shows", |app| {
            state(app, page).visible == visible
        });
    }
}

fn a_view_opens_one_settings_window(settings: &Path) {
    struct Opener;

    impl View for Opener {
        fn body(&self, cx: &mut Cx) -> impl View {
            let env = cx.env().clone();
            Button::new("Settings", move || {
                let scene = Scene::new(options("Settings"), || Text::new("Settings"));
                assert!(env.open_window(scene.id("settings")));
            })
        }
    }

    let mut app = start(settings, App::new().window(options("Main"), || Opener));
    let main = app.active().unwrap();
    for _ in 0..2 {
        let host = app.host(main).unwrap();
        let button = host.find("Settings").unwrap();
        assert!(host.perform(button, SemanticAction::Activate, None));
        app.pump();
    }
    let [_, opened] = app.windows()[..] else {
        panic!("one settings window")
    };
    assert_eq!(app.title(opened).as_deref(), Some("Settings"));
}

fn a_child_window_closes_with_its_parent(settings: &Path) {
    let app = App::new().window(options("Main"), || Text::new("Main"));
    let mut app = start(settings, app);
    let main = app.active().unwrap();
    let child = |title: &str| Scene::new(options(title), || Text::new("Child"));
    let palette = app
        .open(child("Palette").child_of(main).start_hidden())
        .unwrap();
    app.pump();
    assert!(!state(&app, palette).visible, "the palette waits");
    app.actions(palette).unwrap().run(WindowCommand::Show);
    until(&mut app, "the palette shows", |app| {
        state(app, palette).visible
    });
    assert_eq!(app.modal_over(main), None);
    let modal = app.open(child("Modal").modal_to(main)).unwrap();
    assert_eq!(app.modal_over(main), Some(modal));
    app.open(child("Nested").child_of(palette)).unwrap();
    app.pump();
    app.close(modal);
    assert_eq!(app.modal_over(main), None);
    app.close(main);
    assert_eq!(app.windows(), []);
}

fn a_tray_app_stays_open_without_windows(settings: &Path) {
    let app = App::new()
        .stay_open()
        .window(options("Main"), || Text::new("Main"));
    let mut app = start(settings, app);
    app.close(app.active().unwrap());
    assert!(app.pump());
    app.reopen();
    assert!(app.pump());
    assert_eq!(app.windows().len(), 1);
    app.quit();
    assert!(!app.pump());
}

fn a_window_with_limits_that_contradict_does_not_open(settings: &Path) {
    let mut app = start(settings, App::new());
    let bad = options("Bad")
        .minimum_size(Size::new(300.0, 300.0))
        .maximum_size(Size::new(100.0, 100.0));
    let scene = Scene::new(bad, || Text::new("Bad"));
    assert!(matches!(
        app.open(scene),
        Err(AppError::InvalidWindowOptions)
    ));
}
