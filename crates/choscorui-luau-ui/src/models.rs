use crate::node::Node;
use crate::parse::{self, Parsed, field};
use crate::rows::RowKey;
use choscorui::ControlKind;
use choscorui::compose::view::{AnyView, Configured, DataTable, Live, View};
use choscorui::controls::{
    ColumnBrowser, ControlMessage, ControlValue, ItemView, TextItemDelegate,
};
use choscorui::core::{
    ItemKey, ItemModel, ModelChange, Role, SelectionMode, SemanticRole, Value as Datum,
};
use choscorui_luau::mlua::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

struct Row {
    id: RowKey,
    cells: Vec<Datum>,
    children: Vec<Self>,
}

struct Entry {
    cells: Vec<Datum>,
    parent: Option<ItemKey>,
    row: usize,
    children: Vec<ItemKey>,
}

#[derive(Default)]
struct Numbers {
    keys: HashMap<RowKey, ItemKey>,
    ids: Vec<RowKey>,
    models: u64,
}

impl Numbers {
    fn of(&mut self, id: &RowKey) -> ItemKey {
        if let Some(key) = self.keys.get(id) {
            return *key;
        }
        let key = ItemKey(self.ids.len() as u64);
        self.ids.push(id.clone());
        self.keys.insert(id.clone(), key);
        key
    }
}

#[derive(Default)]
struct Rows {
    revision: u64,
    headers: Rc<[String]>,
    roots: Vec<ItemKey>,
    entries: HashMap<ItemKey, Entry>,
}

impl Rows {
    fn add(
        &mut self,
        numbers: &mut Numbers,
        rows: &[Row],
        parent: Option<ItemKey>,
    ) -> Vec<ItemKey> {
        rows.iter()
            .enumerate()
            .map(|(index, row)| {
                let key = numbers.of(&row.id);
                let children = self.add(numbers, &row.children, Some(key));
                let entry = Entry {
                    cells: row.cells.clone(),
                    parent,
                    row: index,
                    children,
                };
                self.entries.insert(key, entry);
                key
            })
            .collect()
    }

    fn siblings(&self, parent: Option<ItemKey>) -> &[ItemKey] {
        match parent {
            None => &self.roots,
            Some(key) => self.entries.get(&key).map_or(&[], |entry| &entry.children),
        }
    }
}

impl ItemModel for Rows {
    fn row_count(&self, parent: Option<ItemKey>) -> usize {
        self.siblings(parent).len()
    }

    fn column_count(&self) -> usize {
        self.headers.len().max(1)
    }

    fn key(&self, parent: Option<ItemKey>, row: usize) -> Option<ItemKey> {
        self.siblings(parent).get(row).copied()
    }

    fn parent(&self, key: ItemKey) -> Option<ItemKey> {
        self.entries.get(&key)?.parent
    }

    fn row(&self, key: ItemKey) -> Option<usize> {
        self.entries.get(&key).map(|entry| entry.row)
    }

    fn data(&self, key: ItemKey, column: usize, role: Role) -> Datum {
        let shown = matches!(
            role,
            Role::Display | Role::Edit | Role::Sort | Role::Accessibility
        );
        self.entries
            .get(&key)
            .and_then(|entry| entry.cells.get(column).filter(|_| shown))
            .cloned()
            .unwrap_or(Datum::None)
    }

