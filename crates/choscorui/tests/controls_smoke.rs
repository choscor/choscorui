#[cfg(target_os = "linux")]
#[path = "controls_smoke/accessibility.rs"]
mod accessibility;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[path = "controls_smoke/pages.rs"]
mod pages;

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
    #[cfg(target_os = "linux")]
    if std::env::var_os(accessibility::SERVED).is_some() {
        return smoke::serve();
    }
    smoke::every_control_shows_in_a_real_window();
    #[cfg(target_os = "linux")]
    accessibility::a_client_in_another_process_reads_and_invokes_every_role();
    println!("controls smoke: ok");
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod smoke {
    use super::pages::{ENABLED, PAGES, Probe, Showcase};
    use choscorui::core::{ColorScheme, DesignTokens, SemanticAction, WindowOptions};
    use choscorui::platform::NativeAccess;
    use choscorui::{App, AppContext, Property, Scene, SemanticEntry, WindowId};
    use std::time::{Duration, Instant};

    const PATIENCE: Duration = Duration::from_secs(5);

    struct Running {
        app: AppContext,
        window: WindowId,
        page: Property<usize>,
        enabled: Property<bool>,
        dark: Property<bool>,
    }

    fn start() -> Running {
        let settings = std::env::temp_dir().join(format!(
            "choscorui-controls-smoke-{}.txt",
            std::process::id()
        ));
        let app = App::new()
            .id("com.choscor.controls")
            .settings_path(settings);
        let runtime = app.runtime().clone();
        let (page, enabled, dark) = (
            runtime.property(0),
            runtime.property(true),
            runtime.property(false),
        );
        let (shown, title, on, scheme) =
            (page.clone(), page.clone(), enabled.clone(), dark.clone());
        let scene = Scene::new(WindowOptions::new("Controls", 1_000.0, 800.0), move || {
            Showcase {
                page: shown.clone(),
                enabled: on.clone(),
            }
        })
        .title(move || PAGES[title.get()].title);
        let app = app
            .tokens(move || {
                if scheme.get() {
                    DesignTokens::dark()
                } else {
                    DesignTokens::light()
                }
            })
            .on_error(|_, error| panic!("{error}"))
            .scene(scene)
            .start()
            .expect("the app must start on the main thread");
        let window = app.windows()[0];
        Running {
            app,
            window,
            page,
            enabled,
            dark,
        }
    }

    impl Running {
        fn paints(&mut self) -> usize {
            self.app.native_window(self.window).unwrap().paint_count()
        }

        fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
            let deadline = Instant::now() + PATIENCE;
            while !done(self) {
                let showing = PAGES[self.page.get()].title;
                assert!(
                    Instant::now() < deadline,
                    "timed out: {what} on {showing}, {}",
                    self.state()
                );
                assert!(self.app.pump(), "the app stays open: {what}");
            }
        }

        fn state(&mut self) -> String {
            let scheme = self.app.tokens().scheme;
            let waits = self.app.host(self.window).unwrap().needs_frame();
            let native = self.app.native_window(self.window).unwrap();
            format!(
                "{scheme:?}, needs a frame: {waits}, visible: {}, paints: {}, size: {:?}",
                native.is_visible(),
                native.paint_count(),
                native.content_size()
            )
        }

        fn paints_after(&mut self, what: &str, change: impl FnOnce(&mut Self)) {
            let before = self.paints();
            change(self);
            self.until(what, |running| running.paints() > before);
        }

        fn repaints_in(&mut self, tokens: DesignTokens) {
            let what = format!("the {:?} theme", tokens.scheme);
            self.dark.set(tokens.scheme == ColorScheme::Dark);
            let deadline = Instant::now() + PATIENCE;
            let mut before = self.paints();
            while self.app.tokens() != tokens {
                assert!(Instant::now() < deadline, "timed out: {what}");
                before = self.paints();
                assert!(self.app.pump(), "the app stays open: {what}");
            }
            self.until(&what, |running| running.paints() > before);
        }

        fn entries(&mut self) -> Vec<SemanticEntry> {
            self.app.host(self.window).unwrap().semantics().0
        }

        fn act(&mut self, name: &str, action: SemanticAction) {
            let host = self.app.host(self.window).unwrap();
            let node = host.find(name).unwrap_or_else(|| panic!("{name} shows"));
            assert!(host.perform(node, action, None), "{name}: {action:?}");
        }
    }

    pub fn every_control_shows_in_a_real_window() {
        let mut running = start();
        running.until("the first frame", |running| running.paints() > 0);
        for (index, page) in PAGES.iter().enumerate() {
            if index > 0 {
                running.paints_after(page.title, |running| running.page.set(index));
            }
            match page.probe {
                Probe::Look => {}
                Probe::Activate(name) => running.act(name, SemanticAction::Activate),
                Probe::Focus(name) => running.act(name, SemanticAction::Focus),
            }
            for (role, name) in page.shows {
                let what = format!("{} shows {role:?} {name:?}", page.title);
                running.until(&what, |running| {
                    let entries = running.entries();
                    entries
                        .iter()
                        .any(|entry| entry.node.role == *role && entry.node.name == *name)
                });
            }
            running.repaints_in(DesignTokens::dark());
            running.repaints_in(DesignTokens::light());
        }
        running.page.set(0);
        running.until("the first page again", |running| {
            running.app.title(running.window).as_deref() == Some(PAGES[0].title)
        });
        running.act(ENABLED, SemanticAction::Activate);
        assert!(!running.enabled.get());
        running.until("the page is disabled", |running| {
            let entries = running.entries();
            entries
                .iter()
                .any(|entry| entry.node.name == "Name" && entry.node.state.disabled)
        });
        running.app.close(running.window);
        assert!(!running.app.pump());
    }

    #[cfg(target_os = "linux")]
    pub fn serve() {
        let mut running = start();
        while running.app.pump() {}
    }
}
