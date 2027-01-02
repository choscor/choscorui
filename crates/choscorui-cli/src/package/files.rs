use super::{BuildError, OUTPUT, at};
use crate::project::{Project, SETTINGS};
use std::fs;
use std::path::{Path, PathBuf};

const CONFIG: &str = ".luaurc";

pub fn of(folder: &Path, project: &Project) -> Result<Vec<PathBuf>, BuildError> {
    let mut found = Vec::new();
    let mut waiting = vec![PathBuf::new()];
    while let Some(inside) = waiting.pop() {
        let place = folder.join(&inside);
        for entry in fs::read_dir(&place).map_err(at(&place))? {
            let entry = entry.map_err(at(&place))?;
            let path = inside.join(entry.file_name());
            if is_left_out(&path, project) {
                continue;
            }
            let kind = entry.file_type().map_err(at(&path))?;
            if kind.is_symlink() {
                return Err(BuildError::Link(path));
            }
            if kind.is_dir() {
                waiting.push(path);
            } else {
                found.push(path);
            }
        }
    }
    let needed = [Path::new(SETTINGS), &project.main];
    match needed
        .iter()
        .find(|file| !found.iter().any(|path| path == *file))
    {
        Some(missing) => Err(BuildError::Outside(missing.to_path_buf())),
        None => Ok(found),
    }
}

fn is_left_out(path: &Path, project: &Project) -> bool {
    let name = path.file_name().unwrap_or_default();
    let hidden = name.as_encoded_bytes().starts_with(b".") && name != CONFIG;
    hidden || path == Path::new(OUTPUT) || project.exclude.iter().any(|other| other == path)
}

pub fn copy(from: &Path, to: &Path) -> Result<(), BuildError> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(at(folder))?;
    }
    fs::copy(from, to).map(|_| ()).map_err(at(from))
}

pub fn write(to: &Path, data: &[u8]) -> Result<(), BuildError> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(at(folder))?;
    }
    fs::write(to, data).map_err(at(to))
}
