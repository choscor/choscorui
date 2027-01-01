mod browse;
mod confirm;
mod control;
mod geometry;
mod paint;

use crate::hosted::{Parts, TypeAhead};
use crate::text_field::TextField;
use browse::Browse;
use choscorui_core::{FileDialogKind, FileDialogRequest, Localizer};
use confirm::Confirm;
use geometry::Geometry;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FileDialogOutcome {
    Selected(Vec<PathBuf>),
    Cancelled,
}

#[derive(Clone, Debug, Default)]
pub struct FileDialogResult(Rc<RefCell<Option<FileDialogOutcome>>>);

impl FileDialogResult {
    pub fn get(&self) -> Option<FileDialogOutcome> {
        self.0.borrow().clone()
    }

    pub fn take(&self) -> Option<FileDialogOutcome> {
        self.0.borrow_mut().take()
    }

    fn set(&self, outcome: FileDialogOutcome) {
        *self.0.borrow_mut() = Some(outcome);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stop {
    Location,
    List,
    Name,
    Filter,
    Hidden,
    Cancel,
    Accept,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    Parent,
    Filter,
    Hidden,
    Cancel,
    Accept,
    Confirm(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Filter {
    label: String,
    extensions: Vec<String>,
}

impl Filter {
    fn list(types: &[String], all_files: &str) -> Vec<Filter> {
        let types: Vec<String> = types
            .iter()
            .map(|extension| extension.trim_start_matches('.').to_lowercase())
            .filter(|extension| !extension.is_empty())
            .collect();
        if types.is_empty() {
            return vec![Filter {
                label: all_files.to_owned(),
                extensions: Vec::new(),
            }];
        }
        let pattern = |extensions: &[String]| {
            extensions
                .iter()
                .map(|extension| format!("*.{extension}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut filters = vec![Filter {
            label: pattern(&types),
            extensions: types.clone(),
        }];
        if types.len() > 1 {
            filters.extend(types.iter().map(|extension| Filter {
                label: pattern(std::slice::from_ref(extension)),
                extensions: vec![extension.clone()],
            }));
        }
        filters
    }

    fn matches(&self, name: &str) -> bool {
        self.extensions.is_empty()
            || Path::new(name)
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    self.extensions
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(extension))
                })
    }
}

#[derive(Clone, Debug)]
struct Labels {
    title: String,
    accept: String,
    cancel: String,
    location: String,
    parent: String,
    files: String,
    name: String,
    filter: String,
    hidden: String,
    folder: String,
    empty: String,
    loading: String,
    failed: String,
    replace: String,
    replace_title: String,
    replace_message: String,
}

impl Labels {
    fn new(kind: FileDialogKind, strings: &Localizer) -> Self {
        let text = |id: &str| strings.message(&format!("choscorui.file_dialog.{id}"), &[]);
        let (title, accept) = match kind {
            FileDialogKind::Open => ("title.open", "open"),
            FileDialogKind::OpenMany => ("title.open_many", "open"),
            FileDialogKind::Directory => ("title.directory", "select"),
            FileDialogKind::Save => ("title.save", "save"),
        };
        Self {
            title: text(title),
            accept: text(accept),
            cancel: strings.message("choscorui.cancel", &[]),
            location: text("location"),
            parent: text("parent"),
            files: text("files"),
            name: text("name"),
            filter: text("filter"),
            hidden: text("hidden"),
            folder: text("folder"),
            empty: text("empty"),
            loading: text("loading"),
            failed: text("failed"),
            replace: text("replace"),
            replace_title: strings
                .message("choscorui.file_dialog.replace.title", &[("name", "{name}")]),
            replace_message: text("replace.message"),
        }
    }
}

pub struct FileDialog {
    kind: FileDialogKind,
    labels: Labels,
    browse: Browse,
    filters: Vec<Filter>,
    filter: usize,
    location: TextField,
    name: TextField,
    focus: Stop,
    parts: Parts<Part>,
    hovered_row: Option<usize>,
    type_ahead: TypeAhead,
    space: Option<Stop>,
    confirm: Option<Confirm>,
    geometry: Geometry,
    result: FileDialogResult,
    next_poll: f64,
    enabled: bool,
}

const POLL_INTERVAL: f64 = 0.05;

impl FileDialog {
    pub fn new(kind: FileDialogKind, directory: impl Into<PathBuf>, strings: &Localizer) -> Self {
        let labels = Labels::new(kind, strings);
        let browse = Browse::new(directory.into());
        let location = TextField::new(labels.location.clone(), browse.path_text()).quiet();
        let name = TextField::new(labels.name.clone(), "").quiet();
        let filters = Filter::list(
            &[],
            &strings.message("choscorui.file_dialog.all_files", &[]),
        );
        let mut dialog = Self {
            kind,
            labels,
            browse,
            filters,
            filter: 0,
            location,
            name,
            focus: Stop::List,
            parts: Parts::default(),
            hovered_row: None,
            type_ahead: TypeAhead::default(),
            space: None,
            confirm: None,
            geometry: Geometry::default(),
            result: FileDialogResult::default(),
            next_poll: f64::NEG_INFINITY,
            enabled: true,
        };
        if kind == FileDialogKind::Save {
            dialog.focus = Stop::Name;
        }
        dialog.browse.load();
        dialog.sync();
        dialog
    }

    pub fn from_request(
        request: &FileDialogRequest,
        directory: impl Into<PathBuf>,
        strings: &Localizer,
    ) -> Self {
        let mut dialog = Self::new(request.kind, directory, strings)
            .with_allowed_types(&request.allowed_types, strings);
        if let Some(title) = &request.title {
            dialog = dialog.with_title(title.clone());
        }
        if let Some(name) = &request.suggested_name {
            dialog = dialog.with_suggested_name(name.clone());
        }
        dialog
    }

    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.labels.title = title.into();
        self
    }

    #[must_use]
    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.labels.accept = prompt.into();
        self
    }

