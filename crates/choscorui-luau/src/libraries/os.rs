use super::{Natives, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use std::path::PathBuf;

pub(super) fn module() -> Module {
    Module::new("os", include_str!("../../luau/os.luau"), |runtime| {
        let permissions = runtime.permissions();
        let app_folders = runtime.app_folders();
        Ok(Natives::new(runtime, "os")?
            .value("platform", std::env::consts::OS)?
            .value("architecture", std::env::consts::ARCH)?
            .value(
                "processors",
                std::thread::available_parallelism().map_or(1, usize::from),
            )?
            .function("variable", move |_, name: String| {
                permissions.variable(&name)?;
                Ok(std::env::var(&name).ok())
            })?
            .function("folder", move |_, name: String| {
                let folder = match name.as_str() {
                    "data" | "cache" => {
                        let folders = app_folders.as_ref().ok_or_else(|| {
                            invalid("the app has no identifier, so it has no own folders")
                        })?;
                        Some(if name == "data" {
                            folders.data.clone()
                        } else {
                            folders.cache.clone()
                        })
                    }
                    "home" => dirs::home_dir(),
                    "documents" => dirs::document_dir(),
                    "downloads" => dirs::download_dir(),
                    "desktop" => dirs::desktop_dir(),
                    "temporary" => Some(std::env::temp_dir()),
                    _ => return Err(invalid(format!("no folder is named {name:?}"))),
                };
                folder
                    .map(|folder| folder.to_string_lossy().into_owned())
                    .ok_or_else(|| {
                        Fault::new(Kind::NotFound, format!("this system has no {name} folder"))
                    })
            })?
            .finish())
    })
}

#[derive(Clone)]
pub(crate) struct AppFolders {
    pub(crate) data: PathBuf,
    pub(crate) cache: PathBuf,
}

impl AppFolders {
    pub(crate) fn of(identifier: &str) -> Option<Self> {
        Some(Self {
            data: dirs::data_dir()?.join(identifier),
            cache: dirs::cache_dir()?.join(identifier).join("cache"),
        })
    }
}
