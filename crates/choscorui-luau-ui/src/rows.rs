use crate::live::Place;
use crate::node::{Node, broken, build};
use crate::parse::{self, Parsed, kind_of};
use crate::problem::Problem;
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Branch, Cx, ForEach, HorizontalAlignment, LazyHStack, LazyVStack, RowList, ScrollView,
    View,
};
use choscorui::core::Axis;
use choscorui_luau::mlua::{self, Function, IntoLua, Lua, Value};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum RowKey {
    Text(Vec<u8>),
    Number(u64),
}

impl RowKey {
    pub fn parse(value: &Value) -> Parsed<Self> {
        Self::of(value).ok_or_else(|| {
            format!(
                "expected an id, which is text or a number, got a {}",
                kind_of(value)
            )
        })
    }

    pub fn optional(value: &Value) -> Parsed<Option<Self>> {
        match value {
            Value::Nil => Ok(None),
            value => Self::parse(value).map(Some),
        }
    }

    pub fn many(value: &Value) -> Parsed<Vec<Self>> {
        match value {
            Value::Table(list) => list
                .sequence_values::<Value>()
                .flatten()
                .map(|id| Self::parse(&id))
                .collect(),
            value => Err(format!("expected a list of ids, got a {}", kind_of(value))),
        }
    }

    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) => Some(Self::Text(text.as_bytes().to_vec())),
            Value::Integer(number) => Some(Self::Number((*number as f64).to_bits())),
            Value::Number(number) => Some(Self::Number(number.to_bits())),
            _ => None,
        }
    }
}

impl IntoLua for RowKey {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::Text(text) => mlua::BString::from(text).into_lua(lua),
            Self::Number(bits) => f64::from_bits(bits).into_lua(lua),
        }
    }
}

#[derive(Clone)]
struct Rows {
    place: Place,
    keys: Function,
    row: Function,
    content: Function,
}

impl Rows {
    fn of(node: &Node) -> Option<Self> {
        let Value::Table(rows) = node.get("rows") else {
            return None;
        };
        Some(Self {
            place: node.place.clone(),
            keys: rows.raw_get("keys").ok()?,
            row: rows.raw_get("row").ok()?,
            content: node.function("content")?,
        })
    }

    fn keys(&self) -> impl Fn() -> Rc<Vec<RowKey>> + 'static {
        let rows = self.clone();
        let last: RefCell<Rc<Vec<RowKey>>> = RefCell::default();
        move || {
            let script = &rows.place.script;
            match script.call(Phase::Live, &rows.keys, ()) {
                Ok(Value::Table(keys)) => {
                    let keys = keys
                        .sequence_values::<Value>()
                        .flatten()
                        .filter_map(|key| RowKey::of(&key))
                        .collect();
                    *last.borrow_mut() = Rc::new(keys);
                }
                Ok(_) => {}
                Err(problem) if problem.site.is_known() => script.report(problem),
                Err(problem) => script.report(Problem {
                    site: rows.place.site.clone(),
                    ..problem
                }),
            }
            last.borrow().clone()
        }
    }

    fn view(&self, key: &RowKey) -> AnyView {
        let script = &self.place.script;
        let row = match key {
            RowKey::Text(text) => {
                let text = mlua::BString::from(text.as_slice());
                script.call(Phase::Build, &self.row, text)
            }
            RowKey::Number(bits) => script.call(Phase::Build, &self.row, f64::from_bits(*bits)),
        };
        match row {
            Ok(row) => build(script, Phase::Build, &self.content, row).into_any(),
            Err(problem) => broken(script, problem),
        }
    }
}

pub(crate) fn each(node: &Node) -> Option<AnyView> {
    let rows = Rows::of(node)?;
    let keys = rows.keys();
    Some(
        ForEach::new(
            move || keys().to_vec(),
            RowKey::clone,
            move |key| rows.view(key),
        )
        .into_any(),
    )
}

const SELECTING: [&str; 6] = [
    "selected",
    "selection",
    "onActivate",
    "onDelete",
    "onMove",
    "reorder",
];

