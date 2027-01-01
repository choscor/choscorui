use super::DesktopError;
use super::mimeapps::XdgDirs;
use super::urls;
use std::path::{Path, PathBuf};

const MADE_BY_US: &str = "X-ChoscorUI-Links=true";
const DEFAULTS: &str = "[Default Applications]";

fn quoted(program: &Path) -> String {
    let mut text = String::from("\"");
    for letter in program.to_string_lossy().chars() {
        match letter {
            '"' | '`' | '$' | '\\' => text.extend(['\\', '\\', letter]),
            '%' => text.push_str("%%"),
            letter => text.push(letter),
        }
    }
    text.push('"');
    text
}

fn entry(name: &str, program: &Path, mime: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={} %U\nNoDisplay=true\n\
         MimeType={mime};\n{MADE_BY_US}\n",
        quoted(program)
    )
}

fn with_default(text: &str, mime: &str, id: &str) -> String {
    let chosen = format!("{mime}={id}");
    let (mut lines, mut inside, mut written) = (Vec::new(), false, false);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = trimmed == DEFAULTS;
            lines.push(line);
            if inside && !written {
                lines.push(&chosen);
                written = true;
            }
        } else if !inside
            || trimmed
                .split_once('=')
                .is_none_or(|(key, _)| key.trim() != mime)
        {
            lines.push(line);
        }
    }
    if !written {
        lines.extend([DEFAULTS, &chosen]);
    }
    lines.join("\n") + "\n"
}

fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut part = target.clone().into_os_string();
    part.push(format!(".{}", std::process::id()));
    std::fs::write(&part, text)?;
    std::fs::rename(&part, &target)
}

fn mime(scheme: &str) -> Result<String, DesktopError> {
    let scheme = urls::scheme(&format!("{scheme}:x"))?;
    if scheme == "file" {
        return Err(DesktopError::InvalidUrl);
    }
    Ok(format!("x-scheme-handler/{scheme}"))
}

fn desktop_id(app: &str) -> Result<String, DesktopError> {
    if app.is_empty() || app.contains('/') {
        return Err(DesktopError::Unavailable);
    }
    Ok(format!("{app}.desktop"))
}

pub fn claim_links_in(
    dirs: &XdgDirs,
    app: &str,
    program: &Path,
    scheme: &str,
) -> Result<(), DesktopError> {
    let (mime, id) = (mime(scheme)?, desktop_id(app)?);
    let (Some(data), Some(config)) = (&dirs.data_home, &dirs.config_home) else {
        return Err(DesktopError::Unavailable);
    };
    let failed = |error: std::io::Error| DesktopError::Failed(error.to_string());
    let ours =
        |path: &PathBuf| std::fs::read_to_string(path).is_ok_and(|text| text.contains(MADE_BY_US));
    if dirs.desktop_file(&id).as_ref().is_none_or(ours) {
        let name = program.file_name().unwrap_or(program.as_os_str());
        let text = entry(&name.to_string_lossy(), program, &mime);
        replace(&data.join("applications").join(&id), &text).map_err(failed)?;
    }
    let list = config.join("mimeapps.list");
    let text = match std::fs::read_to_string(&list) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(error)),
    };
    replace(&list, &with_default(&text, &mime, &id)).map_err(failed)
}

pub fn claims_links_in(dirs: &XdgDirs, app: &str, scheme: &str) -> Result<bool, DesktopError> {
    let (mime, id) = (mime(scheme)?, desktop_id(app)?);
    let chosen = super::mimeapps::default_application(dirs, &mime);
    Ok(chosen.is_some() && chosen == dirs.desktop_file(&id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claimed_scheme_opens_this_app_and_keeps_the_other_choices() {
        let root = std::env::temp_dir().join(format!("choscorui-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = XdgDirs {
            config_home: Some(root.join("config")),
            data_home: Some(root.join("data")),
            ..XdgDirs::default()
        };
        let list = root.join("config/mimeapps.list");
        std::fs::create_dir_all(root.join("config")).unwrap();
        let earlier = "[Added Associations]\nimage/png=b.desktop\n\n[Default Applications]\n\
                       image/png=b.desktop\nx-scheme-handler/notes=b.desktop\n";
        std::fs::write(&list, earlier).unwrap();
        let app = "com.example.Notes";
        assert_eq!(claims_links_in(&dirs, app, "notes"), Ok(false));
        let program = Path::new("/opt/my $app/100%");
        claim_links_in(&dirs, app, program, "Notes").unwrap();
        claim_links_in(&dirs, app, program, "notes").unwrap();
        assert_eq!(claims_links_in(&dirs, app, "notes"), Ok(true));
        assert_eq!(claims_links_in(&dirs, app, "other"), Ok(false));
        assert_eq!(
            std::fs::read_to_string(&list).unwrap(),
            "[Added Associations]\nimage/png=b.desktop\n\n[Default Applications]\n\
             x-scheme-handler/notes=com.example.Notes.desktop\nimage/png=b.desktop\n"
        );
        let made = root.join("data/applications/com.example.Notes.desktop");
        let text = std::fs::read_to_string(&made).unwrap();
        assert!(text.contains(r#"Exec="/opt/my \\$app/100%%" %U"#), "{text}");
        let installed = "[Desktop Entry]\nName=Notes\nExec=notes %U\n";
        std::fs::write(&made, installed).unwrap();
        claim_links_in(&dirs, app, program, "memo").unwrap();
        assert_eq!(std::fs::read_to_string(&made).unwrap(), installed);
        assert_eq!(claims_links_in(&dirs, app, "memo"), Ok(true));
        for bad in ["", "two words", "1a", "file"] {
            assert!(claim_links_in(&dirs, app, program, bad).is_err(), "{bad:?}");
        }
        assert_eq!(
            claim_links_in(&dirs, "", program, "notes"),
            Err(DesktopError::Unavailable)
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
