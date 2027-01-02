use crate::harness::{Folder, PRELUDE, Running, open_in};
use choscorui::CloseReply;
use choscorui::compose::view::{Env, WindowAction};
use choscorui::core::{
    BackendCapabilities, ColorScheme, DesktopEvent, FileDialogKind, FileDialogRequest,
    NotificationPermission, ServiceBackend, ServiceError, Services, Support, SystemAppearance,
    SystemNotification,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const LIBRARIES: &str = r#"
local desktop = require("@choscorui/desktop")
local errors = require("@choscorui/errors")
local fs = require("@choscorui/fs")
local task = require("@choscorui/task")
local result = ui.state("")
local function try(work)
	return function()
		local ok, value = pcall(work)
		result.value = if ok then `got {value}` else `{errors.from(value).kind}: {errors.from(value).message}`
	end
end
"#;

#[derive(Default)]
struct Fake {
    clipboard: RefCell<Option<String>>,
    opened: RefCell<Vec<String>>,
    chosen: RefCell<Vec<PathBuf>>,
    requests: RefCell<Vec<FileDialogRequest>>,
    posted: RefCell<Vec<SystemNotification>>,
    events: RefCell<Vec<DesktopEvent>>,
}

impl ServiceBackend for Fake {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("fake");
        capabilities.clipboard = Support::Supported;
        capabilities.notifications = Support::Supported;
        capabilities.open_urls = Support::Supported;
        capabilities.native_dialogs = Support::Supported;
        capabilities
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        Ok(self.clipboard.borrow().clone())
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        *self.clipboard.borrow_mut() = Some(text.to_owned());
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<(), ServiceError> {
        self.opened.borrow_mut().push(url.to_owned());
        Ok(())
    }

    fn reveal_path(&self, path: &Path) -> Result<(), ServiceError> {
        self.open_url(&path.to_string_lossy())
    }

    fn choose_files(&self, request: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        self.requests.borrow_mut().push(request.clone());
        Ok(self.chosen.borrow().clone())
    }

    fn notification_permission(&self) -> Result<NotificationPermission, ServiceError> {
        Ok(NotificationPermission::Granted)
    }

    fn post_notification(&self, notification: &SystemNotification) -> Result<(), ServiceError> {
        self.posted.borrow_mut().push(notification.clone());
        Ok(())
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.events.take()
    }
}

struct Desk {
    app: Running,
    fake: Rc<Fake>,
    services: Services,
    env: Env,
}

fn desk(body: &str) -> Desk {
    let fake: Rc<Fake> = Rc::default();
    let services = Services::new(fake.clone());
    let mut env = Env::default();
    env.set_services(services.clone());
    let source = format!("{PRELUDE}{LIBRARIES}{body}");
    let folder = Folder::with(&[("main.luau", &source)]);
    let app = open_in(folder, |app| app, env.clone()).expect("the app opens");
    Desk {
        app,
        fake,
        services,
        env,
    }
}

impl Desk {
    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Running) -> bool) {
        let start = Instant::now();
        while !ready(&mut self.app) {
            assert!(start.elapsed() < Duration::from_secs(20), "it never ends");
            std::thread::sleep(Duration::from_millis(2));
            self.app.ui.update();
        }
    }

    #[track_caller]
    fn press(&mut self, name: &str) -> String {
        self.app.press(name);
        self.wait(|app| !app.texts()[0].is_empty());
        self.app.texts()[0].clone()
    }
}

fn buttons(actions: &[(&str, &str)]) -> String {
    let buttons: String = actions
        .iter()
        .map(|(name, action)| format!("\t\tButton({name:?}, try(function() {action} end)),\n"))
        .collect();
    format!("return App(function()\n\treturn VStack({{\n\t\tText(result),\n{buttons}\t}})\nend)")
}

#[test]
fn the_clipboard_and_links_reach_the_system() {
    let mut desk = desk(&buttons(&[
        ("copy", "desktop.copy('héllo') return desktop.paste()"),
        ("link", "desktop.open('https://example.com')"),
    ]));
    assert_eq!(desk.press("copy"), "got héllo");
    assert_eq!(desk.fake.clipboard.borrow().as_deref(), Some("héllo"));
    desk.press("link");
    assert_eq!(*desk.fake.opened.borrow(), ["https://example.com"]);
    desk.app.assert_clean();
}

#[test]
fn a_call_that_is_wrong_or_unsafe_is_refused_with_a_reason() {
    let reveal = format!("desktop.reveal({:?})", std::env::temp_dir());
    for (action, expected) in [
        ("desktop.open('file:///bin/sh')", "permission: "),
        ("desktop.open('/bin/sh')", "permission: "),
        (reveal.as_str(), "permission: "),
        ("desktop.setBadge('3')", "unsupported: "),
        ("desktop.notify({ body = 'x' })", "needs a title"),
        (
            "desktop.notify({ title = 'x', boddy = 'x' })",
            "did you mean \"body\"?",
        ),
        (
            "desktop.chooseFile({ extensions = 'md' })",
            "expected a list",
        ),
    ] {
        let mut desk = desk(&buttons(&[("go", action)]));
        let shown = desk.press("go");
        assert!(shown.contains(expected), "{action}: {shown}");
        assert!(desk.fake.opened.borrow().is_empty());
    }
}

