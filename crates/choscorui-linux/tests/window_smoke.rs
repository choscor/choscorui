#![cfg(target_os = "linux")]

use choscorui_core::{
    Color, CursorShape, DisplayList, Image, Point, Rect, Size, Support, WindowCommand,
    WindowGeometry, WindowOptions,
};
use choscorui_linux::{Application, BackendKind, Error, Painter, WindowEvent, capabilities};
use std::time::{Duration, Instant};

fn enabled() -> bool {
    std::env::var("CHOSCORUI_RUN_LINUX_SMOKE").is_ok_and(|value| value == "1")
}

fn requested_backend() -> Option<BackendKind> {
    match std::env::var("CHOSCORUI_BACKEND").ok()?.as_str() {
        "wayland" => Some(BackendKind::Wayland),
        "x11" => Some(BackendKind::X11),
        _ => None,
    }
}

fn pump_until(application: &Application, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        application
            .dispatch_next_event(Duration::from_millis(20))
            .unwrap();
    }
    done()
}

fn check_painter(painter: Painter) {
    let gpu = capabilities().gpu_painting;
    if std::env::var("CHOSCORUI_PAINTER").is_ok_and(|value| value == "cairo") {
        assert_eq!(painter, Painter::Cairo);
        assert_eq!(gpu, Support::Unsupported);
    } else {
        assert_eq!(painter, Painter::Gles);
        assert_eq!(gpu, Support::Supported);
    }
}

#[test]
fn a_window_shows_paints_retitles_and_closes() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    if let Some(requested) = requested_backend() {
        assert_eq!(application.backend(), requested);
    }
    let window = application
        .create_window(WindowOptions::new("Smoke", 320.0, 200.0))
        .unwrap();
    check_painter(window.painter());
    window.show();
    let mut list = DisplayList::new();
    list.fill_rect(
        Rect::new(Point::new(10.0, 10.0), Size::new(50.0, 50.0)),
        Color::rgb8(40, 100, 200),
    );
    window.set_display_list(list);
    assert!(pump_until(&application, || window.paint_count() > 0));
    assert!(window.is_visible());
    assert!(window.content_size().width > 0.0);
    let image = window.capture().unwrap();
    let scale = window.backing_scale_factor();
    let at = ((20.0 * scale) as usize * image.width() as usize + (20.0 * scale) as usize) * 4;
    assert_eq!(&image.pixels()[at..at + 4], &[40, 100, 200, 255]);
    let events = window.take_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, WindowEvent::Resized { .. }))
    );
    let mut list = DisplayList::new();
    list.fill_rect(
        Rect::new(Point::new(20.0, 20.0), Size::new(50.0, 50.0)),
        Color::rgb8(200, 100, 40),
    );
    window.set_display_list(list);
    assert!(pump_until(&application, || window.paint_count() > 1));
    window.set_title("Renamed").unwrap();
    assert_eq!(window.title(), "Renamed");
    assert!(window.set_title("bad\0title").is_err());
    application.beep();
    application
        .dispatch_next_event(Duration::from_millis(10))
        .unwrap();
    assert_eq!(application.window_count(), 1);
    window.close();
    assert_eq!(application.window_count(), 0);
    application
        .dispatch_next_event(Duration::from_millis(10))
        .unwrap();
}

#[test]
fn a_window_repaints_each_change() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = application
        .create_window(WindowOptions::new("Repaint", 200.0, 120.0))
        .unwrap();
    check_painter(window.painter());
    window.show();
    for step in 0..6u8 {
        let mut list = DisplayList::new();
        list.fill_rect(
            Rect::new(Point::new(0.0, 0.0), Size::new(200.0, 120.0)),
            Color::WHITE,
        );
        list.fill_rect(
            Rect::new(
                Point::new(f64::from(step) * 20.0, 10.0),
                Size::new(15.0, 15.0),
            ),
            Color::rgb8(200, 40, 40),
        );
        let before = window.paint_count();
        window.set_display_list(list);
        assert!(pump_until(&application, || window.paint_count() > before));
    }
    check_painter(window.painter());
    window.close();
}

