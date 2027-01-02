use crate::app::{LuauApp, Options, Root};
use crate::parse::{self, Parsed, field};
use crate::script::{Phase, Script};
use choscorui::compose::view::{Document, DocumentFormat, Live};
use choscorui::{Documents, Property};
use choscorui_luau::mlua::{self, Function, Lua, Table, UserData, UserDataMethods, Value};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

const OWN_WINDOWS: [&str; 4] = ["body", "onClose", "remember", "hidden"];

pub(crate) struct Format {
    pub body: Function,
    types: Vec<String>,
    blank: Value,
    read: Function,
    write: Function,
    autosave: bool,
}

impl Format {
    pub fn of(app: &Table) -> Parsed<Option<Self>> {
        let Some(content) = field(app, "documents", |value| {
            match value {
                Value::Table(table) => table.raw_get::<Option<Table>>("__documents").ok().flatten(),
                _ => None,
            }
            .ok_or_else(|| "expected the result of ui.documents({ ... })".to_owned())
        })?
        else {
            return Ok(None);
        };
        if let Some(name) = OWN_WINDOWS
            .iter()
            .find(|name| app.contains_key(**name).unwrap_or(false))
        {
            return Err(format!(
                "each document has its own window, so the app cannot have \"{name}\""
            ));
        }
        parse::only(
            &content,
            &["body", "types", "blank", "read", "write", "autosave"],
        )?;
        let run = |name| {
            field(&content, name, parse::function)?
                .ok_or_else(|| format!("documents: {name} must be a function"))
        };
        Ok(Some(Self {
            body: run("body")?,
            types: field(&content, "types", |value| {
                parse::list(value, |kind| {
                    parse::text(kind).map(|kind| kind.trim_start_matches('.').to_owned())
                })
            })?
            .unwrap_or_default(),
            blank: content.raw_get("blank").unwrap_or(Value::Nil),
            read: run("read")?,
            write: run("write")?,
            autosave: field(&content, "autosave", parse::boolean)? == Some(true),
        }))
    }
}

#[derive(Clone)]
struct Now {
    script: Weak<Script>,
    options: Weak<RefCell<Rc<Options>>>,
}

impl Now {
    fn convert(&self, pick: fn(&Format) -> &Function, value: Value) -> Result<Value, String> {
        let closed = || "the app has closed".to_owned();
        let script = self.script.upgrade().ok_or_else(closed)?;
        let options = self.options.upgrade().ok_or_else(closed)?;
        let options = options.borrow().clone();
        let convert = options.documents.as_ref().map(pick).ok_or_else(closed)?;
        script
            .call(Phase::Live, convert, value)
            .map_err(|problem| problem.message)
    }

    fn read(&self, bytes: &[u8]) -> Result<Value, String> {
        let text = self
            .script
            .upgrade()
            .and_then(|script| script.with_lua(|lua| lua.create_string(bytes)));
        let text = text.ok_or("the app has closed")?;
        self.convert(|format| &format.read, Value::String(text))
    }

    fn write(&self, content: &Value) -> Result<Vec<u8>, String> {
        match self.convert(|format| &format.write, content.clone())? {
            Value::String(text) => Ok(text.as_bytes().to_vec()),
            value => Err(format!(
                "write must return text, and it returned a {}",
                parse::kind_of(&value)
            )),
        }
    }
}

impl LuauApp {
    pub(crate) fn prepare_documents(&self) {
        let options = self.options.borrow().clone();
        let Some(format) = &options.documents else {
            return;
        };
        let now = Now {
            script: Rc::downgrade(&self.script),
            options: Rc::downgrade(&self.options),
        };
        let (reading, writing) = (now.clone(), now.clone());
        let read = DocumentFormat::new(
            format.types.clone(),
            format.blank.clone(),
            move |bytes: &[u8]| reading.read(bytes),
            move |content: &Value| writing.write(content),
        );
        let desktop = self.desktop.clone();
        let starts: Property<u64> = self.code.starts.clone();
        let documents = Documents::new(options.frame.options(), read, move |document| {
            let (script, options) = (now.script.upgrade()?, now.options.upgrade()?);
            let changed = starts.clone();
            Some(Root {
                number: script.windows.number(),
                document: Some(document.clone()),
                script,
                desktop: desktop.clone(),
                options: Live::Computed(Rc::new(move || {
                    changed.with(|_| ());
                    options.borrow().clone()
                })),
                starts: starts.clone(),
            })
        });
        let _ = self
            .script
            .documents
            .set(documents.autosave(format.autosave));
    }
}

