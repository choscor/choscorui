use super::{Bytes, Natives, blocking, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Links, Permissions};
use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use mlua::BString;
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const MAX_TEXT: u64 = 256 << 20;
const MAX_FILES: u64 = 4 << 30;
#[cfg(unix)]
const PERMISSION_BITS: u32 = 0o777;

pub(super) fn module() -> Module {
    Module::new(
        "archive",
        include_str!("../../luau/archive.luau"),
        |runtime| {
            Ok(Natives::new(runtime, "archive")?
                .waitable("gzip", |_, data: Bytes| {
                    Ok(blocking(move || {
                        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                        encoder.write_all(&data.0).map_err(invalid)?;
                        encoder.finish().map(BString::from).map_err(invalid)
                    }))
                })?
                .waitable("gunzip", |_, (data, max_size): (Bytes, Option<u64>)| {
                    let max_size = max_size.unwrap_or(MAX_TEXT);
                    Ok(blocking(move || {
                        let mut text = Vec::new();
                        MultiGzDecoder::new(data.0.as_slice())
                            .take(max_size.saturating_add(1))
                            .read_to_end(&mut text)
                            .map_err(invalid)?;
                        if text.len() as u64 > max_size {
                            return Err(too_large(max_size));
                        }
                        Ok(BString::from(text))
                    }))
                })?
                .files("zip", |allowed, (folder, path): (String, String)| {
                    let source = allowed.path(&folder, Access::Read, Links::Follow)?;
                    let target = allowed.path(&path, Access::Write, Links::Follow)?;
                    let (draft, file) = super::fs::Draft::create(target)
                        .map_err(|error| Fault::io(&error, &path))?;
                    let mut writer = ZipWriter::new(BufWriter::new(file));
                    let drafted = draft.path().to_owned();
                    pack(&mut writer, &source, "", &drafted)
                        .map_err(|error| failed(error, &folder))?;
                    let file = writer.finish().map_err(|error| failed(error, &path))?;
                    file.into_inner()
                        .map_err(io::IntoInnerError::into_error)
                        .and_then(|file| file.sync_all())
                        .map_err(|error| Fault::io(&error, &path))?;
                    draft.keep()
                })?
                .files(
                    "unzip",
                    |allowed, (path, folder, max_size): (String, String, Option<u64>)| {
                        unpack(allowed, &path, &folder, max_size.unwrap_or(MAX_FILES))
                    },
                )?
                .files("list", |allowed, path: String| {
                    let archive = open(allowed, &path)?;
                    archive
                        .file_names()
                        .map(|name| name.map(Cow::into_owned))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|error| failed(error, &path))
                })?
                .finish())
        },
    )
}

fn too_large(max_size: u64) -> Fault {
    invalid(format!("the content is larger than {max_size} bytes"))
}

fn failed(error: ZipError, subject: &str) -> Fault {
    match error {
        ZipError::Io(error) => Fault::io(&error, subject),
        error => invalid(format!("{subject}: {error}")),
    }
}

fn open(allowed: &Permissions, path: &str) -> Result<ZipArchive<BufReader<File>>, Fault> {
    let source = allowed.path(path, Access::Read, Links::Follow)?;
    let file = File::open(source).map_err(|error| Fault::io(&error, path))?;
    ZipArchive::new(BufReader::new(file)).map_err(|error| failed(error, path))
}

fn pack(
    writer: &mut ZipWriter<BufWriter<File>>,
    folder: &Path,
    prefix: &str,
    skipped: &Path,
) -> Result<(), ZipError> {
    let mut entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            writer.add_directory(format!("{name}/"), SimpleFileOptions::default())?;
            pack(writer, &entry.path(), &format!("{name}/"), skipped)?;
        } else if metadata.is_file() && entry.path() != skipped {
            let options = SimpleFileOptions::default()
                .large_file(metadata.len() >= u64::from(u32::MAX))
                .unix_permissions(mode(&metadata));
            writer.start_file(name, options)?;
            io::copy(&mut File::open(entry.path())?, writer)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn mode(metadata: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & PERMISSION_BITS
}

#[cfg(not(unix))]
fn mode(_: &fs::Metadata) -> u32 {
    0o644
}

#[cfg(unix)]
fn set_mode(file: &File, mode: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match mode {
        Some(mode) => file.set_permissions(fs::Permissions::from_mode(mode & PERMISSION_BITS)),
        None => Ok(()),
    }
}

#[cfg(not(unix))]
fn set_mode(_: &File, _: Option<u32>) -> io::Result<()> {
    Ok(())
}

fn unpack(allowed: &Permissions, path: &str, folder: &str, max_size: u64) -> Result<(), Fault> {
    let mut archive = open(allowed, path)?;
    let target = allowed.path(folder, Access::Write, Links::Follow)?;
    let mut left = max_size;
    fs::create_dir_all(&target).map_err(|error| Fault::io(&error, folder))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| failed(error, path))?;
        let name = entry
            .enclosed_name()
            .filter(|_| !entry.is_symlink())
            .ok_or_else(|| {
                Fault::new(
                    Kind::Permission,
                    format!(
                        "{path}: {:?} would leave the folder",
                        entry.name().unwrap_or_default()
                    ),
                )
            })?;
        let place = target.join(name);
        let place = allowed.path(&place.to_string_lossy(), Access::Write, Links::Follow)?;
        let problem = |error: io::Error| Fault::io(&error, &place.to_string_lossy());
        if !place.starts_with(&target) {
            return Err(Fault::new(
                Kind::Permission,
                format!(
                    "{path}: {:?} would leave the folder",
                    entry.name().unwrap_or_default()
                ),
            ));
        }
        if entry.is_dir() {
            fs::create_dir_all(&place).map_err(problem)?;
            continue;
        }
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent).map_err(problem)?;
        }
        let mode = entry.unix_mode();
        let mut file = File::create(&place).map_err(problem)?;
        let written =
            io::copy(&mut (&mut entry).take(left.saturating_add(1)), &mut file).map_err(problem)?;
        left = left
            .checked_sub(written)
            .ok_or_else(|| too_large(max_size))?;
        set_mode(&file, mode).map_err(problem)?;
    }
    Ok(())
}
