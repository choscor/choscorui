use crate::harness::{Folder, PRELUDE, Running, open_in, run};
use choscorui::compose::LoweredMenus;
use choscorui::compose::view::{AppAction, Env, ViewHost, WindowAction};
use choscorui::core::{
    Attention, BackendCapabilities, DesktopEvent, MenuEntry, MenuSpec, Point, Rect, Screen,
    SemanticAction, ServiceBackend, ServiceError, Services, StatusItemSpec, Support, WindowCommand,
};
use choscorui::{CloseReply, Scene};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const EDITOR: &str = r#"
local count, log = ui.state(0), ui.state("")
local editor: any
return App(function()
	return VStack({
		Button("Open", function()
			editor = ui.openWindow({
				id = "editor",
				title = function() return `Editor {count.value}` end,
				width = 320,
				height = 200,
				remember = "editor",
				onClose = function()
					log.value ..= "asked "
					return count:peek() > 1
				end,
				body = function(window)
					ui.onCleanup(function() log.value ..= "left " end)
					return VStack({
						Button("Count", function() count.value += 1 end),
						Button("Move", function() window.move({ x = -5, y = 20 }) end),
					})
				end,
			})
			editor.center()
		end),
		Text(function() return `{count.value} {log.value}` end),
		Button("Look", function() log.value = tostring(editor.state().open) end),
	})
end)"#;

fn shown(app: &mut Running) -> String {
    app.texts().pop().expect("the summary")
}

fn press(host: &mut ViewHost, name: &str) {
    let node = host.find(name).expect("a button");
    assert!(host.perform(node, SemanticAction::Activate, None));
}

#[track_caller]
fn wait(app: &mut Running, mut ready: impl FnMut(&mut Running) -> bool) {
    let start = Instant::now();
    while !ready(app) {
        assert!(start.elapsed() < Duration::from_secs(20), "it never ends");
        std::thread::sleep(Duration::from_millis(2));
        app.ui.update();
    }
}

fn only(scenes: Vec<Scene>) -> Scene {
    let [scene] = <[Scene; 1]>::try_from(scenes)
        .ok()
        .expect("one window opens");
    scene
}

#[test]
fn a_second_window_shares_states_and_answers_its_handle() {
    let mut app = run(EDITOR);
    app.press("Open");
    let scene = only(app.ui.opened());
    assert_eq!(scene.options().title(), "Editor 0");
    assert_eq!(scene.options().width(), 320.0);
    let mut editor = app.ui.mount(&scene, Env::default());
    let window = editor.env().window().clone();
    assert_eq!(window.take(), [WindowAction::Run(WindowCommand::Center)]);
    press(&mut editor, "Count");
    press(&mut editor, "Move");
    app.ui.update();
    assert_eq!(shown(&mut app), "1 ");
    let [WindowAction::Run(WindowCommand::SetFrame(frame))] = window.take()[..] else {
        panic!("the window moves");
    };
    assert_eq!((frame.origin.x, frame.origin.y), (-5.0, 20.0));
    app.press("Open");
    assert!(app.ui.opened().is_empty(), "the same id keeps one window");
    assert_eq!(
        window.take(),
        [
            WindowAction::Run(WindowCommand::Focus),
            WindowAction::Run(WindowCommand::Center)
        ]
    );
    app.assert_clean();
}

#[test]
fn a_second_window_can_stay_open_and_runs_its_cleanup_when_it_closes() {
    let mut app = run(EDITOR);
    app.press("Open");
    let scene = only(app.ui.opened());
    let mut editor = app.ui.mount(&scene, Env::default());
    let window = editor.env().window().clone();
    window.take();
    assert_eq!(scene.close_reply(), CloseReply::Keep);
    wait(&mut app, |app| shown(app) == "0 asked ");
    app.ui.update();
    assert!(window.take().is_empty(), "the answer was false");
    for _ in 0..2 {
        press(&mut editor, "Count");
    }
    let closes = Cell::new(false);
    assert_eq!(scene.close_reply(), CloseReply::Keep);
    wait(&mut app, |_| {
        closes.set(closes.get() || window.take() == [WindowAction::Close]);
        closes.get()
    });
    drop(editor);
    app.ui.update();
    assert_eq!(shown(&mut app), "2 asked asked left ");
    app.press("Look");
    assert_eq!(shown(&mut app), "2 false");
    app.press("Open");
    assert_eq!(only(app.ui.opened()).options().title(), "Editor 2");
    app.assert_clean();
}

