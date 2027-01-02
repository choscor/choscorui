use crate::{AppContext, CloseReply, Scene};
use choscorui_compose::view::{
    AnyView, AppActions, Binding, Button, CommandMenu, Cx, Document, DocumentContent,
    DocumentError, DocumentFormat, Env, HStack, IntoLive, MenuChoice, Spacer, State, Storage, Text,
    TextContent, VStack, View, ViewExt, WindowActions,
};
use choscorui_compose::{Property, Runtime, t};
use choscorui_controls::{ButtonVariant, ShortcutModifiers};
use choscorui_core::{
    DesktopEvent, FileDialogKind, FileDialogRequest, FontWeight, Key, MenuRole, SettingValue,
    Space, WindowOptions,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const RECENT_KEY: &str = "choscorui.documents.recent";
const RECENT_LIMIT: usize = 10;
const AUTOSAVE: Duration = Duration::from_secs(5);

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    command: true,
    control: false,
    option: false,
    shift: false,
};

const COMMAND_SHIFT: ShortcutModifiers = ShortcutModifiers {
    shift: true,
    ..COMMAND
};

enum Request {
    New,
    Choose,
    Open(PathBuf),
    ForgetRecent,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Close,
    Changed,
}

struct Window<C> {
    number: u64,
    document: Document<C>,
    actions: WindowActions,
    ask: State<Option<Ask>>,
    failure: State<Option<String>>,
}

impl<C> Clone for Window<C> {
    fn clone(&self) -> Self {
        Self {
            number: self.number,
            document: self.document.clone(),
            actions: self.actions.clone(),
            ask: self.ask,
            failure: self.failure,
        }
    }
}

impl<C: DocumentContent> Window<C> {
    fn finish(&self, result: Result<(), DocumentError>) -> bool {
        match result {
            Ok(()) => true,
            Err(DocumentError::ChangedOnDisk(_)) => {
                self.ask.set(Some(Ask::Changed));
                false
            }
            Err(error) => {
                self.failure.set(Some(error.to_string()));
                false
            }
        }
    }

    fn save_as(&self) -> bool {
        match self.document.ask_and_save() {
            Ok(saved) => saved,
            Err(error) => self.finish(Err(error)),
        }
    }

    fn save(&self) -> bool {
        match self.document.save() {
            Err(DocumentError::NoFile) => self.save_as(),
            result => self.finish(result),
        }
    }

    fn overwrite(&self) {
        if let Some(path) = Runtime::untracked(|| self.document.path()) {
            self.finish(self.document.save_to(&path));
        }
    }
}

type Content<C> = Rc<dyn Fn(&Document<C>) -> AnyView>;

struct Hub<C> {
    options: WindowOptions,
    format: Rc<DocumentFormat<C>>,
    content: Content<C>,
    autosave: bool,
    requests: RefCell<Vec<Request>>,
    windows: RefCell<Vec<Window<C>>>,
    next: Cell<u64>,
    active: OnceCell<Property<u64>>,
    recent: OnceCell<Property<Vec<PathBuf>>>,
    quitting: Cell<bool>,
}

pub struct Documents<C>(Rc<Hub<C>>);

impl<C> Clone for Documents<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: DocumentContent> Documents<C> {
    pub fn new<V: View>(
        options: WindowOptions,
        format: DocumentFormat<C>,
        content: impl Fn(&Document<C>) -> V + 'static,
    ) -> Self {
        Self(Rc::new(Hub {
            options,
            format: Rc::new(format),
            content: Rc::new(move |document| content(document).into_any()),
            autosave: false,
            requests: RefCell::default(),
            windows: RefCell::default(),
            next: Cell::new(1),
            active: OnceCell::new(),
            recent: OnceCell::new(),
            quitting: Cell::new(false),
        }))
    }

