#![cfg(windows)]

use choscorui_core::{
    AccessibleRequest, AnnouncementPriority, NodeId, Point, Rect, SemanticAction, SemanticNode,
    SemanticRange, SemanticRelation, SemanticRole, SemanticState, SemanticText, SemanticTree, Size,
    Tree, WindowOptions,
};
use choscorui_windows::{AccessibleWindow, Application};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TITLE: &str = "Accessibility";
const CLIENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/accessibility_client.cs");

fn enabled() -> bool {
    std::env::var("CHOSCORUI_RUN_WINDOWS_SMOKE").is_ok_and(|value| value == "1")
}

fn named(role: SemanticRole, name: &str) -> SemanticNode {
    SemanticNode {
        role,
        name: name.to_owned(),
        description: String::new(),
        value: None,
        state: SemanticState::default(),
        relations: Vec::new(),
        actions: Vec::new(),
        text: None,
    }
}

fn text(content: &str, selection: std::ops::Range<usize>) -> Option<SemanticText> {
    Some(SemanticText {
        character_count_utf16: content.encode_utf16().count(),
        selection_utf16: selection,
        multiline: false,
    })
}

struct App {
    tree: Tree,
    semantics: SemanticTree,
    nodes: HashMap<NodeId, SemanticNode>,
    ids: HashMap<String, NodeId>,
    done: Vec<String>,
}

impl App {
    fn bounds(&self, parent: NodeId) -> Rect {
        if parent == self.tree.root() {
            return Rect::new(Point::new(0.0, 0.0), Size::new(400.0, 400.0));
        }
        let row = self.ids.len() as f64;
        Rect::new(Point::new(10.0, row * 15.0), Size::new(20.0, 10.0))
    }

    fn add(&mut self, parent: NodeId, node: SemanticNode) -> NodeId {
        let id = self.tree.attach(parent, self.bounds(parent)).unwrap();
        self.ids.insert(node.name.clone(), id);
        self.set(id, node);
        id
    }

    fn set(&mut self, id: NodeId, node: SemanticNode) {
        self.semantics.set(id, node.clone(), &self.tree).unwrap();
        self.nodes.insert(id, node);
    }

    fn change(&mut self, name: &str, change: impl FnOnce(&mut SemanticNode)) {
        let id = self.ids[name];
        let mut node = self.nodes[&id].clone();
        change(&mut node);
        self.set(id, node);
    }

    fn focus(&mut self, name: &str) {
        self.tree.set_focus(Some(self.ids[name])).unwrap();
        self.semantics.sync_focus(&self.tree);
    }

    fn new() -> Self {
        let bounds = Rect::new(Point::new(0.0, 0.0), Size::new(400.0, 400.0));
        let mut app = Self {
            tree: Tree::new(bounds),
            semantics: SemanticTree::new(),
            nodes: HashMap::new(),
            ids: HashMap::new(),
            done: Vec::new(),
        };
        let all = app.add(app.tree.root(), named(SemanticRole::Group, "All"));
        let label = app.add(all, named(SemanticRole::StaticText, "Label"));

        let mut save = named(SemanticRole::Button, "Save");
        save.description = "Writes the file".to_owned();
        save.actions = vec![SemanticAction::Activate, SemanticAction::Focus];
        let save = app.add(all, save);

        let mut locked = named(SemanticRole::Button, "Locked");
        locked.state.disabled = true;
        locked.actions = vec![SemanticAction::Activate];
        app.add(all, locked);

        let mut bold = named(SemanticRole::Checkbox, "Bold");
        bold.state.checked = Some(false);
        bold.actions = vec![SemanticAction::Activate];
        app.add(all, bold);

        let mut notes = named(SemanticRole::TextField, "Notes");
        notes.value = Some("hello wide world".to_owned());
        notes.text = text("hello wide world", 6..10);
        notes.relations = vec![SemanticRelation::LabelledBy(label)];
        notes.actions = vec![SemanticAction::SetValue, SemanticAction::Focus];
        let notes = app.add(all, notes);

        app.add(all, named(SemanticRole::PasswordField, "Secret"));

        let mut volume = named(SemanticRole::Slider, "Volume");
        volume.state.range = Some(SemanticRange {
            value: 3.0,
            minimum: 0.0,
            maximum: 10.0,
            step: 1.0,
        });
        volume.actions = vec![SemanticAction::SetValue];
        app.add(all, volume);

        let mut fonts = named(SemanticRole::ComboBox, "Fonts");
        fonts.state.expanded = Some(false);
        fonts.actions = vec![SemanticAction::ShowMenu];
        app.add(all, fonts);

        app.add(all, named(SemanticRole::Image, "Picture"));

        let files = app.add(all, named(SemanticRole::Table, "Files"));
        for header in ["Name", "Size"] {
            app.add(files, named(SemanticRole::ColumnHeader, header));
        }
        for [name, size] in [["a.txt", "10 KB"], ["b.txt", "20 KB"]] {
            let row = app.add(files, named(SemanticRole::Row, &format!("Row {name}")));
            app.add(row, named(SemanticRole::Cell, name));
            app.add(row, named(SemanticRole::Cell, size));
        }

        let colors = app.add(all, named(SemanticRole::List, "Colors"));
        for (color, selected) in [("Red", true), ("Blue", false)] {
            let mut item = named(SemanticRole::ListItem, color);
            item.state.selected = Some(selected);
            item.actions = vec![SemanticAction::Activate];
            app.add(colors, item);
        }

        for id in [save, notes] {
            app.tree.set_focusable(id, true).unwrap();
        }
        app.focus("Save");
        app
    }

