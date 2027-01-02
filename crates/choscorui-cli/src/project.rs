use choscorui_luau::{Feature, Permissions};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "choscorui.toml";

const RESERVED: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
const WEB: [&str; 4] = ["file", "http", "https", "mailto"];

#[derive(Debug)]
pub enum ProjectError {
    Missing(PathBuf),
    Unreadable(PathBuf, std::io::Error),
    Syntax(PathBuf, String),
    Name(String),
    Identifier(String),
    Version(String),
    Scheme(String),
    Folder(PathBuf),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(file) => write!(f, "{} does not exist", file.display()),
            Self::Unreadable(file, error) => write!(f, "{}: {error}", file.display()),
            Self::Syntax(file, problem) => write!(f, "{}: {problem}", file.display()),
            Self::Name(name) => write!(f, "the name {name:?} cannot be the name of a file"),
            Self::Identifier(id) => write!(
                f,
                "the id {id:?} must have two or more parts, such as com.example.notes"
            ),
            Self::Version(version) => {
                write!(
                    f,
                    "the version {version:?} must have three numbers, such as 1.0.0"
                )
            }
            Self::Scheme(scheme) => write!(f, "an app cannot claim the links {scheme:?}"),
            Self::Folder(folder) => {
                write!(f, "the folder {} must start with / or ~/", folder.display())
            }
        }
    }
}

impl std::error::Error for ProjectError {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub name: String,
    pub id: String,
    pub version: String,
    #[serde(default = "main_file")]
    pub main: PathBuf,
    pub icon: Option<PathBuf>,
    #[serde(default)]
    pub exclude: Vec<PathBuf>,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    permissions: Access,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Access {
    hosts: Vec<String>,
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
    programs: Vec<String>,
    variables: Vec<String>,
    shortcuts: bool,
    startup: bool,
    updates: bool,
}

fn main_file() -> PathBuf {
    "main.luau".into()
}

impl Project {
    pub fn read(folder: &Path) -> Result<Self, ProjectError> {
        Self::find(folder)?.ok_or_else(|| ProjectError::Missing(folder.join(SETTINGS)))
    }

    pub fn find(folder: &Path) -> Result<Option<Self>, ProjectError> {
        let file = folder.join(SETTINGS);
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                let project: Self = toml::from_str(&text)
                    .map_err(|error| ProjectError::Syntax(file, error.to_string()))?;
                project.checked().map(Some)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(ProjectError::Unreadable(file, error)),
        }
    }

    fn checked(self) -> Result<Self, ProjectError> {
        if !is_file_name(&self.name) {
            return Err(ProjectError::Name(self.name));
        }
        if !is_identifier(&self.id) {
            return Err(ProjectError::Identifier(self.id));
        }
        if numbers(&self.version).is_none() {
            return Err(ProjectError::Version(self.version));
        }
        if let Some(scheme) = self.links.iter().find(|scheme| !is_scheme(scheme)) {
            return Err(ProjectError::Scheme(scheme.clone()));
        }
        let folders = self.permissions.read.iter().chain(&self.permissions.write);
        for folder in folders {
            if absolute(folder).is_none() {
                return Err(ProjectError::Folder(folder.clone()));
            }
        }
        Ok(self)
    }

    pub fn permissions(&self) -> Permissions {
        let access = &self.permissions;
        let mut given = Permissions::none();
        for host in &access.hosts {
            given = given.allow_host(host);
        }
        for folder in access.read.iter().filter_map(|folder| absolute(folder)) {
            given = given.allow_read(folder);
        }
        for folder in access.write.iter().filter_map(|folder| absolute(folder)) {
            given = given.allow_write(folder);
        }
        for program in &access.programs {
            given = given.allow_program(program);
        }
        for variable in &access.variables {
            given = given.allow_variable(variable);
        }
        let features = [
            (access.shortcuts, Feature::Shortcuts),
            (access.startup, Feature::Startup),
            (access.updates, Feature::Updates),
            (!self.links.is_empty(), Feature::Links),
        ];
        features
            .into_iter()
            .filter(|(allowed, _)| *allowed)
            .fold(given, |given, (_, feature)| given.allow(feature))
    }

    pub fn version_numbers(&self) -> [u16; 3] {
        numbers(&self.version).unwrap_or_default()
    }
}

fn absolute(folder: &Path) -> Option<PathBuf> {
    match folder.strip_prefix("~") {
        Ok(rest) => std::env::home_dir().map(|home| home.join(rest)),
        Err(_) => Some(folder.to_owned()).filter(|folder| folder.is_absolute()),
    }
}

fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', ' ', '-'])
        && !name.ends_with(['.', ' '])
        && !name.contains(|letter: char| letter.is_control() || RESERVED.contains(&letter))
}

fn is_identifier(id: &str) -> bool {
    id.split('.').count() >= 2
        && id.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn is_scheme(scheme: &str) -> bool {
    scheme.starts_with(|letter: char| letter.is_ascii_lowercase())
        && scheme.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"+-.".contains(&byte)
        })
        && !WEB.contains(&scheme)
}

fn numbers(version: &str) -> Option<[u16; 3]> {
    let parts: Option<Vec<u16>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::{Project, ProjectError};

    const PLAIN: &str = "name = \"Notes\"\nid = \"com.example.notes\"\nversion = \"1.2.3\"\n";

    fn project(text: &str) -> Result<Project, ProjectError> {
        toml::from_str::<Project>(text)
            .map_err(|error| ProjectError::Syntax("settings".into(), error.to_string()))?
            .checked()
    }

    #[test]
    fn three_settings_are_sufficient() {
        let project = project(PLAIN).unwrap();
        assert_eq!(project.main.to_str(), Some("main.luau"));
        assert_eq!(project.version_numbers(), [1, 2, 3]);
        let access = project.permissions();
        assert!(access.reachable("https://example.com").is_err());
    }

    #[test]
    fn permissions_reach_the_app() {
        let text =
            format!("{PLAIN}links = [\"notes\"]\n[permissions]\nhosts = [\"example.com\"]\n");
        let access = project(&text).unwrap().permissions();
        assert!(access.reachable("https://example.com").is_ok());
        assert!(access.reachable("https://example.org").is_err());
        assert!(access.feature(choscorui_luau::Feature::Links).is_ok());
        assert!(access.feature(choscorui_luau::Feature::Updates).is_err());
    }

    #[test]
    fn a_wrong_setting_is_refused() {
        for (from, to) in [
            ("Notes", "../Notes"),
            ("Notes", ""),
            ("com.example.notes", "notes"),
            ("com.example.notes", "com.example.<key>"),
            ("1.2.3", "1.2"),
            ("1.2.3", "1.2.3-beta"),
            ("name", "nmae"),
        ] {
            assert!(project(&PLAIN.replacen(from, to, 1)).is_err(), "{to}");
        }
        for line in [
            "links = [\"https\"]",
            "[permissions]\nread = [\"notes\"]",
            "[permissions]\nhost = [\"example.com\"]",
        ] {
            assert!(project(&format!("{PLAIN}{line}\n")).is_err(), "{line}");
        }
    }
}