    #[must_use]
    pub fn autosave(mut self, autosave: bool) -> Self {
        if let Some(hub) = Rc::get_mut(&mut self.0) {
            hub.autosave = autosave;
        }
        self
    }

    fn ask(&self, request: Request) {
        self.0.requests.borrow_mut().push(request);
    }

    pub fn create(&self) {
        self.ask(Request::New);
    }

    pub fn open(&self, path: impl Into<PathBuf>) {
        self.ask(Request::Open(path.into()));
    }

    pub fn choose(&self) {
        self.ask(Request::Choose);
    }

    pub fn forget_recent(&self) {
        self.ask(Request::ForgetRecent);
    }

    pub fn recent(&self) -> Vec<PathBuf> {
        self.0.recent.get().map(Property::get).unwrap_or_default()
    }

    fn window(&self) -> Option<Window<C>> {
        let active = self.0.active.get()?.get();
        let windows = self.0.windows.borrow();
        windows
            .iter()
            .find(|window| window.number == active)
            .cloned()
    }

    pub fn active(&self) -> Option<Document<C>> {
        self.window().map(|window| window.document)
    }

    fn with_window<R>(&self, act: impl FnOnce(&Window<C>) -> R) {
        if let Some(window) = Runtime::untracked(|| self.window()) {
            act(&window);
        }
    }

    pub fn save(&self) {
        self.with_window(|window| window.save());
    }

    pub fn save_as(&self) {
        self.with_window(|window| window.save_as());
    }

    pub fn revert(&self) {
        self.with_window(|window| window.finish(window.document.revert()));
    }

    pub fn file_menu(&self) -> CommandMenu {
        let documents = self.clone();
        CommandMenu::new(t!("choscorui.document.menu"), move |_: &Env| {
            documents.menu_items()
        })
    }

    fn menu_items(&self) -> Vec<MenuChoice> {
        let item = |label, act: fn(&Self)| {
            let documents = self.clone();
            MenuChoice::action(label, move || act(&documents))
        };
        let recent = self.recent();
        let mut files: Vec<MenuChoice> = recent
            .iter()
            .map(|path| {
                let (documents, file) = (self.clone(), path.clone());
                let name = path.file_name().unwrap_or(path.as_os_str());
                MenuChoice::action(name.to_string_lossy().into_owned(), move || {
                    documents.open(file.clone());
                })
            })
            .collect();
        if !files.is_empty() {
            files.push(MenuChoice::separator());
        }
        files.push(
            item(t!("choscorui.document.clear_recent"), Self::forget_recent)
                .disabled(recent.is_empty()),
        );
        let active = self.active();
        let (none, clean) = (
            active.is_none(),
            active
                .as_ref()
                .is_none_or(|document| !document.is_edited() || document.path().is_none()),
        );
        vec![
            item(t!("choscorui.document.new"), Self::create).keyboard_shortcut('n', COMMAND),
            item(t!("choscorui.document.open"), Self::choose).keyboard_shortcut('o', COMMAND),
            MenuChoice::submenu(t!("choscorui.document.recent"), files),
            MenuChoice::separator(),
            MenuChoice::role(MenuRole::CloseWindow),
            item(t!("choscorui.document.save_item"), Self::save)
                .keyboard_shortcut('s', COMMAND)
                .disabled(none),
            item(t!("choscorui.document.save_as"), Self::save_as)
                .keyboard_shortcut('s', COMMAND_SHIFT)
                .disabled(none),
            item(t!("choscorui.document.revert"), Self::revert).disabled(clean),
        ]
    }

    pub fn restore(&self, runtime: &Runtime, storage: &Storage) {
        let saved = match storage.get(RECENT_KEY) {
            Some(SettingValue::List(paths)) => paths.into_iter().map(PathBuf::from).collect(),
            _ => Vec::new(),
        };
        let _ = self.0.recent.set(runtime.property(saved));
        let _ = self.0.active.set(runtime.property(0));
    }

