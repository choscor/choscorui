mod handler;
mod interfaces;
mod model;
mod roles;
mod tree;

use crate::dbus::{self, Connection, Export, Message, Value};
use crate::native::Window;
use choscorui_core::{
    AccessibleRequest, AnnouncementPriority, SemanticEntry, Support, semantic_text as text,
};
use model::{Model, ROOT_PATH, Target, WindowModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use tree::Event;

const BUS_NAME: &str = "org.a11y.Bus";
const BUS_PATH: &str = "/org/a11y/bus";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const REGISTRY_PATH: &str = "/org/a11y/atspi/registry";
const SOCKET: &str = "org.a11y.atspi.Socket";
const EVENT_OBJECT: &str = "org.a11y.atspi.Event.Object";
const EVENT_WINDOW: &str = "org.a11y.atspi.Event.Window";
const EVENT_FOCUS: &str = "org.a11y.atspi.Event.Focus";
const EXPORT_PATH: &str = "/org/a11y/atspi";
const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AccessibilityError {
    Bus(dbus::Error),
    NoAddress,
    Embed(dbus::Error),
}

impl std::fmt::Display for AccessibilityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bus(error) => write!(f, "the accessibility bus is not reachable: {error}"),
            Self::NoAddress => f.write_str("the accessibility bus launcher gave no address"),
            Self::Embed(error) => write!(f, "the AT-SPI registry did not embed the app: {error}"),
        }
    }
}

impl std::error::Error for AccessibilityError {}

fn bus_address() -> Result<String, AccessibilityError> {
    if let Ok(address) = std::env::var("AT_SPI_BUS_ADDRESS")
        && !address.is_empty()
    {
        return Ok(address);
    }
    let session = Connection::session().map_err(AccessibilityError::Bus)?;
    let call = Message::method_call(Some(BUS_NAME), BUS_PATH, Some(BUS_NAME), "GetAddress")
        .map_err(AccessibilityError::Bus)?;
    let reply = session
        .call(call, TIMEOUT)
        .and_then(|reply| reply.args())
        .map_err(AccessibilityError::Bus)?;
    reply
        .first()
        .and_then(Value::as_str)
        .filter(|address| !address.is_empty())
        .map(str::to_owned)
        .ok_or(AccessibilityError::NoAddress)
}

fn open_bus() -> Result<Connection, AccessibilityError> {
    Connection::open_private(&bus_address()?).map_err(AccessibilityError::Bus)
}

pub fn accessibility_support() -> Support {
    if open_bus().is_ok() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}

pub struct Bridge {
    connection: Connection,
    model: Rc<RefCell<Model>>,
    _export: Export,
}

impl Bridge {
    pub fn connect(app_name: &str) -> Result<Rc<Self>, AccessibilityError> {
        let connection = open_bus()?;
        let model = Rc::new(RefCell::new(Model::new(app_name.to_owned())));
        let handled = Rc::clone(&model);
        let export = connection
            .export_fallback(
                EXPORT_PATH,
                Rc::new(move |connection: &Connection, message: &Message| {
                    handler::handle(&handled, connection, message)
                }),
            )
            .map_err(AccessibilityError::Bus)?;
        let me = connection.unique_name().unwrap_or_default();
        let embed = Message::method_call(Some(REGISTRY), ROOT_PATH, Some(SOCKET), "Embed")
            .and_then(|message| message.with(&[handler::reference(&me, ROOT_PATH)]))
            .and_then(|message| connection.call(message, TIMEOUT))
            .and_then(|reply| reply.args())
            .map_err(AccessibilityError::Embed)?;
        let parent = embed.first().and_then(Value::as_struct).and_then(|fields| {
            Some((
                fields.first()?.as_str()?.to_owned(),
                fields.get(1)?.as_str()?.to_owned(),
            ))
        });
        model.borrow_mut().parent = parent;
        Ok(Rc::new(Self {
            connection,
            model,
            _export: export,
        }))
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn add_window(self: &Rc<Self>, window: &Window) -> AccessibleWindow {
        let id = self.model.borrow_mut().add_window(WindowModel::new(
            Rc::clone(&window.shared),
            Rc::clone(&window.surface),
        ));
        let index = self.model.borrow().window_index(id).unwrap_or(0);
        self.children_changed(Target::Root, true, index, Target::Window(id));
        AccessibleWindow {
            bridge: Rc::clone(self),
            id,
        }
    }

    fn emit(
        &self,
        target: Target,
        interface: &str,
        member: &str,
        detail: &str,
        (detail1, detail2): (i32, i32),
        data: Value,
    ) {
        let args = [
            Value::from(detail),
            Value::from(detail1),
            Value::from(detail2),
            Value::variant(data),
            Value::Dict {
                key: "s".to_owned(),
                value: "v".to_owned(),
                entries: Vec::new(),
            },
        ];
        let _ = self
            .connection
            .emit(&target.path(), interface, member, &args);
    }

    fn reference(&self, target: Target) -> Value {
        handler::reference(
            &self.connection.unique_name().unwrap_or_default(),
            &target.path(),
        )
    }

    fn children_changed(&self, parent: Target, added: bool, index: usize, child: Target) {
        self.emit(
            parent,
            EVENT_OBJECT,
            "ChildrenChanged",
            if added { "add" } else { "remove" },
            (handler::count(index), 0),
            self.reference(child),
        );
    }

    fn state_changed(&self, target: Target, state: u32, on: bool) {
        self.emit(
            target,
            EVENT_OBJECT,
            "StateChanged",
            roles::state::name(state),
            (i32::from(on), 0),
            Value::from(0i32),
        );
    }

    fn announcements_registered(&self) -> bool {
        let Ok(call) = Message::method_call(
            Some(REGISTRY),
            REGISTRY_PATH,
            Some(REGISTRY),
            "GetRegisteredEvents",
        ) else {
            return false;
        };
        let Ok(args) = self
            .connection
            .call(call, TIMEOUT)
            .and_then(|reply| reply.args())
        else {
            return false;
        };
        args.first()
            .and_then(Value::as_array)
            .is_some_and(|events| {
                events.iter().any(|event| {
                    event
                        .as_struct()
                        .and_then(|fields| fields.get(1)?.as_str())
                        .is_some_and(|name| {
                            let name = name.to_ascii_lowercase().replace([':', '-'], "");
                            name.starts_with("objectannouncement")
                        })
                })
            })
    }
}

pub struct AccessibleWindow {
    bridge: Rc<Bridge>,
    id: u32,
}

impl AccessibleWindow {
    pub fn path(&self) -> String {
        Target::Window(self.id).path()
    }

