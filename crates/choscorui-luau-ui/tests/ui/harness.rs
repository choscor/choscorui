use choscorui::compose::view::{Env, ViewHost};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{
    DisplayCommand, Key, KeyEvent, NodeId, Point, PointerButton, PointerEvent, SemanticAction,
    SemanticRole,
};
use choscorui_luau_ui::{Headless, LuauApp, LuauAppBuilder, LuauAppError, Problem, Severity};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const PRELUDE: &str = r#"
local ui = require("@choscorui/ui")
local VStack, HStack, Text, Button = ui.VStack, ui.HStack, ui.Text, ui.Button
local function App(body, options)
	local content = table.clone(options or {})
	content.title = content.title or "Test"
	content.body = body
	return ui.App(content)
end
"#;

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn with(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "choscorui-luau-ui-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = Self(std::env::temp_dir().join(name));
        std::fs::create_dir_all(&folder.0).expect("the folder is created");
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    pub fn write(&self, path: &str, text: &str) {
        let folder = self.0.join(path);
        std::fs::create_dir_all(folder.parent().expect("a folder")).expect("the folder is created");
        std::fs::write(self.0.join(path), text).expect("the file is written");
    }

    pub fn save(&self, path: &str, text: &str, seconds: u64) {
        self.write(path, text);
        let file = std::fs::File::options()
            .append(true)
            .open(self.0.join(path))
            .expect("the file opens");
        let time = std::time::SystemTime::now() + std::time::Duration::from_secs(seconds);
        file.set_modified(time).expect("the time is set");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Running {
    pub ui: Headless,
    pub problems: Rc<RefCell<Vec<Problem>>>,
    pub folder: Folder,
}

pub fn open(folder: Folder) -> Result<Running, LuauAppError> {
    open_with(folder, |builder| builder)
}

pub fn open_with(
    folder: Folder,
    change: impl FnOnce(LuauAppBuilder) -> LuauAppBuilder,
) -> Result<Running, LuauAppError> {
    open_in(folder, change, Env::default())
}

pub fn open_in(
    folder: Folder,
    change: impl FnOnce(LuauAppBuilder) -> LuauAppBuilder,
    env: Env,
) -> Result<Running, LuauAppError> {
    let problems: Rc<RefCell<Vec<Problem>>> = Rc::default();
    let seen = problems.clone();
    let app = change(LuauApp::builder())
        .watch(true)
        .on_problem(move |problem| seen.borrow_mut().push(problem.clone()))
        .open(folder.0.join("main.luau"))?;
    let mut ui = app.headless_in(env);
    ui.update();
    Ok(Running {
        ui,
        problems,
        folder,
    })
}

pub fn run(body: &str) -> Running {
    let source = format!("{PRELUDE}{body}");
    open(Folder::with(&[("main.luau", &source)])).expect("the app opens")
}

pub fn line_of(body: &str, marker: &str) -> u32 {
    let source = format!("{PRELUDE}{body}");
    let line = source
        .lines()
        .position(|line| line.contains(marker))
        .expect("the marker is in the source");
    u32::try_from(line + 1).expect("a small file")
}

impl Running {
    pub fn host(&mut self) -> &mut ViewHost {
        self.ui.host()
    }

    pub fn texts(&mut self) -> Vec<String> {
        let (snapshot, _) = self.host().semantics();
        snapshot
            .into_iter()
            .filter(|entry| entry.node.role == SemanticRole::StaticText)
            .map(|entry| entry.node.name)
            .collect()
    }

    pub fn node(&mut self, name: &str) -> NodeId {
        match self.host().find(name) {
            Some(node) => node,
            None => panic!("no node is named {name:?}: {:?}", self.texts()),
        }
    }

    pub fn press(&mut self, name: &str) {
        self.node(name);
        let (snapshot, _) = self.host().semantics();
        let entry = snapshot.iter().find(|entry| entry.node.name == name);
        let entry = entry.expect("a node with this name");
        let activate = SemanticAction::Activate;
        assert!(
            match entry.part {
                Some(part) => self.host().perform_part(entry.id, part, activate),
                None => self.host().perform(entry.id, activate, None),
            },
            "{name} can be activated"
        );
        self.ui.update();
    }

    pub fn type_into(&mut self, name: &str, text: &str) {
        let node = self.node(name);
        self.host().focus(Some(node));
        self.host().text(text);
        self.ui.update();
    }

    pub fn key(&mut self, key: Key, modifiers: ShortcutModifiers) {
        self.host()
            .key(KeyEvent::Down { key, repeat: false }, modifiers);
        self.ui.update();
    }

    pub fn center(&mut self, name: &str) -> Point {
        let (snapshot, _) = self.host().semantics();
        let entry = snapshot.iter().find(|entry| entry.node.name == name);
        let bounds = entry.expect("a node with this name").bounds;
        Point::new(
            bounds.min_x() + bounds.size.width / 2.0,
            bounds.min_y() + bounds.size.height / 2.0,
        )
    }

    pub fn drag_by(&mut self, from: Point, dx: f64, dy: f64) {
        let to = Point::new(from.x + dx, from.y + dy);
        let button = PointerButton::Primary;
        for event in [
            PointerEvent::Move { position: from },
            PointerEvent::Down {
                position: from,
                button,
            },
            PointerEvent::Move { position: to },
            PointerEvent::Up {
                position: to,
                button,
            },
        ] {
            self.host().pointer(event, ShortcutModifiers::default());
        }
        self.ui.update();
    }

    pub fn messages(&self, severity: Severity) -> Vec<String> {
        self.problems
            .borrow()
            .iter()
            .filter(|problem| problem.severity == severity)
            .map(ToString::to_string)
            .collect()
    }

    pub fn errors(&self) -> Vec<String> {
        self.messages(Severity::Error)
    }

    pub fn warnings(&self) -> Vec<String> {
        self.messages(Severity::Warning)
    }

    #[track_caller]
    pub fn assert_clean(&self) {
        let problems = self.problems.borrow();
        assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
    }

    pub fn paint(&mut self) -> Vec<DisplayCommand> {
        self.host().paint().commands().to_vec()
    }
}