    pub fn blank(&self) -> Scene {
        self.scene(None)
    }

    fn scene(&self, path: Option<PathBuf>) -> Scene {
        let number = self.0.next.get();
        self.0.next.set(number + 1);
        let find = move |documents: &Self| {
            let windows = documents.0.windows.borrow();
            windows
                .iter()
                .find(|window| window.number == number)
                .cloned()
        };
        let (titled, asked, shown) = (self.clone(), self.clone(), self.clone());
        let name = self.0.options.title().to_owned();
        Scene::new(self.0.options.clone(), move || Page {
            number,
            documents: shown.clone(),
            path: path.clone(),
        })
        .title(move || find(&titled).map_or_else(|| name.clone(), |window| window.document.title()))
        .on_close_request(move || match find(&asked) {
            Some(window) if Runtime::untracked(|| window.document.is_edited()) => {
                window.ask.set(Some(Ask::Close));
                window.actions.focus();
                CloseReply::Keep
            }
            _ => CloseReply::Close,
        })
    }

    fn remember(&self, context: &AppContext, change: impl FnOnce(&mut Vec<PathBuf>)) {
        let Some(recent) = self.0.recent.get() else {
            return;
        };
        let mut paths = recent.get_untracked();
        change(&mut paths);
        paths.truncate(RECENT_LIMIT);
        let list = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let _ = match paths.first() {
            Some(newest) => context.services().add_recent_file(newest),
            None => context.services().clear_recent_files(),
        };
        recent.set(paths);
        if let Err(error) = context.storage().set(RECENT_KEY, SettingValue::List(list)) {
            context.storage().report(error);
        }
    }

    fn open_path(&self, context: &mut AppContext, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let windows = self.0.windows.borrow().clone();
        let at = |window: &Window<C>| Runtime::untracked(|| window.document.path());
        if let Some(window) = windows
            .iter()
            .find(|window| at(window).as_deref() == Some(&path))
        {
            window.actions.focus();
            return;
        }
        let blank = windows.iter().find(|window| {
            at(window).is_none() && !Runtime::untracked(|| window.document.is_edited())
        });
        match blank {
            Some(window) => {
                window.finish(window.document.open(&path));
                window.actions.focus();
            }
            None => context.try_open(self.scene(Some(path))),
        }
    }
}

pub(crate) trait DocumentApp {
    fn first(&self) -> Scene;
    fn start(&self, context: &AppContext);
    fn menu(&self) -> CommandMenu;
    fn tick(&self, context: &mut AppContext);
    fn desktop(&self, event: &DesktopEvent);
    fn quitting(&self, quitting: bool);
}

impl<C: DocumentContent> DocumentApp for Documents<C> {
    fn first(&self) -> Scene {
        self.blank()
    }

    fn start(&self, context: &AppContext) {
        self.restore(&context.runtime, context.storage());
    }

    fn menu(&self) -> CommandMenu {
        self.file_menu()
    }

    fn tick(&self, context: &mut AppContext) {
        for request in self.0.requests.take() {
            match request {
                Request::New => context.try_open(self.scene(None)),
                Request::Open(path) => self.open_path(context, path),
                Request::ForgetRecent => self.remember(context, Vec::clear),
                Request::Choose => {
                    let request = FileDialogRequest::new(FileDialogKind::OpenMany)
                        .allowed_types(self.0.format.types().iter().cloned());
                    match context.services().choose_files(&request) {
                        Ok(paths) => {
                            for path in paths {
                                self.open_path(context, path);
                            }
                        }
                        Err(error) => context
                            .log()
                            .error("choscorui.documents", &error.to_string()),
                    }
                }
            }
        }
        let windows = self.0.windows.borrow().clone();
        for window in windows {
            let Some(path) = Runtime::untracked(|| window.document.path()) else {
                continue;
            };
            let recent = self.0.recent.get().map(Property::get_untracked);
            if recent.is_some_and(|recent| !recent.contains(&path)) {
                self.remember(context, |paths| paths.insert(0, path));
            }
            if self.0.autosave
                && window
                    .document
                    .edited_for()
                    .is_some_and(|time| time > AUTOSAVE)
                && Runtime::untracked(|| window.ask.get()).is_none()
                && Runtime::untracked(|| window.failure.get()).is_none()
            {
                window.save();
            }
        }
    }

