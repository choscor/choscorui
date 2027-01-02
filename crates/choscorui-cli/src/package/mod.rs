mod files;
mod icon;
mod linux;
mod macos;
mod windows;

use crate::app::{self, Mode, Settings, StartError};
use crate::project::{Project, ProjectError, SETTINGS};
use icon::Icon;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const OUTPUT: &str = "build";

#[derive(Debug)]
pub enum BuildError {
    Project(ProjectError),
    Start(StartError),
    Problems,
    File(PathBuf, io::Error),
    Icon(PathBuf, String),
    Link(PathBuf),
    Outside(PathBuf),
    Taken(PathBuf),
    Program(String),
    Signature(String),
    System,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(error) => error.fmt(f),
            Self::Start(error) => error.fmt(f),
            Self::Problems => f.write_str("correct these problems, then build the app again"),
            Self::File(path, error) => write!(f, "{}: {error}", path.display()),
            Self::Icon(path, problem) => write!(f, "the icon {}: {problem}", path.display()),
            Self::Link(path) => write!(
                f,
                "{} is a link; replace it with a file, or add it to exclude",
                path.display()
            ),
            Self::Outside(path) => {
                write!(f, "{} is not one of the files in the app", path.display())
            }
            Self::Taken(path) => write!(
                f,
                "{} is not an app that this command made; move it, then build again",
                path.display()
            ),
            Self::Program(problem) => write!(f, "cannot write the program: {problem}"),
            Self::Signature(problem) => write!(f, "cannot sign the app: {problem}"),
            Self::System => f.write_str("this system cannot build apps"),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<ProjectError> for BuildError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error)
    }
}

pub fn at(path: &Path) -> impl FnOnce(io::Error) -> BuildError + use<> {
    let path = path.to_owned();
    move |error| BuildError::File(path, error)
}

pub struct Parts<'a> {
    pub project: &'a Project,
    pub icon: Option<Icon>,
    pub runtime: PathBuf,
}

struct Layout {
    name: String,
    files: PathBuf,
    write: fn(&Parts<'_>, &Path) -> Result<(), BuildError>,
}

fn layout(project: &Project) -> Option<Layout> {
    let name = &project.name;
    Some(match std::env::consts::OS {
        "macos" => Layout {
            name: format!("{name}.app"),
            files: Path::new("Contents/Resources").join(app::PACKED),
            write: macos::write,
        },
        "linux" => Layout {
            name: name.clone(),
            files: app::PACKED.into(),
            write: linux::write,
        },
        "windows" => Layout {
            name: name.clone(),
            files: app::PACKED.into(),
            write: windows::write,
        },
        _ => return None,
    })
}

fn without_problems(project: &Project, folder: &Path) -> Result<(), BuildError> {
    let settings = Settings::of(project, folder);
    match app::run(&settings, Mode::Check(Duration::ZERO)) {
        Ok(true) => Ok(()),
        Ok(false) => Err(BuildError::Problems),
        Err(error) => Err(BuildError::Start(error)),
    }
}

pub fn build(folder: &Path) -> Result<PathBuf, BuildError> {
    let project = Project::read(folder)?;
    let layout = layout(&project).ok_or(BuildError::System)?;
    let files = files::of(folder, &project)?;
    without_problems(&project, folder)?;
    let icon = project
        .icon
        .as_ref()
        .map(|icon| Icon::read(&folder.join(icon)));
    let parts = Parts {
        icon: icon.transpose()?,
        runtime: std::env::current_exe().map_err(at(Path::new("choscorui")))?,
        project: &project,
    };
    let output = folder.join(OUTPUT);
    let (target, draft) = (output.join(&layout.name), output.join(".draft"));
    if target.exists() && !target.join(&layout.files).join(SETTINGS).is_file() {
        return Err(BuildError::Taken(target));
    }
    remove(&draft)?;
    let packed = draft.join(&layout.files);
    for file in &files {
        files::copy(&folder.join(file), &packed.join(file))?;
    }
    (layout.write)(&parts, &draft)?;
    remove(&target)?;
    fs::rename(&draft, &target).map_err(at(&target))?;
    Ok(target)
}

fn remove(folder: &Path) -> Result<(), BuildError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(BuildError::File(folder.to_owned(), error))
        }
        _ => Ok(()),
    }
}
