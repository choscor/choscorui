use super::mimeapps::{self, XdgDirs};
use crate::native::file_uri;
use choscorui_core::file_uri_path;
use std::fs;
use std::io::{Error, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0"
      xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks"
      xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info"
>
</xbel>
"#;
const OPEN: &str = "<bookmark ";
const CLOSE: &str = "</bookmark>";
const END: &str = "</xbel>";
const LIMIT: usize = 50;

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            letter => escaped.push(letter),
        }
    }
    escaped
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let length = tag[start..].find('"')?;
    Some(&tag[start..start + length])
}

fn utc(time: Duration) -> String {
    let seconds = time.as_secs();
    let days = i64::try_from(seconds / 86_400).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (seconds / 3_600 % 24, seconds / 60 % 60, seconds % 60);
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{:06}Z",
        time.subsec_micros()
    )
}

pub(crate) struct RecentFiles {
    file: PathBuf,
    application: String,
}

struct List {
    head: String,
    bookmarks: Vec<String>,
}

impl List {
    fn parse(text: &str) -> Option<Self> {
        let body = &text[..text.rfind(END)?];
        let mut pieces = body.split(OPEN);
        let head = pieces.next()?.trim_end().to_owned();
        let bookmarks = pieces
            .map(|piece| Some(format!("{OPEN}{}{CLOSE}", &piece[..piece.find(CLOSE)?])))
            .collect::<Option<Vec<_>>>()?;
        Some(Self { head, bookmarks })
    }

    fn text(&self) -> String {
        let mut text = self.head.clone();
        for bookmark in &self.bookmarks {
            text.push_str("\n  ");
            text.push_str(bookmark);
        }
        text.push('\n');
        text.push_str(END);
        text.push('\n');
        text
    }
}

impl RecentFiles {
    pub(crate) fn new(dirs: &XdgDirs, application: &str) -> Option<Self> {
        Some(Self {
            file: dirs.data_home.as_ref()?.join("recently-used.xbel"),
            application: application.to_owned(),
        })
    }

