use super::{LogRecord, LogSink};
use crate::is_valid_setting_key;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LogFileOptions {
    pub max_bytes: u64,
    pub old_files: u32,
}

impl Default for LogFileOptions {
    fn default() -> Self {
        Self {
            max_bytes: 4 * 1024 * 1024,
            old_files: 3,
        }
    }
}

struct Open {
    file: File,
    bytes: u64,
}

pub struct LogFile {
    path: PathBuf,
    options: LogFileOptions,
    open: Mutex<Open>,
}

pub(super) fn old_path(path: &Path, age: u32) -> PathBuf {
    let extension = path.extension().map_or_else(String::new, |extension| {
        format!(".{}", extension.to_string_lossy())
    });
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}.{age}{extension}"))
}

fn append_to(path: &Path) -> io::Result<Open> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let bytes = file.metadata()?.len();
    Ok(Open { file, bytes })
}

impl LogFile {
    pub fn open(path: impl Into<PathBuf>, options: LogFileOptions) -> io::Result<Self> {
        let path = path.into();
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(Self {
            open: Mutex::new(append_to(&path)?),
            path,
            options,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn old_path(&self, age: u32) -> PathBuf {
        old_path(&self.path, age)
    }

    fn rotate(&self) -> io::Result<Open> {
        if self.options.old_files == 0 {
            File::create(&self.path)?;
            return append_to(&self.path);
        }
        for age in (1..self.options.old_files).rev() {
            let old = self.old_path(age);
            if old.exists() {
                fs::rename(old, self.old_path(age + 1))?;
            }
        }
        fs::rename(&self.path, self.old_path(1))?;
        append_to(&self.path)
    }

    fn append(&self, line: &str) -> io::Result<()> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let added = line.len() as u64;
        if open.bytes > 0 && open.bytes + added > self.options.max_bytes {
            *open = self.rotate()?;
        }
        open.file.write_all(line.as_bytes())?;
        open.bytes += added;
        Ok(())
    }
}

impl LogSink for LogFile {
    fn write(&self, run: &str, record: &LogRecord) {
        let mut line = record.to_json(run);
        line.push('\n');
        let _ = self.append(&line);
    }

    fn path(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

pub fn user_log_path(app_id: &str) -> Option<PathBuf> {
    if !is_valid_setting_key(app_id) || app_id.contains('/') || app_id.starts_with('.') {
        return None;
    }
    let variable = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let folder = if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Logs").join(app_id)
    } else if cfg!(target_os = "windows") {
        variable("LOCALAPPDATA")?.join(app_id).join("Logs")
    } else {
        variable("XDG_STATE_HOME")
            .or_else(|| Some(variable("HOME")?.join(".local/state")))?
            .join(app_id)
    };
    Some(folder.join("app.log"))
}
