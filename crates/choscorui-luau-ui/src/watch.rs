use choscorui_luau::mlua::Table;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub(crate) struct Themes {
    loading: Cell<bool>,
    made: RefCell<HashMap<(String, usize), Table>>,
    counts: RefCell<HashMap<String, usize>>,
}

impl Themes {
    pub fn record<R>(&self, load: impl FnOnce() -> R) -> R {
        self.loading.set(true);
        let result = load();
        self.loading.set(false);
        result
    }

    pub fn restart(&self, file: &str) {
        self.counts.borrow_mut().remove(file);
    }

    pub fn add(&self, file: String, theme: &Table) -> Option<usize> {
        if !self.loading.get() {
            return None;
        }
        let mut counts = self.counts.borrow_mut();
        let count = counts.entry(file.clone()).or_default();
        *count += 1;
        self.made.borrow_mut().insert((file, *count), theme.clone());
        Some(*count)
    }

    pub fn latest(&self, file: &str, number: usize) -> Option<Table> {
        self.made.borrow().get(&(file.to_owned(), number)).cloned()
    }

    pub fn restart_all(&self) {
        self.counts.borrow_mut().clear();
    }

    pub fn has(&self, file: &str) -> bool {
        self.counts.borrow().contains_key(file)
    }
}

pub(crate) struct Watched {
    pub path: PathBuf,
    modified: Option<SystemTime>,
}

impl Watched {
    pub fn new(path: PathBuf) -> Self {
        Self {
            modified: modified(&path),
            path,
        }
    }

    pub fn name(&self, root: &Path) -> String {
        let name = self.path.strip_prefix(root).unwrap_or(&self.path);
        name.to_string_lossy().replace('\\', "/")
    }

    pub fn changed(&mut self) -> bool {
        let now = modified(&self.path);
        if now.is_none() || now == self.modified {
            return false;
        }
        self.modified = now;
        true
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|data| data.modified()).ok()
}
