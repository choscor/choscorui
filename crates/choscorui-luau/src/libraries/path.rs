use super::Natives;
use crate::modules::Module;
use mlua::Variadic;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

pub(super) fn module() -> Module {
    Module::new("path", include_str!("../../luau/path.luau"), |runtime| {
        Ok(Natives::new(runtime, "path")?
            .value("separator", MAIN_SEPARATOR_STR)?
            .function("join", |_, parts: Variadic<String>| {
                Ok(text(&normalize(&parts.iter().collect::<PathBuf>())))
            })?
            .function("normalize", |_, path: String| {
                Ok(text(&normalize(Path::new(&path))))
            })?
            .function("relative", |_, (from, to): (String, String)| {
                Ok(relative(Path::new(&from), Path::new(&to)).map(|path| text(&path)))
            })?
            .function("parent", |_, path: String| {
                Ok(Path::new(&path).parent().map(text))
            })?
            .function("name", |_, path: String| {
                Ok(Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()))
            })?
            .function("stem", |_, path: String| {
                Ok(Path::new(&path)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned()))
            })?
            .function("extension", |_, path: String| {
                Ok(Path::new(&path)
                    .extension()
                    .map(|extension| extension.to_string_lossy().into_owned()))
            })?
            .function("isAbsolute", |_, path: String| {
                Ok(Path::new(&path).is_absolute())
            })?
            .finish())
    })
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match normal.components().next_back() {
                Some(Component::Normal(_)) => {
                    normal.pop();
                }
                Some(Component::RootDir) => {}
                _ => normal.push(".."),
            },
            other => normal.push(other),
        }
    }
    if normal.as_os_str().is_empty() {
        normal.push(".");
    }
    normal
}

fn relative(from: &Path, to: &Path) -> Option<PathBuf> {
    let (from, to) = (normalize(from), normalize(to));
    if from.is_absolute() != to.is_absolute() {
        return None;
    }
    let parts = |path: &Path| -> Vec<PathBuf> {
        path.components()
            .filter(|part| *part != Component::CurDir)
            .map(|part| PathBuf::from(part.as_os_str()))
            .collect()
    };
    let (from, to) = (parts(&from), parts(&to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    if from[shared..]
        .iter()
        .any(|part| part == Path::new("..") || part.has_root() || part.is_absolute())
    {
        return None;
    }
    let up = from[shared..].iter().map(|_| PathBuf::from(".."));
    Some(normalize(
        &up.chain(to[shared..].iter().cloned()).collect::<PathBuf>(),
    ))
}
