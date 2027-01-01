use choscorui_luau_ui::{LuauApp, LuauAppError, Problem, Severity, print_problem};
use std::cell::Cell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

const USAGE: &str = "usage: choscorui-run [--check] <main.luau>";

struct Arguments {
    file: PathBuf,
    check: bool,
}

fn arguments(given: impl Iterator<Item = String>) -> Option<Arguments> {
    let (flags, files): (Vec<String>, Vec<String>) =
        given.partition(|argument| argument.starts_with("--"));
    let [file] = files.as_slice() else {
        return None;
    };
    flags
        .iter()
        .all(|flag| flag == "--check")
        .then(|| Arguments {
            file: file.into(),
            check: !flags.is_empty(),
        })
}

fn check(file: PathBuf) -> Result<bool, LuauAppError> {
    let failed = Rc::new(Cell::new(false));
    let seen = failed.clone();
    let app = LuauApp::builder()
        .on_problem(move |problem: &Problem| {
            seen.set(seen.get() || problem.severity == Severity::Error);
            print_problem(problem);
        })
        .open(file)?;
    app.headless().update();
    Ok(!failed.get())
}

fn run(file: PathBuf) -> Result<bool, LuauAppError> {
    LuauApp::builder().watch_themes(true).open(file)?.run()?;
    Ok(true)
}

fn main() -> ExitCode {
    let Some(arguments) = arguments(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = if arguments.check {
        check(arguments.file)
    } else {
        run(arguments.file)
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
