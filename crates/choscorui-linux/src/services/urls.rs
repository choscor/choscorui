use super::DesktopError;
use super::mimeapps::{self, XdgDirs};
use super::portal;
use crate::dbus::{Connection, Value};
use crate::native::file_uri;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn scheme(url: &str) -> Result<String, DesktopError> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(DesktopError::InvalidUrl);
    }
    let (scheme, rest) = url.split_once(':').ok_or(DesktopError::InvalidUrl)?;
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !valid || rest.is_empty() {
        return Err(DesktopError::InvalidUrl);
    }
    Ok(scheme.to_ascii_lowercase())
}

pub fn file_uri_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut input = path.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let high = input.next()?;
            let low = input.next()?;
            let text = [high, low];
            let hex = std::str::from_utf8(&text).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

fn handler_type(dirs: &XdgDirs, url: &str, scheme: &str) -> Option<String> {
    if scheme != "file" {
        return Some(format!("x-scheme-handler/{scheme}"));
    }
    let path = file_uri_path(url)?;
    if path.is_dir() {
        return Some("inode/directory".to_owned());
    }
    let name = path.file_name()?.to_string_lossy().into_owned();
    mimeapps::mime_type_of(dirs, &name)
}

pub fn url_handler_in(dirs: &XdgDirs, url: &str) -> Result<Option<PathBuf>, DesktopError> {
    let scheme = scheme(url)?;
    Ok(
        handler_type(dirs, url, &scheme)
            .and_then(|mime| mimeapps::default_application(dirs, &mime)),
    )
}

pub fn url_handler(url: &str) -> Result<Option<PathBuf>, DesktopError> {
    url_handler_in(&XdgDirs::from_env(), url)
}

pub(crate) fn open_url(
    connection: Option<&Connection>,
    portal: bool,
    parent_window: &str,
    url: &str,
) -> Result<(), DesktopError> {
    let scheme = scheme(url)?;
    if let Some(connection) = connection.filter(|_| portal && scheme != "file") {
        let options = Value::vardict([("handle_token", Value::from(portal::token()))]);
        let opened = connection.call_method(
            portal::DESKTOP,
            portal::PATH,
            "org.freedesktop.portal.OpenURI",
            "OpenURI",
            &[Value::from(parent_window), Value::from(url), options],
        );
        if opened.is_ok() {
            return Ok(());
        }
    }
    if url_handler(url)?.is_none() {
        return Err(DesktopError::NoHandler);
    }
    spawn_xdg_open(url)
}

fn existing_file_uri(path: &Path) -> Result<String, DesktopError> {
    if !path.exists() {
        return Err(DesktopError::NoHandler);
    }
    std::path::absolute(path)
        .map(|path| file_uri(&path))
        .map_err(|_| DesktopError::InvalidUrl)
}

pub(crate) fn open_path(path: &Path) -> Result<(), DesktopError> {
    open_url(None, false, "", &existing_file_uri(path)?)
}

pub(crate) fn reveal_path(
    connection: Option<&Connection>,
    path: &Path,
) -> Result<(), DesktopError> {
    let uri = existing_file_uri(path)?;
    let shown = connection.is_some_and(|connection| {
        connection
            .call_method(
                "org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                "ShowItems",
                &[Value::strings([uri.as_str()]), Value::from("")],
            )
            .is_ok()
    });
    if shown {
        return Ok(());
    }
    let path = std::path::absolute(path).map_err(|_| DesktopError::InvalidUrl)?;
    open_path(path.parent().unwrap_or(&path))
}

fn spawn_xdg_open(url: &str) -> Result<(), DesktopError> {
    let mut child = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => DesktopError::NoHandler,
            _ => DesktopError::Failed(error.to_string()),
        })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_url_needs_a_scheme() {
        assert_eq!(scheme("HTTPS://example.com").unwrap(), "https");
        assert_eq!(scheme("mailto:a@example.com").unwrap(), "mailto");
        assert_eq!(scheme("x-my.app+1:open").unwrap(), "x-my.app+1");
        for bad in [
            "",
            "example.com",
            "1http://x",
            "http:",
            "a b:c",
            "ht tp://x",
        ] {
            assert_eq!(scheme(bad), Err(DesktopError::InvalidUrl), "{bad}");
        }
    }

    #[test]
    fn file_uris_decode_their_escapes() {
        assert_eq!(
            file_uri_path("file:///tmp/a%20b/%C3%BC%25.txt").as_deref(),
            Some(Path::new("/tmp/a b/ü%.txt"))
        );
        assert_eq!(
            file_uri_path("file://localhost/etc/hosts").as_deref(),
            Some(Path::new("/etc/hosts"))
        );
        assert_eq!(file_uri_path("file://host/x"), None);
        assert_eq!(file_uri_path("https://x/y"), None);
        assert_eq!(file_uri_path("file:///bad%2"), None);
    }

    #[test]
    fn the_handler_of_a_url_comes_from_the_scheme_type() {
        let root = std::env::temp_dir().join(format!("choscorui-urls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let applications = root.join("data/applications");
        std::fs::create_dir_all(&applications).unwrap();
        std::fs::write(
            applications.join("mail.desktop"),
            "[Desktop Entry]\nName=Mail\n",
        )
        .unwrap();
        std::fs::write(
            applications.join("mimeapps.list"),
            "[Default Applications]\nx-scheme-handler/mailto=mail.desktop\n",
        )
        .unwrap();
        let dirs = XdgDirs {
            data_dirs: vec![root.join("data")],
            ..XdgDirs::default()
        };
        assert_eq!(
            url_handler_in(&dirs, "mailto:a@example.com").unwrap(),
            Some(applications.join("mail.desktop"))
        );
        assert_eq!(url_handler_in(&dirs, "gopher://x").unwrap(), None);
        assert_eq!(
            url_handler_in(&dirs, "not a url"),
            Err(DesktopError::InvalidUrl)
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
