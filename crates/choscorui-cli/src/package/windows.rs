use super::files::write as write_file;
use super::{BuildError, Parts, at};
use editpe::constants::IMAGE_SUBSYSTEM_WINDOWS_GUI;
use editpe::types::{FixedFileInfo, VersionU16, VersionU32};
use editpe::{Image, VersionInfo, VersionStringTable};
use std::fmt::Display;
use std::fs;
use std::path::Path;

const ENGLISH: u16 = 0x0409;
const UNICODE: u16 = 1200;
const HEADER_OFFSET: usize = 0x3c;
const SIGNATURE_ENTRY: usize = 24 + 112 + 4 * 8;

pub fn write(parts: &Parts<'_>, app: &Path) -> Result<(), BuildError> {
    let mut runtime = fs::read(&parts.runtime).map_err(at(&parts.runtime))?;
    remove_signature(&mut runtime);
    let program = program(parts, &runtime)?;
    write_file(
        &app.join(format!("{}.exe", parts.project.name)),
        program.data(),
    )
}

fn program<'a>(parts: &Parts<'_>, runtime: &'a [u8]) -> Result<Image<'a>, BuildError> {
    let mut image = Image::parse(runtime).map_err(problem)?;
    image.set_subsystem(IMAGE_SUBSYSTEM_WINDOWS_GUI);
    let mut resources = image.resource_directory().cloned().unwrap_or_default();
    if let Some(icon) = &parts.icon {
        resources.set_main_icon(icon.ico()).map_err(problem)?;
    }
    resources
        .set_version_info(&version_info(parts))
        .map_err(problem)?;
    image.set_resource_directory(resources).map_err(problem)?;
    Ok(image)
}

fn problem(error: impl Display) -> BuildError {
    BuildError::Program(error.to_string())
}

fn version_info(parts: &Parts<'_>) -> VersionInfo {
    let project = parts.project;
    let [major, minor, patch] = project.version_numbers().map(u32::from);
    let number = || VersionU32 {
        major: major << 16 | minor,
        minor: patch << 16,
    };
    let mut table = VersionStringTable {
        key: format!("{ENGLISH:04x}{UNICODE:04x}"),
        ..VersionStringTable::default()
    };
    for (name, value) in [
        ("FileDescription", &project.name),
        ("FileVersion", &project.version),
        ("ProductName", &project.name),
        ("ProductVersion", &project.version),
    ] {
        table.strings.insert(name.to_owned(), value.clone());
    }
    VersionInfo {
        info: FixedFileInfo {
            file_version: number(),
            product_version: number(),
            ..FixedFileInfo::default()
        },
        strings: vec![table],
        vars: vec![VersionU16 {
            major: ENGLISH,
            minor: UNICODE,
        }],
    }
}

fn remove_signature(program: &mut Vec<u8>) {
    let number = |at: usize| {
        let bytes = program.get(at..at + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let Some(entry) = number(HEADER_OFFSET).map(|header| header + SIGNATURE_ENTRY) else {
        return;
    };
    let (Some(start), Some(length)) = (number(entry), number(entry + 4)) else {
        return;
    };
    if length > 0 && start + length == program.len() {
        program[entry..entry + 8].fill(0);
        program.truncate(start);
    }
}

#[cfg(test)]
mod tests {
    use super::{HEADER_OFFSET, SIGNATURE_ENTRY, remove_signature};

    #[test]
    fn the_signature_of_the_runtime_is_removed() {
        let (header, entry) = (64, 64 + SIGNATURE_ENTRY);
        let mut signed = vec![7; 512];
        signed[HEADER_OFFSET..HEADER_OFFSET + 4].copy_from_slice(&(header as u32).to_le_bytes());
        signed[entry..entry + 4].copy_from_slice(&400_u32.to_le_bytes());
        signed[entry + 4..entry + 8].copy_from_slice(&112_u32.to_le_bytes());
        remove_signature(&mut signed);
        assert_eq!(signed.len(), 400);
        assert_eq!(signed[entry..entry + 8], [0; 8]);
        let unsigned = signed.clone();
        remove_signature(&mut signed);
        assert_eq!(signed, unsigned);
    }
}