#[test]
fn a_wrong_window_names_the_mistake_and_the_line() {
    let body = r#"
return App(function()
	return Button("Open", function() ui.openWindow({ title = "a", body = print, width = "wide" }) end)
end)"#;
    let mut app = run(body);
    app.press("Open");
    let line = crate::harness::line_of(body, "wide");
    let errors = app.errors();
    assert!(
        errors[0].starts_with(&format!("main.luau:{line}: ")) && errors[0].contains("width"),
        "{errors:?}"
    );
}

#[test]
fn quitting_asks_the_app_first_and_then_its_windows() {
    let mut app = run(r#"
local log, stay = ui.state(""), ui.state(true)
return App(function()
	return VStack({ ui.Checkbox("stay", stay), Text(log) })
end, {
	onQuit = function()
		log.value ..= "app "
		return not stay:peek()
	end,
	onClose = function() log.value ..= "window " end,
})"#);
    let actions = app.host().env().app().clone();
    let window = app.host().env().window().clone();
    assert_eq!(app.ui.app().request_quit(), CloseReply::Keep);
    wait(&mut app, |app| shown(app) == "app ");
    app.ui.update();
    assert_eq!(actions.take(), []);
    app.press("stay");
    assert_eq!(app.ui.app().request_quit(), CloseReply::Keep);
    let asked = Cell::new(false);
    wait(&mut app, |_| {
        asked.set(asked.get() || actions.take() == [AppAction::RequestQuit]);
        asked.get()
    });
    assert_eq!(app.ui.app().request_quit(), CloseReply::Close);
    assert_eq!(app.ui.app().request_close(), CloseReply::Keep);
    wait(&mut app, |_| !window.take().is_empty());
    assert_eq!(actions.take(), [AppAction::RequestQuit]);
    assert_eq!(shown(&mut app), "app app window ");
    app.assert_clean();
}

fn titles(entries: &[MenuEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Command { state, .. } => {
                format!("{}{}", state.title, if state.enabled { "" } else { " off" })
            }
            MenuEntry::Separator => "-".to_owned(),
            MenuEntry::Role { role, .. } => format!("{role:?}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_menu_bar_follows_states_and_runs_its_actions() {
    let mut app = run(r#"
local saved = ui.state(0)
return App(function()
	return Text(function() return saved.value end)
end, {
	menus = { "app", {
		title = "File",
		items = function()
			return {
				{ label = `Save {saved.value}`, shortcut = "cmd+s", disabled = saved.value > 0, action = function() saved.value += 1 end },
				"divider",
				{ role = "closeWindow" },
			}
		end,
	} },
})"#);
    let env = app.host().env().clone();
    let lower = |app: &Running| LoweredMenus::lower(&app.ui.app().menus(), &env).expect("menus");
    let menus = lower(&app);
    let file = &menus.model().menus()[1];
    assert_eq!(file.title, "File");
    assert_eq!(titles(&file.entries), ["Save 0", "-", "CloseWindow"]);
    let MenuEntry::Command { command: id, .. } = file.entries[0] else {
        panic!("a command");
    };
    menus.action(id).expect("an action")();
    app.ui.update();
    assert_eq!(shown(&mut app), "1");
    assert_eq!(
        titles(&lower(&app).model().menus()[1].entries)[0],
        "Save 1 off"
    );
    let standard = run("return App(function() return Text(\"a\") end)");
    assert_eq!(standard.ui.app().menus().len(), 3);
    app.assert_clean();
}

#[derive(Default)]
struct Bar {
    items: RefCell<Vec<StatusItemSpec>>,
    dock: RefCell<Option<MenuSpec>>,
    in_dock: Cell<Option<bool>>,
    attention: RefCell<Vec<Attention>>,
    events: RefCell<Vec<DesktopEvent>>,
}

impl ServiceBackend for Bar {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("bar");
        capabilities.status_items = Support::Supported;
        capabilities.app_icon = Support::Supported;
        capabilities
    }

    fn set_status_items(&self, items: &[StatusItemSpec]) -> Result<(), ServiceError> {
        *self.items.borrow_mut() = items.to_vec();
        Ok(())
    }

    fn set_dock_menu(&self, menu: Option<&MenuSpec>) -> Result<(), ServiceError> {
        *self.dock.borrow_mut() = menu.cloned();
        Ok(())
    }

    fn set_dock_visible(&self, visible: bool) -> Result<(), ServiceError> {
        self.in_dock.set(Some(visible));
        Ok(())
    }

    fn request_attention(&self, attention: Attention) -> Result<(), ServiceError> {
        self.attention.borrow_mut().push(attention);
        Ok(())
    }

    fn pointer_position(&self) -> Option<Point> {
        Some(Point::new(-3.0, 8.0))
    }

    fn screens(&self) -> Vec<Screen> {
        vec![Screen {
            name: "Left".to_owned(),
            frame: Rect::from_xywh(-800.0, 0.0, 800.0, 600.0),
            usable: Rect::from_xywh(-800.0, 24.0, 800.0, 576.0),
            scale: 2.0,
            primary: false,
        }]
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.events.take()
    }
}

fn first_command(menu: &MenuSpec) -> choscorui::MenuCommandId {
    match menu.entries[0] {
        MenuEntry::Command { command: id, .. } => id,
        ref other => panic!("not a command: {other:?}"),
    }
}

#[test]
fn tray_items_and_the_dock_menu_follow_states_and_run_actions() {
    let bar: Rc<Bar> = Rc::default();
    let services = Services::new(bar.clone());
    let mut env = Env::default();
    env.set_services(services.clone());
    let body = r#"
local running, log = ui.state(false), ui.state("")
return App(function() return Text(log) end, {
	showInDock = function() return running.value end,
	trays = function()
		local trays = { { title = "Plain", onClick = function(frame) log.value ..= `at {frame.x} ` end } :: any }
		table.insert(trays, {
			id = "timer",
			title = if running.value then "On" else "Off",
			tooltip = "Timer",
			items = { { label = "Start", action = function()
				running.value = true
				log.value ..= "start "
			end } },
		})
		return trays
	end,
	dockMenu = { { label = "Stop", action = function()
		running.value = false
		log.value ..= "stop "
	end } },
})"#;
    let source = format!("{PRELUDE}{body}");
    let mut app =
        open_in(Folder::with(&[("main.luau", &source)]), |app| app, env).expect("the app opens");
    let names = || -> Vec<String> {
        let items = bar.items.borrow();
        items.iter().map(|item| item.title.clone()).collect()
    };
    assert_eq!(names(), ["Plain", "Off"]);
    assert_eq!(bar.in_dock.get(), Some(false));
    let start = first_command(bar.items.borrow()[1].menu.as_ref().expect("a menu"));
    let stop = first_command(bar.dock.borrow().as_ref().expect("a Dock menu"));
    let mut send = |event| {
        bar.events.borrow_mut().push(event);
        services.poll();
        app.ui.update();
    };
    send(DesktopEvent::StatusMenu(start));
    assert_eq!((names()[1].as_str(), bar.in_dock.get()), ("On", Some(true)));
    send(DesktopEvent::DockMenu(stop));
    assert_eq!(names()[1], "Off");
    send(DesktopEvent::StatusClicked {
        identifier: "tray-1".to_owned(),
        frame: Rect::from_xywh(7.0, 0.0, 10.0, 10.0),
    });
    assert_eq!(shown(&mut app), "start stop at 7 ");
    app.assert_clean();
}

#[test]
fn the_app_reads_the_screens_and_asks_for_attention() {
    let bar: Rc<Bar> = Rc::default();
    let mut env = Env::default();
    env.set_services(Services::new(bar.clone()));
    let body = r#"
local desktop = require("@choscorui/desktop")
local log = ui.state("")
return App(function()
	return VStack({
		Button("Ask", function()
			desktop.requestAttention()
			desktop.requestAttention(true)
			local screen, pointer = desktop.screens()[1], desktop.pointer()
			log.value = `{screen.name} {screen.x} {screen.usable.y} {screen.scale} {pointer.x}`
		end),
		Text(log),
	})
end)"#;
    let source = format!("{PRELUDE}{body}");
    let mut app =
        open_in(Folder::with(&[("main.luau", &source)]), |app| app, env).expect("the app opens");
    app.press("Ask");
    assert_eq!(shown(&mut app), "Left -800 24 2 -3");
    assert_eq!(
        *bar.attention.borrow(),
        [Attention::Once, Attention::UntilActive]
    );
    app.assert_clean();
}
