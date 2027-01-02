use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MAIN: &str = "local ui = require(\"@choscorui/ui\")\nreturn ui.App({ title = \"x\", body = function() return nil end })\n";

fn project(name: &str, settings: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("build")
        .join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the folder is created");
    fs::write(folder.join("main.luau"), MAIN).expect("the main file is written");
    let settings =
        format!("name = \"My App\"\nid = \"com.example.app\"\nversion = \"1.0.0\"\n{settings}");
    fs::write(folder.join("choscorui.toml"), settings).expect("the settings are written");
    folder
}

fn build(folder: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_choscorui"))
        .arg("build")
        .arg(folder)
        .output()
        .expect("the program starts")
}

fn app(folder: &Path) -> (PathBuf, PathBuf) {
    let name = if cfg!(target_os = "macos") {
        "My App.app"
    } else {
        "My App"
    };
    let app = folder.join("build").join(name);
    let files = if cfg!(target_os = "macos") {
        app.join("Contents/Resources/app-files")
    } else {
        app.join("app-files")
    };
    (app, files)
}

fn problem(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn an_app_has_its_files_but_not_the_private_ones() {
    let folder = project("files", "exclude = [\"notes\"]\n");
    for file in [
        ".env",
        ".git/config",
        ".luaurc",
        "notes/plan.txt",
        "pictures/a.svg",
    ] {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "{}").unwrap();
    }
    for _ in 0..2 {
        let output = build(&folder);
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}");
    }
    let (_, files) = app(&folder);
    let names: BTreeSet<String> = fs::read_dir(&files)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let expected = [".luaurc", "choscorui.toml", "main.luau", "pictures"];
    assert_eq!(names, expected.map(str::to_owned).into());
    assert!(files.join("pictures/a.svg").is_file());
}

#[test]
fn an_app_with_a_problem_is_not_built_and_the_earlier_one_stays() {
    let folder = project("problem", "");
    assert!(build(&folder).status.success());
    fs::write(folder.join("main.luau"), "return nil +").unwrap();
    assert!(problem(&build(&folder)).contains("main.luau:1"));
    let (_, files) = app(&folder);
    assert_eq!(fs::read_to_string(files.join("main.luau")).unwrap(), MAIN);
}

#[test]
fn a_folder_that_is_not_an_app_is_not_replaced() {
    let folder = project("taken", "");
    let (app, _) = app(&folder);
    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("letter.txt"), "mine").unwrap();
    assert!(problem(&build(&folder)).contains("is not an app that this command made"));
    assert!(app.join("letter.txt").is_file());
}

#[test]
fn a_project_without_its_files_is_refused() {
    let folder = project("main", "main = \"../main/main.luau\"\n");
    assert!(problem(&build(&folder)).contains("is not one of the files"));
    let folder = project("settings", "");
    fs::remove_file(folder.join("choscorui.toml")).unwrap();
    assert!(problem(&build(&folder)).contains("choscorui.toml does not exist"));
}

#[cfg(windows)]
#[test]
fn a_windows_program_opens_without_a_console_and_has_a_name_and_an_icon() {
    let folder = project("program", "icon = \"icon.png\"\n");
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/apps/proof/icon.png");
    fs::copy(icon, folder.join("icon.png")).unwrap();
    assert!(build(&folder).status.success());
    let (app, _) = app(&folder);
    let program = editpe::Image::parse_file(app.join("My App.exe")).unwrap();
    assert_eq!(
        program.subsystem(),
        editpe::constants::IMAGE_SUBSYSTEM_WINDOWS_GUI
    );
    let resources = program.resource_directory().unwrap();
    assert!(resources.get_main_icon().unwrap().is_some());
    let version = resources.get_version_info().unwrap().unwrap();
    assert_eq!(version.strings[0].strings["ProductName"], "My App");
}
