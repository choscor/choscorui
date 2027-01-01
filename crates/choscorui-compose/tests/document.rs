use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Cx, Document, DocumentContent, DocumentError, Empty, Env, View, ViewHost,
};
use choscorui_controls::EstimatedText;
use choscorui_core::{
    BackendCapabilities, DesignTokens, FileDialogRequest, ServiceBackend, ServiceError, Services,
    Size, Support,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, Default, PartialEq)]
struct Count(u32);

impl DocumentContent for Count {
    const TYPES: &'static [&'static str] = &["count"];

    fn read(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        text.parse()
            .map(Self)
            .map_err(|_| format!("{text:?} is not a count"))
    }

    fn write(&self) -> Result<Vec<u8>, String> {
        Ok(self.0.to_string().into_bytes())
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("choscorui-doc-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Chooser {
    answer: RefCell<Vec<PathBuf>>,
    asked: RefCell<Option<FileDialogRequest>>,
}

impl ServiceBackend for Chooser {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("chooser");
        capabilities.native_dialogs = Support::Supported;
        capabilities
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        *self.asked.borrow_mut() = Some(request.clone());
        Ok(self.answer.borrow().clone())
    }
}

struct Owner(Rc<Cell<Option<Document<Count>>>>);

impl View for Owner {
    fn body(&self, cx: &mut Cx) -> impl View {
        self.0.set(Some(cx.document()));
        Empty
    }
}

fn document(services: Services) -> (ViewHost, Document<Count>) {
    let slot = Rc::new(Cell::new(None));
    let mut env = Env::default();
    env.set_services(services);
    let mut host = ViewHost::new(
        Size::new(10.0, 10.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(Owner(slot.clone()));
    let document = slot.take().expect("a document");
    (host, document)
}

#[test]
fn undo_returns_to_the_saved_state() {
    let folder = Folder::new("undo");
    let path = folder.0.join("a.count");
    let (_host, document) = document(Services::none());
    assert_eq!(document.save(), Err(DocumentError::NoFile));
    for value in [1, 2, 3] {
        document.set(Count(value));
    }
    document.edit("Double", |count| count.0 *= 2);
    assert!(document.undo());
    assert_eq!(document.get(), Count(3));
    assert!(document.undo());
    assert_eq!(document.get(), Count(0));
    assert!(!document.is_edited() && !document.undo());
    assert!(document.redo() && document.redo() && !document.redo());
    assert_eq!(document.get(), Count(6));

    document.save_to(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"6");
    assert!(!document.is_edited());
    assert_eq!(document.title(), "a");
    assert!(document.undo() && document.is_edited());
    assert!(document.redo() && !document.is_edited());
    document.set(Count(7));
    document.save().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"7");
}

#[test]
fn a_file_that_another_app_changed_is_not_overwritten() {
    let folder = Folder::new("changed");
    let path = folder.0.join("a.count");
    fs::write(&path, "1").unwrap();
    let (_host, document) = document(Services::none());
    document.open(&path).unwrap();
    document.set(Count(2));
    fs::write(&path, "9").unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(later).unwrap();
    assert_eq!(
        document.save(),
        Err(DocumentError::ChangedOnDisk(path.clone()))
    );
    assert_eq!(fs::read(&path).unwrap(), b"9");
    document.revert().unwrap();
    assert_eq!(document.get(), Count(9));
    assert!(!document.is_edited() && !document.can_undo());

    fs::write(&path, "many").unwrap();
    assert!(matches!(document.revert(), Err(DocumentError::Read { .. })));
    assert_eq!(document.get(), Count(9));
}

#[test]
fn a_new_document_asks_where_to_save() {
    let folder = Folder::new("ask");
    let path = folder.0.join("b.count");
    let chooser = Rc::new(Chooser {
        answer: RefCell::default(),
        asked: RefCell::default(),
    });
    let (_host, document) = document(Services::new(chooser.clone()));
    document.set(Count(4));
    assert_eq!(document.ask_and_save(), Ok(false));
    assert!(document.is_edited() && document.path().is_none());
    chooser.answer.borrow_mut().push(path.clone());
    assert_eq!(document.ask_and_save(), Ok(true));
    let asked = chooser.asked.borrow_mut().take().unwrap();
    assert_eq!(asked.suggested_name.as_deref(), Some("Untitled.count"));
    assert_eq!(asked.allowed_types, ["count"]);
    assert_eq!(fs::read(&path).unwrap(), b"4");
}
