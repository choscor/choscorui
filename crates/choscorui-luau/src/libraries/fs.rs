use super::{Bytes, Natives, blocking, invalid, random_name};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::Links::{Follow, Keep};
use crate::permissions::{
    Access::{Read, Write},
    Permissions,
};
use mlua::{Buffer, IntoLua, Lua, Value};
use std::fs::{self, File, FileType, Metadata, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

struct Binary(Vec<u8>);

impl IntoLua for Binary {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        lua.create_buffer(self.0)
            .map(|buffer: Buffer| Value::Buffer(buffer))
    }
}

struct Entry {
    name: String,
    kind: &'static str,
}

impl IntoLua for Entry {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let entry = lua.create_table_with_capacity(0, 2)?;
        entry.raw_set("name", self.name)?;
        entry.raw_set("kind", self.kind)?;
        Ok(Value::Table(entry))
    }
}

struct Info {
    kind: &'static str,
    size: u64,
    modified: Option<f64>,
}

impl IntoLua for Info {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let info = lua.create_table_with_capacity(0, 3)?;
        info.raw_set("kind", self.kind)?;
        info.raw_set("size", self.size)?;
        info.raw_set("modified", self.modified)?;
        Ok(Value::Table(info))
    }
}

pub(super) fn module() -> Module {
    Module::new("fs", include_str!("../../luau/fs.luau"), |runtime| {
        Ok(Files {
            natives: Natives::new(runtime, "fs")?,
            permissions: runtime.permissions(),
        }
        .call("readText", |allowed, path: String| {
            let file = allowed.path(&path, Read, Follow)?;
            let bytes = fs::read(file).map_err(|error| Fault::io(&error, &path))?;
            String::from_utf8(bytes).map_err(|_| invalid(format!("{path:?} is not UTF-8 text")))
        })?
        .call("readBytes", |allowed, path: String| {
            let file = allowed.path(&path, Read, Follow)?;
            fs::read(file)
                .map(Binary)
                .map_err(|error| Fault::io(&error, &path))
        })?
        .call("write", |allowed, (path, data): (String, Bytes)| {
            let file = allowed.path(&path, Write, Follow)?;
            replace(&file, &data.0).map_err(|error| Fault::io(&error, &path))
        })?
        .call("append", |allowed, (path, data): (String, Bytes)| {
            let file = allowed.path(&path, Write, Follow)?;
            OpenOptions::new()
                .append(true)
                .create(true)
                .open(file)
                .and_then(|mut file| file.write_all(&data.0))
                .map_err(|error| Fault::io(&error, &path))
        })?
        .call("list", |allowed, path: String| {
            let folder = allowed.path(&path, Read, Follow)?;
            list(&folder).map_err(|error| Fault::io(&error, &path))
        })?
        .call("info", |allowed, path: String| {
            let file = allowed.path(&path, Read, Follow)?;
            match fs::metadata(file) {
                Ok(metadata) => Ok(Some(info(&metadata))),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(Fault::io(&error, &path)),
            }
        })?
        .call("createFolder", |allowed, path: String| {
            let folder = allowed.path(&path, Write, Follow)?;
            fs::create_dir_all(folder).map_err(|error| Fault::io(&error, &path))
        })?
        .call("copy", |allowed, (from, to): (String, String)| {
            let source = allowed.path(&from, Read, Follow)?;
            let target = allowed.path(&to, Write, Follow)?;
            absent(&target, &to)?;
            if source.is_dir() {
                return Err(invalid(format!("{from:?} is a folder")));
            }
            fs::copy(source, target)
                .map(|_| ())
                .map_err(|error| Fault::io(&error, &format!("{from} to {to}")))
        })?
        .call("move", |allowed, (from, to): (String, String)| {
            let source = allowed.path(&from, Write, Keep)?;
            let target = allowed.path(&to, Write, Keep)?;
            absent(&target, &to)?;
            fs::rename(source, target)
                .map_err(|error| Fault::io(&error, &format!("{from} to {to}")))
        })?
        .call("remove", |allowed, (path, recursive): (String, bool)| {
            let target = allowed.path(&path, Write, Keep)?;
            remove(&target, recursive).map_err(|error| Fault::io(&error, &path))
        })?
        .natives
        .finish())
    })
}

struct Files<'a> {
    natives: Natives<'a>,
    permissions: Arc<Permissions>,
}

impl Files<'_> {
    fn call<A, T>(
        self,
        name: &str,
        work: impl Fn(&Permissions, A) -> Result<T, Fault> + Copy + Send + 'static,
    ) -> mlua::Result<Self>
    where
        A: mlua::FromLuaMulti + Send + 'static,
        T: mlua::IntoLuaMulti + Send + 'static,
    {
        let permissions = self.permissions.clone();
        let natives = self.natives.waitable(name, move |_, args: A| {
            let permissions = permissions.clone();
            Ok(blocking(move || work(&permissions, args)))
        })?;
        Ok(Self {
            natives,
            permissions: self.permissions,
        })
    }
}

fn kind(kind: FileType) -> &'static str {
    if kind.is_symlink() {
        "link"
    } else if kind.is_dir() {
        "folder"
    } else if kind.is_file() {
        "file"
    } else {
        "other"
    }
}

fn info(metadata: &Metadata) -> Info {
    Info {
        kind: kind(metadata.file_type()),
        size: metadata.len(),
        modified: metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_secs_f64()),
    }
}

fn list(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(folder)?
        .map(|entry| {
            let entry = entry?;
            Ok(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind: kind(entry.file_type()?),
            })
        })
        .collect::<io::Result<Vec<Entry>>>()?;
    entries.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

fn absent(target: &Path, path: &str) -> Result<(), Fault> {
    if fs::symlink_metadata(target).is_ok() {
        return Err(Fault::new(
            Kind::AlreadyExists,
            format!("{path:?} already exists"),
        ));
    }
    Ok(())
}

fn remove(target: &Path, recursive: bool) -> io::Result<()> {
    if !fs::symlink_metadata(target)?.is_dir() {
        fs::remove_file(target)
    } else if recursive {
        fs::remove_dir_all(target)
    } else {
        fs::remove_dir(target)
    }
}

fn replace(target: &Path, data: &[u8]) -> io::Result<()> {
    let (draft, mut file) = Draft::create(target.to_owned())?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    draft.rename()
}

pub(super) struct Draft {
    path: PathBuf,
    target: PathBuf,
}

impl Draft {
    pub(super) fn create(target: PathBuf) -> io::Result<(Self, File)> {
        let path = target.with_file_name(random_name()?);
        let file = File::create_new(&path)?;
        let draft = Self { path, target };
        if let Ok(metadata) = fs::metadata(&draft.target) {
            file.set_permissions(metadata.permissions())?;
        }
        Ok((draft, file))
    }

    pub(super) fn keep(self) -> Result<(), Fault> {
        self.rename()
            .map_err(|error| Fault::io(&error, &self.target.to_string_lossy()))
    }

    fn rename(&self) -> io::Result<()> {
        fs::rename(&self.path, &self.target)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
