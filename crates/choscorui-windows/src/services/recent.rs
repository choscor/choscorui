use crate::ffi::clipboard::{path_from_units, path_units};
use choscorui_core::replace_file;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::{fs, io};

const LIMIT: usize = 50;

pub(super) struct RecentFiles {
    file: PathBuf,
}

impl RecentFiles {
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            file: folder.join("recent-files"),
        }
    }

    fn load(&self) -> io::Result<Vec<PathBuf>> {
        let bytes = match fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let (pairs, rest) = bytes.as_chunks();
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        if !rest.is_empty() || units.last().is_some_and(|unit| *unit != 0) {
            return Err(Error::from(ErrorKind::InvalidData));
        }
        let names = units.split(|unit| *unit == 0);
        Ok(names
            .filter(|name| !name.is_empty())
            .map(path_from_units)
            .collect())
    }

    fn store(&self, files: &[PathBuf]) -> io::Result<()> {
        let bytes: Vec<u8> = files
            .iter()
            .flat_map(|path| path_units(path))
            .flat_map(u16::to_le_bytes)
            .collect();
        replace_file(&self.file, &bytes)
    }

    pub(super) fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = self.load()?;
        files.retain(|path| path.exists());
        Ok(files)
    }

    pub(super) fn add(&self, path: &Path) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        fs::metadata(&path)?;
        let mut files = self.load()?;
        files.retain(|known| *known != path);
        files.insert(0, path);
        files.truncate(LIMIT);
        self.store(&files)
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        self.store(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_the_newest_files_that_exist() {
        let folder = std::env::temp_dir().join(format!("choscorui-recent-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let list = RecentFiles::new(&folder.join("app"));
        assert!(list.files().unwrap().is_empty());
        let files: Vec<PathBuf> = (0..LIMIT + 2)
            .map(|index| folder.join(format!("ghi chú {index}.txt")))
            .collect();
        for file in &files {
            fs::write(file, "").unwrap();
            list.add(file).unwrap();
        }
        list.add(&files[LIMIT]).unwrap();
        let recent = list.files().unwrap();
        assert_eq!(recent.len(), LIMIT);
        assert_eq!(
            recent[..2],
            [files[LIMIT].clone(), files[LIMIT + 1].clone()]
        );
        assert!(!recent.contains(&files[1]));
        fs::remove_file(&files[LIMIT]).unwrap();
        assert_eq!(list.files().unwrap().first(), Some(&files[LIMIT + 1]));
        assert!(list.add(&files[LIMIT]).is_err());
        list.clear().unwrap();
        assert!(list.files().unwrap().is_empty());
        fs::write(&list.file, "odd").unwrap();
        assert!(list.add(&files[0]).is_err());
        assert_eq!(fs::read(&list.file).unwrap(), b"odd");
        fs::remove_dir_all(folder).unwrap();
    }
}
