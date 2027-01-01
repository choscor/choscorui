use crate::is_valid_setting_key;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserFolder {
    Home,
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppFolder {
    Data,
    Cache,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Platform {
    Mac,
    Windows,
    Other,
}

const PLATFORM: Platform = if cfg!(target_os = "macos") {
    Platform::Mac
} else if cfg!(target_os = "windows") {
    Platform::Windows
} else {
    Platform::Other
};

struct Places<V> {
    platform: Platform,
    variable: V,
    user_dirs: fn(PathBuf) -> Option<String>,
}

impl UserFolder {
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Home => ("", ""),
            Self::Desktop => ("Desktop", "XDG_DESKTOP_DIR"),
            Self::Documents => ("Documents", "XDG_DOCUMENTS_DIR"),
            Self::Downloads => ("Downloads", "XDG_DOWNLOAD_DIR"),
            Self::Music => ("Music", "XDG_MUSIC_DIR"),
            Self::Pictures => ("Pictures", "XDG_PICTURES_DIR"),
            Self::Videos => ("Videos", "XDG_VIDEOS_DIR"),
        }
    }
}

impl<V: Fn(&str) -> Option<PathBuf>> Places<V> {
    fn home(&self) -> Option<PathBuf> {
        (self.variable)(match self.platform {
            Platform::Windows => "USERPROFILE",
            _ => "HOME",
        })
    }

    fn user(&self, folder: UserFolder) -> Option<PathBuf> {
        let home = self.home()?;
        if folder == UserFolder::Home {
            return Some(home);
        }
        let (name, key) = folder.names();
        match self.platform {
            Platform::Mac if folder == UserFolder::Videos => Some(home.join("Movies")),
            Platform::Mac | Platform::Windows => Some(home.join(name)),
            Platform::Other => Some(self.chosen(&home, key).unwrap_or_else(|| home.join(name))),
        }
    }

    fn chosen(&self, home: &std::path::Path, key: &str) -> Option<PathBuf> {
        let config = (self.variable)("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let text = (self.user_dirs)(config.join("user-dirs.dirs"))?;
        let value = text.lines().find_map(|line| {
            let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
            value.strip_prefix('"')?.strip_suffix('"')
        })?;
        match value.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => value.starts_with('/').then(|| PathBuf::from(value)),
        }
    }

    fn app(&self, folder: AppFolder, app_id: &str) -> Option<PathBuf> {
        if !is_valid_setting_key(app_id) || app_id.contains('/') || app_id.starts_with('.') {
            return None;
        }
        let home = || self.home();
        let base = match (self.platform, folder) {
            (Platform::Mac, AppFolder::Data) => home()?.join("Library/Application Support"),
            (Platform::Mac, AppFolder::Cache) => home()?.join("Library/Caches"),
            (Platform::Windows, AppFolder::Data) => (self.variable)("APPDATA")?,
            (Platform::Windows, AppFolder::Cache) => (self.variable)("LOCALAPPDATA")?,
            (Platform::Other, AppFolder::Data) => match (self.variable)("XDG_DATA_HOME") {
                Some(data) => data,
                None => home()?.join(".local/share"),
            },
            (Platform::Other, AppFolder::Cache) => match (self.variable)("XDG_CACHE_HOME") {
                Some(cache) => cache,
                None => home()?.join(".cache"),
            },
        };
        let base = base.join(app_id);
        Some(match (self.platform, folder) {
            (Platform::Windows, AppFolder::Cache) => base.join("Cache"),
            _ => base,
        })
    }
}

fn here() -> Places<impl Fn(&str) -> Option<PathBuf>> {
    Places {
        platform: PLATFORM,
        variable: |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        },
        user_dirs: |path| std::fs::read_to_string(path).ok(),
    }
}

pub fn user_folder(folder: UserFolder) -> Option<PathBuf> {
    here().user(folder)
}

pub fn app_folder(folder: AppFolder, app_id: &str) -> Option<PathBuf> {
    here().app(folder, app_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(
        platform: Platform,
        user_dirs: fn(PathBuf) -> Option<String>,
    ) -> Places<impl Fn(&str) -> Option<PathBuf>> {
        Places {
            platform,
            variable: |name: &str| match name {
                "HOME" | "USERPROFILE" => Some(PathBuf::from("/home/lan")),
                "APPDATA" => Some(PathBuf::from("/roaming")),
                "LOCALAPPDATA" => Some(PathBuf::from("/local")),
                "XDG_CACHE_HOME" => Some(PathBuf::from("/fast")),
                _ => None,
            },
            user_dirs,
        }
    }

    fn translated(path: PathBuf) -> Option<String> {
        assert_eq!(path, PathBuf::from("/home/lan/.config/user-dirs.dirs"));
        Some(
            "# XDG_MUSIC_DIR=\"/wrong\"\nXDG_DOWNLOAD_DIR=\"$HOME/Tải về\"\nXDG_MUSIC_DIR=\"/srv/music\"\nXDG_VIDEOS_DIR=\"relative\"\n"
                .to_owned(),
        )
    }

    #[test]
    fn folders_follow_the_names_that_the_user_chose() {
        let places = places(Platform::Other, translated);
        for (folder, path) in [
            (UserFolder::Home, "/home/lan"),
            (UserFolder::Downloads, "/home/lan/Tải về"),
            (UserFolder::Music, "/srv/music"),
            (UserFolder::Videos, "/home/lan/Videos"),
            (UserFolder::Desktop, "/home/lan/Desktop"),
        ] {
            assert_eq!(places.user(folder), Some(PathBuf::from(path)));
        }
    }

    #[test]
    fn each_platform_keeps_app_files_in_its_own_place() {
        for (platform, folder, path) in [
            (
                Platform::Mac,
                AppFolder::Data,
                "/home/lan/Library/Application Support/notes",
            ),
            (
                Platform::Mac,
                AppFolder::Cache,
                "/home/lan/Library/Caches/notes",
            ),
            (Platform::Windows, AppFolder::Data, "/roaming/notes"),
            (Platform::Windows, AppFolder::Cache, "/local/notes/Cache"),
            (
                Platform::Other,
                AppFolder::Data,
                "/home/lan/.local/share/notes",
            ),
            (Platform::Other, AppFolder::Cache, "/fast/notes"),
        ] {
            let places = places(platform, |_| None);
            assert_eq!(places.app(folder, "notes"), Some(PathBuf::from(path)));
            for bad in ["", "../notes", ".notes", "a/b"] {
                assert_eq!(places.app(folder, bad), None);
            }
        }
        let videos = places(Platform::Mac, |_| None).user(UserFolder::Videos);
        assert_eq!(videos, Some(PathBuf::from("/home/lan/Movies")));
    }
}
