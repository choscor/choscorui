use crate::fault::{Fault, Kind};
use crate::libraries::normalize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use url::Url;

#[derive(Clone, Debug, Default)]
pub struct Permissions {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
    hosts: Vec<String>,
    programs: Vec<String>,
    variables: Vec<String>,
    features: Vec<Feature>,
    chosen: Arc<RwLock<Vec<PathBuf>>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Feature {
    Shortcuts,
    Startup,
    Updates,
    Links,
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

    pub fn allow_host(mut self, host: impl Into<String>) -> Self {
        self.hosts.push(host.into().to_ascii_lowercase());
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

    pub fn allow(mut self, feature: Feature) -> Self {
        self.features.push(feature);
        self
    }

    pub(crate) fn separate(self) -> Self {
        Self {
            chosen: Arc::default(),
            ..self
        }
    }

    pub fn readable(&self, path: &str) -> Result<PathBuf, Fault> {
        self.path(path, Access::Read, Links::Follow)
    }

    pub fn removable(&self, path: &str) -> Result<PathBuf, Fault> {
        self.path(path, Access::Write, Links::Keep)
    }

    pub fn reachable(&self, url: &str) -> Result<(), Fault> {
        let url = Url::parse(url)
            .map_err(|error| Fault::new(Kind::Invalid, format!("{url:?}: {error}")))?;
        self.url(&url)
    }

    pub fn allow_chosen(&self, path: impl Into<PathBuf>) {
        let path = path.into();
        let mut chosen = self.chosen.write().unwrap_or_else(PoisonError::into_inner);
        if !chosen.contains(&path) {
            chosen.push(path);
        }
    }

    pub fn feature(&self, feature: Feature) -> Result<(), Fault> {
        if self.features.contains(&feature) {
            return Ok(());
        }
        let action = match feature {
            Feature::Shortcuts => "register global shortcuts",
            Feature::Startup => "change what starts at login",
            Feature::Updates => "install updates",
            Feature::Links => "choose itself for a kind of link",
        };
        Err(denied(format!("the app is not allowed to {action}")))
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
        let chosen = self.chosen.read().unwrap_or_else(PoisonError::into_inner);
        let allowed = roots
            .iter()
            .chain(chosen.iter())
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

    pub(crate) fn url(&self, url: &Url) -> Result<(), Fault> {
        let host = url.host_str().unwrap_or_default();
        self.host(host, url.port_or_known_default())
    }

    pub(crate) fn host(&self, host: &str, port: Option<u16>) -> Result<(), Fault> {
        let name = host.trim_end_matches('.').to_ascii_lowercase();
        if self.hosts.iter().any(|rule| admits(rule, &name, port)) {
            return Ok(());
        }
        let port = port.map_or_else(String::new, |port| format!(":{port}"));
        Err(denied(format!(
            "the app is not allowed to connect to {name}{port}"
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

fn admits(rule: &str, name: &str, port: Option<u16>) -> bool {
    let (wanted, only) = match rule.rsplit_once(':') {
        Some((wanted, only)) if !wanted.contains(':') || wanted.ends_with(']') => {
            (wanted, Some(only))
        }
        _ => (rule, None),
    };
    let port_matches = only.is_none_or(|only| only.parse().ok() == port && port.is_some());
    let name_matches = match wanted.strip_prefix('*') {
        Some("") => true,
        Some(suffix) => suffix.starts_with('.') && name.ends_with(suffix),
        None => wanted == name,
    };
    name_matches && port_matches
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