#[test]
fn posted_work_and_timers_run_on_the_ui_thread() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let poster = application.poster();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        poster.post(move || sender.send(1).unwrap()).unwrap();
    })
    .join()
    .unwrap();
    let fired = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = std::rc::Rc::clone(&fired);
    let _timer = application
        .schedule_repeating(Duration::from_millis(10), move || {
            counter.set(counter.get() + 1);
        })
        .unwrap();
    assert!(pump_until(&application, || fired.get() >= 3
        && receiver.try_recv().is_ok()));
    application
        .poster()
        .post(|| panic!("posted panic"))
        .unwrap();
    assert!(pump_until(&application, || application
        .posted_panic_count()
        == 1));
    let poster = application.poster();
    drop(application);
    assert!(poster.post(|| {}).is_err());
    assert!(poster.wake().is_err());
}

#[test]
fn a_wake_from_another_thread_ends_the_wait() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    while application
        .dispatch_next_event(Duration::from_millis(50))
        .unwrap()
    {}
    let poster = application.poster();
    let waker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        poster.wake().unwrap();
    });
    let started = std::time::Instant::now();
    while !application
        .dispatch_next_event(Duration::from_secs(20))
        .unwrap()
    {}
    assert!(started.elapsed() < Duration::from_secs(10));
    waker.join().unwrap();
}

#[test]
fn x11_geometry_round_trips_on_an_unmapped_window() {
    if !enabled() || requested_backend() != Some(BackendKind::X11) {
        return;
    }
    let application = Application::new().unwrap();
    assert_eq!(application.backend(), BackendKind::X11);
    let window = application
        .create_window(WindowOptions::new("Geometry", 320.0, 200.0))
        .unwrap();
    let placed = WindowGeometry {
        frame: Rect::new(Point::new(40.0, 30.0), Size::new(400.0, 300.0)),
        zoomed: true,
        full_screen: false,
    };
    window.set_geometry(&placed).unwrap();
    assert_eq!(window.geometry(), placed);
    let full_screen = WindowGeometry {
        zoomed: false,
        full_screen: true,
        ..placed
    };
    window.set_geometry(&full_screen).unwrap();
    assert_eq!(window.geometry(), full_screen);
    let mut resized = false;
    assert!(pump_until(&application, || {
        resized |= window.take_events().iter().any(|event| {
            matches!(event, WindowEvent::Resized { size, .. } if *size == Size::new(400.0, 300.0))
        });
        resized
    }));
    assert_eq!(window.content_size(), Size::new(400.0, 300.0));
    let screens = application.screens();
    let whole = Rect::new(Point::new(0.0, 0.0), Size::new(1280.0, 800.0));
    assert!(screens.iter().any(|screen| screen.frame == whole));
    assert!(screens[0].primary || screens.iter().all(|screen| !screen.primary));
    window.run(&WindowCommand::SetFullScreen(false)).unwrap();
    window.run(&WindowCommand::Center).unwrap();
    assert_eq!(
        window.state().frame,
        Rect::new(Point::new(440.0, 250.0), Size::new(400.0, 300.0))
    );
    assert_eq!(
        window.run(&WindowCommand::SetEdited(true)),
        Err(Error::Unsupported("the edited mark"))
    );
    window.set_cursor(CursorShape::IBeam).unwrap();
    let image = Image::from_fn(16, 16, |x, _| [255, 0, 0, if x < 8 { 255 } else { 128 }]);
    window
        .set_cursor(CursorShape::Custom {
            image,
            hotspot: Point::new(8.0, 8.0),
        })
        .unwrap();
    window.close();
    application
        .dispatch_next_event(Duration::from_millis(10))
        .unwrap();
}

const WITHOUT_DISPLAY: &str = "x11_without_a_display_fails_with_no_display";

#[test]
fn x11_without_a_display_fails_with_no_display() {
    let Some(case) = std::env::var_os("CHOSCORUI_TEST_DISPLAY_CASE") else {
        for case in ["unset", "missing"] {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    WITHOUT_DISPLAY,
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env("CHOSCORUI_TEST_DISPLAY_CASE", case)
                .env("CHOSCORUI_BACKEND", "x11")
                .env_remove("WAYLAND_DISPLAY");
            if case == "unset" {
                command.env_remove("DISPLAY");
            } else {
                command.env("DISPLAY", ":4321");
            }
            let status = command.status().unwrap();
            assert!(status.success(), "the {case} case failed: {status}");
        }
        return;
    };
    match Application::new() {
        Err(Error::NoDisplay(reason)) => assert!(!reason.is_empty(), "{case:?}"),
        Err(error) => panic!("{case:?}: unexpected error {error}"),
        Ok(_) => panic!("{case:?}: an application without a display server"),
    }
}

