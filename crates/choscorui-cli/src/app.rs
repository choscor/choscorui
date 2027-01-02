use crate::project::{Project, ProjectError, SETTINGS};
use choscorui_luau::Permissions;
use choscorui_luau_ui::{LuauApp, LuauAppBuilder, LuauAppError, Problem, Severity, print_problem};
use std::cell::Cell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const CHECK_PAUSE: Duration = Duration::from_millis(5);
pub const PACKED: &str = "app-files";

#[derive(Debug)]
pub enum StartError {
    Project(ProjectError),
    App(LuauAppError),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(error) => error.fmt(f),
            Self::App(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for StartError {}

impl From<ProjectError> for StartError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error)
    }
}

impl From<LuauAppError> for StartError {
    fn from(error: LuauAppError) -> Self {
        Self::App(error)
    }
}

#[derive(Default)]
pub struct Settings {
    pub file: PathBuf,
    pub identifier: Option<String>,
    pub version: Option<String>,
    pub permissions: Permissions,
}

impl Settings {
    pub fn of(project: &Project, folder: &Path) -> Self {
        Self {
            file: folder.join(&project.main),
            identifier: Some(project.id.clone()),
            version: Some(project.version.clone()),
            permissions: project.permissions(),
        }
    }

    fn builder(&self) -> LuauAppBuilder {
        let mut app = LuauApp::builder().permissions(self.permissions.clone());
        if let Some(identifier) = &self.identifier {
            app = app.identifier(identifier);
        }
        if let Some(version) = &self.version {
            app = app.version(version);
        }
        app
    }
}

#[derive(Clone, Copy)]
pub enum Mode {
    Live,
    Limited(Duration),
    Check(Duration),
}

pub fn run(settings: &Settings, mode: Mode) -> Result<bool, StartError> {
    let failed = Rc::new(Cell::new(false));
    let seen = failed.clone();
    let app = settings
        .builder()
        .watch(matches!(mode, Mode::Live))
        .on_problem(move |problem: &Problem| {
            seen.set(seen.get() || problem.severity == Severity::Error);
            print_problem(problem);
        })
        .open(&settings.file)?;
    match mode {
        Mode::Live => {
            app.run()?;
            return Ok(true);
        }
        Mode::Limited(limit) => app.run_for(limit)?,
        Mode::Check(limit) => check(app, limit, &failed),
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

pub fn packed_folder(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    let folder = if beside.ends_with("Contents/MacOS") {
        beside.parent()?.join("Resources").join(PACKED)
    } else {
        beside.join(PACKED)
    };
    folder.join(SETTINGS).is_file().then_some(folder)
}

pub fn run_packed(folder: &Path) -> Result<(), StartError> {
    let project = Project::read(folder)?;
    let settings = Settings::of(&project, folder);
    let app = settings.builder().log_problems().open(&settings.file)?;
    app.run()?;
    Ok(())
}