    fn desktop(&self, event: &DesktopEvent) {
        if let DesktopEvent::OpenFiles(paths) = event {
            for path in paths.iter().filter(|path| self.0.format.opens(path)) {
                self.open(path);
            }
        }
    }

    fn quitting(&self, quitting: bool) {
        self.0.quitting.set(quitting);
    }
}

struct Page<C> {
    number: u64,
    documents: Documents<C>,
    path: Option<PathBuf>,
}

struct Registered<C: DocumentContent> {
    documents: Documents<C>,
    number: u64,
}

impl<C: DocumentContent> Drop for Registered<C> {
    fn drop(&mut self) {
        let mut windows = self.documents.0.windows.borrow_mut();
        windows.retain(|window| window.number != self.number);
    }
}

fn shown<T: Copy + PartialEq + 'static>(
    state: State<Option<T>>,
    wanted: T,
    dismissed: impl Fn() + 'static,
) -> Binding<bool> {
    Binding::new(
        move || state.try_get().ok().flatten() == Some(wanted),
        move |shown| {
            if !shown {
                state.set(None);
                dismissed();
            }
        },
    )
}

fn title<C: DocumentContent>(document: &Document<C>) -> impl Fn() -> String + 'static {
    let document = document.clone();
    move || document.title()
}

fn question<M, N>(
    title: impl IntoLive<TextContent, M>,
    note: impl IntoLive<TextContent, N>,
    buttons: impl View,
) -> impl View {
    VStack::new((
        Text::new(title).font_weight(FontWeight::SEMIBOLD),
        Text::new(note),
        HStack::new((Spacer::new(), buttons)).spacing(Space::S2),
    ))
    .spacing(Space::S4)
}

impl<C: DocumentContent> Page<C> {
    fn close_question(
        &self,
        window: &Window<C>,
        app: &AppActions,
    ) -> impl Fn() -> AnyView + 'static {
        let (window, app, documents) = (window.clone(), app.clone(), self.documents.clone());
        move || {
            let leave = {
                let (window, app, documents) = (window.clone(), app.clone(), documents.clone());
                Rc::new(move || {
                    window.ask.set(None);
                    window.actions.close();
                    if documents.0.quitting.get() {
                        app.request_quit();
                    }
                })
            };
            let (stay, kept, failed) = (documents.clone(), window.clone(), documents.clone());
            let (saved, save_and_leave) = (window.clone(), leave.clone());
            question(
                t!("choscorui.document.ask").arg("name", title(&window.document)),
                t!("choscorui.document.ask_note"),
                (
                    Button::new(t!("choscorui.document.discard"), move || leave())
                        .variant(ButtonVariant::Destructive),
                    Button::new(t!("choscorui.cancel"), move || {
                        stay.0.quitting.set(false);
                        kept.ask.set(None);
                    })
                    .variant(ButtonVariant::Outline),
                    Button::new(t!("choscorui.document.save"), move || {
                        saved.ask.set(None);
                        if saved.save() {
                            save_and_leave();
                        } else {
                            failed.0.quitting.set(false);
                        }
                    }),
                ),
            )
            .into_any()
        }
    }
}