    fn header(&self, column: usize, role: Role) -> Datum {
        match self.headers.get(column).filter(|_| role == Role::Display) {
            Some(header) => Datum::Text(header.clone()),
            None => Datum::None,
        }
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn changes_since(&self, _revision: u64) -> Vec<ModelChange> {
        vec![ModelChange::Reset]
    }
}

fn datum(value: &Value) -> Parsed<Datum> {
    Ok(match value {
        Value::Boolean(value) => Datum::Bool(*value),
        Value::Integer(value) => Datum::Int(*value),
        Value::Number(value) => Datum::Float(*value),
        value => Datum::Text(parse::text(value)?),
    })
}

fn row(value: &Value) -> Parsed<Row> {
    let Value::Table(table) = value else {
        return Err("expected a row".to_owned());
    };
    Ok(Row {
        id: field(table, "id", RowKey::parse)?.ok_or("the row has no id")?,
        cells: field(table, "cells", |cells| parse::list(cells, datum))?.unwrap_or_default(),
        children: field(table, "children", |rows| parse::list(rows, row))?.unwrap_or_default(),
    })
}

struct Source {
    rows: Live<Rc<Vec<Row>>>,
    headers: Rc<[String]>,
    numbers: Rc<RefCell<Numbers>>,
}

impl Source {
    fn of(node: &Node, headers: Vec<String>) -> Self {
        let rows = node.place.live(&node.get("rows"), Rc::default(), |value| {
            parse::list(value, row).map(Rc::new)
        });
        Self {
            rows,
            headers: headers.into(),
            numbers: Rc::default(),
        }
    }

    fn model(&self) -> impl Fn() -> Box<dyn ItemModel> + 'static + use<> {
        let (rows, headers) = (self.rows.clone(), self.headers.clone());
        let numbers = self.numbers.clone();
        move || {
            let rows = rows.get();
            let mut numbers = numbers.borrow_mut();
            numbers.models += 1;
            let mut model = Rows {
                revision: numbers.models,
                headers: headers.clone(),
                ..Rows::default()
            };
            model.roots = model.add(&mut numbers, &rows, None);
            Box::new(model)
        }
    }

    fn flat_ids(&self) -> impl Fn() -> Vec<RowKey> + 'static + use<> {
        let rows = self.rows.clone();
        move || rows.get().iter().map(|row| row.id.clone()).collect()
    }
}

pub(crate) fn table(node: &Node) -> Option<AnyView> {
    let headers = node.optional("headers", |value| parse::list(value, parse::text))?;
    let hidden = node
        .optional("hidden", |value| parse::list(value, parse::count))
        .unwrap_or_default();
    let source = Source::of(node, headers);
    let ids = source.flat_ids();
    let selection = match node.get("selection") {
        Value::Nil => None,
        value => Some(node.place.part("selection").binding(
            &value,
            Vec::new(),
            RowKey::many,
            |ids| ids,
        )?),
    };
    let (filter, empty) = (
        node.optional("filter", parse::text),
        node.optional("empty", parse::text).unwrap_or_default(),
    );
    let menu = node.optional("columnMenu", parse::text);
    let size = node.optional("pageSize", parse::count).unwrap_or(10);
    let (previous, next) = (
        node.words_or("previous", "choscorui.page.previous"),
        node.words_or("next", "choscorui.page.next"),
    );
    let (name, first, fresh) = (node.label(), source.model(), source.model());
    let mut table: DataTable = Configured::custom(ControlKind::Table, move |env| {
        let model = choscorui::Runtime::untracked(&first);
        let mut table = choscorui::controls::DataTable::new(
            name.get().resolve(env),
            model,
            previous.get().resolve(env),
            next.get().resolve(env),
        )
        .with_page_size(size)
        .with_empty(empty.clone());
        if let Some(filter) = &filter {
            table = table.with_filter(filter.clone(), None);
        }
        if let Some(menu) = &menu {
            table = table.with_column_menu(menu.clone());
        }
        hidden
            .iter()
            .fold(table, |table, column| table.with_hidden(column - 1))
    })
    .update(move |table, _| table.replace_model(fresh()));
    if let Some(selection) = selection {
        let (shown, chosen) = (source.flat_ids(), selection);
        table = table
            .value(move || {
                let wanted = chosen.get();
                let ids = shown().into_iter().enumerate();
                let rows = ids.filter(|(_, id)| wanted.contains(id));
                ControlValue::Indices(rows.map(|(row, _)| row).collect())
            })
            .on_message(move |message| {
                if let ControlMessage::Changed(ControlValue::Indices(rows)) = message {
                    let ids = choscorui::Runtime::untracked(&ids);
                    selection.set(
                        rows.iter()
                            .filter_map(|row| ids.get(*row).cloned())
                            .collect(),
                    );
                }
            });
    }
    Some(table.into_any())
}

