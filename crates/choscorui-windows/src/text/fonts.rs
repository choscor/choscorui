use crate::ffi::direct_write::{Collection, Font, FontFace, Variant, Writer};
use crate::ffi::system::{UntilExit, message_font, user_locale, wide};
use choscorui_core::{FontSlant, LineMetrics, TextStyle};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

const FACE_CACHE_LIMIT: usize = 128;
const CHAIN_CACHE_LIMIT: usize = 64;
const PICK_CACHE_LIMIT: usize = 4096;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct FaceKey {
    family: String,
    variant: Variant,
}

static ADDED_COUNT: AtomicUsize = AtomicUsize::new(0);
static ADDED_FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static REGISTRY: Mutex<Option<HashMap<String, FaceKey>>> = Mutex::new(None);

struct Library {
    writer: Writer,
    fonts: Collection,
    added: RefCell<Vec<Option<Collection>>>,
    faces: RefCell<HashMap<FaceKey, Option<Rc<Face>>>>,
    names: RefCell<HashMap<String, Option<Rc<Face>>>>,
    chains: RefCell<HashMap<ChainKey, Rc<FontChain>>>,
}

thread_local! {
    static LIBRARY: OnceCell<Option<UntilExit<Rc<Library>>>> = const { OnceCell::new() };
}

fn library() -> Option<Rc<Library>> {
    let library = LIBRARY.with(|library| {
        library
            .get_or_init(|| {
                let writer = Writer::new().ok()?;
                let fonts = writer.fonts()?;
                Some(UntilExit::new(Rc::new(Library {
                    writer,
                    fonts,
                    added: RefCell::default(),
                    faces: RefCell::default(),
                    names: RefCell::default(),
                    chains: RefCell::default(),
                })))
            })
            .as_ref()
            .and_then(UntilExit::get)
            .cloned()
    })?;
    library.take_added_files();
    Some(library)
}

fn added_files() -> MutexGuard<'static, Vec<PathBuf>> {
    ADDED_FILES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

pub(crate) fn can_add_files() -> bool {
    library().is_some_and(|library| library.writer.reads_font_files())
}

pub fn add_font_file(path: &Path) -> Vec<String> {
    let (Some(library), Ok(path)) = (library(), std::path::absolute(path)) else {
        return Vec::new();
    };
    let families = library
        .writer
        .fonts_of_file(&path)
        .map(|fonts| fonts.families())
        .unwrap_or_default();
    if families.is_empty() {
        return families;
    }
    let mut files = added_files();
    if !files.contains(&path) {
        files.push(path);
        ADDED_COUNT.store(files.len(), Ordering::Release);
    }
    families
}

pub(crate) fn families() -> Vec<String> {
    let Some(library) = library() else {
        return Vec::new();
    };
    let mut families = library.fonts.families();
    for fonts in library.added.borrow().iter().flatten() {
        families.extend(fonts.families());
    }
    families
}

pub(crate) fn writer() -> Option<Writer> {
    Some(library()?.writer.clone())
}

fn candidates(family: &str) -> Vec<String> {
    let names: &[&str] = match family {
        "system-ui" | "ui-sans-serif" | "sans-serif" => {
            return vec![message_font(), "Segoe UI".to_owned()];
        }
        "ui-monospace" | "monospace" => &["Cascadia Mono", "Consolas", "Courier New"],
        "ui-serif" | "serif" => &["Times New Roman", "Georgia"],
        own => &[own],
    };
    names.iter().map(|name| (*name).to_owned()).collect()
}

pub(crate) struct Face {
    pub(crate) name: String,
    pub(crate) face: FontFace,
    pub(crate) has_color: bool,
    font: Font,
    unit: LineMetrics,
    covered: RefCell<HashMap<char, bool>>,
}

impl Face {
    pub(crate) fn metrics(&self, size: f64) -> LineMetrics {
        LineMetrics {
            ascent: self.unit.ascent * size,
            descent: self.unit.descent * size,
            leading: self.unit.leading * size,
        }
    }

    pub(crate) fn covers(&self, grapheme: &str) -> bool {
        grapheme
            .chars()
            .filter(|character| !ignorable(*character))
            .all(|character| {
                let mut covered = self.covered.borrow_mut();
                if covered.len() >= PICK_CACHE_LIMIT {
                    covered.clear();
                }
                *covered
                    .entry(character)
                    .or_insert_with(|| self.font.has_character(character))
            })
    }
}

fn ignorable(character: char) -> bool {
    matches!(u32::from(character),
        0x00..=0x1F | 0x7F..=0x9F | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F
        | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF)
}

fn register(font: &Font, key: &FaceKey) -> String {
    let known = FaceKey {
        family: font.family().unwrap_or_else(|| key.family.clone()),
        variant: match font.simulations() {
            0 => font.variant(),
            _ => key.variant,
        },
    };
    let base = font
        .postscript_name()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| known.family.clone());
    let mut registry = REGISTRY.lock().unwrap_or_else(|poison| poison.into_inner());
    let registry = registry.get_or_insert_with(HashMap::new);
    let mut name = base.clone();
    let mut suffix = 1;
    while registry.get(&name).is_some_and(|other| *other != known) {
        suffix += 1;
        name = format!("{base}#{suffix}");
    }
    registry.insert(name.clone(), known);
    name
}

