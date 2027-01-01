use crate::live::Place;
use crate::node::{Node, broken, build};
use crate::parse;
use crate::problem::Problem;
use crate::script::Phase;
use choscorui::compose::view::{
    AnyView, Branch, Cx, ForEach, HorizontalAlignment, LazyVStack, ScrollView, View,
};
use choscorui_luau::mlua::{self, Function, Value};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum RowKey {
    Text(Vec<u8>),
    Number(u64),
}

impl RowKey {
    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) => Some(Self::Text(text.as_bytes().to_vec())),
            Value::Integer(number) => Some(Self::Number((*number as f64).to_bits())),
            Value::Number(number) => Some(Self::Number(number.to_bits())),
            _ => None,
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

pub(crate) struct ListView {
    rows: Rows,
    height: f64,
    spacing: f64,
}

impl ListView {
    pub fn new(node: &Node) -> Option<Self> {
        Some(Self {
            rows: Rows::of(node)?,
            height: node.optional("rowHeight", parse::length).unwrap_or(32.0),
            spacing: node.optional("spacing", parse::length).unwrap_or(0.0),
        })
    }
}

impl View for ListView {
    fn body(&self, cx: &mut Cx) -> impl View {
        let keys = cx.memo(self.rows.keys());
        let rows = self.rows.clone();
        ScrollView::new(
            LazyVStack::new(
                move || keys.get().len(),
                self.height,
                move |index| {
                    let rows = rows.clone();
                    Branch::new(
                        move || keys.get().get(index).cloned(),
                        move |key| key.as_ref().map(|key| rows.view(key)),
                    )
                },
            )
            .spacing(self.spacing)
            .alignment(HorizontalAlignment::Fill),
        )
    }
}
