use crate::DesktopEvent;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub fn url_scheme(url: &str) -> Option<String> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    (valid && !rest.is_empty()).then(|| scheme.to_ascii_lowercase())
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    let text = String::from_utf8(bytes).ok()?;
    let drive = text
        .strip_prefix('/')
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'));
    Some(PathBuf::from(drive.unwrap_or(&text)))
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
    path_from_bytes(bytes)
}

pub fn open_events(
    items: impl IntoIterator<Item = OsString>,
    current: Option<&Path>,
) -> Vec<DesktopEvent> {
    let mut files = Vec::new();
    let mut links = Vec::new();
    for item in items {
        if let Some(text) = item.to_str() {
            if let Some(path) = file_uri_path(text) {
                files.push(path);
                continue;
            }
            if url_scheme(text).is_some_and(|scheme| scheme.len() > 1) {
                links.push(text.to_owned());
                continue;
            }
        }
        let path = PathBuf::from(item);
        files.push(match current {
            Some(current) if path.is_relative() => current.join(path),
            _ => path,
        });
    }
    let mut events = Vec::new();
    if !files.is_empty() {
        events.push(DesktopEvent::OpenFiles(files));
    }
    if !links.is_empty() {
        events.push(DesktopEvent::OpenUrls(links));
    }
    events
}

pub fn launch_events(args: impl IntoIterator<Item = OsString>) -> Vec<DesktopEvent> {
    let mut items = Vec::new();
    let mut options = true;
    for arg in args {
        if options && arg == "--" {
            options = false;
        } else if options
            && arg
                .to_str()
                .is_some_and(|text| text.starts_with('-') && text.len() > 1)
        {
            continue;
        } else {
            items.push(arg);
        }
    }
    open_events(items, std::env::current_dir().ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = if cfg!(windows) { "C:/" } else { "/" };

    fn uri(path: &str) -> String {
        format!("file:///{}{path}", ROOT.trim_start_matches('/'))
    }

    #[test]
    fn a_url_needs_a_scheme() {
        assert_eq!(url_scheme("HTTPS://example.com").unwrap(), "https");
        assert_eq!(url_scheme("mailto:a@example.com").unwrap(), "mailto");
        assert_eq!(url_scheme("x-my.app+1:open").unwrap(), "x-my.app+1");
        for bad in [
            "",
            "example.com",
            "1http://x",
            "http:",
            "a b:c",
            "ht tp://x",
        ] {
            assert_eq!(url_scheme(bad), None, "{bad}");
        }
    }

    #[test]
    fn file_uris_decode_their_escapes() {
        assert_eq!(
            file_uri_path(&uri("tmp/a%20b/%C3%BC%25.txt")),
            Some(PathBuf::from(format!("{ROOT}tmp/a b/ü%.txt")))
        );
        assert_eq!(
            file_uri_path("file://localhost/etc/hosts").as_deref(),
            Some(Path::new("/etc/hosts"))
        );
        assert_eq!(file_uri_path("file://host/x"), None);
        assert_eq!(file_uri_path("https://x/y"), None);
        assert_eq!(file_uri_path(&uri("bad%2")), None);
    }

    #[test]
    fn arguments_become_files_and_urls() {
        let (plain, escaped) = (format!("{ROOT}tmp/a.txt"), uri("tmp/b%20c"));
        let args = [
            "--verbose",
            &plain,
            "https://example.com/x",
            &escaped,
            "--",
            "-dash",
        ];
        let events = launch_events(args.into_iter().map(OsString::from));
        let current = std::env::current_dir().unwrap();
        assert_eq!(
            events,
            vec![
                DesktopEvent::OpenFiles(vec![
                    PathBuf::from(plain),
                    PathBuf::from(format!("{ROOT}tmp/b c")),
                    current.join("-dash"),
                ]),
                DesktopEvent::OpenUrls(vec!["https://example.com/x".to_owned()]),
            ]
        );
        assert!(launch_events(Vec::<OsString>::new()).is_empty());
    }
}