fn across(node: &Node) -> bool {
    node.optional("axis", parse::axis) == Some(Axis::Horizontal)
}

pub(crate) fn list(node: &Node) -> Option<AnyView> {
    if SELECTING.iter().all(|name| node.get(name).is_nil()) {
        return Some(ListView::new(node)?.into_any());
    }
    if across(node) {
        node.place
            .part("axis")
            .report("rows that people select or move are always vertical");
    }
    if !node.get("spacing").is_nil() {
        node.place.part("spacing").report(
            "rows that people select or move have no space between them; put padding in the row",
        );
    }
    let rows = Rows::of(node)?;
    let keys = rows.keys();
    let height = node.optional("rowHeight", parse::length).unwrap_or(32.0);
    let shown = rows.clone();
    let mut list = RowList::new(
        move || keys().to_vec(),
        RowKey::clone,
        height,
        move |key| shown.view(key),
    );
    match (node.get("selected"), node.get("selection")) {
        (Value::Nil, Value::Nil) => {}
        (one, Value::Nil) => {
            let place = node.place.part("selected");
            list = list.selected(place.binding(&one, None, RowKey::optional, |key| key)?);
        }
        (_, many) => {
            let place = node.place.part("selection");
            list = list.selection(place.binding(&many, Vec::new(), RowKey::many, |keys| keys)?);
        }
    }
    if let Some(open) = node.handler::<RowKey>("onActivate") {
        list = list.on_activate(move |key| open(key.clone()));
    }
    if let Some(delete) = node.handler::<Vec<RowKey>>("onDelete") {
        list = list.on_delete(move |keys| delete(keys));
    }
    let moved = match node.optional("reorder", parse::boolean) {
        Some(true) => {
            let Value::Table(source) = node.get("rows") else {
                return None;
            };
            let reorder = source.raw_get("reorder").unwrap_or(Value::Nil);
            if reorder.is_nil() {
                node.place.part("reorder").report(
                    "only a list in a state can reorder itself; pass the state, or use onMove",
                );
                None
            } else {
                Some(node.place.part("reorder").handler(&reorder))
            }
        }
        _ => node.handler("onMove"),
    };
    if let Some(moved) = moved {
        let keys = rows.keys();
        list = list.on_move(move |rows, to| {
            let keys = choscorui::Runtime::untracked(&keys);
            let ids: Vec<RowKey> = rows
                .iter()
                .filter_map(|row| keys.get(*row).cloned())
                .collect();
            let before = (to..keys.len())
                .find(|row| !rows.contains(row))
                .map(|row| keys[row].clone());
            moved((ids, before));
        });
    }
    Some(list.into_any())
}

pub(crate) struct ListView {
    rows: Rows,
    extent: f64,
    spacing: f64,
    across: bool,
}

impl ListView {
    pub fn new(node: &Node) -> Option<Self> {
        let across = across(node);
        let (size, usual) = if across {
            ("rowWidth", 120.0)
        } else {
            ("rowHeight", 32.0)
        };
        Some(Self {
            rows: Rows::of(node)?,
            extent: node.optional(size, parse::length).unwrap_or(usual),
            across,
            spacing: node.optional("spacing", parse::length).unwrap_or(0.0),
        })
    }
}

impl View for ListView {
    fn body(&self, cx: &mut Cx) -> impl View {
        let keys = cx.memo(self.rows.keys());
        let rows = self.rows.clone();
        let count = move || keys.get().len();
        let row = move |index: usize| {
            let rows = rows.clone();
            Branch::new(
                move || keys.get().get(index).cloned(),
                move |key| key.as_ref().map(|key| rows.view(key)),
            )
        };
        if self.across {
            let stack = LazyHStack::new(count, self.extent, row).spacing(self.spacing);
            ScrollView::new(stack).axis(Axis::Horizontal).into_any()
        } else {
            let stack = LazyVStack::new(count, self.extent, row).spacing(self.spacing);
            ScrollView::new(stack.alignment(HorizontalAlignment::Fill)).into_any()
        }
    }
}
