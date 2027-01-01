use crate::backend::NativeWindow;
use crate::context::{AppContext, AppWindow};
use crate::diagnostics::{SLOW_FRAME, SlowWork, milliseconds};
use crate::scene::Parent;
use crate::{AppError, CloseReply, Scene, WindowId};
use choscorui_compose::view::{AppAction, ViewError, ViewHost, WindowAction, WindowActions};
use choscorui_core::{
    LogLevel, LogRecord, RecipeSet, Rect, WindowCommand, WindowGeometry, WindowOptions, WindowState,
};
use std::time::Instant;

impl AppContext {
    pub fn open(&mut self, scene: Scene) -> Result<WindowId, AppError> {
        let opened = Instant::now();
        let Scene {
            options,
            title,
            root,
            restore,
            on_close_request,
            id: scene,
            parent,
            hidden,
        } = scene;
        if let Some(open) = self.find(scene.as_deref()) {
            self.run_command(open, &WindowCommand::Focus);
            return Ok(open);
        }
        let parent = parent.filter(|parent| self.index(parent.window).is_some());
        let mut native = self.platform.open_window(&options)?;
        self.place(&mut native, restore.as_deref(), &options);
        if let Some(index) = parent.and_then(|parent| self.index(parent.window)) {
            self.windows[index].native.attach(&native);
        }
        let id = WindowId(self.next_window);
        self.next_window += 1;
        let state = self.runtime.property(native.state());
        let live = state.clone();
        let actions = WindowActions::tracking(options.style().clone(), move || live.get());
        let mut env = self.env.clone();
        env.set_window(actions.clone());
        env.set_value(id);
        let mut host = ViewHost::new(
            native.content_size(),
            self.current,
            env,
            self.runtime.clone(),
            self.text.clone(),
        );
        host.set_feedback(self.platform.feedback());
        for (kind, recipe) in &self.recipes {
            host.styles_mut()
                .set_recipe(RecipeSet::DEFAULT, *kind, recipe.clone());
        }
        host.set_accessibility(self.appearance.get_untracked().accessibility);
        native.set_color_scheme(self.current.scheme);
        host.mount(root());
        if !hidden {
            native.show();
        }
        self.windows.push(AppWindow {
            id,
            native,
            host,
            title,
            restore,
            on_close_request,
            actions,
            state,
            scene,
            parent,
            opened,
            frames: 0,
            slow: SlowWork::new("slow frame", SLOW_FRAME),
        });
        self.active = Some(id);
        self.draw(id);
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "window opened")
                .field("window", id.0)
                .field("first_frame_ms", milliseconds(opened.elapsed())),
        );
        Ok(id)
    }

    fn find(&self, scene: Option<&str>) -> Option<WindowId> {
        let scene = scene?;
        self.windows
            .iter()
            .find(|entry| entry.scene.as_deref() == Some(scene))
            .map(|entry| entry.id)
    }

    fn place(&self, native: &mut NativeWindow, key: Option<&str>, options: &WindowOptions) {
        let screens: Vec<Rect> = self
            .services()
            .screens()
            .iter()
            .map(|screen| screen.usable)
            .collect();
        let saved = key.and_then(|key| {
            self.storage()
                .with_settings(|settings| WindowGeometry::restore(settings, key))
        });
        if let Some(geometry) = saved {
            let frame = geometry.fit_to_screens(&screens, options.minimum());
            native.set_geometry(&WindowGeometry { frame, ..geometry });
            return;
        }
        let open: Vec<Rect> = self
            .windows
            .iter()
            .map(|entry| entry.native.geometry().frame)
            .collect();
        let geometry = native.geometry();
        if let Some(frame) = options.place(geometry.frame.size, &screens, &open) {
            native.set_geometry(&WindowGeometry { frame, ..geometry });
        }
    }

    pub(crate) fn try_open(&mut self, scene: Scene) {
        if let Err(error) = self.open(scene) {
            self.log().write(
                &LogRecord::new(LogLevel::Error, "choscorui.window", "a window did not open")
                    .field("error", error.to_string()),
            );
        }
    }

    pub fn reopen(&mut self) {
        if self.windows.is_empty()
            && let Some(scene) = self.hooks.reopen.clone()
        {
            self.try_open(scene);
        }
    }

    pub fn state(&self, id: WindowId) -> Option<WindowState> {
        let index = self.index(id)?;
        Some(self.windows[index].state.get_untracked())
    }

    pub fn actions(&self, id: WindowId) -> Option<WindowActions> {
        let index = self.index(id)?;
        Some(self.windows[index].actions.clone())
    }

    pub fn modal_over(&self, id: WindowId) -> Option<WindowId> {
        self.windows
            .iter()
            .rfind(|entry| {
                entry.parent
                    == Some(Parent {
                        window: id,
                        modal: true,
                    })
            })
            .map(|entry| entry.id)
    }

    pub(crate) fn track_windows(&mut self) {
        for entry in &self.windows {
            entry.state.set(entry.native.state());
        }
    }

    fn run_command(&mut self, id: WindowId, command: &WindowCommand) {
        let Some(index) = self.index(id) else {
            return;
        };
        if *command == WindowCommand::Focus {
            self.active = Some(id);
        }
        let entry = &mut self.windows[index];
        if let Err(error) = entry.native.run(command) {
            self.log().write(
                &LogRecord::new(
                    LogLevel::Warn,
                    "choscorui.window",
                    "a window command failed",
                )
                .field("window", id.0)
                .field("command", command.name())
                .field("error", error),
            );
        } else if *command == WindowCommand::BeginDrag {
            entry.host.cancel_interaction();
        }
    }

    pub fn close(&mut self, id: WindowId) {
        let children: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|entry| entry.parent.is_some_and(|parent| parent.window == id))
            .map(|entry| entry.id)
            .collect();
        for child in children {
            self.close(child);
        }
        let Some(index) = self.index(id) else {
            return;
        };
        self.remember(index);
        let mut closed = self.windows.remove(index);
        closed.native.close();
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "window closed")
                .field("window", id.0)
                .field("seconds", closed.opened.elapsed().as_secs_f64())
                .field("frames", closed.frames),
        );
        if self.active == Some(id) {
            self.active = self.windows.last().map(|entry| entry.id);
        }
    }

    pub(crate) fn remember(&self, index: usize) {
        let entry = &self.windows[index];
        let Some(key) = &entry.restore else {
            return;
        };
        let geometry = entry.native.geometry();
        if let Err(error) = self
            .storage()
            .update(|settings| geometry.store(settings, key))
        {
            let error = choscorui_compose::view::StorageError::Save {
                message: error.to_string(),
            };
            self.report(Some(entry.id), &ViewError::Storage(error));
        }
    }

    pub fn request_close(&mut self, id: WindowId) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let reply = self.windows[index]
            .on_close_request
            .as_ref()
            .map_or(CloseReply::Close, |ask| ask());
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.window", "asked to close")
                .field("window", id.0)
                .field("allowed", reply == CloseReply::Close),
        );
        if reply == CloseReply::Close {
            self.close(id);
        }
        reply == CloseReply::Close
    }

    pub fn request_quit(&mut self) -> bool {
        let app = self.hooks.on_quit_request.iter();
        let windows = self
            .windows
            .iter()
            .filter_map(|entry| entry.on_close_request.as_ref());
        let allowed = app.chain(windows).all(|ask| ask() == CloseReply::Close);
        self.log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.app", "asked to quit")
                .field("allowed", allowed),
        );
        self.quit |= allowed;
        allowed
    }

    pub(crate) fn run_actions(&mut self) {
        for id in self.windows() {
            let Some(index) = self.index(id) else {
                continue;
            };
            for action in self.windows[index].actions.take() {
                match action {
                    WindowAction::Close => self.close(id),
                    WindowAction::RequestClose => {
                        self.request_close(id);
                    }
                    WindowAction::Run(command) => self.run_command(id, &command),
                }
                if self.index(id).is_none() {
                    break;
                }
            }
        }
        for scene in self.openings.take() {
            self.try_open(scene);
        }
        for action in self.env.app().clone().take() {
            match action {
                AppAction::Quit => self.quit(),
                AppAction::RequestQuit => {
                    self.request_quit();
                }
                AppAction::Perform(role) => self.perform_role(role),
            }
        }
    }

    pub(crate) fn deliver(&mut self, id: WindowId) {
        let Some(index) = self.index(id) else {
            return;
        };
        let modal = self.modal_over(id);
        let entry = &mut self.windows[index];
        let delivery = entry.native.deliver(&mut entry.host, modal.is_some());
        if delivery.blocked
            && let Some(modal) = modal
        {
            self.run_command(modal, &WindowCommand::Focus);
        }
        if delivery.focused {
            self.active = Some(id);
        }
        if let Some(error) = delivery.drag_failed {
            self.log().write(
                &LogRecord::new(LogLevel::Error, "choscorui.window", "a drag did not start")
                    .field("window", id.0)
                    .field("error", error),
            );
        }
        if delivery.closed {
            self.close(id);
        } else if delivery.close_requested {
            self.request_close(id);
        }
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use crate::prelude::*;
    use choscorui_core::{Support, WindowCommand};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn options(title: &str) -> WindowOptions {
        WindowOptions::new(title, 320.0, 200.0)
    }

    fn start(app: App) -> AppContext {
        app.start_on(Support::Supported).unwrap()
    }

    #[test]
    fn a_view_controls_its_window_and_sees_the_result() {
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
        let mut app = start(App::new().window(options("Page"), move || Page(states.clone())));
        let window = app.actions(app.active().unwrap()).unwrap();
        window.set_full_screen(true);
        window.minimize();
        window.resize(Size::new(500.0, 400.0));
        assert!(app.pump());
        let states = seen.borrow();
        let last = states.last().unwrap();
        assert!(!states[0].full_screen);
        assert!(last.full_screen && last.minimized);
        assert_eq!(last.content, Size::new(500.0, 400.0));
        assert_eq!(app.state(app.active().unwrap()).as_ref(), Some(last));
    }

    #[test]
    fn a_view_opens_one_settings_window() {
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

        let mut app = start(App::new().window(options("Main"), || Opener));
        let main = app.active().unwrap();
        for _ in 0..2 {
            let host = app.host(main).unwrap();
            let button = host.find("Settings").unwrap();
            assert!(host.perform(button, choscorui_core::SemanticAction::Activate, None));
            app.pump();
        }
        let [_, settings] = app.windows()[..] else {
            panic!("one settings window")
        };
        assert_eq!(app.active(), Some(settings));
        assert_eq!(app.title(settings).as_deref(), Some("Settings"));
    }

    #[test]
    fn a_child_window_closes_with_its_parent() {
        let mut app = start(App::new().window(options("Main"), || Text::new("Main")));
        let main = app.active().unwrap();
        let child = |title: &str| Scene::new(options(title), || Text::new("Child"));
        let palette = app.open(child("Palette").child_of(main)).unwrap();
        assert_eq!(app.modal_over(main), None);
        let modal = app.open(child("Modal").modal_to(main)).unwrap();
        assert_eq!(app.modal_over(main), Some(modal));
        app.open(child("Nested").child_of(palette)).unwrap();
        app.close(modal);
        assert_eq!(app.modal_over(main), None);
        app.close(main);
        assert_eq!(app.windows(), []);
    }

    #[test]
    fn a_tray_app_stays_open_without_windows() {
        let mut app = start(
            App::new()
                .stay_open()
                .window(options("Main"), || Text::new("Main")),
        );
        app.close(app.active().unwrap());
        assert!(app.pump());
        app.reopen();
        assert!(app.pump());
        assert_eq!(app.windows().len(), 1);
        app.quit();
        assert!(!app.pump());
    }

    #[test]
    fn a_hidden_window_waits_until_it_shows() {
        let mut app = start(App::new());
        let scene = Scene::new(options("Panel"), || Text::new("Panel"));
        let panel = app.open(scene.start_hidden()).unwrap();
        assert!(!app.state(panel).unwrap().visible);
        app.actions(panel).unwrap().run(WindowCommand::Show);
        app.pump();
        assert!(app.state(panel).unwrap().visible);
    }

    #[test]
    fn a_window_with_limits_that_contradict_does_not_open() {
        let mut app = start(App::new());
        let bad = options("Bad")
            .minimum_size(Size::new(300.0, 300.0))
            .maximum_size(Size::new(100.0, 100.0));
        let scene = Scene::new(bad, || Text::new("Bad"));
        assert!(matches!(
            app.open(scene),
            Err(AppError::InvalidWindowOptions)
        ));
    }
}
