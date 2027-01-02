#![cfg(windows)]

mod support;

use choscorui_core::{
    Color, CursorShape, DisplayList, DragEvent, DragFormat, DragItem, DragOperation,
    DragOperations, Image, Key, KeyEvent, Point, PointerButton, PointerEvent, Rect, Size,
    TextInputState, WindowCommand, WindowGeometry, WindowOptions, WindowStyle,
};
use choscorui_windows::{Application, Error, ImeEvent, Window, WindowEvent, capabilities};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use support::{Hand, center};

const LETTER_A: u32 = 0x41;

fn enabled() -> bool {
    std::env::var("CHOSCORUI_RUN_WINDOWS_SMOKE").is_ok_and(|value| value == "1")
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

fn square(x: f64, color: Color) -> DisplayList {
    let mut list = DisplayList::new();
    list.fill_rect(Rect::from_xywh(0.0, 0.0, 2000.0, 2000.0), Color::WHITE);
    list.fill_rect(Rect::from_xywh(x, 10.0, 50.0, 50.0), color);
    list
}

fn shown(application: &Application, title: &str) -> Window {
    let window = application
        .create_window(WindowOptions::new(title, 320.0, 200.0))
        .unwrap();
    window.show();
    window.set_display_list(square(10.0, Color::rgb8(40, 100, 200)));
    assert!(pump_until(application, || window.paint_count() > 0));
    window
}

#[test]
fn a_window_shows_paints_retitles_and_closes() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "Smoke");
    assert_eq!(capabilities().backend, "windows");
    assert!(window.is_visible());
    assert!(application.has_visible_windows());
    assert_eq!(window.content_size(), Size::new(320.0, 200.0));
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
    for step in 1..6 {
        let before = window.paint_count();
        window.set_display_list(square(f64::from(step) * 20.0, Color::BLACK));
        assert!(pump_until(&application, || window.paint_count() > before));
    }
    let before = window.paint_count();
    let mut blurred = square(60.0, Color::BLACK);
    blurred
        .backdrop_blur(Rect::from_xywh(0.0, 0.0, 320.0, 200.0), 0.0, 4.0)
        .unwrap();
    window.set_display_list(blurred);
    assert!(
        pump_until(&application, || window.paint_count() > before),
        "a window paints a backdrop blur"
    );
    window.set_title("Renamed").unwrap();
    assert_eq!(window.title(), "Renamed");
    assert_eq!(window.set_title("bad\0title"), Err(Error::InvalidTitle));
    assert_eq!(application.window_count(), 1);
    window.close();
    assert_eq!(application.window_count(), 0);
    assert_eq!(window.set_title("late"), Err(Error::Closed));
    application
        .dispatch_next_event(Duration::from_millis(10))
        .unwrap();
}

#[test]
fn posted_work_and_timers_run_and_a_wake_ends_the_wait() {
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
    let fired = Rc::new(Cell::new(0));
    let counter = Rc::clone(&fired);
    let timer = application
        .schedule_repeating(Duration::from_millis(10), move || {
            counter.set(counter.get() + 1);
        })
        .unwrap();
    assert!(pump_until(&application, || fired.get() >= 3
        && receiver.try_recv().is_ok()));
    drop(timer);
    while application
        .dispatch_next_event(Duration::from_millis(50))
        .unwrap()
    {}
    let poster = application.poster();
    let waker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        poster.wake().unwrap();
    });
    let started = Instant::now();
    while !application
        .dispatch_next_event(Duration::from_secs(20))
        .unwrap()
    {}
    assert!(started.elapsed() < Duration::from_secs(10));
    waker.join().unwrap();
    let poster = application.poster();
    drop(application);
    assert!(poster.post(|| {}).is_err());
}