    fn perform(&mut self, request: AccessibleRequest) {
        let name = self.nodes[&request.node].name.clone();
        if request.action == SemanticAction::Focus {
            return self.focus(&name);
        }
        let value = request.value.unwrap_or_default();
        self.done
            .push(format!("{:?} {name} {value}", request.action));
        match (name.as_str(), request.action) {
            ("Blue", SemanticAction::Activate) => {
                self.change("Red", |node| node.state.selected = Some(false));
                self.change("Blue", |node| node.state.selected = Some(true));
            }
            ("Volume", SemanticAction::SetValue) => self.change("Volume", |node| {
                let range = node.state.range.as_mut().unwrap();
                range.value = value.parse().unwrap();
            }),
            ("Fonts", SemanticAction::ShowMenu) => {
                self.change("Fonts", |node| node.state.expanded = Some(true));
            }
            ("Bold", SemanticAction::Activate) => {
                self.change("Bold", |node| node.state.checked = Some(true));
            }
            ("Notes", SemanticAction::SetValue) => self.change("Notes", |node| {
                node.text = text(&value, 0..0);
                node.value = Some(value);
            }),
            ("Save", SemanticAction::Activate) => {
                let picture = self.ids["Picture"];
                self.semantics.remove(picture);
                self.tree.detach(picture).unwrap();
            }
            other => panic!("the client asked for {other:?}"),
        }
    }

    fn publish(&self, window: &AccessibleWindow) {
        window.publish(&self.semantics.snapshot(&self.tree));
    }
}

#[test]
fn a_client_reads_controls_and_follows_a_window() {
    if !enabled() {
        return;
    }
    let application = Application::new().unwrap();
    let window = application
        .create_window(WindowOptions::new(TITLE, 400.0, 400.0))
        .unwrap();
    window.show();
    let accessible = AccessibleWindow::new(&window);
    let mut app = App::new();
    app.publish(&accessible);

    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
         Add-Type -Path '{CLIENT}' -ReferencedAssemblies \
         UIAutomationClient, UIAutomationTypes, WindowsBase, System.Core; \
         try {{ [AccessibilityClient]::Run({}, '{TITLE}') }} \
         catch {{ Write-Host $_.Exception; exit 1 }}",
        std::process::id()
    );
    let mut client = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-MTA", "-Command", &script])
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = client.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > end {
            client.kill().unwrap();
            panic!("the client did not finish after {:?}", app.done);
        }
        application
            .dispatch_next_event(Duration::from_millis(10))
            .unwrap();
        for request in accessible.take_requests() {
            app.perform(request);
            app.publish(&accessible);
            accessible.announce("Done", AnnouncementPriority::Medium);
        }
    };
    assert!(status.success(), "the client failed after {:?}", app.done);
    assert_eq!(
        app.done,
        [
            "Activate Blue ",
            "SetValue Volume 7",
            "ShowMenu Fonts ",
            "Activate Bold ",
            "SetValue Notes bye",
            "Activate Save ",
        ]
    );
}
