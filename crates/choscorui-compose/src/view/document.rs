use super::env::Env;
use super::host::Cx;
use super::state::{Binding, State};
use crate::reactive::Runtime;
use choscorui_core::{
    FileDialogKind, FileDialogRequest, ServiceError, Services, UndoStack, replace_file,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

const UNDO_STEPS: usize = 200;
const ONE_EDIT: Duration = Duration::from_millis(800);

type Read<C> = Box<dyn Fn(&[u8]) -> Result<C, String>>;
type Write<C> = Box<dyn Fn(&C) -> Result<Vec<u8>, String>>;

pub trait DocumentContent: Clone + PartialEq + Default + 'static {}

impl<C: Clone + PartialEq + Default + 'static> DocumentContent for C {}

pub struct DocumentFormat<C> {
    types: Vec<String>,
    blank: C,
    read: Read<C>,
    write: Write<C>,
}

impl<C> DocumentFormat<C> {
    pub fn new(
        types: impl IntoIterator<Item = impl Into<String>>,
        blank: C,
        read: impl Fn(&[u8]) -> Result<C, String> + 'static,
        write: impl Fn(&C) -> Result<Vec<u8>, String> + 'static,
    ) -> Self {
        Self {
            types: types.into_iter().map(Into::into).collect(),
            blank,
            read: Box::new(read),
            write: Box::new(write),
        }
    }

    pub fn types(&self) -> &[String] {
        &self.types
    }

    pub fn opens(&self, path: &Path) -> bool {
        self.types.is_empty()
            || path.extension().is_some_and(|extension| {
                self.types
                    .iter()
                    .any(|kind| extension.eq_ignore_ascii_case(kind))
            })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DocumentError {
    NoFile,
    Read { path: PathBuf, message: String },
    Write { path: PathBuf, message: String },
    Content(String),
    ChangedOnDisk(PathBuf),
    Service(ServiceError),
}

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFile => f.write_str("the document has no file yet"),
            Self::Read { path, message } => {
                write!(f, "{} could not be read: {message}", path.display())
            }
            Self::Write { path, message } => {
                write!(f, "{} could not be written: {message}", path.display())
            }
            Self::Content(message) => write!(f, "the document is not valid: {message}"),
            Self::ChangedOnDisk(path) => {
                write!(f, "another app changed {}", path.display())
            }
            Self::Service(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for DocumentError {}

impl From<ServiceError> for DocumentError {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

struct History<C> {
    steps: UndoStack<(C, C)>,
    last: Option<Instant>,
}

struct Parts<C> {
    format: Rc<DocumentFormat<C>>,
    content: State<C>,
    path: State<Option<PathBuf>>,
    edited: State<bool>,
    steps: State<(bool, bool)>,
    history: RefCell<History<C>>,
    written: Cell<Option<SystemTime>>,
    edited_at: Cell<Option<Instant>>,
    services: Services,
    untitled: String,
}

pub struct Document<C>(Rc<Parts<C>>);

impl<C> Clone for Document<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn history<C>() -> History<C> {
    History {
        steps: UndoStack::new(UNDO_STEPS),
        last: None,
    }
}

impl<C: DocumentContent> Document<C> {
    pub fn is_open(&self) -> bool {
        Runtime::untracked(|| self.0.content.try_get()).is_ok()
    }

    pub fn get(&self) -> C {
        self.0.content.get()
    }

    pub fn content(&self) -> Binding<C> {
        let (read, write) = (self.0.content, self.clone());
        Binding::new(move || read.get(), move |content| write.set(content))
    }

    pub fn set(&self, content: C) {
        self.record("", content, true);
    }

    pub fn edit(&self, label: &str, change: impl FnOnce(&mut C)) {
        let mut content = Runtime::untracked(|| self.get());
        change(&mut content);
        self.record(label, content, false);
    }

    fn record(&self, label: &str, content: C, typing: bool) {
        let before = Runtime::untracked(|| self.get());
        if before == content {
            return;
        }
        {
            let mut history = self.0.history.borrow_mut();
            let now = Instant::now();
            let recent = history
                .last
                .is_some_and(|last| now.duration_since(last) < ONE_EDIT);
            if !(typing && recent) {
                history.steps.break_merge();
            }
            history.last = typing.then_some(now);
            history
                .steps
                .push_merging(label, (before, content.clone()), |old, new| {
                    old.1.clone_from(&new.1);
                    true
                });
        }
        self.0.content.set(content);
        self.follow();
    }

    fn follow(&self) {
        let (edited, steps) = {
            let steps = &self.0.history.borrow().steps;
            (!steps.is_clean(), (steps.can_undo(), steps.can_redo()))
        };
        self.0.edited_at.set(edited.then(Instant::now));
        self.0.edited.set(edited);
        self.0.steps.set(steps);
    }

    pub fn undo(&self) -> bool {
        self.step(|steps| Some(steps.undo()?.entries.first()?.0.clone()))
    }

    pub fn redo(&self) -> bool {
        self.step(|steps| Some(steps.redo()?.entries.last()?.1.clone()))
    }

    fn step(&self, step: impl FnOnce(&mut UndoStack<(C, C)>) -> Option<C>) -> bool {
        let content = step(&mut self.0.history.borrow_mut().steps);
        let Some(content) = content else {
            return false;
        };
        self.0.content.set(content);
        self.follow();
        true
    }

    pub fn can_undo(&self) -> bool {
        self.0.steps.get().0
    }

    pub fn can_redo(&self) -> bool {
        self.0.steps.get().1
    }

    pub fn is_edited(&self) -> bool {
        self.0.edited.get()
    }

    pub fn edited_for(&self) -> Option<Duration> {
        self.0.edited_at.get().map(|at| at.elapsed())
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.0.path.get()
    }

    pub fn title(&self) -> String {
        self.path()
            .and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
            .unwrap_or_else(|| self.0.untitled.clone())
    }

    pub fn open(&self, path: &Path) -> Result<(), DocumentError> {
        let failed = |message: String| DocumentError::Read {
            path: path.to_owned(),
            message,
        };
        let written = modified(path);
        let bytes = std::fs::read(path).map_err(|error| failed(error.to_string()))?;
        let content = (self.0.format.read)(&bytes).map_err(failed)?;
        self.0.content.set(content);
        self.0.path.set(Some(path.to_owned()));
        self.0.written.set(written);
        *self.0.history.borrow_mut() = history();
        self.follow();
        Ok(())
    }

    fn file(&self) -> Result<PathBuf, DocumentError> {
        Runtime::untracked(|| self.path()).ok_or(DocumentError::NoFile)
    }

    pub fn revert(&self) -> Result<(), DocumentError> {
        self.open(&self.file()?)
    }

    pub fn changed_on_disk(&self) -> bool {
        self.file()
            .is_ok_and(|path| modified(&path).is_some_and(|now| Some(now) != self.0.written.get()))
    }

    pub fn save(&self) -> Result<(), DocumentError> {
        let path = self.file()?;
        if self.changed_on_disk() {
            return Err(DocumentError::ChangedOnDisk(path));
        }
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), DocumentError> {
        let content = Runtime::untracked(|| self.get());
        let bytes = (self.0.format.write)(&content).map_err(DocumentError::Content)?;
        replace_file(path, &bytes).map_err(|error| DocumentError::Write {
            path: path.to_owned(),
            message: error.to_string(),
        })?;
        self.0.written.set(modified(path));
        self.0.path.set(Some(path.to_owned()));
        self.0.history.borrow_mut().steps.set_clean();
        self.follow();
        Ok(())
    }

    pub fn ask_and_save(&self) -> Result<bool, DocumentError> {
        let title = Runtime::untracked(|| self.title());
        let name = match self.0.format.types.first() {
            Some(extension) => format!("{title}.{extension}"),
            None => title,
        };
        let request = FileDialogRequest::new(FileDialogKind::Save)
            .allowed_types(self.0.format.types.iter().cloned())
            .suggested_name(name);
        let Some(path) = self.0.services.choose_files(&request)?.into_iter().next() else {
            return Ok(false);
        };
        self.save_to(&path).map(|()| true)
    }
}

impl Cx<'_> {
    pub fn document<C: DocumentContent>(&mut self, format: &Rc<DocumentFormat<C>>) -> Document<C> {
        let env: &Env = self.env();
        let services = env.services().clone();
        let untitled = env.text("choscorui.document.untitled", &[]);
        Document(Rc::new(Parts {
            format: format.clone(),
            content: self.state(format.blank.clone()),
            path: self.state(None),
            edited: self.state(false),
            steps: self.state((false, false)),
            history: RefCell::new(history()),
            written: Cell::new(None),
            edited_at: Cell::new(None),
            services,
            untitled,
        }))
    }
}