#[test]
fn geometry_round_trips_before_and_after_the_window_shows() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let screen = application.screens().remove(0);
    assert!(screen.primary);
    assert!(screen.usable.size.height <= screen.frame.size.height);
    let origin = screen.usable.origin;
    let normal = WindowGeometry {
        frame: Rect::from_xywh(origin.x + 40.0, origin.y + 30.0, 400.0, 300.0),
        zoomed: false,
        full_screen: false,
    };
    let window = application
        .create_window(WindowOptions::new("Geometry", 320.0, 200.0))
        .unwrap();
    let states = [(false, false), (true, false), (false, false), (false, true)];
    for show in [false, true] {
        if show {
            window.show();
            window.set_display_list(square(0.0, Color::BLACK));
            assert!(pump_until(&application, || window.paint_count() > 0));
        }
        for (zoomed, full_screen) in states {
            let wanted = WindowGeometry {
                zoomed,
                full_screen,
                ..normal
            };
            window.set_geometry(&wanted).unwrap();
            assert_eq!(window.geometry(), wanted, "shown: {show}");
        }
    }
    assert_eq!(window.content_size(), screen.frame.size);
    window.run(&WindowCommand::SetFullScreen(false)).unwrap();
    assert_eq!(window.state().frame, normal.frame);
    window.run(&WindowCommand::Center).unwrap();
    let center = window.state().frame.center();
    assert!((center.x - screen.usable.center().x).abs() <= 1.0);
    window
        .run(&WindowCommand::SetContentSize(Size::new(500.0, 350.0)))
        .unwrap();
    assert_eq!(window.content_size(), Size::new(500.0, 350.0));
    let limited = WindowStyle {
        maximum: Some(Size::new(450.0, 320.0)),
        ..WindowStyle::default()
    };
    window.run(&WindowCommand::Restyle(limited)).unwrap();
    assert_eq!(window.content_size(), Size::new(450.0, 320.0));
    assert_eq!(
        window.run(&WindowCommand::SetEdited(true)),
        Err(Error::Unsupported("the edited mark"))
    );
}

#[test]
fn minimizing_hides_the_content_until_the_window_returns() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "Minimize");
    window.take_events();
    window.run(&WindowCommand::Minimize).unwrap();
    assert!(window.state().minimized);
    let painted = window.paint_count();
    window.set_display_list(square(70.0, Color::BLACK));
    for _ in 0..3 {
        application.dispatch_next_event(Duration::ZERO).unwrap();
    }
    assert_eq!(window.paint_count(), painted);
    assert!(window.take_events().contains(&WindowEvent::Occluded(true)));
    window.run(&WindowCommand::Restore).unwrap();
    assert!(!window.state().minimized);
    assert!(pump_until(&application, || window.paint_count() > painted));
    assert!(window.take_events().contains(&WindowEvent::Occluded(false)));
}

#[test]
fn pointer_and_keyboard_messages_become_events() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "Input");
    window.set_text_input_state(TextInputState {
        active: true,
        ..TextInputState::default()
    });
    window.take_events();
    let position = Point::new(30.0, 20.0);
    for _ in 0..2 {
        window.simulate_pointer(position, Some(true)).unwrap();
        window.simulate_pointer(position, Some(false)).unwrap();
    }
    window.simulate_key(LETTER_A, true).unwrap();
    window.simulate_key(LETTER_A, false).unwrap();
    let mut events = Vec::new();
    assert!(pump_until(&application, || {
        events.extend(window.take_events());
        events.iter().any(|event| {
            matches!(
                event,
                WindowEvent::Key {
                    event: KeyEvent::Up { .. },
                    ..
                }
            )
        })
    }));
    let button = PointerButton::Primary;
    let presses: Vec<u32> = events
        .iter()
        .filter_map(|event| match event {
            WindowEvent::Pointer { event, details, .. }
                if *event == PointerEvent::Down { position, button } =>
            {
                Some(details.click_count)
            }
            _ => None,
        })
        .collect();
    assert_eq!(presses, [1, 2]);
    let key = Key::Character('a');
    assert!(events.iter().any(|event| matches!(
        event,
        WindowEvent::Key { event: KeyEvent::Down { key: pressed, repeat: false }, .. }
            if *pressed == key
    )));
    assert!(events.contains(&WindowEvent::Ime(ImeEvent::CommitText {
        text: "a".to_owned(),
        replacement_utf16: None,
    })));
}

#[test]
fn a_title_bar_press_does_not_stop_the_application() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "Move");
    let fired = Rc::new(Cell::new(0));
    let counter = Rc::clone(&fired);
    let _timer = application
        .schedule_repeating(Duration::from_millis(10), move || {
            counter.set(counter.get() + 1);
        })
        .unwrap();
    window.run(&WindowCommand::BeginDrag).unwrap();
    assert!(pump_until(&application, || fired.get() >= 5));
    let painted = window.paint_count();
    window.set_display_list(square(90.0, Color::BLACK));
    assert!(pump_until(&application, || window.paint_count() > painted));
    window.close();
    let other = shown(&application, "After");
    assert!(other.is_visible());
    assert_eq!(application.callback_panic_count(), 0);
}

#[test]
fn an_application_can_end_inside_a_move() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "End");
    window.run(&WindowCommand::BeginDrag).unwrap();
    for _ in 0..5 {
        application
            .dispatch_next_event(Duration::from_millis(5))
            .unwrap();
    }
    drop(application);
    drop(window);
    let application = Application::new().unwrap();
    shown(&application, "Again");
}