pub(crate) fn face_named(name: &str) -> Option<Rc<Face>> {
    let library = library()?;
    if let Some(face) = library.names.borrow().get(name) {
        return face.clone();
    }
    let key = REGISTRY
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        .and_then(|registry| registry.get(name).cloned());
    let face = key.and_then(|key| library.face(&key));
    let mut names = library.names.borrow_mut();
    if names.len() >= FACE_CACHE_LIMIT {
        names.clear();
    }
    names.insert(name.to_owned(), face.clone());
    face
}

impl Library {
    fn take_added_files(&self) {
        let known = self.added.borrow().len();
        if ADDED_COUNT.load(Ordering::Acquire) == known {
            return;
        }
        let files = added_files()[known..].to_vec();
        let fonts = files
            .iter()
            .map(|file| self.writer.fonts_of_file(file).ok());
        self.added.borrow_mut().extend(fonts);
        self.faces.borrow_mut().clear();
        self.names.borrow_mut().clear();
        self.chains.borrow_mut().clear();
    }

    fn font(&self, key: &FaceKey) -> Option<Font> {
        let added = self.added.borrow();
        let added = added.iter().rev().flatten();
        added
            .chain([&self.fonts])
            .find_map(|fonts| fonts.font(&key.family, key.variant))
    }

    fn face(&self, key: &FaceKey) -> Option<Rc<Face>> {
        if let Some(face) = self.faces.borrow().get(key) {
            return face.clone();
        }
        let face = self.load(key);
        let mut faces = self.faces.borrow_mut();
        if faces.len() >= FACE_CACHE_LIMIT {
            faces.clear();
        }
        faces.insert(key.clone(), face.clone());
        face
    }

    fn load(&self, key: &FaceKey) -> Option<Rc<Face>> {
        let font = self.font(key)?;
        let face = font.face()?;
        let metrics = face.metrics();
        let unit = |value: f64| value / f64::from(metrics.designUnitsPerEm.max(1));
        Some(Rc::new(Face {
            name: register(&font, key),
            has_color: face.has_color(),
            unit: LineMetrics {
                ascent: unit(f64::from(metrics.ascent)),
                descent: unit(f64::from(metrics.descent)),
                leading: unit(f64::from(metrics.lineGap)).max(0.0),
            },
            face,
            font,
            covered: RefCell::default(),
        }))
    }

    fn first(&self, families: &[String], variant: Variant) -> Option<Rc<Face>> {
        families.iter().find_map(|family| {
            self.face(&FaceKey {
                family: family.clone(),
                variant,
            })
        })
    }

    fn any(&self, variant: Variant) -> Option<Rc<Face>> {
        self.first(&candidates("system-ui"), variant)
            .or_else(|| self.first(&self.fonts.families(), variant))
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct ChainKey {
    family: String,
    variant: Variant,
    fallback: Vec<String>,
    locale: Option<String>,
}

pub(crate) struct FontChain {
    pub(crate) primary: Rc<Face>,
    pub(crate) locale: Vec<u16>,
    named: Vec<Rc<Face>>,
    variant: Variant,
    picks: RefCell<HashMap<String, Rc<Face>>>,
}

impl FontChain {
    pub(crate) fn face_for(&self, grapheme: &str) -> Rc<Face> {
        if self.primary.covers(grapheme) {
            return Rc::clone(&self.primary);
        }
        if let Some(face) = self.picks.borrow().get(grapheme) {
            return Rc::clone(face);
        }
        let face = self
            .named
            .iter()
            .find(|face| face.covers(grapheme))
            .cloned()
            .or_else(|| self.system_face(grapheme))
            .unwrap_or_else(|| Rc::clone(&self.primary));
        let mut picks = self.picks.borrow_mut();
        if picks.len() >= PICK_CACHE_LIMIT {
            picks.clear();
        }
        picks.insert(grapheme.to_owned(), Rc::clone(&face));
        face
    }

    fn system_face(&self, grapheme: &str) -> Option<Rc<Face>> {
        let library = library()?;
        let text: Vec<u16> = grapheme.encode_utf16().collect();
        let font =
            library
                .writer
                .fallback_font(&text, &self.locale, &message_font(), self.variant)?;
        library.face(&FaceKey {
            family: font.family()?,
            variant: self.variant,
        })
    }
}

pub(crate) fn chain(style: &TextStyle) -> Option<Rc<FontChain>> {
    let library = library()?;
    let key = ChainKey {
        family: style.family.clone(),
        variant: Variant {
            weight: u32::from(style.weight.0),
            italic: style.slant == FontSlant::Italic,
        },
        fallback: style.fallback.clone(),
        locale: style.locale.clone(),
    };
    if let Some(chain) = library.chains.borrow().get(&key) {
        return Some(Rc::clone(chain));
    }
    let named: Vec<Rc<Face>> = key
        .fallback
        .iter()
        .filter_map(|family| library.first(&candidates(family), key.variant))
        .collect();
    let primary = library
        .first(&candidates(&key.family), key.variant)
        .or_else(|| named.first().cloned())
        .or_else(|| library.any(key.variant))?;
    let locale = key.locale.clone().unwrap_or_else(user_locale);
    let chain = Rc::new(FontChain {
        primary,
        locale: wide(&locale),
        named,
        variant: key.variant,
        picks: RefCell::default(),
    });
    let mut chains = library.chains.borrow_mut();
    if chains.len() >= CHAIN_CACHE_LIMIT {
        chains.clear();
    }
    chains.insert(key, Rc::clone(&chain));
    Some(chain)
}
