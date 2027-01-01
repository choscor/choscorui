use crate::ffi::shell::{self, Kind, OpenFailure};
use crate::ffi::system::set_user_text;
use choscorui_core::{Service, ServiceError, file_uri_path, url_scheme};
use std::ffi::OsStr;
use std::path::Path;

const SYSTEM_SCHEMES: [&str; 3] = ["file", "http", "https"];

impl From<OpenFailure> for ServiceError {
    fn from(failure: OpenFailure) -> Self {
        match failure {
            OpenFailure::NoHandler => Self::NoHandler,
            OpenFailure::Failed => Self::Failed(Service::OpenUrls),
        }
    }
}

fn valid_scheme(scheme: &str) -> Result<String, ServiceError> {
    url_scheme(&format!("{scheme}:x")).ok_or(ServiceError::InvalidUrl)
}

fn path_handler(path: &Path) -> Option<String> {
    if path.is_dir() {
        return shell::handler_name(Kind::Folder);
    }
    shell::handler_name(Kind::Extension(path.extension()?.to_str()?))
}

pub(super) fn handler(url: &str) -> Result<Option<String>, ServiceError> {
    let scheme = url_scheme(url).ok_or(ServiceError::InvalidUrl)?;
    Ok(match file_uri_path(url) {
        Some(path) => path_handler(&path),
        None => shell::handler_name(Kind::Scheme(&scheme)),
    })
}

pub(super) fn open_url(url: &str) -> Result<(), ServiceError> {
    if let Some(path) = file_uri_path(url) {
        return open_path(&path);
    }
    if handler(url)?.is_none() {
        return Err(ServiceError::NoHandler);
    }
    Ok(shell::open(OsStr::new(url))?)
}

pub(super) fn open_path(path: &Path) -> Result<(), ServiceError> {
    let path = existing(path)?;
    Ok(shell::open(path.as_os_str())?)
}

pub(super) fn reveal_path(path: &Path) -> Result<(), ServiceError> {
    if shell::reveal(&existing(path)?) {
        Ok(())
    } else {
        Err(ServiceError::Failed(Service::OpenUrls))
    }
}

fn existing(path: &Path) -> Result<std::path::PathBuf, ServiceError> {
    if !path.exists() {
        return Err(ServiceError::NoHandler);
    }
    std::path::absolute(path).map_err(|_| ServiceError::InvalidUrl)
}

pub(super) fn claim(scheme: &str) -> Result<(), ServiceError> {
    let scheme = valid_scheme(scheme)?;
    if SYSTEM_SCHEMES.contains(&scheme.as_str()) {
        return Err(ServiceError::Unsupported(Service::OpenUrls));
    }
    let failed = ServiceError::Failed(Service::OpenUrls);
    let program = std::env::current_exe().map_err(|_| failed.clone())?;
    let program = program.to_str().ok_or_else(|| failed.clone())?;
    let class = format!("Software\\Classes\\{scheme}");
    let written = set_user_text(&class, "", &format!("URL:{scheme}"))
        && set_user_text(&class, "URL Protocol", "")
        && set_user_text(
            &format!("{class}\\shell\\open\\command"),
            "",
            &format!("\"{program}\" \"%1\""),
        );
    if !written {
        return Err(failed);
    }
    shell::handlers_changed();
    Ok(())
}

pub(super) fn claims(scheme: &str) -> Result<bool, ServiceError> {
    let scheme = valid_scheme(scheme)?;
    let program = std::env::current_exe().map_err(|_| ServiceError::Failed(Service::OpenUrls))?;
    let handler = shell::handler_program(Kind::Scheme(&scheme));
    Ok(handler.is_some_and(|handler| handler.as_os_str().eq_ignore_ascii_case(&program)))
}
