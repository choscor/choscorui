use super::mimeapps::XdgDirs;
use crate::ffi::libc;
use crate::native::file_uri;
use choscorui_core::{Service, ServiceError};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const STICKY: u32 = 0o1000;

struct Trash {
    root: PathBuf,
    relative_to: Option<PathBuf>,
}

fn device(path: &Path) -> Option<u64> {
    path.ancestors()
        .find_map(|path| fs::metadata(path).ok())
        .map(|metadata| metadata.dev())
}

fn top_directory(parent: &Path, device: u64) -> PathBuf {
    parent
        .ancestors()
        .take_while(|path| fs::metadata(path).is_ok_and(|metadata| metadata.dev() == device))
        .last()
        .unwrap_or(parent)
        .to_owned()
}

fn user() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|own| own.uid())
}

fn shared_trash(top: &Path, user: u32) -> Option<PathBuf> {
    let shared = top.join(".Trash");
    let metadata = fs::symlink_metadata(&shared).ok()?;
    (metadata.is_dir() && metadata.mode() & STICKY != 0).then(|| shared.join(user.to_string()))
}

fn create(root: &Path) -> std::io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(root.join("info"))?;
    builder.create(root.join("files"))
}

fn trash_for(dirs: &XdgDirs, parent: &Path, device_of_item: u64) -> Option<Trash> {
    if let Some(data) = &dirs.data_home
        && device(data) == Some(device_of_item)
    {
        let root = data.join("Trash");
        create(&root).ok()?;
        return Some(Trash {
            root,
            relative_to: None,
        });
    }
    let top = top_directory(parent, device_of_item);
    let user = user()?;
    let root = shared_trash(&top, user)
        .into_iter()
        .chain([top.join(format!(".Trash-{user}"))])
        .find(|root| create(root).is_ok())?;
    Some(Trash {
        root,
        relative_to: Some(top),
    })
}

fn numbered(name: &OsStr, number: u32) -> OsString {
    if number == 1 {
        return name.to_owned();
    }
    let name = Path::new(name);
    let mut result = name.file_stem().unwrap_or_default().to_owned();
    result.push(format!(".{number}"));
    if let Some(extension) = name.extension() {
        result.push(".");
        result.push(extension);
    }
    result
}

fn reserve(trash: &Trash, name: &OsStr, record: &str) -> std::io::Result<(PathBuf, PathBuf)> {
    for number in 1..=u32::from(u16::MAX) {
        let name = numbered(name, number);
        let mut info_name = name.clone();
        info_name.push(".trashinfo");
        let info = trash.root.join("info").join(info_name);
        let target = trash.root.join("files").join(name);
        if fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&info) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(record.as_bytes()) {
                    let _ = fs::remove_file(&info);
                    return Err(error);
                }
                return Ok((info, target));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn deletion_date() -> Option<String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    libc::local_time(i64::try_from(now.as_secs()).ok()?)
}

pub(crate) fn move_to_trash(dirs: &XdgDirs, path: &Path) -> Result<(), ServiceError> {
    let failed = ServiceError::Failed(Service::Trash);
    let path = std::path::absolute(path).map_err(|_| failed.clone())?;
    let metadata = fs::symlink_metadata(&path).map_err(|_| failed.clone())?;
    let (parent, name) = path
        .parent()
        .and_then(|parent| fs::canonicalize(parent).ok())
        .zip(path.file_name())
        .ok_or(failed.clone())?;
    let trash = trash_for(dirs, &parent, metadata.dev()).ok_or(failed.clone())?;
    let item = parent.join(name);
    let recorded = trash
        .relative_to
        .as_ref()
        .and_then(|top| item.strip_prefix(top).ok())
        .unwrap_or(&item);
    let uri = file_uri(recorded);
    let recorded = uri.strip_prefix("file://").unwrap_or(&uri);
    let date = deletion_date().ok_or(failed.clone())?;
    let record = format!("[Trash Info]\nPath={recorded}\nDeletionDate={date}\n");
    let (info, target) = reserve(&trash, name, &record).map_err(|_| failed.clone())?;
    fs::rename(&item, &target).map_err(|_| {
        let _ = fs::remove_file(&info);
        failed
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("choscorui-trash-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(fs::canonicalize(root).unwrap())
        }

        fn dirs(&self) -> XdgDirs {
            XdgDirs {
                data_home: Some(self.0.join("data")),
                ..XdgDirs::default()
            }
        }

        fn trashed(&self, path: &str) -> PathBuf {
            self.0.join("data/Trash").join(path)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn two_files_of_one_name_keep_their_contents_and_origins() {
        let home = Home::new("names");
        let file = home.0.join("ghi chú 1.txt");
        for text in ["first", "second"] {
            fs::write(&file, text).unwrap();
            move_to_trash(&home.dirs(), &file).unwrap();
            assert!(!file.exists());
        }
        let read = |path: &str| fs::read_to_string(home.trashed(path)).unwrap();
        assert_eq!(read("files/ghi chú 1.txt"), "first");
        assert_eq!(read("files/ghi chú 1.2.txt"), "second");
        let info = read("info/ghi chú 1.2.txt.trashinfo");
        let lines: Vec<&str> = info.lines().collect();
        assert_eq!(lines[0], "[Trash Info]");
        assert_eq!(
            lines[1],
            format!("Path={}/ghi%20ch%C3%BA%201.txt", home.0.display())
        );
        let date = lines[2].strip_prefix("DeletionDate=").unwrap();
        assert_eq!((date.len(), &date[4..5], &date[10..11]), (19, "-", "T"));
    }

    #[test]
    fn a_link_goes_to_the_trash_without_its_target() {
        let home = Home::new("link");
        let target = home.0.join("kept");
        fs::create_dir(&target).unwrap();
        let link = home.0.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        move_to_trash(&home.dirs(), &link).unwrap();
        assert!(target.is_dir());
        assert!(fs::symlink_metadata(&link).is_err());
        assert_eq!(fs::read_link(home.trashed("files/link")).unwrap(), target);
    }

    #[test]
    fn a_refused_move_leaves_no_record() {
        let home = Home::new("refused");
        fs::create_dir(home.0.join("data")).unwrap();
        let failed = Err(ServiceError::Failed(Service::Trash));
        assert_eq!(move_to_trash(&home.dirs(), &home.0.join("missing")), failed);
        assert_eq!(move_to_trash(&home.dirs(), &home.0.join("data")), failed);
        assert_eq!(fs::read_dir(home.trashed("info")).unwrap().count(), 0);
    }

    #[test]
    fn only_a_sticky_directory_is_a_shared_trash() {
        use std::os::unix::fs::PermissionsExt;
        let home = Home::new("shared");
        let shared = home.0.join(".Trash");
        fs::create_dir(&shared).unwrap();
        assert_eq!(shared_trash(&home.0, 7), None);
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        assert_eq!(shared_trash(&home.0, 7), Some(shared.join("7")));
    }
}
