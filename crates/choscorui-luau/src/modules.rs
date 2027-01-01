use crate::runtime::{Inner, Runtime};
use mlua::luau::{NavigateError, Require};
use mlua::{Error, Function, Lua, Table, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Weak;

const ALIAS: &str = "choscorui";
const CONFIG: &str = ".luaurc";
const ENTRY: &str = "init";

pub(crate) type Native = Box<dyn Fn(&Runtime) -> mlua::Result<Table>>;

pub struct Module {
    pub(crate) name: &'static str,
    source: &'static str,
    native: Native,
}

impl Module {
    pub fn new(
        name: &'static str,
        source: &'static str,
        native: impl Fn(&Runtime) -> mlua::Result<Table> + 'static,
    ) -> Self {
        Self {
            name,
            source,
            native: Box::new(native),
        }
    }

    pub(crate) fn load(&self, runtime: &Runtime) -> mlua::Result<Value> {
        runtime
            .lua()
            .load(self.source)
            .set_name(format!("@@{ALIAS}/{}", self.name))
            .call((self.native)(runtime)?)
    }
}

#[derive(Clone)]
enum Place {
    BuiltIn(Option<String>),
    App(PathBuf),
}

pub(crate) struct Modules {
    runtime: Weak<Inner>,
    root: Option<PathBuf>,
    place: Place,
}

impl Modules {
    pub(crate) fn new(runtime: Weak<Inner>, root: Option<PathBuf>) -> Self {
        Self {
            runtime,
            root,
            place: Place::BuiltIn(None),
        }
    }

    fn file(&self, path: &Path) -> Result<Option<PathBuf>, NavigateError> {
        let Some(root) = &self.root else {
            return Err(NavigateError::NotFound);
        };
        let target = root.join(path);
        let named = target
            .file_name()
            .filter(|_| !path.as_os_str().is_empty())
            .map(|name| {
                let mut name = name.to_os_string();
                name.push(".luau");
                target.with_file_name(name)
            })
            .filter(|file| file.is_file());
        let entry = Some(target.join(format!("{ENTRY}.luau"))).filter(|file| file.is_file());
        let found = match (named, entry) {
            (Some(_), Some(_)) => return Err(NavigateError::Ambiguous),
            (None, None) if target.is_dir() => return Ok(None),
            (None, None) => return Err(NavigateError::NotFound),
            (named, entry) => named.or(entry),
        };
        let inside = found
            .as_ref()
            .and_then(|file| file.canonicalize().ok())
            .is_some_and(|file| file.starts_with(root));
        if inside {
            Ok(found)
        } else {
            Err(NavigateError::NotFound)
        }
    }

    fn move_to(&mut self, path: PathBuf) -> Result<(), NavigateError> {
        self.file(&path)?;
        self.place = Place::App(path);
        Ok(())
    }

    fn config_file(&self) -> Option<PathBuf> {
        let (Some(root), Place::App(path)) = (&self.root, &self.place) else {
            return None;
        };
        Some(root.join(path).join(CONFIG)).filter(|file| file.is_file())
    }

    fn current_file(&self) -> Option<PathBuf> {
        match &self.place {
            Place::App(path) => self.file(path).ok().flatten(),
            Place::BuiltIn(_) => None,
        }
    }
}

pub(crate) fn load_file(lua: &Lua, root: &Path, file: &Path) -> mlua::Result<Function> {
    let source = fs::read(file)?;
    let name = file
        .strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/");
    lua.load(source)
        .set_name(format!("@{name}"))
        .set_mode(mlua::chunk::ChunkMode::Text)
        .into_function()
}

fn requirer(chunk: &str) -> Option<&str> {
    let chunk = chunk.strip_prefix('@')?;
    Some(match chunk.rsplit_once(':') {
        Some((name, line)) if line.parse::<u32>().is_ok() => name,
        _ => chunk,
    })
}

impl Require for Modules {
    fn is_require_allowed(&self, chunk_name: &str) -> bool {
        requirer(chunk_name).is_some()
    }

    fn reset(&mut self, chunk_name: &str) -> Result<(), NavigateError> {
        let name = requirer(chunk_name).ok_or(NavigateError::NotFound)?;
        if let Some(built_in) = name.strip_prefix('@') {
            let module = built_in.rsplit('/').next().map(str::to_owned);
            self.place = Place::BuiltIn(module);
            return Ok(());
        }
        let path = Path::new(name).with_extension("");
        let path = if path.file_name().is_some_and(|name| name == ENTRY) {
            path.parent().map(Path::to_owned).unwrap_or_default()
        } else {
            path
        };
        self.place = Place::App(path);
        Ok(())
    }

    fn jump_to_alias(&mut self, _: &str) -> Result<(), NavigateError> {
        Err(NavigateError::NotFound)
    }

    fn to_alias_override(&mut self, alias: &str) -> Result<(), NavigateError> {
        if alias != ALIAS {
            return Err(NavigateError::NotFound);
        }
        self.place = Place::BuiltIn(None);
        Ok(())
    }

    fn to_parent(&mut self) -> Result<(), NavigateError> {
        let Place::App(path) = &self.place else {
            return Err(NavigateError::NotFound);
        };
        let parent = path.parent().ok_or(NavigateError::NotFound)?.to_owned();
        self.place = Place::App(parent);
        Ok(())
    }

    fn to_child(&mut self, name: &str) -> Result<(), NavigateError> {
        match &self.place {
            Place::BuiltIn(None) => {
                let known = self
                    .runtime
                    .upgrade()
                    .is_some_and(|inner| inner.modules.iter().any(|module| module.name == name));
                if !known {
                    return Err(NavigateError::NotFound);
                }
                self.place = Place::BuiltIn(Some(name.to_owned()));
                Ok(())
            }
            Place::BuiltIn(Some(_)) => Err(NavigateError::NotFound),
            Place::App(path) => self.move_to(path.join(name)),
        }
    }

    fn has_module(&self) -> bool {
        matches!(self.place, Place::BuiltIn(Some(_))) || self.current_file().is_some()
    }

    fn cache_key(&self) -> String {
        match &self.place {
            Place::BuiltIn(name) => format!("@{ALIAS}/{}", name.as_deref().unwrap_or_default()),
            Place::App(path) => {
                let runtime = self.runtime.upgrade();
                let start = runtime.map_or(0, |inner| inner.starts.get());
                format!("{start}:{}", path.to_string_lossy())
            }
        }
    }

    fn has_config(&self) -> bool {
        self.config_file().is_some()
    }

    fn config(&self) -> io::Result<Vec<u8>> {
        self.config_file()
            .map_or_else(|| Err(io::ErrorKind::NotFound.into()), fs::read)
    }

    fn loader(&self, lua: &Lua) -> mlua::Result<Function> {
        if let (Some(root), Some(file)) = (&self.root, self.current_file()) {
            if let Some(inner) = self.runtime.upgrade() {
                inner.files.borrow_mut().insert(file.clone());
            }
            return load_file(lua, root, &file);
        }
        let (runtime, place) = (self.runtime.clone(), self.place.clone());
        lua.create_function(move |_, ()| {
            let inner = runtime
                .upgrade()
                .ok_or_else(|| Error::runtime("the runtime has stopped"))?;
            let Place::BuiltIn(Some(name)) = &place else {
                return Err(Error::runtime("the module does not exist"));
            };
            let module = inner
                .modules
                .iter()
                .position(|module| module.name == name)
                .ok_or_else(|| Error::runtime("the module does not exist"))?;
            inner.modules[module].load(&Runtime::from(inner.clone()))
        })
    }
}
