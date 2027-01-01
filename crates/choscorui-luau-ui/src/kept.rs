use crate::parse::kind_of;
use choscorui_luau::mlua::{Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const DEPTH: usize = 32;
const CREATES: &str = "state(";

#[derive(Clone, Eq, Hash, PartialEq)]
struct Key {
    file: String,
    text: String,
    number: usize,
}

#[derive(Default)]
struct States {
    lines: HashMap<String, Vec<String>>,
    made: HashMap<(String, String), Vec<Table>>,
}

#[derive(Default)]
pub(crate) struct Kept {
    root: PathBuf,
    now: RefCell<States>,
    before: RefCell<HashMap<Key, Value>>,
}

impl States {
    fn line(&mut self, root: &Path, file: &str, line: usize) -> Option<String> {
        let lines = self.lines.entry(file.to_owned()).or_insert_with(|| {
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
            text.lines().map(|line| line.trim().to_owned()).collect()
        });
        lines.get(line.checked_sub(1)?).cloned()
    }

    fn values(&self) -> HashMap<Key, Value> {
        let once = self
            .made
            .iter()
            .filter(|((_, text), made)| made.len() <= text.matches(CREATES).count());
        once.flat_map(|((file, text), made)| {
            made.iter().enumerate().filter_map(|(number, state)| {
                let value: Value = state.raw_get("__value").ok()?;
                let key = Key {
                    file: file.clone(),
                    text: text.clone(),
                    number,
                };
                is_data(&value, DEPTH).then_some((key, value))
            })
        })
        .collect()
    }
}

impl Kept {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            ..Self::default()
        }
    }

    pub fn restart<T, E>(&self, start: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let earlier = self.now.take();
        self.before.replace(earlier.values());
        let started = start();
        if started.is_err() {
            self.now.replace(earlier);
            self.before.take();
        }
        started
    }

    pub fn remember(&self, file: String, line: usize, state: Table) -> Option<Value> {
        let mut now = self.now.borrow_mut();
        let text = now.line(&self.root, &file, line)?;
        let most = text.matches(CREATES).count();
        let made = now.made.entry((file.clone(), text.clone())).or_default();
        if made.len() > most {
            return None;
        }
        let number = made.len();
        made.push(state.clone());
        let key = Key { file, text, number };
        let value = self.before.borrow_mut().remove(&key)?;
        let initial: Value = state.raw_get("__value").ok()?;
        (initial.is_nil() || kind_of(&initial) == kind_of(&value)).then_some(value)
    }
}

fn is_data(value: &Value, depth: usize) -> bool {
    match value {
        Value::Nil
        | Value::Boolean(_)
        | Value::Integer(_)
        | Value::Number(_)
        | Value::String(_)
        | Value::Vector(_)
        | Value::Buffer(_) => true,
        Value::Table(table) => {
            depth > 0
                && table.metatable().is_none()
                && table
                    .pairs::<Value, Value>()
                    .flatten()
                    .all(|(key, value)| is_data(&key, depth - 1) && is_data(&value, depth - 1))
        }
        _ => false,
    }
}
