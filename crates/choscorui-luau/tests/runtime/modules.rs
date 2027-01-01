use crate::harness::{App, Folder};
use choscorui_luau::{Kind, Module, Runtime, RuntimeError};

fn app(files: &[(&str, &str)]) -> (App, Folder) {
    let folder = Folder::with(files);
    (
        App::build(Runtime::builder().app_root(folder.path())),
        folder,
    )
}

fn start(app: &App) -> Result<String, String> {
    let main = app
        .runtime
        .load("main.luau")
        .map_err(|error| error.to_string())?;
    let task = app.runtime.spawn(&main, ()).unwrap();
    app.finish(&task).map_err(|failure| failure.to_string())
}

#[test]
fn app_files_load_each_other_once_by_relative_path_and_alias() {
    let (app, _folder) = app(&[
        (".luaurc", r#"{ "aliases": { "shared": "./lib/shared" } }"#),
        (
            "main.luau",
            "local a = require('./screens/home')\nlocal b = require('@shared/names')\nreturn a .. b.next()",
        ),
        ("screens/init.luau", "return 'screens'"),
        (
            "screens/home.luau",
            "local names = require('../lib/shared/names')\nreturn names.next()",
        ),
        (
            "lib/shared/names.luau",
            "local count = 0\nreturn { next = function() count += 1 return tostring(count) end }",
        ),
    ]);
    assert_eq!(start(&app).unwrap(), "12");
}

#[test]
fn a_module_outside_the_app_folder_cannot_load() {
    let outside = Folder::with(&[("secret.luau", "return 'secret'")]);
    let name = outside.path().file_name().unwrap().to_str().unwrap();
    let source = format!("return require('../{name}/secret')");
    let (app, _folder) = app(&[("main.luau", &source)]);
    assert!(start(&app).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_app_folder_cannot_load() {
    let outside = Folder::with(&[("secret.luau", "return 'secret'")]);
    let (app, folder) = app(&[("main.luau", "return require('./link')")]);
    std::os::unix::fs::symlink(
        outside.path().join("secret.luau"),
        folder.path().join("link.luau"),
    )
    .unwrap();
    assert!(start(&app).is_err());
}

#[test]
fn a_syntax_error_names_the_file_and_the_line() {
    let (app, _folder) = app(&[("main.luau", "local a = 1\nlocal b = = 2")]);
    match app.runtime.load("main.luau") {
        Err(RuntimeError::Load(failure)) => {
            assert_eq!(
                (failure.file.as_deref(), failure.line),
                (Some("main.luau"), Some(2))
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_error_in_a_loaded_module_names_that_module() {
    let (app, _folder) = app(&[
        ("main.luau", "return require('./view')"),
        ("view.luau", "\n\nerror('bad view')"),
    ]);
    assert!(start(&app).unwrap_err().contains("view.luau:3"));
}

#[test]
fn a_host_module_receives_its_native_functions() {
    let module = Module::new(
        "host",
        "local native = ...\nlocal errors = require('@choscorui/errors')\nreturn { double = native.double, kind = errors.new('system', '').kind }",
        |runtime| {
            let native = runtime.lua().create_table()?;
            native.raw_set(
                "double",
                runtime.function("host.double", |_, n: i64| Ok(n * 2))?,
            )?;
            Ok(native)
        },
    );
    let app = App::build(Runtime::builder().module(module));
    let (number, kind): (i64, String) = app
        .run("local host = require('@choscorui/host') return host.double(21), host.kind")
        .unwrap();
    assert_eq!((number, kind.as_str()), (42, "system"));
}

#[test]
fn two_modules_cannot_share_a_name() {
    let empty = |name| Module::new(name, "return {}", |runtime| runtime.lua().create_table());
    let built = Runtime::builder().module(empty("task")).build();
    assert!(matches!(built, Err(RuntimeError::DuplicateModule("task"))));
}

#[test]
fn scripts_cannot_change_shared_libraries() {
    let app = App::new();
    for source in [
        "string.format = nil",
        "require('@choscorui/task').sleep = nil",
    ] {
        assert_eq!(app.run::<()>(source).unwrap_err().kind, Kind::Runtime);
    }
}