    fn load(&self) -> std::io::Result<List> {
        let text = match fs::read_to_string(&self.file) {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) => EMPTY.to_owned(),
            Err(error) if error.kind() == ErrorKind::NotFound => EMPTY.to_owned(),
            Err(error) => return Err(error),
        };
        List::parse(&text).ok_or_else(|| Error::from(ErrorKind::InvalidData))
    }

    fn store(&self, list: &List) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let draft = self
            .file
            .with_extension(format!("xbel.{}", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&draft)?;
        file.write_all(list.text().as_bytes())?;
        file.sync_all()?;
        fs::rename(draft, &self.file)
    }

    fn application_tag<'a>(&self, bookmark: &'a str) -> Option<&'a str> {
        let name = format!(" name=\"{}\"", escape(&self.application));
        let start = bookmark
            .match_indices("<bookmark:application ")
            .map(|(start, _)| start)
            .find(|start| {
                let tag = &bookmark[*start..];
                tag[..tag.find('>').unwrap_or(tag.len())].contains(&name)
            })?;
        let tag = &bookmark[start..];
        Some(&tag[..=tag.find('>')?])
    }

    fn forget(&self, list: &mut List, keep: impl Fn(&str) -> bool) {
        list.bookmarks.retain_mut(|bookmark| {
            let Some(tag) = self.application_tag(bookmark).map(str::to_owned) else {
                return true;
            };
            if keep(bookmark) {
                return true;
            }
            *bookmark = bookmark.replacen(&tag, "", 1);
            bookmark.contains("<bookmark:application ")
        });
    }

    pub(crate) fn files(&self) -> std::io::Result<Vec<PathBuf>> {
        let list = self.load()?;
        let mut files: Vec<(String, PathBuf)> = list
            .bookmarks
            .iter()
            .filter_map(|bookmark| {
                let modified = attribute(self.application_tag(bookmark)?, "modified")?;
                let uri = unescape(attribute(bookmark, "href")?);
                Some((modified.to_owned(), file_uri_path(&uri)?))
            })
            .filter(|(_, path)| path.exists())
            .collect();
        files.reverse();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(files.into_iter().map(|(_, path)| path).collect())
    }

    pub(crate) fn add(&self, path: &Path, dirs: &XdgDirs) -> std::io::Result<()> {
        let path = std::path::absolute(path)?;
        fs::metadata(&path)?;
        let mut list = self.load()?;
        let href = escape(&file_uri(&path));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let now = utc(now);
        let application = format!(
            "<bookmark:application name=\"{name}\" exec=\"&apos;{name} %u&apos;\" modified=\"{now}\" count=\"1\"/>",
            name = escape(&self.application)
        );
        let known = list
            .bookmarks
            .iter()
            .position(|bookmark| attribute(bookmark, "href") == Some(&href));
        let others = known.map(|index| {
            let mut bookmark = list.bookmarks.remove(index);
            if let Some(tag) = self.application_tag(&bookmark).map(str::to_owned) {
                bookmark = bookmark.replacen(&tag, "", 1);
            }
            bookmark
        });
        let applications = "</bookmark:applications>";
        let bookmark = match others {
            Some(bookmark) if bookmark.contains(applications) => {
                bookmark.replacen(applications, &format!("{application}{applications}"), 1)
            }
            _ => {
                let mime = path
                    .file_name()
                    .and_then(|name| mimeapps::mime_type_of(dirs, &name.to_string_lossy()))
                    .unwrap_or_else(|| "application/octet-stream".to_owned());
                format!(
                    "{OPEN}href=\"{href}\" added=\"{now}\" modified=\"{now}\" visited=\"{now}\">\
                     <info><metadata owner=\"http://freedesktop.org\">\
                     <mime:mime-type type=\"{}\"/>\
                     <bookmark:applications>{application}{applications}\
                     </metadata></info>{CLOSE}",
                    escape(&mime)
                )
            }
        };
        list.bookmarks.push(bookmark);
        let own = list
            .bookmarks
            .iter()
            .filter(|bookmark| self.application_tag(bookmark).is_some())
            .count();
        for _ in LIMIT..own {
            let oldest = list
                .bookmarks
                .iter()
                .find(|bookmark| self.application_tag(bookmark).is_some())
                .cloned();
            self.forget(&mut list, |bookmark| Some(bookmark) != oldest.as_deref());
        }
        self.store(&list)
    }

    pub(crate) fn clear(&self) -> std::io::Result<()> {
        let mut list = self.load()?;
        self.forget(&mut list, |_| false);
        self.store(&list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("choscorui-recent-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        fn dirs(&self) -> XdgDirs {
            XdgDirs {
                data_home: Some(self.0.clone()),
                ..XdgDirs::default()
            }
        }

        fn list(&self, application: &str) -> RecentFiles {
            RecentFiles::new(&self.dirs(), application).unwrap()
        }

        fn file(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, name).unwrap();
            path
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn each_application_sees_its_own_files_newest_first() {
        let home = Home::new("order");
        let (ours, theirs) = (home.list("Ghi chú & \"vẽ\""), home.list("Other"));
        let (one, two) = (home.file("một & hai.txt"), home.file("two.txt"));
        for path in [&one, &two, &one] {
            ours.add(path, &home.dirs()).unwrap();
        }
        theirs.add(&two, &home.dirs()).unwrap();
        assert_eq!(ours.files().unwrap(), [one.clone(), two.clone()]);
        assert_eq!(theirs.files().unwrap(), std::slice::from_ref(&two));
        ours.clear().unwrap();
        assert!(ours.files().unwrap().is_empty());
        assert_eq!(theirs.files().unwrap(), std::slice::from_ref(&two));
        fs::remove_file(two).unwrap();
        assert!(theirs.files().unwrap().is_empty());
    }

    #[test]
    fn the_list_of_other_applications_keeps_its_bytes() {
        let home = Home::new("foreign");
        let file = home.0.join("recently-used.xbel");
        let bookmark = "<bookmark href=\"file:///a.png\" added=\"2026-01-01T00:00:00.5Z\">\n    \
                        <title>Ảnh</title>\n    <info><metadata owner=\"http://freedesktop.org\">\
                        <bookmark:applications><bookmark:application name=\"GIMP\" \
                        modified=\"2026-01-01T00:00:00.5Z\" count=\"3\"/></bookmark:applications>\
                        </metadata></info>\n  </bookmark>";
        fs::write(&file, EMPTY.replace(END, &format!("  {bookmark}\n{END}"))).unwrap();
        let ours = home.list("Notes");
        ours.add(&home.file("a.txt"), &home.dirs()).unwrap();
        ours.clear().unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains(bookmark));
        fs::write(&file, "broken").unwrap();
        assert!(ours.clear().is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "broken");
    }

    #[test]
    fn the_list_drops_the_oldest_files_past_its_limit() {
        let home = Home::new("limit");
        let ours = home.list("Notes");
        let files: Vec<PathBuf> = (0..LIMIT + 2)
            .map(|index| home.file(&format!("{index}.txt")))
            .collect();
        for file in &files {
            ours.add(file, &home.dirs()).unwrap();
        }
        let recent = ours.files().unwrap();
        assert_eq!(recent.len(), LIMIT);
        assert_eq!(recent.first(), files.last());
        assert!(!recent.contains(&files[1]));
    }

    #[test]
    fn times_are_written_in_utc() {
        assert_eq!(utc(Duration::from_secs(0)), "1970-01-01T00:00:00.000000Z");
        assert_eq!(
            utc(Duration::from_secs(951_782_400)),
            "2000-02-29T00:00:00.000000Z"
        );
        assert_eq!(
            utc(Duration::from_secs(1_798_761_599)),
            "2026-12-31T23:59:59.000000Z"
        );
    }
}
