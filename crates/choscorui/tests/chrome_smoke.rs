#[cfg(target_os = "linux")]
fn main() {
    if std::env::var("CHOSCORUI_RUN_LINUX_SMOKE").is_ok_and(|value| value == "1") {
        match choscorui::capabilities().backend {
            "wayland" => {
                smoke::run();
                smoke::drag_and_drop();
            }
            "x11" => smoke::run_x11(),
            _ => return,
        }
        println!("chrome smoke: ok");
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod smoke {
    use choscorui::compose::view::*;
    use choscorui::controls::{ControlKind, ShortcutModifiers, Slot, StyleQuery, Styles};
    use choscorui::core::{
        DesignTokens, DragFormat, DragItem, Insets, MenuCommandId, MenuEntry, MenuItemState,
        MenuSpec, Point, Rect, WindowOptions,
    };
    use choscorui::platform::{ContextMenu, NativeAccess, Timer};
    use choscorui::{App, AppContext, CloseReply, WindowId};
    use std::cell::{Cell, RefCell};
    use std::process::Command;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    const Q: u32 = 16;
    const ENTER: u32 = 28;
    const CTRL: u32 = 29;
    const F: u32 = 33;
    const K: u32 = 37;
    const ALT: u32 = 56;
    const F10: u32 = 68;
    const END: u32 = 107;
    const DOWN: u32 = 108;
    const LEFT_BUTTON: u32 = 272;
    const RIGHT_BUTTON: u32 = 273;

    const ORIGIN: Point = Point::new(100.0, 100.0);
    const SCREEN_HEIGHT: f64 = 800.0;

    pub fn run() {
        let app = App::new();
        let count = app.runtime().property(0_u32);
        let counted = count.clone();
        let asked = Rc::new(Cell::new(0));
        let count_asked = asked.clone();
        let ctrl = ShortcutModifiers {
            command: true,
            ..ShortcutModifiers::default()
        };
        let menu = CommandMenu::new("File", move |_: &Env| {
            let counted = counted.clone();
            vec![
                MenuChoice::action("Count", move || counted.set(counted.get() + 1))
                    .keyboard_shortcut('k', ctrl),
            ]
        });
        let mut running = app
            .commands(move || vec![CommandMenu::app(), menu.clone(), CommandMenu::window()])
            .on_quit_request(move || {
                count_asked.set(count_asked.get() + 1);
                CloseReply::Keep
            })
            .window(WindowOptions::new("Chrome", 400.0, 300.0), || {
                Text::new("content")
            })
            .start()
            .expect("the app must start");
        let window = running.windows()[0];
        pump_until(&mut running, |running| {
            running.native_window(window).unwrap().is_visible()
        });
        place("Chrome", &mut running);
        let csd = !running
            .native_window(window)
            .unwrap()
            .has_server_decorations();

        let file = bounds(&mut running, window, "File");
        if csd {
            let close = bounds(&mut running, window, "Close");
            assert!(file.origin.y >= close.max_y(), "{file:?} {close:?}");
            assert!(
                close.max_x() > 380.0,
                "the buttons are at the edge: {close:?}"
            );
            assert!(bounds(&mut running, window, "Minimize").size.width > 0.0);
        } else {
            let host = running.host(window).unwrap();
            assert!(host.find("Close").is_none(), "one title bar");
            let margin = running.native_window(window).unwrap().frame_margin();
            assert_eq!(margin, Insets::default());
        }
        let bar = bounds(&mut running, window, "Menu bar");
        assert_eq!((bar.origin.x, bar.size.width), (0.0, 400.0));
        let content = bounds(&mut running, window, "content");
        assert!(
            content.origin.y > file.max_y(),
            "the content is below the bars"
        );

        click(&mut running, content.center());
        chord(&mut running, &[CTRL, K]);
        assert_eq!(count.get(), 1, "Ctrl+K runs the command");

        click(&mut running, file.center());
        let item = bounds(&mut running, window, "Count");
        assert!(item.max_y() <= 300.0, "the menu shows in the window");
        click(&mut running, item.center());
        assert_eq!(count.get(), 2, "a click runs the command");

        chord(&mut running, &[ALT, F]);
        chord(&mut running, &[ENTER]);
        assert_eq!(count.get(), 3, "Alt+F, Enter runs the command");

        chord(&mut running, &[F10]);
        chord(&mut running, &[DOWN]);
        chord(&mut running, &[ENTER]);
        assert_eq!(count.get(), 4, "F10, ArrowDown, Enter runs the command");

        chord(&mut running, &[CTRL, Q]);
        assert_eq!(asked.get(), 1, "Ctrl+Q asks the app");

        for full_screen in [true, false] {
            choose(&mut running, window, "Window");
            choose(&mut running, window, "Toggle Full Screen");
            pump_until(&mut running, |running| {
                let native = running.native_window(window).unwrap();
                native.geometry().full_screen == full_screen
            });
            pump(&mut running, Duration::from_millis(300));
        }
        place("Chrome", &mut running);

        context_menus(&mut running, window);
        if csd {
            title_bar(&mut running, window);
        }
    }

    pub fn drag_and_drop() {
        let heard: Rc<RefCell<Vec<String>>> = Rc::default();
        let (dropped, ended) = (heard.clone(), heard.clone());
        let mut running = App::new()
            .window(WindowOptions::new("Drag", 300.0, 300.0), move || {
                let (dropped, ended) = (dropped.clone(), ended.clone());
                VStack::new((
                    Text::new("card")
                        .frame(Frame::size(200.0, 60.0))
                        .draggable(|| vec![DragItem::Text("note".to_owned())])
                        .on_drag_ended(move |operation| {
                            ended.borrow_mut().push(format!("ended {operation:?}"));
                        }),
                    Text::new("bin").frame(Frame::size(200.0, 60.0)).on_drop(
                        &[DragFormat::Text],
                        move |drop| {
                            dropped.borrow_mut().push(format!("{:?}", drop.items));
                        },
                    ),
                ))
            })
            .start()
            .unwrap();
        let window = running.windows()[0];
        pump_until(&mut running, |running| {
            running.native_window(window).unwrap().is_visible()
        });
        place("Drag", &mut running);
        let card = bounds(&mut running, window, "card").center();
        let bin = bounds(&mut running, window, "bin").center();
        for (to, expected) in [
            (Point::new(150.0, 290.0), vec!["ended None"]),
            (bin, vec!["[Text(\"note\")]", "ended Move"]),
        ] {
            let (from, to) = (screen(card), screen(to));
            virtual_input(&format!("move {} {}", from.x, from.y));
            virtual_input(&format!("button {LEFT_BUTTON} 1"));
            for step in [0.2, 0.6, 1.0] {
                let y = (from.y + (to.y - from.y) * step).round();
                virtual_input(&format!("move {} {y}", to.x));
                pump(&mut running, Duration::from_millis(100));
            }
            virtual_input(&format!("button {LEFT_BUTTON} 0"));
            pump(&mut running, Duration::from_millis(300));
            assert_eq!(heard.take(), expected);
        }
    }

    fn context_menus(running: &mut AppContext, window: WindowId) {
        let command =
            |id, title: &str| MenuEntry::command(MenuCommandId(id), MenuItemState::new(title));
        let menu = ContextMenu::new(MenuSpec::new(
            "Edit",
            vec![command(1, "Alpha"), command(2, "Beta")],
        ))
        .unwrap();
        let at = Point::new(50.0, 80.0);

        press_in_window(running, at);
        later(&[
            "key 108 1",
            "key 108 0",
            "key 108 1",
            "key 108 0",
            "key 28 1",
            "key 28 0",
        ]);
        let chosen = running.show_context_menu(window, &menu, at);
        assert_eq!(chosen, Some(MenuCommandId(2)));
        assert_eq!(menu.take_activations(), vec![MenuCommandId(2)]);

        press_in_window(running, at);
        later(&["key 1 1", "key 1 0"]);
        assert_eq!(running.show_context_menu(window, &menu, at), None);

        press_in_window(running, at);
        later(&["move 1000 700", "button 272 1", "button 272 0"]);
        assert_eq!(running.show_context_menu(window, &menu, at), None);
        assert!(menu.take_activations().is_empty());

        let long = ContextMenu::new(MenuSpec::new(
            "Long",
            (1..=60)
                .map(|id| command(id, &format!("Row {id}")))
                .collect(),
        ))
        .unwrap();
        let bottom = SCREEN_HEIGHT - 6.0;
        let x = screen(at).x + 20.0;
        press_in_window(running, at);
        later(&[
            &format!("key {END} 1"),
            &format!("key {END} 0"),
            &format!("move {x} {bottom}"),
            "button 272 1",
            "button 272 0",
        ]);
        assert_eq!(
            running.show_context_menu(window, &long, at),
            Some(MenuCommandId(60))
        );
    }

    pub fn run_x11() {
        let app = App::new();
        let mut running = app
            .window(WindowOptions::new("Chrome", 400.0, 300.0), || {
                Text::new("content")
            })
            .start()
            .expect("the app must start");
        let window = running.windows()[0];
        pump_until(&mut running, |running| {
            running.native_window(window).unwrap().is_visible()
        });
        pump(&mut running, Duration::from_millis(300));
        let origin = running
            .native_window(window)
            .unwrap()
            .geometry()
            .frame
            .origin;
        let command =
            |id, title: &str| MenuEntry::command(MenuCommandId(id), MenuItemState::new(title));
        let menu = ContextMenu::new(MenuSpec::new(
            "Edit",
            vec![command(1, "Alpha"), command(2, "Beta")],
        ))
        .unwrap();
        let at = Point::new(50.0, 80.0);
        let styles = Styles::new();
        let tokens = DesignTokens::light();
        let style = |slot| styles.resolve(&tokens, StyleQuery::new(ControlKind::Menu, slot));
        let (item, panel) = (style(Slot::Item), style(Slot::Root));
        let row = item
            .min_height
            .max(item.text.line_height + item.padding.vertical());
        let beta = Point::new(
            origin.x + at.x + 20.0,
            origin.y + at.y + 1.0 + panel.padding.block_start + row * 1.5,
        );

        let input = click_later(&running, beta);
        let chosen = running.show_context_menu(window, &menu, at);
        drop(input);
        assert_eq!(chosen, Some(MenuCommandId(2)));
        assert_eq!(menu.take_activations(), vec![MenuCommandId(2)]);

        let input = click_later(&running, Point::new(1000.0, 700.0));
        assert_eq!(running.show_context_menu(window, &menu, at), None);
        drop(input);
        assert!(menu.take_activations().is_empty());
        assert!(running.pump(), "the window stays open");
    }

    fn click_later(running: &AppContext, point: Point) -> Timer {
        let application = running.native_application();
        let sender = application
            .create_window(WindowOptions::new("Input", 10.0, 10.0))
            .unwrap();
        application
            .schedule_once(Duration::from_millis(500), move || {
                sender.simulate_pointer(point, Some(true)).unwrap();
                sender.simulate_pointer(point, Some(false)).unwrap();
            })
            .unwrap()
    }

    fn title_bar(running: &mut AppContext, window: WindowId) {
        let before = sway_rect("Chrome").origin.x;
        let title = bounds(running, window, "Chrome");
        let start = screen(Point::new(title.origin.x + 40.0, title.center().y));
        virtual_input(&format!("move {} {}", start.x, start.y));
        pump(running, Duration::from_millis(100));
        virtual_input(&format!("button {LEFT_BUTTON} 1"));
        pump(running, Duration::from_millis(100));
        for step in 1..=6 {
            let x = start.x + f64::from(step) * 10.0;
            virtual_input(&format!("move {x} {}", start.y));
            pump(running, Duration::from_millis(60));
        }
        virtual_input(&format!("button {LEFT_BUTTON} 0"));
        pump(running, Duration::from_millis(300));
        let after = sway_rect("Chrome").origin.x;
        assert!(
            after > before,
            "the drag moves the window: {before} -> {after}"
        );
        place("Chrome", running);
        frame(running, window);
        place("Chrome", running);

        let close = bounds(running, window, "Close");
        let deadline = Instant::now() + Duration::from_secs(5);
        let center = screen(close.center());
        virtual_input(&format!("move {} {}", center.x, center.y));
        virtual_input(&format!("button {LEFT_BUTTON} 1"));
        virtual_input(&format!("button {LEFT_BUTTON} 0"));
        while running.pump() {
            assert!(Instant::now() < deadline, "Close closes the window");
        }
    }

    fn frame(running: &mut AppContext, window: WindowId) {
        let size = running.native_window(window).unwrap().content_size();
        let margin = running.native_window(window).unwrap().frame_margin();
        assert!(
            margin.left > 4.0 && margin.bottom > margin.top,
            "{margin:?}"
        );
        let rect = sway_rect("Chrome");
        assert_eq!(rect.origin, ORIGIN, "the geometry starts at the content");
        assert_eq!(rect.size, size, "the geometry is the content");

        let start = screen(Point::new(1.0, size.height / 2.0));
        virtual_input(&format!("move {} {}", start.x, start.y));
        pump(running, Duration::from_millis(100));
        virtual_input(&format!("button {LEFT_BUTTON} 1"));
        pump(running, Duration::from_millis(100));
        for step in 1..=6 {
            let x = start.x - f64::from(step) * 10.0;
            virtual_input(&format!("move {x} {}", start.y));
            pump(running, Duration::from_millis(60));
        }
        virtual_input(&format!("button {LEFT_BUTTON} 0"));
        pump(running, Duration::from_millis(300));
        let wider = running.native_window(window).unwrap().content_size();
        assert!(
            wider.width > size.width && wider.height == size.height,
            "the drag on the left band resizes the window: {size:?} -> {wider:?}"
        );
        assert_eq!(sway_rect("Chrome").size, wider);
    }

    fn press_in_window(running: &mut AppContext, at: Point) {
        let point = screen(at);
        virtual_input(&format!("move {} {}", point.x, point.y));
        virtual_input(&format!("button {RIGHT_BUTTON} 1"));
        virtual_input(&format!("button {RIGHT_BUTTON} 0"));
        pump(running, Duration::from_millis(200));
    }

    fn later(commands: &[&str]) {
        let commands: Vec<String> = commands.iter().map(|&command| command.to_owned()).collect();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            for command in &commands {
                virtual_input(command);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
    }

    fn screen(point: Point) -> Point {
        Point::new((ORIGIN.x + point.x).round(), (ORIGIN.y + point.y).round())
    }

    fn bounds(running: &mut AppContext, window: WindowId, name: &str) -> Rect {
        let host = running.host(window).unwrap();
        let (snapshot, _) = host.semantics();
        snapshot
            .iter()
            .find(|entry| entry.node.name == name)
            .unwrap_or_else(|| panic!("no node named {name}"))
            .bounds
    }

    fn click(running: &mut AppContext, at: Point) {
        click_screen(running, screen(at));
    }

    fn click_screen(running: &mut AppContext, point: Point) {
        virtual_input(&format!("move {} {}", point.x, point.y));
        pump(running, Duration::from_millis(50));
        virtual_input(&format!("button {LEFT_BUTTON} 1"));
        virtual_input(&format!("button {LEFT_BUTTON} 0"));
        pump(running, Duration::from_millis(200));
    }

    fn choose(running: &mut AppContext, window: WindowId, name: &str) {
        let point = bounds(running, window, name).center();
        let geometry = running.native_window(window).unwrap().geometry();
        let point = if geometry.full_screen {
            Point::new(point.x.round(), point.y.round())
        } else {
            screen(point)
        };
        click_screen(running, point);
    }

    fn chord(running: &mut AppContext, keys: &[u32]) {
        for key in keys {
            virtual_input(&format!("key {key} 1"));
        }
        for key in keys.iter().rev() {
            virtual_input(&format!("key {key} 0"));
        }
        pump(running, Duration::from_millis(200));
    }

    fn pump(running: &mut AppContext, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            assert!(running.pump(), "the window stays open");
        }
    }

    fn pump_until(running: &mut AppContext, done: impl Fn(&mut AppContext) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(running) {
            assert!(Instant::now() < deadline, "timed out");
            running.pump();
        }
    }

    fn place(title: &str, running: &mut AppContext) {
        let output = Command::new("swaymsg")
            .arg(format!(
                "[title=\"{title}\"] move position {} {}",
                ORIGIN.x, ORIGIN.y
            ))
            .output()
            .unwrap();
        assert!(output.status.success());
        pump(running, Duration::from_millis(300));
    }

    fn sway_rect(title: &str) -> Rect {
        let script = format!(
            "import json,sys\n\
             def walk(node):\n\
             \x20   if node.get('name') == '{title}':\n\
             \x20       r = node['rect']; print(r['x'], r['y'], r['width'], r['height']); sys.exit()\n\
             \x20   for child in node.get('nodes', []) + node.get('floating_nodes', []):\n\
             \x20       walk(child)\n\
             walk(json.load(sys.stdin))\n"
        );
        let tree = Command::new("swaymsg")
            .args(["-t", "get_tree"])
            .output()
            .unwrap();
        let mut python = Command::new("python3")
            .args(["-c", &script])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        python
            .stdin
            .take()
            .unwrap()
            .write_all(&tree.stdout)
            .unwrap();
        let output = python.wait_with_output().unwrap();
        let values: Vec<f64> = String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .map(|value| value.parse().expect("a number"))
            .collect();
        let [x, y, width, height] = values[..] else {
            panic!("sway knows the window");
        };
        Rect::from_xywh(x, y, width, height)
    }

    fn virtual_input(command: &str) {
        use std::io::Write;
        let path = std::env::var("CHOSCORUI_VIRTUAL_INPUT").expect("run in headless-session.sh");
        let mut fifo = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        writeln!(fifo, "{command}").unwrap();
    }
}
