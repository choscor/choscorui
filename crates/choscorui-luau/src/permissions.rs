use crate::fault::{Fault, Kind};
use crate::libraries::normalize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Permissions {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
    programs: Vec<String>,
    variables: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Access {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Links {
    Follow,
    Keep,
}

impl Permissions {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn allow_read(mut self, folder: impl Into<PathBuf>) -> Self {
        self.read.push(folder.into());
        self
    }

    pub fn allow_write(mut self, folder: impl Into<PathBuf>) -> Self {
        self.write.push(folder.into());
        self
    }

    pub fn allow_program(mut self, program: impl Into<String>) -> Self {
        self.programs.push(program.into());
        self
    }

    pub fn allow_variable(mut self, name: impl Into<String>) -> Self {
        self.variables.push(name.into());
        self
    }

    pub(crate) fn path(&self, path: &str, access: Access, links: Links) -> Result<PathBuf, Fault> {
        let wanted = Path::new(path);
        if !wanted.is_absolute() {
            return Err(Fault::new(
                Kind::Invalid,
                format!("{path:?} must be an absolute path"),
            ));
        }
        let wanted = normalize(wanted);
        let resolved = match (links, wanted.parent(), wanted.file_name()) {
            (Links::Keep, Some(parent), Some(name)) => resolve(parent).map(|at| at.join(name)),
            _ => resolve(&wanted),
        }
        .map_err(|error| Fault::io(&error, path))?;
        let roots = match access {
            Access::Read => &self.read,
            Access::Write => &self.write,
        };
        let allowed = roots
            .iter()
            .filter_map(|root| resolve(&normalize(root)).ok())
            .any(|root| resolved.starts_with(root));
        if allowed {
            return Ok(resolved);
        }
        let access = match access {
            Access::Read => "read",
            Access::Write => "change",
        };
        Err(denied(format!(
            "the app is not allowed to {access} {path:?}"
        )))
    }

    pub(crate) fn program(&self, program: &str) -> Result<(), Fault> {
        if self.programs.iter().any(|allowed| allowed == program) {
            return Ok(());
        }
        Err(denied(format!("the app is not allowed to run {program:?}")))
    }

    pub(crate) fn variable(&self, name: &str) -> Result<(), Fault> {
        if self.variables.iter().any(|allowed| allowed == name) {
            return Ok(());
        }
        Err(denied(format!(
            "the app is not allowed to read the variable {name:?}"
        )))
    }
}

fn denied(message: String) -> Fault {
    Fault::new(Kind::Permission, message)
}

fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut at = path;
    loop {
        match fs::symlink_metadata(at) {
            Ok(_) => {
                let found = at.canonicalize()?;
                return Ok(missing
                    .iter()
                    .rev()
                    .fold(found, |path, name| path.join(name)));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let (Some(parent), Some(name)) = (at.parent(), at.file_name()) else {
                    return Err(error);
                };
                missing.push(name);
                at = parent;
            }
            Err(error) => return Err(error),
        }
    }
}
