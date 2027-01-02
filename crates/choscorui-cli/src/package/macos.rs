use super::files::{copy, write as write_file};
use super::{BuildError, Parts};
use crate::project::Project;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

const OLDEST_SYSTEM: &str = "15.0";
const ICON: &str = "icon.icns";

pub fn write(parts: &Parts<'_>, app: &Path) -> Result<(), BuildError> {
    let (project, contents) = (parts.project, app.join("Contents"));
    copy(&parts.runtime, &contents.join("MacOS").join(&project.name))?;
    if let Some(icon) = &parts.icon {
        write_file(&contents.join("Resources").join(ICON), &icon.icns())?;
    }
    let information = information(project, parts.icon.is_some());
    write_file(&contents.join("Info.plist"), information.as_bytes())?;
    sign(app, &project.id)
}

fn sign(app: &Path, id: &str) -> Result<(), BuildError> {
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-", "--identifier", id])
        .arg(app)
        .output()
        .map_err(|error| BuildError::Signature(error.to_string()))?;
    if signed.status.success() {
        return Ok(());
    }
    let problem = String::from_utf8_lossy(&signed.stderr).trim().to_owned();
    Err(BuildError::Signature(problem))
}

fn information(project: &Project, has_icon: bool) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n",
    );
    let icon = has_icon.then_some(("CFBundleIconFile", ICON));
    let values = [
        ("CFBundleDisplayName", project.name.as_str()),
        ("CFBundleExecutable", &project.name),
        ("CFBundleIdentifier", &project.id),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", &project.name),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", &project.version),
        ("CFBundleVersion", &project.version),
        ("LSMinimumSystemVersion", OLDEST_SYSTEM),
        ("NSPrincipalClass", "NSApplication"),
    ];
    for (key, value) in values.into_iter().chain(icon) {
        let _ = writeln!(text, "<key>{key}</key><string>{}</string>", escaped(value));
    }
    text.push_str("<key>NSHighResolutionCapable</key><true/>\n");
    if !project.links.is_empty() {
        let schemes: String = project
            .links
            .iter()
            .map(|link| format!("<string>{link}</string>"))
            .collect();
        let _ = writeln!(
            text,
            "<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>{}</string><key>CFBundleURLSchemes</key><array>{schemes}</array></dict></array>",
            project.id
        );
    }
    text.push_str("</dict>\n</plist>\n");
    text
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