fn changed_question<C: DocumentContent>(window: &Window<C>) -> impl Fn() -> AnyView + 'static {
    let window = window.clone();
    move || {
        let (reload, keep) = (window.clone(), window.clone());
        question(
            t!("choscorui.document.changed").arg("name", title(&window.document)),
            t!("choscorui.document.changed_note"),
            (
                Button::new(t!("choscorui.document.reload"), move || {
                    reload.ask.set(None);
                    reload.finish(reload.document.revert());
                })
                .variant(ButtonVariant::Outline),
                Button::new(t!("choscorui.document.keep"), move || {
                    keep.ask.set(None);
                    keep.overwrite();
                }),
            ),
        )
        .into_any()
    }
}

fn failure_note(failure: State<Option<String>>) -> impl Fn() -> AnyView + 'static {
    move || {
        question(
            t!("choscorui.document.failed"),
            move || failure.get().unwrap_or_default(),
            Button::new(t!("choscorui.document.ok"), move || failure.set(None)),
        )
        .into_any()
    }
}

fn watch<C: DocumentContent>(cx: &mut Cx, documents: &Documents<C>, window: &Window<C>) {
    let registered = Registered {
        documents: documents.clone(),
        number: window.number,
    };
    let marked = window.clone();
    cx.effect(move || {
        let _ = &registered;
        marked.actions.set_edited(marked.document.is_edited());
        marked
            .actions
            .set_document(marked.document.path().as_deref());
    });
    let (focused, active) = (window.clone(), documents.0.active.get().cloned());
    let before = Cell::new(false);
    cx.effect(move || {
        let now = focused.actions.state().focused;
        if before.replace(now) || !now {
            return;
        }
        Runtime::untracked(|| {
            if let Some(active) = &active {
                active.set(focused.number);
            }
            if !focused.document.changed_on_disk() {
                return;
            }
            if focused.document.is_edited() {
                focused.ask.set(Some(Ask::Changed));
            } else {
                focused.finish(focused.document.revert());
            }
        });
    });
}

