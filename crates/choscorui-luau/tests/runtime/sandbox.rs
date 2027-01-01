use crate::harness::{App, Folder};
use choscorui_luau::mlua::FromLuaMulti;
use choscorui_luau::{Failure, Kind, Permissions, Runtime, TaskHandle};
use std::fs;
use std::path::Path;

pub const LIBRARIES: &str = r#"
local archive = require("@choscorui/archive")
local crypto = require("@choscorui/crypto")
local csv = require("@choscorui/csv")
local errors = require("@choscorui/errors")
local fs = require("@choscorui/fs")
local json = require("@choscorui/json")
local os = require("@choscorui/os")
local path = require("@choscorui/path")
local process = require("@choscorui/process")
local secrets = require("@choscorui/secrets")
local sqlite = require("@choscorui/sqlite")
local task = require("@choscorui/task")
local toml = require("@choscorui/toml")
local watch = require("@choscorui/watch")
local yaml = require("@choscorui/yaml")
"#;

pub struct Sandbox {
    pub app: App,
    pub folder: Folder,
}

impl Sandbox {
    pub fn new(files: &[(&str, &str)], grant: impl Fn(Permissions, &Path) -> Permissions) -> Self {
        let folder = Folder::with(files);
        fs::create_dir_all(folder.path()).unwrap();
        let permissions = grant(Permissions::none(), folder.path());
        let app = App::build(Runtime::builder().permissions(permissions));
        Self { app, folder }
    }

    pub fn open(files: &[(&str, &str)]) -> Self {
        Self::new(files, |permissions, root| {
            permissions.allow_read(root).allow_write(root)
        })
    }

    pub fn run<R: FromLuaMulti>(&self, body: &str) -> Result<R, Failure> {
        self.app.finish(&self.start(body))
    }

    pub fn start(&self, body: &str) -> TaskHandle {
        let root = self.folder.path().to_str().unwrap();
        let root = format!("local root = [==[{root}]==]\n");
        self.app.start(&format!("{LIBRARIES}{root}{body}"))
    }

    pub fn kind(&self, body: &str) -> Kind {
        self.run::<()>(body).expect_err(body).kind
    }
}