    pub fn node_path(&self, id: choscorui_core::NodeId) -> Option<String> {
        let model = self.bridge.model.borrow();
        let node = model.windows.get(&self.id)?.tree.identity(id)?;
        Some(Target::Node(self.id, node).path())
    }

    pub fn publish(&self, snapshot: &[SemanticEntry]) {
        let (events, title) = {
            let mut model = self.bridge.model.borrow_mut();
            let Some(window) = model.windows.get_mut(&self.id) else {
                return;
            };
            let title = window.current_title();
            let renamed = (title != window.title).then(|| title.clone());
            window.title = title;
            let changes = window.tree.reconcile(snapshot);
            (tree::events(&window.tree, changes), renamed)
        };
        let window = Target::Window(self.id);
        if let Some(title) = title {
            self.bridge.emit(
                window,
                EVENT_OBJECT,
                "PropertyChange",
                "accessible-name",
                (0, 0),
                Value::from(title),
            );
        }
        let node = |identity: u64| Target::Node(self.id, identity);
        for event in events {
            match event {
                Event::Children {
                    parent,
                    added,
                    index,
                    child,
                } => self.bridge.children_changed(
                    parent.map_or(window, node),
                    added,
                    index,
                    node(child),
                ),
                Event::State {
                    node: identity,
                    state,
                    on,
                } => self.bridge.state_changed(node(identity), state, on),
                Event::Property {
                    node: identity,
                    name,
                    value,
                } => self.bridge.emit(
                    node(identity),
                    EVENT_OBJECT,
                    "PropertyChange",
                    name,
                    (0, 0),
                    value,
                ),
                Event::Text {
                    node: identity,
                    inserted,
                    start,
                    text,
                } => {
                    let length = handler::count(text::char_count(&text));
                    self.bridge.emit(
                        node(identity),
                        EVENT_OBJECT,
                        "TextChanged",
                        if inserted { "insert" } else { "delete" },
                        (handler::count(start), length),
                        Value::from(text),
                    );
                }
                Event::Caret {
                    node: identity,
                    offset,
                } => self.bridge.emit(
                    node(identity),
                    EVENT_OBJECT,
                    "TextCaretMoved",
                    "",
                    (handler::count(offset), 0),
                    Value::from(0i32),
                ),
                Event::TextSelection { node: identity } => self.bridge.emit(
                    node(identity),
                    EVENT_OBJECT,
                    "TextSelectionChanged",
                    "",
                    (0, 0),
                    Value::from(0i32),
                ),
                Event::Focus { node: identity } => self.bridge.emit(
                    node(identity),
                    EVENT_FOCUS,
                    "Focus",
                    "",
                    (0, 0),
                    Value::from(0i32),
                ),
            }
        }
    }

    pub fn set_active(&self, active: bool) {
        let title = {
            let model = self.bridge.model.borrow();
            match model.windows.get(&self.id) {
                Some(window) => window.current_title(),
                None => return,
            }
        };
        let window = Target::Window(self.id);
        self.bridge.emit(
            window,
            EVENT_WINDOW,
            if active { "Activate" } else { "Deactivate" },
            "",
            (0, 0),
            Value::from(title),
        );
        self.bridge
            .state_changed(window, roles::state::ACTIVE, active);
    }

    pub fn announce(&self, text: &str, priority: AnnouncementPriority) {
        let focused = {
            let model = self.bridge.model.borrow();
            match model.windows.get(&self.id) {
                Some(window) => window.tree.focused,
                None => return,
            }
        };
        let source = match focused {
            Some(node) if !self.bridge.announcements_registered() => Target::Node(self.id, node),
            _ => Target::Window(self.id),
        };
        let politeness = match priority {
            AnnouncementPriority::High => 2,
            AnnouncementPriority::Low | AnnouncementPriority::Medium => 1,
        };
        self.bridge.emit(
            source,
            EVENT_OBJECT,
            "Announcement",
            "",
            (politeness, 0),
            Value::from(text),
        );
    }

    pub fn take_requests(&self) -> Vec<AccessibleRequest> {
        self.bridge
            .model
            .borrow_mut()
            .windows
            .get_mut(&self.id)
            .map(|window| std::mem::take(&mut window.actions))
            .unwrap_or_default()
    }
}

impl Drop for AccessibleWindow {
    fn drop(&mut self) {
        let index = {
            let mut model = self.bridge.model.borrow_mut();
            let index = model.window_index(self.id);
            model.windows.remove(&self.id);
            index
        };
        if let Some(index) = index {
            self.bridge
                .children_changed(Target::Root, false, index, Target::Window(self.id));
        }
    }
}
