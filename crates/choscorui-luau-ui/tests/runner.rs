use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn runner(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_choscorui-run"))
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
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(examples).expect("the examples") {
        let path = entry.expect("an entry").path();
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
        &[][..],
        &["a", "b"],
        &["--chekc", "a"],
        &["--quit-after", "soon", "a"],
    ] {
        assert_eq!(runner(arguments).status.code(), Some(2));
    }
}
