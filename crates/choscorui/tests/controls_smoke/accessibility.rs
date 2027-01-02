use super::pages::{ENABLED, PAGES, Probe};
use choscorui::core::SemanticRole;
use choscorui_linux::dbus::{Connection, MatchRule, Subscription, Value};
use std::cell::RefCell;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const EVENTS: &str = "org.a11y.atspi.Event.Object";
const BUS: &str = "org.freedesktop.DBus";

pub const SERVED: &str = "CHOSCORUI_SMOKE_SERVED";
const APP_ID: &str = "com.choscor.controls";
const CHECKED: u32 = 4;
const PATIENCE: Duration = Duration::from_secs(20);

const ALL: &[SemanticRole] = &[
    SemanticRole::Application,
    SemanticRole::Window,
    SemanticRole::Group,
    SemanticRole::Button,
    SemanticRole::Checkbox,
    SemanticRole::RadioButton,
    SemanticRole::RadioGroup,
    SemanticRole::TextField,
    SemanticRole::PasswordField,
    SemanticRole::SearchField,
    SemanticRole::StaticText,
    SemanticRole::List,
    SemanticRole::ListItem,
    SemanticRole::ScrollArea,
    SemanticRole::Slider,
    SemanticRole::SpinButton,
    SemanticRole::ProgressIndicator,
    SemanticRole::Tab,
    SemanticRole::TabList,
    SemanticRole::TabPanel,
    SemanticRole::Table,
    SemanticRole::Row,
    SemanticRole::Cell,
    SemanticRole::ColumnHeader,
    SemanticRole::Tree,
    SemanticRole::TreeItem,
    SemanticRole::Menu,
    SemanticRole::MenuItem,
    SemanticRole::ComboBox,
    SemanticRole::PopUpButton,
    SemanticRole::Tooltip,
    SemanticRole::Dialog,
    SemanticRole::Toolbar,
    SemanticRole::StatusBar,
    SemanticRole::Image,
    SemanticRole::Link,
    SemanticRole::ScrollBar,
    SemanticRole::MenuBar,
    SemanticRole::MenuBarItem,
    SemanticRole::Switch,
];

fn atspi(role: SemanticRole) -> (&'static str, &'static str) {
    match role {
        SemanticRole::Application => ("application", ""),
        SemanticRole::Window => ("window", ""),
        SemanticRole::Group => ("panel", ""),
        SemanticRole::Button => ("push button", ""),
        SemanticRole::Checkbox => ("check box", ""),
        SemanticRole::RadioButton => ("radio button", ""),
        SemanticRole::RadioGroup => ("panel", "radiogroup"),
        SemanticRole::TextField => ("entry", ""),
        SemanticRole::PasswordField => ("password text", ""),
        SemanticRole::SearchField => ("entry", "searchbox"),
        SemanticRole::StaticText => ("label", ""),
        SemanticRole::List => ("list", ""),
        SemanticRole::ListItem => ("list item", ""),
        SemanticRole::ScrollArea => ("scroll pane", ""),
        SemanticRole::Slider => ("slider", ""),
        SemanticRole::SpinButton => ("spin button", ""),
        SemanticRole::ProgressIndicator => ("progress bar", ""),
        SemanticRole::Tab => ("page tab", ""),
        SemanticRole::TabList => ("page tab list", ""),
        SemanticRole::TabPanel => ("panel", "tabpanel"),
        SemanticRole::Table => ("table", ""),
        SemanticRole::Row => ("table row", ""),
        SemanticRole::Cell => ("table cell", ""),
        SemanticRole::ColumnHeader => ("column header", ""),
        SemanticRole::Tree => ("tree", ""),
        SemanticRole::TreeItem => ("tree item", ""),
        SemanticRole::Menu => ("menu", ""),
        SemanticRole::MenuItem => ("menu item", ""),
        SemanticRole::ComboBox => ("combo box", ""),
        SemanticRole::PopUpButton => ("combo box", "button"),
        SemanticRole::Tooltip => ("tool tip", ""),
        SemanticRole::Dialog => ("dialog", ""),
        SemanticRole::Toolbar => ("tool bar", ""),
        SemanticRole::StatusBar => ("status bar", ""),
        SemanticRole::Image => ("image", ""),
        SemanticRole::Link => ("link", ""),
        SemanticRole::ScrollBar => ("scroll bar", ""),
        SemanticRole::MenuBar => ("menu bar", ""),
        SemanticRole::MenuBarItem => ("menu", "menuitem"),
        SemanticRole::Switch => ("toggle button", "switch"),
    }
}

const SHARED_ROLES: &[&str] = &["panel", "entry", "combo box", "menu", "toggle button"];

