use crate::content::readable;
use crate::live::Place;
use crate::menus;
use crate::parse::{self, Parsed, field};
use crate::script::Script;
use choscorui::Documents;
use choscorui::compose::LoweredMenus;
use choscorui::compose::view::{CommandMenu, Env, Live};
use choscorui::core::{Image, MenuCommandId, MenuSpec, Rect, StatusItemSpec};
use choscorui_luau::mlua::{Function, Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

const LOG: &str = "choscorui.luau";

#[derive(Clone)]
pub(crate) struct Tray {
    id: String,
    title: String,
    tooltip: Option<String>,
    image: Option<PathBuf>,
    colored: bool,
    menu: Option<CommandMenu>,
    click: Option<Function>,
}

#[derive(Default)]
pub(crate) struct Trays {
    shown: RefCell<Option<LoweredMenus>>,
    clicks: RefCell<HashMap<String, Function>>,
    dock: RefCell<Option<LoweredMenus>>,
    images: RefCell<HashMap<PathBuf, Image>>,
}

fn menu(place: &Place, title: String, value: Value) -> CommandMenu {
    menus::check(place, &value);
    CommandMenu::new(title, menus::items(place, value))
}

fn tray(place: &Place, value: &Value, number: usize) -> Parsed<Tray> {
    let Value::Table(table) = value else {
        return Err("expected a table, such as { title = \"Notes\", items = { ... } }".to_owned());
    };
    let known = [
        "id", "title", "tooltip", "image", "colored", "items", "onClick",
    ];
    parse::only(table, &known)?;
    let title = field(table, "title", parse::text)?.unwrap_or_default();
    let root = &place.script.root;
    let image = field(table, "image", |value| {
        readable(root, value).map(|(_, path)| path)
    })?;
    if title.is_empty() && image.is_none() {
        return Err("the tray item needs a title or an image".to_owned());
    }
    let items = match table.raw_get("items").unwrap_or(Value::Nil) {
        Value::Nil => None,
        items => Some(menu(&place.part("items"), title.clone(), items)),
    };
    Ok(Tray {
        id: field(table, "id", parse::text)?.unwrap_or_else(|| format!("tray-{number}")),
        title,
        tooltip: field(table, "tooltip", parse::text)?,
        image,
        colored: field(table, "colored", parse::boolean)? == Some(true),
        menu: items,
        click: field(table, "onClick", parse::function)?,
    })
}

pub(crate) fn trays(place: &Place, value: &Value) -> Live<Vec<Tray>> {
    let place = place.part("trays");
    let inner = place.clone();
    place.live(value, Vec::new(), move |value| {
        let number = std::cell::Cell::new(0);
        let trays = parse::list(value, |value| {
            number.set(number.get() + 1);
            tray(&inner, value, number.get())
        })?;
        for (index, tray) in trays.iter().enumerate() {
            if trays[..index].iter().any(|other| other.id == tray.id) {
                return Err(format!("two tray items have the id {:?}", tray.id));
            }
        }
        Ok(trays)
    })
}

pub(crate) fn dock(place: &Place, value: Value) -> CommandMenu {
    menu(&place.part("dockMenu"), String::new(), value)
}

type Refused = Box<dyn std::error::Error>;

fn warn(env: &Env, what: &str, error: &dyn std::fmt::Display) {
    env.log().warn(LOG, &format!("{what}: {error}"));
}

impl Trays {
    fn image(&self, env: &Env, path: &PathBuf) -> Option<Image> {
        if let Some(image) = self.images.borrow().get(path) {
            return Some(image.clone());
        }
        let decode = env.services().image_decoder()?;
        let bytes = std::fs::read(path).map_err(|error| error.to_string());
        match bytes.and_then(|bytes| decode(&bytes).map_err(|error| error.to_string())) {
            Ok(image) => {
                self.images.borrow_mut().insert(path.clone(), image.clone());
                Some(image)
            }
            Err(error) => {
                warn(env, "a tray image did not load", &error);
                None
            }
        }
    }

    fn spec(&self, env: &Env, tray: &Tray, menu: Option<MenuSpec>) -> StatusItemSpec {
        let mut spec = StatusItemSpec::new(tray.title.clone()).identifier(tray.id.clone());
        spec.tooltip.clone_from(&tray.tooltip);
        spec.menu = menu;
        match tray.image.as_ref().and_then(|path| self.image(env, path)) {
            Some(image) if tray.colored => spec.image(image),
            Some(image) => spec.template_image(image),
            None => spec,
        }
    }

    fn show(&self, env: &Env, trays: &[Tray]) -> Result<(), Refused> {
        let menus: Vec<CommandMenu> = trays.iter().filter_map(|tray| tray.menu.clone()).collect();
        let lowered = LoweredMenus::lower(&menus, env)?;
        let mut menus = lowered.model().menus().iter().cloned();
        let specs: Vec<StatusItemSpec> = trays
            .iter()
            .map(|tray| {
                let menu = tray.menu.as_ref().and_then(|_| menus.next());
                self.spec(env, tray, menu)
            })
            .collect();
        *self.clicks.borrow_mut() = trays
            .iter()
            .filter_map(|tray| Some((tray.id.clone(), tray.click.clone()?)))
            .collect();
        *self.shown.borrow_mut() = Some(lowered);
        let services = env.services();
        for old in services.status_items() {
            if !specs.iter().any(|spec| spec.identifier == old.identifier) {
                services.remove_status_item(&old.identifier)?;
            }
        }
        for spec in specs {
            if !services.status_items().contains(&spec) {
                services.set_status_item(Some(spec))?;
            }
        }
        Ok(())
    }

    pub fn show_trays(&self, env: &Env, trays: &[Tray]) {
        if trays.is_empty() && env.services().status_items().is_empty() {
            return;
        }
        if let Err(error) = self.show(env, trays) {
            warn(env, "the tray was not shown", &error);
        }
    }

    pub fn show_dock(&self, env: &Env, menu: Option<CommandMenu>) {
        if menu.is_none() && self.dock.borrow().is_none() {
            return;
        }
        let show = || -> Result<(), Refused> {
            let lowered = LoweredMenus::lower(menu.as_slice(), env)?;
            let spec = lowered.model().menus().first();
            env.services().set_dock_menu(spec)?;
            *self.dock.borrow_mut() = Some(lowered);
            Ok(())
        };
        if let Err(error) = show() {
            warn(env, "the Dock menu was not shown", &error);
        }
    }

    pub fn choose(&self, id: MenuCommandId, dock: bool) {
        let menus = if dock { &self.dock } else { &self.shown };
        let action = menus.borrow().as_ref().and_then(|menus| menus.action(id));
        if let Some(action) = action {
            action();
        }
    }

    pub fn click(&self, script: &Script, id: &str, frame: Rect) {
        let Some(click) = self.clicks.borrow().get(id).cloned() else {
            return;
        };
        let place = script.table().and_then(|place: Table| {
            place.raw_set("x", frame.origin.x)?;
            place.raw_set("y", frame.origin.y)?;
            place.raw_set("width", frame.size.width)?;
            place.raw_set("height", frame.size.height)?;
            Ok(place)
        });
        match place {
            Ok(place) => script.act(&click, place),
            Err(error) => script.fail(&error),
        }
    }
}

fn bar_menu(place: &Place, value: &Value) -> Parsed<CommandMenu> {
    match value {
        Value::String(_) => {
            let [app, edit, window] = CommandMenu::standard();
            let names = [("app", 0), ("edit", 1), ("window", 2), ("file", 3)];
            let index = parse::name("menu", value, &names)?;
            let file = place.script.documents.get().map(Documents::file_menu);
            [Some(app), Some(edit), Some(window), file]
                .into_iter()
                .nth(index)
                .flatten()
                .ok_or_else(|| "the \"file\" menu needs the documents option".to_owned())
        }
        Value::Table(table) => {
            parse::only(table, &["title", "items"])?;
            let title = field(table, "title", parse::text)?.ok_or("the menu needs a title")?;
            let items = table.raw_get("items").unwrap_or(Value::Nil);
            Ok(menu(&place.part(&title), title, items))
        }
        _ => Err(
            "expected \"app\", \"file\", \"edit\", \"window\", or { title = ..., items = ... }"
                .to_owned(),
        ),
    }
}

pub(crate) fn bar(place: &Place, value: &Value) -> Live<Vec<CommandMenu>> {
    let place = place.part("menus");
    let inner = place.clone();
    place.live(value, CommandMenu::standard().into(), move |value| {
        parse::list(value, |value| bar_menu(&inner, value))
    })
}