#[test]
fn the_app_can_use_only_the_file_that_the_user_chose() {
    let data = Folder::with(&[("chosen.md", "chosen"), ("other.md", "other")]);
    let (chosen, other) = (data.0.join("chosen.md"), data.0.join("other.md"));
    let mut desk = desk(&buttons(&[
        (
            "choose",
            "return fs.readText(desktop.chooseFile({ title = 'Open', extensions = { '.md' }, folder = '/srv', confirm = 'Import' }))",
        ),
        ("save", "fs.write(desktop.chooseSaveFile(), 'new')"),
        ("other", &format!("return fs.readText({other:?})")),
        ("none", "return desktop.chooseFolder()"),
    ]));
    desk.fake.chosen.borrow_mut().push(chosen.clone());
    assert_eq!(desk.press("choose"), "got chosen");
    desk.press("save");
    let saved = chosen.clone();
    desk.wait(|_| std::fs::read_to_string(&saved).is_ok_and(|text| text == "new"));
    desk.app.press("other");
    desk.wait(|app| app.texts()[0].contains("permission: "));
    desk.fake.chosen.borrow_mut().clear();
    desk.app.press("none");
    desk.wait(|app| app.texts()[0] == "got nil");
    let requests = desk.fake.requests.borrow();
    let kinds: Vec<FileDialogKind> = requests.iter().map(|request| request.kind).collect();
    assert_eq!(
        kinds,
        [
            FileDialogKind::Open,
            FileDialogKind::Save,
            FileDialogKind::Directory
        ]
    );
    assert_eq!(requests[0].allowed_types, ["md"]);
    assert_eq!(requests[0].folder.as_deref(), Some(Path::new("/srv")));
    assert_eq!(requests[0].confirm.as_deref(), Some("Import"));
}

#[test]
fn a_notification_returns_its_answer_to_the_app() {
    let body = r#"
return App(function()
	return VStack({
		Text(result),
		Button("notify", function()
			desktop.notify({
				title = "Mail",
				silent = true,
				after = 1.5,
				actions = { { id = "answer", title = "Answer", reply = "Text" } },
			})
		end),
	})
end, { onNotification = function(event)
	task.sleep(0)
	result.value = `{event.id} {event.action} {event.reply}`
end })"#;
    let mut desk = desk(body);
    desk.app.press("notify");
    let posted = desk.fake.posted.borrow()[0].clone();
    assert_eq!(posted.title, "Mail");
    assert_eq!(posted.after, Some(Duration::from_millis(1500)));
    assert_eq!(posted.actions[0].reply.as_deref(), Some("Text"));
    desk.fake
        .events
        .borrow_mut()
        .push(DesktopEvent::NotificationActivated {
            identifier: posted.identifier,
            action: "answer".to_owned(),
            reply: Some("yes".to_owned()),
        });
    desk.services.poll();
    desk.wait(|app| app.texts()[0] == "notification-1 answer yes");
    desk.app.assert_clean();
}

#[test]
fn an_app_can_wait_before_it_closes_and_can_stay_open() {
    let body = r#"
local stay = ui.state(true)
return App(function()
	return VStack({ Text(result), ui.Checkbox("stay", stay) })
end, { onClose = function()
	task.sleep(0.01)
	result.value = "saved"
	return not stay:peek()
end })"#;
    let mut desk = desk(body);
    assert_eq!(desk.app.ui.app().request_close(), CloseReply::Keep);
    desk.wait(|app| app.texts()[0] == "saved");
    desk.app.ui.update();
    assert_eq!(desk.env.app().take(), []);
    desk.app.press("stay");
    assert_eq!(desk.app.ui.app().request_close(), CloseReply::Keep);
    let (window, closed) = (desk.env.window().clone(), Cell::new(false));
    desk.wait(|_| {
        closed.set(closed.get() || window.take() == [WindowAction::Close]);
        closed.get()
    });
    desk.app.assert_clean();
}

#[test]
fn a_theme_without_a_scheme_follows_the_system() {
    let source = format!(
        "{PRELUDE}return App(function() return Text('x') end, {{ theme = ui.Theme({{ colors = {{ background = {{ light = '#ffffff', dark = '#101010' }} }} }}) }})"
    );
    let mut env = Env::default();
    env.set_system_appearance(move || SystemAppearance {
        scheme: ColorScheme::Dark,
        ..SystemAppearance::default()
    });
    let folder = Folder::with(&[("main.luau", &source)]);
    let app = open_in(folder, |app| app, env).expect("the app opens");
    let tokens = app.ui.app().tokens();
    assert_eq!(tokens.scheme, ColorScheme::Dark);
    let background = tokens.color(choscorui::core::ColorRole::Background);
    assert_eq!(background, choscorui::core::Color::rgb8(0x10, 0x10, 0x10));
    app.assert_clean();
}