const NOT_SHOWN: &[(SemanticRole, &str)] = &[
    (
        SemanticRole::Window,
        "a window is the `frame` object of the bridge, and no node has the Window role",
    ),
    (
        SemanticRole::TreeItem,
        "the column browser shows its levels as lists, and no view makes a tree item",
    ),
];

#[derive(Clone, Debug)]
struct Object {
    path: String,
    role: String,
    xml_roles: String,
    name: String,
}

impl Object {
    fn is(&self, role: SemanticRole, name: &str) -> bool {
        let (atspi_role, xml_roles) = atspi(role);
        self.role == atspi_role && self.xml_roles == xml_roles && self.name == name
    }
}

struct Served(Child);

impl Served {
    fn start() -> Self {
        let test = std::env::current_exe().expect("the test knows its path");
        let child = Command::new(test).env(SERVED, "1").spawn();
        Self(child.expect("the app starts"))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn accessibility_bus() -> Connection {
    let session = Connection::session().unwrap();
    let address = session
        .call_method(
            "org.a11y.Bus",
            "/org/a11y/bus",
            "org.a11y.Bus",
            "GetAddress",
            &[],
        )
        .unwrap();
    Connection::open_private(address[0].as_str().unwrap()).unwrap()
}

fn reference(value: &Value) -> (String, String) {
    let fields = value.as_struct().unwrap();
    (
        fields[0].as_str().unwrap().to_owned(),
        fields[1].as_str().unwrap().to_owned(),
    )
}

fn wait_for<T>(what: impl Fn() -> String, mut condition: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(value) = condition() {
            return value;
        }
        assert!(Instant::now() < deadline, "{}", what());
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Client {
    bus: Connection,
    app: String,
}

impl Client {
    fn find(pid: u32) -> Self {
        let bus = accessibility_bus();
        let app = wait_for(
            || format!("the registry does not list the app (process {pid})"),
            || {
                let desktop = bus
                    .call_method(REGISTRY, ROOT, ACCESSIBLE, "GetChildren", &[])
                    .ok()?;
                desktop[0]
                    .as_array()?
                    .iter()
                    .map(reference)
                    .filter(|(_, path)| path == ROOT)
                    .map(|(name, _)| name)
                    .find(|name| {
                        bus.call_method(
                            BUS,
                            "/org/freedesktop/DBus",
                            BUS,
                            "GetConnectionUnixProcessID",
                            &[Value::from(name.as_str())],
                        )
                        .is_ok_and(|reply| reply[0].as_u32() == Some(pid))
                    })
            },
        );
        Self { bus, app }
    }

    fn call(
        &self,
        path: &str,
        interface: &str,
        member: &str,
        args: &[Value],
    ) -> Option<Vec<Value>> {
        self.bus
            .call_method(&self.app, path, interface, member, args)
            .ok()
    }

    fn walk(&self) -> Option<Vec<Object>> {
        let mut found = Vec::new();
        let mut pending = vec![ROOT.to_owned()];
        while let Some(path) = pending.pop() {
            let role = self.call(&path, ACCESSIBLE, "GetRoleName", &[])?;
            let name = self
                .bus
                .get_property(&self.app, &path, ACCESSIBLE, "Name")
                .ok()?;
            let role = role[0].as_str()?.to_owned();
            let xml_roles = if SHARED_ROLES.contains(&role.as_str()) {
                let attributes = self.call(&path, ACCESSIBLE, "GetAttributes", &[])?;
                let xml_roles = attributes[0].get("xml-roles").and_then(Value::as_str);
                xml_roles.unwrap_or_default().to_owned()
            } else {
                String::new()
            };
            let children = self.call(&path, ACCESSIBLE, "GetChildren", &[])?;
            found.push(Object {
                role,
                xml_roles,
                name: name.as_str()?.to_owned(),
                path,
            });
            let children = children[0].as_array()?;
            pending.extend(children.iter().rev().map(|child| reference(child).1));
        }
        Some(found)
    }

    fn walk_until(&self, what: &str, condition: impl Fn(&[Object]) -> bool) -> Vec<Object> {
        let last = RefCell::new(Vec::new());
        wait_for(
            || format!("{what}; the last walk found {:#?}", last.borrow()),
            || {
                let found = self.walk()?;
                if condition(&found) {
                    return Some(found);
                }
                *last.borrow_mut() = found;
                None
            },
        )
    }

    fn wait_title(&self, page: &str) {
        let last = RefCell::new(Vec::new());
        wait_for(
            || format!("no window is {page:?}; the windows are {:?}", last.borrow()),
            || {
                let windows = self.call(ROOT, ACCESSIBLE, "GetChildren", &[])?;
                let names: Vec<String> = windows[0]
                    .as_array()?
                    .iter()
                    .filter_map(|window| {
                        let path = reference(window).1;
                        let name = self.bus.get_property(&self.app, &path, ACCESSIBLE, "Name");
                        name.ok()?.as_str().map(str::to_owned)
                    })
                    .collect();
                let shown = names.iter().any(|name| name == page);
                *last.borrow_mut() = names;
                shown.then_some(())
            },
        );
    }

    fn click(&self, path: &str) {
        let name = self
            .call(path, ACTION, "GetName", &[Value::from(0i32)])
            .unwrap();
        assert_eq!(name[0].as_str(), Some("click"), "{path}");
        let done = self
            .call(path, ACTION, "DoAction", &[Value::from(0i32)])
            .unwrap();
        assert_eq!(done[0].as_bool(), Some(true), "{path}");
    }

    fn has_state(&self, path: &str, state: u32) -> bool {
        let reply = self.call(path, ACCESSIBLE, "GetState", &[]).unwrap();
        let words = reply[0].as_array().unwrap();
        let word = words[(state / 32) as usize].as_u32().unwrap();
        word & (1 << (state % 32)) != 0
    }

    fn events(&self) -> Subscription {
        self.bus
            .subscribe(MatchRule::signal().sender(&self.app).interface(EVENTS))
            .unwrap()
    }

    fn event(&self, events: &Subscription, member: &str, path: &str, detail: &str) -> Vec<Value> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "no {member} {detail} event from {path}");
            let signal = self
                .bus
                .wait_signal(events, Some(left))
                .unwrap_or_else(|error| panic!("no {member} {detail} event from {path}: {error}"));
            let args = signal.args().unwrap();
            if signal.member().as_deref() == Some(member)
                && signal.path().as_deref() == Some(path)
                && args[0].as_str() == Some(detail)
            {
                return args;
            }
        }
    }
}

