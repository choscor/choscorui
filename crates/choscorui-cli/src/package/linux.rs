use super::files::{copy, write as write_file};
use super::{BuildError, Parts};
use std::path::Path;

pub fn write(parts: &Parts<'_>, app: &Path) -> Result<(), BuildError> {
    let project = parts.project;
    copy(&parts.runtime, &app.join(&project.name))?;
    write_file(
        &app.join(format!("{}.desktop", project.id)),
        entry(&project.name, &project.id, &project.links).as_bytes(),
    )?;
    match parts.icon.as_ref().and_then(|icon| icon.png(512)) {
        Some(png) => write_file(&app.join(format!("{}.png", project.id)), png),
        None => Ok(()),
    }
}

fn entry(name: &str, id: &str, links: &[String]) -> String {
    let quoted: String = name
        .chars()
        .flat_map(|letter| {
            let escape = match letter {
                '`' | '$' => "\\\\",
                '%' => "%",
                _ => "",
            };
            escape.chars().chain([letter])
        })
        .collect();
    let mut entry = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{quoted}\" %U\nIcon={id}\nStartupWMClass={id}\n"
    );
    if !links.is_empty() {
        entry.push_str("MimeType=");
        for link in links {
            entry.push_str(&format!("x-scheme-handler/{link};"));
        }
        entry.push('\n');
    }
    entry
}

#[cfg(test)]
mod tests {
    use super::entry;

    #[test]
    fn a_desktop_entry_quotes_the_program_and_claims_the_links() {
        let text = entry("Cost $ 5%", "com.example.cost", &["cost".to_owned()]);
        assert!(text.contains("\nName=Cost $ 5%\n"), "{text}");
        assert!(text.contains("\nExec=\"Cost \\\\$ 5%%\" %U\n"), "{text}");
        assert!(
            text.ends_with("\nMimeType=x-scheme-handler/cost;\n"),
            "{text}"
        );
    }
}
