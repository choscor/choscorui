use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Button, Cx, Env, NavigationStack, Navigator, Screen, State, Text, Toggle, View, ViewExt,
    ViewHost,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{DesignTokens, Key, KeyEvent, SemanticAction, SemanticRole, Size};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    command: true,
    control: false,
    option: false,
    shift: false,
};

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<String>>>);

struct Page {
    path: Rc<Cell<Option<State<Vec<u32>>>>>,
    log: Log,
}

struct Open(u32);

impl View for Open {
    fn body(&self, cx: &mut Cx) -> impl View {
        let next = self.0;
        let navigator = *cx.env().value::<Navigator<u32>>().expect("a navigator");
        Button::new(format!("Open {next}"), move || navigator.push(next))
    }
}

impl View for Page {
    fn body(&self, cx: &mut Cx) -> impl View {
        let path = cx.state(Vec::new());
        self.path.set(Some(path));
        let on = cx.state(false);
        let log = self.log.clone();
        let root = Screen::new(
            "Folders".to_owned(),
            (
                Toggle::new("Wide".to_owned(), on.binding()),
                Open(1),
                Text::new("Root text".to_owned()),
            ),
        );
        NavigationStack::new(path.binding(), root, move |route: &u32| {
            let (route, log) = (*route, log.clone());
            log.0.borrow_mut().push(format!("build {route}"));
            Screen::new(
                format!("Note {route}"),
                (Text::new(format!("Body {route}")), Open(route + 1)),
            )
            .actions(
                Button::new(format!("Share {route}"), || ()).keyboard_shortcut(
                    Key::Character('e'),
                    COMMAND,
                    move || log.0.borrow_mut().push(format!("share {route}")),
                ),
            )
        })
    }
}

struct Stage {
    host: ViewHost,
    path: State<Vec<u32>>,
    log: Log,
}

impl Stage {
    fn new() -> Self {
        let (path, log) = (Rc::default(), Log::default());
        let mut host = ViewHost::new(
            Size::new(400.0, 300.0),
            DesignTokens::light(),
            Env::default(),
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        host.mount(Page {
            path: Rc::clone(&path),
            log: log.clone(),
        });
        host.layout();
        let path = path.get().expect("a mounted page");
        Self { host, path, log }
    }

    fn press(&mut self, name: &str) {
        let node = self.host.find(name).expect("a button");
        self.host.focus(Some(node));
        assert!(self.host.perform(node, SemanticAction::Activate, None));
        self.host.layout();
    }

    fn command(&mut self, key: char) {
        let key = Key::Character(key);
        self.host
            .key(KeyEvent::Down { key, repeat: false }, COMMAND);
        self.host.layout();
    }

    fn focused(&mut self) -> Option<String> {
        let (entries, _) = self.host.semantics();
        let entry = entries.into_iter().find(|entry| entry.focused)?;
        Some(entry.node.name)
    }

    fn texts(&mut self) -> Vec<String> {
        let (entries, _) = self.host.semantics();
        let texts = entries
            .into_iter()
            .filter(|entry| entry.node.role == SemanticRole::StaticText);
        texts.map(|entry| entry.node.name).collect()
    }
}

#[test]
fn a_pushed_screen_covers_the_others_and_back_restores_them() {
    let mut stage = Stage::new();
    assert_eq!(stage.texts(), ["Folders", "Root text"]);
    stage.press("Wide");
    stage.press("Open 1");
    assert_eq!(stage.texts(), ["Note 1", "Body 1"]);
    assert!(stage.host.find("Open 1").is_none());
    assert_eq!(stage.focused().as_deref(), Some("Folders"));
    stage.press("Open 2");
    assert_eq!(stage.texts(), ["Note 2", "Body 2"]);
    stage.press("Note 1");
    assert_eq!(stage.texts(), ["Note 1", "Body 1"]);
    assert_eq!(stage.focused().as_deref(), Some("Open 2"));
    stage.command('[');
    assert_eq!(stage.texts(), ["Folders", "Root text"]);
    assert_eq!(stage.focused().as_deref(), Some("Open 1"));
    let wide = stage.host.find("Wide").expect("the toggle");
    assert!(
        stage
            .host
            .semantic(wide)
            .expect("a node")
            .state
            .checked
            .is_some()
    );
    assert_eq!(*stage.log.0.borrow(), ["build 1", "build 2"]);
}

#[test]
fn a_path_opens_many_screens_and_keeps_the_shared_ones() {
    let mut stage = Stage::new();
    stage.path.set(vec![4, 5]);
    stage.host.flush();
    stage.host.layout();
    assert_eq!(stage.texts(), ["Note 5", "Body 5"]);
    stage.command('e');
    stage.path.set(vec![4, 6]);
    stage.host.flush();
    stage.host.layout();
    assert_eq!(stage.texts(), ["Note 6", "Body 6"]);
    stage.command('e');
    stage.path.set(Vec::new());
    stage.host.flush();
    stage.host.layout();
    stage.command('e');
    assert_eq!(stage.texts(), ["Folders", "Root text"]);
    assert_eq!(
        *stage.log.0.borrow(),
        ["build 4", "build 5", "share 5", "build 6", "share 6"]
    );
    assert!(stage.host.take_errors().is_empty());
}