    #[must_use]
    pub fn with_allowed_types(mut self, types: &[String], strings: &Localizer) -> Self {
        let all = strings.message("choscorui.file_dialog.all_files", &[]);
        self.filters = Filter::list(types, &all);
        self.filter = 0;
        self.sync_rows();
        self
    }

    #[must_use]
    pub fn with_suggested_name(mut self, name: impl Into<String>) -> Self {
        self.name.replace_value(&name.into());
        self
    }

    #[must_use]
    pub fn with_hidden_files(mut self, show: bool) -> Self {
        if self.browse.show_hidden() != show {
            self.browse.set_show_hidden(show);
        }
        self
    }

    #[must_use]
    pub fn with_waker(mut self, waker: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.browse.set_waker(Some(waker));
        self
    }

    pub fn kind(&self) -> FileDialogKind {
        self.kind
    }

    pub fn directory(&self) -> &Path {
        self.browse.path()
    }

    pub fn shows_hidden_files(&self) -> bool {
        self.browse.show_hidden()
    }

    pub fn is_loading(&self) -> bool {
        self.browse.is_loading()
    }

    pub fn result(&self) -> FileDialogResult {
        self.result.clone()
    }

    pub fn poll(&mut self) -> bool {
        self.browse.poll();
        self.sync()
    }

    pub fn wait(&mut self, timeout: Duration) -> bool {
        self.browse.wait(timeout);
        self.sync()
    }

    fn sync(&mut self) -> bool {
        if self.browse.stale() {
            self.sync_rows();
            true
        } else {
            false
        }
    }

    fn sync_rows(&mut self) {
        let filter = &self.filters[self.filter.min(self.filters.len() - 1)];
        let directories_only = self.kind == FileDialogKind::Directory;
        self.browse
            .rebuild(|row| row.is_dir || (!directories_only && filter.matches(&row.name)));
        self.hovered_row = None;
    }

    fn finish(&mut self, cx: &mut crate::ControlContext<'_>, outcome: FileDialogOutcome) {
        let message = match outcome {
            FileDialogOutcome::Selected(_) => crate::ControlMessage::Activated,
            FileDialogOutcome::Cancelled => crate::ControlMessage::Dismissed,
        };
        self.result.set(outcome);
        cx.emit(message);
    }
}