fn path_of(found: &[Object], role: SemanticRole, name: &str) -> String {
    found
        .iter()
        .find(|object| object.is(role, name))
        .map(|object| object.path.clone())
        .unwrap_or_else(|| panic!("no {role:?} named {name:?}: {found:#?}"))
}

fn each_role_is_walked_or_has_a_reason() {
    let app = (SemanticRole::Application, APP_ID);
    for &role in ALL {
        let shown = PAGES.iter().flat_map(|page| page.shows).chain([&app]);
        let walked = shown.filter(|(expected, _)| *expected == role).count();
        let skipped = NOT_SHOWN
            .iter()
            .filter(|(skipped, _)| *skipped == role)
            .count();
        assert_eq!(walked + skipped, 1, "{role:?} is {:?}", atspi(role));
        let (atspi_role, xml_roles) = atspi(role);
        assert!(xml_roles.is_empty() || SHARED_ROLES.contains(&atspi_role));
    }
}

pub fn a_client_in_another_process_reads_and_invokes_every_role() {
    each_role_is_walked_or_has_a_reason();
    let served = Served::start();
    let client = Client::find(served.0.id());
    client.wait_title(PAGES[0].title);
    let mut found = client.walk_until("the application has no name", |found| {
        found
            .iter()
            .any(|object| object.is(SemanticRole::Application, APP_ID))
    });
    for (index, page) in PAGES.iter().enumerate() {
        if index > 0 {
            client.click(&path_of(&found, SemanticRole::Button, page.title));
            client.wait_title(page.title);
        }
        match page.probe {
            Probe::Look => {}
            Probe::Activate(name) => {
                let found = client.walk_until(&format!("no button {name:?}"), |found| {
                    found
                        .iter()
                        .any(|object| object.is(SemanticRole::Button, name))
                });
                client.click(&path_of(&found, SemanticRole::Button, name));
            }
            Probe::Focus(name) => {
                let found = client.walk_until(&format!("no object {name:?}"), |found| {
                    found.iter().any(|object| object.name == name)
                });
                let target = found.iter().find(|object| object.name == name).unwrap();
                let done = client
                    .call(&target.path, COMPONENT, "GrabFocus", &[])
                    .unwrap();
                assert_eq!(done[0].as_bool(), Some(true));
            }
        }
        found = client.walk_until(
            &format!("the {} page lacks {:?}", page.title, page.shows),
            |found| {
                page.shows
                    .iter()
                    .all(|(role, name)| found.iter().any(|object| object.is(*role, name)))
            },
        );
    }

    let checkbox = path_of(&found, SemanticRole::Checkbox, ENABLED);
    assert!(client.has_state(&checkbox, CHECKED));
    let events = client.events();
    client.click(&checkbox);
    let changed = client.event(&events, "StateChanged", &checkbox, "checked");
    assert_eq!(changed[1].as_i64(), Some(0));
    assert!(!client.has_state(&checkbox, CHECKED));
}
