use choscorui_luau_ui::{LuauApp, LuauAppError, Problem, Severity, print_problem};
use std::cell::Cell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

const USAGE: &str = "usage: choscorui-run [--check | --quit-after <milliseconds>] <main.luau>";

enum Mode {
    Window,
    Check,
    Timed(Duration),
}

fn arguments(given: &[String]) -> Option<(Mode, PathBuf)> {
    let given: Vec<&str> = given.iter().map(String::as_str).collect();
    let (mode, file) = match given.as_slice() {
        ["--check", file] => (Mode::Check, file),
        ["--quit-after", time, file] => {
            let time = Duration::from_millis(time.parse().ok()?);
            (Mode::Timed(time), file)
        }
        [file] => (Mode::Window, file),
        _ => return None,
    };
    (!file.starts_with("--")).then(|| (mode, file.into()))
}

fn start(mode: &Mode, file: PathBuf) -> Result<bool, LuauAppError> {
    let failed = Rc::new(Cell::new(false));
    let seen = failed.clone();
    let app = LuauApp::builder()
        .watch_themes(matches!(mode, Mode::Window))
        .on_problem(move |problem: &Problem| {
            seen.set(seen.get() || problem.severity == Severity::Error);
            print_problem(problem);
        })
        .open(file)?;
    match mode {
        Mode::Window => {
            app.run()?;
            return Ok(true);
        }
        Mode::Check => app.headless().update(),
        Mode::Timed(time) => app.run_for(*time)?,
    }
    Ok(!failed.get())
}

fn main() -> ExitCode {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let Some((mode, file)) = arguments(&given) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match start(&mode, file) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