#[test]
fn a_modal_window_blocks_the_others_until_it_ends() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let owner = shown(&application, "Owner");
    let dialog = application
        .create_window(WindowOptions::new("Dialog", 200.0, 100.0))
        .unwrap();
    let session = application.begin_modal(&dialog);
    owner.take_events();
    let clicks = |window: &Window| {
        for down in [true, false] {
            window
                .simulate_pointer(Point::new(5.0, 5.0), Some(down))
                .unwrap();
        }
        for _ in 0..5 {
            application
                .dispatch_next_event(Duration::from_millis(5))
                .unwrap();
        }
        window.take_events().iter().any(|event| {
            matches!(
                event,
                WindowEvent::Pointer {
                    event: PointerEvent::Down { .. },
                    ..
                }
            )
        })
    };
    assert!(!clicks(&owner));
    drop(session);
    dialog.close();
    assert!(clicks(&owner));
}

#[test]
fn a_popup_opens_at_its_anchor_without_taking_the_focus() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = shown(&application, "Popup owner");
    let anchor = Rect::from_xywh(20.0, 30.0, 1.0, 1.0);
    let popup = window.open_popup(anchor, Size::new(120.0, 80.0)).unwrap();
    popup.show();
    popup.set_display_list(square(0.0, Color::BLACK));
    assert!(pump_until(&application, || popup.paint_count() > 0));
    assert!(!popup.is_focused());
    assert_eq!(popup.content_size(), Size::new(120.0, 80.0));
    assert_eq!(popup.state().frame.size, Size::new(120.0, 80.0));
    window.run(&WindowCommand::BeginDrag).unwrap();
    assert!(pump_until(&application, || {
        popup.take_events().contains(&WindowEvent::Closing)
    }));
}

#[test]
fn cursors_take_system_shapes_and_images() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = application
        .create_window(WindowOptions::new("Cursor", 100.0, 100.0))
        .unwrap();
    window.set_cursor(CursorShape::IBeam).unwrap();
    let image = Image::from_fn(17, 16, |x, _| [255, 0, 0, if x < 8 { 255 } else { 128 }]);
    let custom = |x| CursorShape::Custom {
        image: image.clone(),
        hotspot: Point::new(x, 8.0),
    };
    window.set_cursor(custom(8.0)).unwrap();
    assert_eq!(window.set_cursor(custom(90.0)), Err(Error::InvalidCursor));
}

#[test]
fn a_drag_between_two_windows_drops_its_items() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let [source, target] = ["Source", "Target"].map(|title| shown(&application, title));
    for (window, x) in [(&source, 40.0), (&target, 440.0)] {
        let frame = Rect::from_xywh(x, 40.0, 340.0, 240.0);
        window.run(&WindowCommand::SetFrame(frame)).unwrap();
    }
    target
        .accept_drops(&[DragFormat::Text], DragOperations::ALL)
        .unwrap();
    let hand = Hand;
    hand.press_at(center(&source));
    let pressed = |event: &WindowEvent| {
        matches!(
            event,
            WindowEvent::Pointer {
                event: PointerEvent::Down { .. },
                ..
            }
        )
    };
    assert!(pump_until(&application, || source
        .take_events()
        .iter()
        .any(pressed)));
    let items = [DragItem::Text("Xin chào".into())];
    let preview = source
        .capture_region(Rect::from_xywh(0.0, 0.0, 40.0, 40.0))
        .unwrap();
    source
        .begin_drag(&items, DragOperations::ALL, Some(&preview))
        .unwrap();
    let (mut entered, mut dropped, mut ended) = (false, None, None);
    let mut step = 0;
    let arrived = pump_until(&application, || {
        step += 1;
        hand.move_to(Point::new(
            center(&target).x + f64::from(step % 8),
            center(&target).y,
        ));
        for event in target.take_events() {
            match event {
                WindowEvent::Drag(DragEvent::Enter { formats, .. }) => {
                    assert_eq!(formats, [DragFormat::Text]);
                    entered = true;
                    hand.release();
                }
                WindowEvent::Drag(DragEvent::Drop {
                    items, operation, ..
                }) => dropped = Some((items, operation)),
                _ => {}
            }
        }
        ended = ended.or(source.take_events().iter().find_map(|event| match event {
            WindowEvent::DragEnded(operation) => Some(*operation),
            _ => None,
        }));
        ended.is_some()
    });
    hand.release();
    assert!(entered && arrived, "entered: {entered}, ended: {arrived}");
    assert_eq!(dropped, Some((items.to_vec(), DragOperation::Move)));
    assert_eq!(ended, Some(DragOperation::Move));
}