pub(crate) struct Paper {
    pub document: Document<Value>,
    pub script: Weak<Script>,
}

impl Paper {
    fn open(&self) -> mlua::Result<&Document<Value>> {
        if self.document.is_open() {
            Ok(&self.document)
        } else {
            Err(mlua::Error::runtime(
                "the window of this document is closed",
            ))
        }
    }
}

impl UserData for Paper {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("read", |_, paper, ()| {
            let script = paper.script.upgrade();
            let building = script.is_some_and(|script| script.phase() == Some(Phase::Build));
            Ok((paper.open()?.get(), building))
        });
        methods.add_method("peek", |_, paper, ()| {
            let document = paper.open()?;
            Ok(choscorui::Runtime::untracked(|| document.get()))
        });
        methods.add_method("set", |_, paper, content: Value| {
            paper.open()?.set(content);
            Ok(())
        });
        methods.add_method("replace", |_, paper, content: Value| {
            paper.open()?.edit("", |now| *now = content);
            Ok(())
        });
        methods.add_method("undo", |_, paper, ()| Ok(paper.open()?.undo()));
        methods.add_method("redo", |_, paper, ()| Ok(paper.open()?.redo()));
        methods.add_method("canUndo", |_, paper, ()| Ok(paper.open()?.can_undo()));
        methods.add_method("canRedo", |_, paper, ()| Ok(paper.open()?.can_redo()));
        methods.add_method("isEdited", |_, paper, ()| Ok(paper.open()?.is_edited()));
        methods.add_method("title", |_, paper, ()| Ok(paper.open()?.title()));
        methods.add_method("path", |_, paper, ()| {
            let path = paper.open()?.path();
            Ok(path.map(|path| path.to_string_lossy().into_owned()))
        });
    }
}

fn open(script: &Script, documents: &Documents<Value>, path: Option<String>) -> Parsed<()> {
    let path = path.ok_or("expected a path")?;
    let recent = choscorui::Runtime::untracked(|| documents.recent());
    let path = match recent.iter().find(|known| known.to_string_lossy() == path) {
        Some(known) => known.clone(),
        None => allowed(script, &path)?,
    };
    documents.open(path);
    Ok(())
}

fn allowed(script: &Script, path: &str) -> Parsed<PathBuf> {
    let permissions = script.permissions().ok_or("the app has closed")?;
    permissions
        .removable(path)
        .and_then(|_| permissions.readable(path))
        .map_err(|fault| fault.message)
}

pub(crate) fn native(script: &Rc<Script>, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    let acting = script.clone();
    table.raw_set(
        "run",
        lua.create_function(move |_, (command, path): (String, Option<String>)| {
            let Some(documents) = acting.documents.get() else {
                return Ok(Some(
                    "give these documents to ui.App, in the documents option".to_owned(),
                ));
            };
            match command.as_str() {
                "create" => documents.create(),
                "choose" => documents.choose(),
                "save" => documents.save(),
                "saveAs" => documents.save_as(),
                "revert" => documents.revert(),
                "forgetRecent" => documents.forget_recent(),
                _ => return Ok(open(&acting, documents, path).err()),
            }
            Ok(None)
        })?,
    )?;
    let listing = script.clone();
    table.raw_set(
        "recent",
        lua.create_function(move |_, ()| {
            let recent = listing.documents.get().map(Documents::recent);
            let paths: Vec<String> = recent
                .unwrap_or_default()
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            Ok(paths)
        })?,
    )?;
    Ok(table)
}
