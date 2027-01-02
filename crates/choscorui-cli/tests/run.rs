use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn runner(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_choscorui"))
        .arg("run")
        .args(arguments)
        .output()
        .expect("the runner starts")
}

fn file(name: &str, source: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("the folder is created");
    let file = folder.join("main.luau");
    std::fs::write(&file, source).expect("the file is written");
    file
}

#[test]
fn check_passes_for_each_example() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../choscorui-luau-ui/examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(examples).expect("the examples") {
        let mut path = entry.expect("an entry").path();
        if path.is_dir() {
            path.push("main.luau");
        }
        let output = runner(&["--check", &path.to_string_lossy()]);
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && text.is_empty(),
            "{path:?}: {text}"
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn check_fails_and_prints_the_line_of_a_mistake() {
    let file = file(
        "mistake",
        "local ui = require(\"@choscorui/ui\")\nreturn ui.App({ title = \"x\", body = function()\n\treturn ui.Text(\"x\"):font(\"huge\")\nend })\n",
    );
    let output = runner(&["--check", &file.to_string_lossy()]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        text.starts_with("error: main.luau:3: Text:font: unknown font \"huge\""),
        "{text}"
    );
}

#[test]
fn a_file_that_cannot_open_and_wrong_arguments_fail() {
    let missing = runner(&["--check", "/nowhere/main.luau"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(!missing.stderr.is_empty());
    for arguments in [
        &["a", "b"][..],
        &["--chekc", "a"],
        &["--quit-after", "soon", "a"],
        &["--id"],
        &["--allow", "everything", "a"],
        &["--allow-program"],
    ] {
        assert_eq!(runner(arguments).status.code(), Some(2));
    }
}

#[test]
fn an_app_reads_only_the_folders_that_the_command_allows() {
    let notes = Path::new(env!("CARGO_TARGET_TMPDIR")).join("notes");
    std::fs::create_dir_all(&notes).expect("the folder is created");
    let file = file(
        "reader",
        &format!(
            "local fs = require(\"@choscorui/fs\")\nlocal ui = require(\"@choscorui/ui\")\nreturn ui.App({{ title = \"x\", body = function()\n\tui.task(function()\n\t\tfs.list({:?})\n\tend)\n\treturn nil\nend }})\n",
            notes.to_string_lossy()
        ),
    );
    let main = file.to_string_lossy();
    let refused = runner(&["--check", "--quit-after", "20000", &main]);
    assert_eq!(refused.status.code(), Some(1));
    let text = String::from_utf8_lossy(&refused.stderr);
    assert!(text.contains("the app is not allowed to read"), "{text}");
    let allowed = runner(&[
        "--check",
        "--quit-after",
        "300",
        "--allow-read",
        &notes.to_string_lossy(),
        &main,
    ]);
    let text = String::from_utf8_lossy(&allowed.stderr);
    assert!(allowed.status.success(), "{text}");
}

#[test]
fn an_app_runs_programs_and_reads_variables_only_when_the_command_allows_it() {
    let program = env!("CARGO_BIN_EXE_choscorui");
    let file = file(
        "helper",
        &format!(
            "local os = require(\"@choscorui/os\")\nlocal process = require(\"@choscorui/process\")\nlocal ui = require(\"@choscorui/ui\")\nreturn ui.App({{ title = \"x\", body = function()\n\tui.task(function()\n\t\tos.variable(\"PATH\")\n\t\tprocess.start({program:?})\n\tend)\n\treturn nil\nend }})\n"
        ),
    );
    let main = file.to_string_lossy();
    let check = ["--check", "--quit-after"];
    let variable = ["--allow-variable", "PATH"];
    for (given, problem) in [
        (&[][..], "the app is not allowed to read the variable"),
        (&variable[..], "the app is not allowed to run"),
    ] {
        let refused = runner(&[&check[..], &["20000"], given, &[&main]].concat());
        assert_eq!(refused.status.code(), Some(1));
        let text = String::from_utf8_lossy(&refused.stderr);
        assert!(text.contains(problem), "{text}");
    }
    let granted = ["--allow-program", program];
    let allowed = runner(&[&check[..], &["300"], &variable, &granted, &[&main]].concat());
    let text = String::from_utf8_lossy(&allowed.stderr);
    assert!(allowed.status.success(), "{text}");
}

#[test]
fn an_app_uses_a_system_feature_only_when_the_command_allows_it() {
    let file = file(
        "shortcut",
        "local shortcuts = require(\"@choscorui/shortcuts\")\nlocal ui = require(\"@choscorui/ui\")\nreturn ui.App({ title = \"x\", body = function()\n\tui.task(function()\n\t\tshortcuts.register(\"not a shortcut\")\n\tend)\n\treturn nil\nend })\n",
    );
    let main = file.to_string_lossy();
    for (feature, allowed) in [("startup", false), ("shortcuts", true)] {
        let output = runner(&[
            "--check",
            "--quit-after",
            "20000",
            "--allow",
            feature,
            &main,
        ]);
        assert_eq!(output.status.code(), Some(1));
        let text = String::from_utf8_lossy(&output.stderr);
        let refused = text.contains("the app is not allowed to register global shortcuts");
        assert_eq!(refused, !allowed, "{text}");
    }
}

#[test]
fn an_app_gets_the_permissions_and_the_id_of_its_settings() {
    let main = file(
        "settings",
        "local os = require(\"@choscorui/os\")\nos.folder(\"data\")\nos.variable(\"PATH\")\nlocal ui = require(\"@choscorui/ui\")\nreturn ui.App({ title = \"x\", body = function() return nil end })\n",
    );
    let settings = main.with_file_name("choscorui.toml");
    let _ = std::fs::remove_file(&settings);
    let main = main.to_string_lossy();
    assert!(!runner(&["--check", &main]).status.success());
    let text = "name = \"X\"\nid = \"com.example.x\"\nversion = \"1.0.0\"\n[permissions]\nvariables = [\"PATH\"]\n";
    std::fs::write(settings, text).expect("the settings are written");
    let allowed = runner(&["--check", &main]);
    let text = String::from_utf8_lossy(&allowed.stderr);
    assert!(allowed.status.success(), "{text}");
}