impl<C: DocumentContent> View for Page<C> {
    fn body(&self, cx: &mut Cx) -> impl View {
        let window = Window {
            number: self.number,
            document: cx.document(&self.documents.0.format),
            actions: cx.env().window().clone(),
            ask: cx.state(None),
            failure: cx.state(None),
        };
        if let Some(path) = &self.path {
            window.finish(window.document.open(path));
        }
        self.documents.0.windows.borrow_mut().push(window.clone());
        if let Some(active) = self.documents.0.active.get() {
            active.set(window.number);
        }
        watch(cx, &self.documents, &window);
        let app = cx.env().app().clone();
        let failure = window.failure;
        let failed = Binding::new(
            move || failure.try_get().ok().flatten().is_some(),
            move |shown| {
                if !shown {
                    failure.set(None);
                }
            },
        );
        let staying = self.documents.clone();
        let (undo, redo) = (window.document.clone(), window.document.clone());
        (self.documents.0.content)(&window.document)
            .keyboard_shortcut(Key::Character('z'), COMMAND, move || {
                undo.undo();
            })
            .keyboard_shortcut(Key::Character('z'), COMMAND_SHIFT, move || {
                redo.redo();
            })
            .alert_dialog(
                shown(window.ask, Ask::Close, move || {
                    staying.0.quitting.set(false)
                }),
                t!("choscorui.document.ask").arg("name", title(&window.document)),
                self.close_question(&window, &app),
            )
            .alert_dialog(
                shown(window.ask, Ask::Changed, || ()),
                t!("choscorui.document.changed").arg("name", title(&window.document)),
                changed_question(&window),
            )
            .alert_dialog(
                failed,
                t!("choscorui.document.failed"),
                failure_note(failure),
            )
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use crate::compose::view::*;
    use crate::core::WindowOptions;
    use crate::{App, AppContext, Documents, WindowId};
    use choscorui_core::{SemanticAction, Support};
    use std::fs;
    use std::path::PathBuf;

    fn windows_can_open() -> bool {
        !cfg!(target_os = "linux")
            || std::env::var("CHOSCORUI_RUN_LINUX_SMOKE").is_ok_and(|value| value == "1")
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("choscorui-documents-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn start(folder: &Folder) -> (AppContext, Documents<String>) {
        let options = WindowOptions::new("Notes", 480.0, 320.0);
        let text = DocumentFormat::new(
            ["txt"],
            String::new(),
            |bytes| String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string()),
            |text: &String| Ok(text.clone().into_bytes()),
        );
        let notes = Documents::new(options, text, |note: &Document<String>| {
            Textarea::new("Note", note.content())
        });
        let app = App::new()
            .settings_path(folder.0.join("settings"))
            .documents(&notes)
            .start_on(Support::Supported)
            .unwrap();
        (app, notes)
    }

    fn press(app: &mut AppContext, window: WindowId, name: &str) {
        app.pump();
        let host = app.host(window).unwrap();
        host.layout();
        let button = host.find(name).unwrap_or_else(|| panic!("no {name}"));
        assert!(host.perform(button, SemanticAction::Activate, None));
        app.pump();
    }

    #[test]
    fn each_file_has_one_window_and_a_blank_window_is_used_first() {
        if !windows_can_open() {
            return;
        }
        let folder = Folder::new("windows");
        let (one, two) = (folder.file("one.txt", "1"), folder.file("two.txt", "2"));
        let (mut app, notes) = start(&folder);
        let first = app.active().unwrap();
        assert_eq!(app.title(first).as_deref(), Some("Untitled"));
        notes.open(&one);
        app.pump();
        assert_eq!(app.windows(), [first]);
        assert_eq!(app.title(first).as_deref(), Some("one"));
        notes.open(&two);
        app.pump();
        notes.open(&one);
        app.pump();
        app.pump();
        assert_eq!(app.windows().len(), 2);
        assert_eq!(app.active(), Some(first));
        assert_eq!(notes.recent(), [two.clone(), one.clone()]);
        app.save();
        drop(app);
        let (_app, notes) = start(&folder);
        assert_eq!(notes.recent(), [two, one]);
    }

    #[test]
    fn an_edited_document_asks_before_it_closes_or_quits() {
        if !windows_can_open() {
            return;
        }
        let folder = Folder::new("close");
        let one = folder.file("one.txt", "1");
        let (mut app, notes) = start(&folder);
        notes.open(&one);
        app.pump();
        notes.create();
        app.pump();
        let [first, second] = app.windows()[..] else {
            panic!("two windows")
        };
        app.close(second);
        app.pump();
        let note = notes.0.windows.borrow()[0].document.clone();
        note.set("changed".to_owned());
        assert!(!app.request_close(first));
        press(&mut app, first, "Cancel");
        assert_eq!(app.windows(), [first]);

        assert!(!app.request_quit());
        press(&mut app, first, "Save");
        assert_eq!(fs::read(&one).unwrap(), b"changed");
        assert!(!app.pump());
        assert!(notes.0.windows.borrow().is_empty());
    }

    #[test]
    fn a_change_from_another_app_arrives_or_asks() {
        if !windows_can_open() {
            return;
        }
        let folder = Folder::new("outside");
        let one = folder.file("one.txt", "1");
        let (mut app, notes) = start(&folder);
        let window = app.active().unwrap();
        notes.open(&one);
        app.pump();
        let note = notes.active().unwrap();
        note.set("mine".to_owned());
        fs::write(&one, "theirs").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let file = fs::File::options().write(true).open(&one).unwrap();
        file.set_modified(later).unwrap();
        drop(file);
        notes.save();
        app.pump();
        assert_eq!(fs::read(&one).unwrap(), b"theirs");
        press(&mut app, window, "Keep Mine");
        assert_eq!(fs::read(&one).unwrap(), b"mine");
        fs::remove_file(&one).unwrap();
        notes.revert();
        app.pump();
        press(&mut app, window, "OK");
        assert_eq!(note.get(), "mine");
    }
}
