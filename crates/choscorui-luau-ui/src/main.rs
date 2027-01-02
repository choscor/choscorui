use choscorui_luau::{Feature, Permissions};
use choscorui_luau_ui::{LuauApp, LuauAppError, Problem, Severity, print_problem};
use std::cell::Cell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

const CHECK_PAUSE: Duration = Duration::from_millis(5);

const USAGE: &str = "usage: choscorui-run [options] <main.luau>

options:
  --check                      run the app without a window, and print the problems
  --quit-after <milliseconds>  stop the app, or the check, after a time
  --id <identifier>            name the app, which gives it a data folder and a log file
  --allow-host <host>          let the app connect to a host
  --allow-read <folder>        let the app read the files in a folder
  --allow-write <folder>       let the app change the files in a folder
  --allow-program <program>    let the app run a program
  --allow-variable <name>      let the app read an environment variable
  --allow <feature>            let the app use shortcuts, startup, updates, or links";

struct Arguments {
    check: bool,
    limit: Option<Duration>,
    identifier: Option<String>,
    permissions: Permissions,
    file: PathBuf,
}

impl Arguments {
    fn parse(mut given: impl Iterator<Item = String>) -> Option<Self> {
        let mut check = false;
        let mut limit = None;
        let mut identifier = None;
        let mut permissions = Permissions::none();
        let file = loop {
            let argument = given.next()?;
            match argument.as_str() {
                "--check" => check = true,
                "--quit-after" => {
                    limit = Some(Duration::from_millis(given.next()?.parse().ok()?));
                }
                "--id" => identifier = Some(given.next()?),
                "--allow-host" => permissions = permissions.allow_host(given.next()?),
                "--allow-read" => permissions = permissions.allow_read(folder(&given.next()?)?),
                "--allow-write" => permissions = permissions.allow_write(folder(&given.next()?)?),
                "--allow-program" => permissions = permissions.allow_program(given.next()?),
                "--allow-variable" => permissions = permissions.allow_variable(given.next()?),
                "--allow" => permissions = permissions.allow(feature(&given.next()?)?),
                option if option.starts_with("--") => return None,
                file => break file.into(),
            }
        };
        given.next().is_none().then_some(Self {
            check,
            limit,
            identifier,
            permissions,
            file,
        })
    }
}

fn feature(name: &str) -> Option<Feature> {
    match name {
        "shortcuts" => Some(Feature::Shortcuts),
        "startup" => Some(Feature::Startup),
        "updates" => Some(Feature::Updates),
        "links" => Some(Feature::Links),
        _ => None,
    }
}

fn folder(path: &str) -> Option<PathBuf> {
    std::path::absolute(path).ok()
}

fn start(arguments: Arguments) -> Result<bool, LuauAppError> {
    let failed = Rc::new(Cell::new(false));
    let seen = failed.clone();
    let mut app = LuauApp::builder()
        .watch(!arguments.check && arguments.limit.is_none())
        .permissions(arguments.permissions)
        .on_problem(move |problem: &Problem| {
            seen.set(seen.get() || problem.severity == Severity::Error);
            print_problem(problem);
        });
    if let Some(identifier) = &arguments.identifier {
        app = app.identifier(identifier);
    }
    let app = app.open(arguments.file)?;
    match (arguments.check, arguments.limit) {
        (true, limit) => check(app, limit.unwrap_or_default(), &failed),
        (false, Some(limit)) => app.run_for(limit)?,
        (false, None) => {
            app.run()?;
            return Ok(true);
        }
    }
    Ok(!failed.get())
}

fn check(app: LuauApp, limit: Duration, failed: &Cell<bool>) {
    let started = Instant::now();
    let mut app = app.headless();
    app.update();
    while !failed.get() && started.elapsed() < limit {
        std::thread::sleep(CHECK_PAUSE);
        app.update();
    }
}

fn main() -> ExitCode {
    let Some(arguments) = Arguments::parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match start(arguments) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
