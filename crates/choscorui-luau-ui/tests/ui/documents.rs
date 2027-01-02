use crate::harness::{Folder, PRELUDE, Running, open, open_in, run};
use choscorui::compose::LoweredMenus;
use choscorui::compose::view::{Env, WindowAction};
use choscorui::core::{
    BackendCapabilities, FileDialogRequest, MenuEntry, ServiceBackend, ServiceError, Services,
    Support,
};
use choscorui_luau::Permissions;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const LISTS: &str = r#"
local json = require("@choscorui/json")
local lists
lists = ui.documents({
	types = { ".list" },
	blank = { items = {} },
	read = function(file)
		return { items = json.decode(file) }
	end,
	write = function(list)
		if #list.items > 3 then error("the list is too long") end
		return json.encode(list.items)
	end,
	body = function(document, window)
		local kept = ui.state(nil)
		return VStack({
			Text(function()
				local content = document.content.value
				return `{document.title()}: {table.concat(content.items, " ")} {document.isEdited()} {document.canUndo()}`
			end),
			Button("Add", function()
				local items = table.clone(document.content:peek().items)
				table.insert(items, tostring(#items + 1))
				document.replace({ items = items })
			end),
			Button("Undo", function() document.undo() end),
			Button("Save", lists.save),
			Button("Center", window.center),
			Button("Open", function() lists.open("/etc/secret.list") end),
		})
	end,
})
return ui.App({ title = "Lists", width = 320, documents = lists })
"#;

struct Chooser(RefCell<Vec<PathBuf>>);

impl ServiceBackend for Chooser {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("chooser");
        capabilities.native_dialogs = Support::Supported;
        capabilities
    }

    fn choose_files(&self, _: &FileDialogRequest) -> Result<Vec<PathBuf>, ServiceError> {
        Ok(self.0.borrow().clone())
    }
}

fn start(file: PathBuf) -> Running {
    let mut env = Env::default();
    env.set_services(Services::new(Rc::new(Chooser(RefCell::new(vec![file])))));
    let source = format!("{PRELUDE}{LISTS}");
    let folder = Folder::with(&[("main.luau", &source)]);
    let none = |app: choscorui_luau_ui::LuauAppBuilder| app.permissions(Permissions::none());
    open_in(folder, none, env).expect("the app opens")
}

#[test]
fn a_document_has_undo_a_title_and_a_file() {
    let folder = Folder::with(&[]);
    let file = folder.0.join("todo.list");
    let mut app = start(file.clone());
    assert_eq!(app.texts(), ["Untitled:  false false"]);
    app.press("Add");
    app.press("Add");
    assert_eq!(app.texts(), ["Untitled: 1 2 true true"]);
    app.press("Undo");
    app.press("Save");
    assert_eq!(app.texts(), ["todo: 1 false true"]);
    assert_eq!(std::fs::read(&file).expect("the file exists"), br#"["1"]"#);
    let window = app.host().env().window().clone();
    window.take();
    app.press("Center");
    assert!(matches!(window.take()[..], [WindowAction::Run(_)]));
    app.assert_clean();
    for _ in 0..3 {
        app.press("Add");
    }
    app.press("Save");
    assert!(
        app.texts()
            .iter()
            .any(|text| text.contains("the list is too long"))
    );
    app.press("OK");
    app.press("Open");
    assert!(
        app.errors()[0].contains("documents.open"),
        "{:?}",
        app.errors()
    );
}

#[test]
fn the_file_menu_is_standard_and_text_needs_no_functions() {
    let mut app = run(r#"
local notes = ui.documents({
	blank = "",
	body = function(document) return ui.TextEditor("Note", document.content) end,
})
return ui.App({ title = "Notes", documents = notes })"#);
    app.type_into("Note", "hi");
    let edited = app.host().env().window().take();
    assert!(
        !edited.is_empty(),
        "the window shows that the document changed"
    );
    let menus = app.ui.app().menus();
    let menus = LoweredMenus::lower(&menus, &Env::default()).expect("the menus are valid");
    let titles: Vec<_> = menus
        .model()
        .menus()
        .iter()
        .map(|menu| menu.title.clone())
        .collect();
    assert_eq!(titles[1], "File");
    assert!(
        menus.model().menus()[1].entries.iter().any(
            |entry| matches!(entry, MenuEntry::Submenu { title, .. } if title == "Open Recent")
        )
    );
    app.assert_clean();
}

#[test]
fn a_document_app_says_what_is_wrong() {
    for (app, wrong) in [
        (
            "{ title = 'A', documents = {} }",
            "expected the result of ui.documents",
        ),
        (
            "{ title = 'A', documents = notes, body = print }",
            "cannot have \"body\"",
        ),
        (
            "{ title = 'A', menus = { 'file' }, body = print }",
            "needs the documents option",
        ),
    ] {
        let source = format!(
            "{PRELUDE}local notes = ui.documents({{ blank = '', body = print }})\nreturn ui.App({app})"
        );
        let message = match open(Folder::with(&[("main.luau", &source)])) {
            Ok(app) => app.errors().join("\n"),
            Err(error) => error.to_string(),
        };
        assert!(message.contains(wrong), "{message}");
    }
}
