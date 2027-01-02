use crate::app::{Mode, Settings};
use crate::project::{Project, ProjectError};
use choscorui_luau::{Feature, Permissions};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USAGE: &str = "usage:
  choscorui run [options] [main.luau]  run an app, and show each change that you save
  choscorui build [folder]             make an app for this system in the folder build
  choscorui --version                  print the version

Both commands read the choscorui.toml file beside the main file.

options of run:
  --check                      run the app without a window, and print the problems
  --quit-after <milliseconds>  stop the app, or the check, after a time
  --id <identifier>            name the app, which gives it a data folder and a log file
  --allow-host <host>          let the app connect to a host
  --allow-read <folder>        let the app read the files in a folder
  --allow-write <folder>       let the app change the files in a folder
  --allow-program <program>    let the app run a program
  --allow-variable <name>      let the app read an environment variable
  --allow <feature>            let the app use shortcuts, startup, updates, or links";

type Grant = Box<dyn Fn(Permissions) -> Permissions>;

pub enum Command {
    Run(Run),
    Build(PathBuf),
    Version,
    Help,
}

pub struct Run {
    file: Option<PathBuf>,
    identifier: Option<String>,
    grants: Vec<Grant>,
    pub mode: Mode,
}

impl Command {
    pub fn parse(mut given: impl Iterator<Item = String>) -> Option<Self> {
        match given.next()?.as_str() {
            "run" => Run::parse(given).map(Self::Run),
            "build" => {
                let folder = given.next().unwrap_or_else(|| ".".to_owned());
                let valid = !folder.starts_with('-') && given.next().is_none();
                valid.then(|| Self::Build(folder.into()))
            }
            "--version" => Some(Self::Version),
            "--help" => Some(Self::Help),
            _ => None,
        }
    }
}

impl Run {
    fn parse(mut given: impl Iterator<Item = String>) -> Option<Self> {
        let (mut check, mut limit) = (false, None);
        let (mut file, mut identifier) = (None, None);
        let mut grants: Vec<Grant> = Vec::new();
        while let Some(argument) = given.next() {
            match argument.as_str() {
                "--check" => check = true,
                "--quit-after" => {
                    limit = Some(Duration::from_millis(given.next()?.parse().ok()?));
                }
                "--id" => identifier = Some(given.next()?),
                option if option.starts_with("--") => grants.push(grant(option, given.next()?)?),
                name if file.is_none() => file = Some(name.into()),
                _ => return None,
            }
        }
        let mode = match (check, limit) {
            (true, limit) => Mode::Check(limit.unwrap_or_default()),
            (false, Some(limit)) => Mode::Limited(limit),
            (false, None) => Mode::Live,
        };
        Some(Self {
            file,
            identifier,
            grants,
            mode,
        })
    }

    pub fn settings(&self) -> Result<Settings, ProjectError> {
        let folder = self.file.as_deref().and_then(Path::parent);
        let folder = folder.unwrap_or(Path::new(""));
        let project = match self.file {
            Some(_) => Project::find(folder)?,
            None => Some(Project::read(folder)?),
        };
        let mut settings =
            project.map_or_else(Settings::default, |project| Settings::of(&project, folder));
        if let Some(file) = &self.file {
            settings.file.clone_from(file);
        }
        if self.identifier.is_some() {
            settings.identifier.clone_from(&self.identifier);
        }
        settings.permissions = self
            .grants
            .iter()
            .fold(settings.permissions, |given, grant| grant(given));
        Ok(settings)
    }
}

fn grant(option: &str, value: String) -> Option<Grant> {
    Some(match option {
        "--allow-host" => Box::new(move |given| given.allow_host(&value)),
        "--allow-read" => {
            let folder = std::path::absolute(value).ok()?;
            Box::new(move |given| given.allow_read(&folder))
        }
        "--allow-write" => {
            let folder = std::path::absolute(value).ok()?;
            Box::new(move |given| given.allow_write(&folder))
        }
        "--allow-program" => Box::new(move |given| given.allow_program(&value)),
        "--allow-variable" => Box::new(move |given| given.allow_variable(&value)),
        "--allow" => {
            let feature = match value.as_str() {
                "shortcuts" => Feature::Shortcuts,
                "startup" => Feature::Startup,
                "updates" => Feature::Updates,
                "links" => Feature::Links,
                _ => return None,
            };
            Box::new(move |given| given.allow(feature))
        }
        _ => return None,
    })
}