const SCALE: &str = "x11_scale_follows_the_physical_size_then_xft_dpi";

#[test]
fn x11_scale_follows_the_physical_size_then_xft_dpi() {
    if let Some(display) = std::env::var_os("CHOSCORUI_TEST_SCALE_DISPLAY") {
        let dpi = std::env::var("CHOSCORUI_TEST_SCALE_DPI").unwrap();
        check_scale(&display, dpi.parse().unwrap());
        return;
    }
    if !enabled() || requested_backend() != Some(BackendKind::X11) {
        return;
    }
    for dpi in ["192", "600"] {
        scale_on_private_xvfb(dpi);
    }
}

fn scale_on_private_xvfb(dpi: &str) {
    let number = (200..400)
        .map(|offset| offset + std::process::id() % 200)
        .find(|number| !std::path::Path::new(&format!("/tmp/.X{number}-lock")).exists())
        .unwrap();
    let display = format!(":{number}");
    let mut server = std::process::Command::new("Xvfb")
        .args([
            display.as_str(),
            "-screen",
            "0",
            "1280x800x24",
            "-dpi",
            dpi,
            "-extension",
            "RANDR",
            "-noreset",
            "-nolisten",
            "tcp",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let socket = format!("/tmp/.X11-unix/X{number}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !std::path::Path::new(&socket).exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([SCALE, "--exact", "--nocapture", "--test-threads=1"])
        .env("CHOSCORUI_TEST_SCALE_DISPLAY", &display)
        .env("CHOSCORUI_TEST_SCALE_DPI", dpi)
        .env("DISPLAY", &display)
        .env("CHOSCORUI_BACKEND", "x11")
        .env_remove("WAYLAND_DISPLAY")
        .status();
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(
        status.unwrap().success(),
        "the child on {display} at {dpi} DPI failed"
    );
}

fn check_scale(display: &std::ffi::OsStr, dpi: u32) {
    let physical = dpi == 192;
    if physical {
        merge_xft_dpi(display);
    }
    let scale = if physical { 2.0 } else { 1.0 };
    let application = Application::new().unwrap();
    assert_eq!(application.backend(), BackendKind::X11);
    let window = application
        .create_window(WindowOptions::new("Scale", 320.0, 200.0))
        .unwrap();
    window.show();
    assert!(pump_until(&application, || window.paint_count() > 0));
    assert_eq!(window.backing_scale_factor(), scale);
    assert_eq!(window.content_size(), Size::new(320.0, 200.0));
    let screens = application.screens();
    assert_eq!(screens.len(), 1);
    assert_eq!(screens[0].scale, scale);
    assert_eq!(
        screens[0].frame,
        Rect::new(
            Point::new(0.0, 0.0),
            Size::new(1280.0 / scale, 800.0 / scale)
        )
    );
    if physical {
        window.close();
        application
            .dispatch_next_event(Duration::from_millis(10))
            .unwrap();
        return;
    }
    window.take_events();
    merge_xft_dpi(display);
    let mut events = Vec::new();
    let resized = |event: &WindowEvent| {
        matches!(event, WindowEvent::Resized { size, scale }
            if *scale == 1.5 && *size == Size::new(320.0, 200.0))
    };
    assert!(pump_until(&application, || {
        events.extend(window.take_events());
        events.iter().any(resized)
    }));
    let changed = events
        .iter()
        .position(|event| matches!(event, WindowEvent::ScaleChanged { scale } if *scale == 1.5))
        .unwrap();
    assert!(changed < events.iter().position(resized).unwrap());
    assert_eq!(window.backing_scale_factor(), 1.5);
    assert_eq!(window.content_size(), Size::new(320.0, 200.0));
    window.close();
    application
        .dispatch_next_event(Duration::from_millis(10))
        .unwrap();
}

fn merge_xft_dpi(display: &std::ffi::OsStr) {
    let mut xrdb = std::process::Command::new("xrdb")
        .arg("-merge")
        .env("DISPLAY", display)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let mut input = xrdb.stdin.take().unwrap();
        input.write_all(b"Xft.dpi: 144\n").unwrap();
    }
    assert!(xrdb.wait().unwrap().success());
}