pub(crate) fn tree(node: &Node) -> Option<AnyView> {
    let source = Source::of(node, Vec::new());
    let open = node.optional("open", RowKey::many).unwrap_or_default();
    let selected = match node.get("selected") {
        Value::Nil => None,
        value => Some(node.place.part("selected").binding(
            &value,
            None,
            RowKey::optional,
            |id| id,
        )?),
    };
    let (name, first, fresh) = (node.label(), source.model(), source.model());
    let numbers = source.numbers.clone();
    let mut tree = Configured::custom(ControlKind::ListView, move |env| {
        let model = choscorui::Runtime::untracked(&first);
        let mut view = ItemView::new(name.get().resolve(env), SemanticRole::Tree, 1.0)
            .with_model(model, Box::new(TextItemDelegate::default()))
            .with_styled_rows()
            .reporting_keys();
        view.set_selection_mode(SelectionMode::Single);
        let mut numbers = numbers.borrow_mut();
        view.restore_expanded(open.iter().map(|id| numbers.of(id)));
        view
    })
    .update(move |view, _| view.replace_model(fresh()));
    if let Some(selected) = selected {
        let (shown, numbers, chosen) = (source.numbers.clone(), source.numbers.clone(), selected);
        tree = tree
            .value(move || {
                let key = chosen.get().map(|id| shown.borrow_mut().of(&id));
                ControlValue::Indices(key.map(|key| key.0 as usize).into_iter().collect())
            })
            .on_message(move |message| {
                if let ControlMessage::Changed(ControlValue::Indices(keys)) = message {
                    let id = keys
                        .first()
                        .and_then(|key| numbers.borrow().ids.get(*key).cloned());
                    selected.set(id);
                }
            });
    }
    if let Some(activate) = node.handler::<RowKey>("onActivate") {
        let numbers = source.numbers.clone();
        tree = tree.on_item(move |key| {
            let id = numbers.borrow().ids.get(key).cloned();
            if let Some(id) = id {
                activate(id);
            }
        });
    }
    Some(tree.into_any())
}

pub(crate) fn column_browser(node: &Node) -> Option<AnyView> {
    let source = Source::of(node, Vec::new());
    let path = match node.get("path") {
        Value::Nil => None,
        value => Some(node.place.part("path").binding(
            &value,
            Vec::new(),
            RowKey::many,
            |ids| ids,
        )?),
    };
    let (name, first, fresh) = (node.label(), source.model(), source.model());
    let mut browser = Configured::custom(ControlKind::ListView, move |env| {
        let model = choscorui::Runtime::untracked(&first);
        ColumnBrowser::new().hosted(name.get().resolve(env), model)
    })
    .update(move |browser, _| browser.replace_model(fresh()));
    if let Some(path) = path {
        let (shown, rows) = (source.rows.clone(), source.rows.clone());
        browser = browser
            .value(move || ControlValue::Indices(rows_of(&shown.get(), &path.get())))
            .on_message(move |message| {
                if let ControlMessage::Changed(ControlValue::Indices(chosen)) = message {
                    let rows = choscorui::Runtime::untracked(|| rows.get());
                    path.set(ids_of(&rows, chosen));
                }
            });
    }
    Some(browser.into_any())
}

fn rows_of(mut level: &[Row], path: &[RowKey]) -> Vec<usize> {
    let mut chosen = Vec::new();
    for id in path {
        let Some(row) = level.iter().position(|row| row.id == *id) else {
            break;
        };
        chosen.push(row);
        level = &level[row].children;
    }
    chosen
}

fn ids_of(mut level: &[Row], chosen: &[usize]) -> Vec<RowKey> {
    let mut path = Vec::new();
    for row in chosen {
        let Some(row) = level.get(*row) else { break };
        path.push(row.id.clone());
        level = &row.children;
    }
    path
}
