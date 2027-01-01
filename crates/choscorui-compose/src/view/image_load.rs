use choscorui_core::{Image, ImageDecoder};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock, Weak};

const WORKERS: usize = 4;

type Fetch = Arc<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>;
type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone)]
#[non_exhaustive]
pub enum ImageSource {
    Image(Image),
    File(PathBuf),
    Bytes(Arc<[u8]>),
    Fetch { key: String, fetch: Fetch },
}

impl ImageSource {
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File(path.into())
    }

    pub fn bytes(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::Bytes(bytes.into())
    }

    pub fn fetch(
        key: impl Into<String>,
        fetch: impl Fn() -> Result<Vec<u8>, String> + Send + Sync + 'static,
    ) -> Self {
        Self::Fetch {
            key: key.into(),
            fetch: Arc::new(fetch),
        }
    }
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Image(a), Self::Image(b)) => a == b,
            (Self::File(a), Self::File(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => Arc::ptr_eq(a, b) || a == b,
            (Self::Fetch { key: a, .. }, Self::Fetch { key: b, .. }) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Debug for ImageSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Image(_) => "ImageSource::Image",
            Self::File(_) => "ImageSource::File",
            Self::Bytes(_) => "ImageSource::Bytes",
            Self::Fetch { .. } => "ImageSource::Fetch",
        })
    }
}

impl From<Image> for ImageSource {
    fn from(image: Image) -> Self {
        Self::Image(image)
    }
}

impl From<&Path> for ImageSource {
    fn from(path: &Path) -> Self {
        Self::File(path.to_owned())
    }
}

pub(super) struct ImageLoad {
    result: Receiver<Result<Image, String>>,
    _wanted: Arc<()>,
}

impl ImageLoad {
    pub(super) fn poll(&self) -> Option<Result<Image, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the loader stopped".to_owned())),
        }
    }
}

fn next_job(jobs: &Mutex<Receiver<Job>>) -> Option<Job> {
    jobs.lock()
        .unwrap_or_else(|held| held.into_inner())
        .recv()
        .ok()
}

fn workers() -> &'static Mutex<Sender<Job>> {
    static WORKERS_QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    WORKERS_QUEUE.get_or_init(|| {
        let (sender, jobs) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        for index in 0..WORKERS {
            let jobs = jobs.clone();
            let _ = std::thread::Builder::new()
                .name(format!("choscorui-image-{index}"))
                .spawn(move || {
                    while let Some(job) = next_job(&jobs) {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                });
        }
        Mutex::new(sender)
    })
}

pub(super) fn decode(source: &ImageSource, decoder: Option<ImageDecoder>) -> Result<Image, String> {
    let decoder = decoder.ok_or("no image decoder is available")?;
    let read;
    let bytes: &[u8] = match source {
        ImageSource::Image(image) => return Ok(image.clone()),
        ImageSource::Bytes(bytes) => bytes,
        ImageSource::File(path) => {
            read = std::fs::read(path).map_err(|error| error.kind().to_string())?;
            &read
        }
        ImageSource::Fetch { fetch, .. } => {
            read = fetch()?;
            &read
        }
    };
    decoder(bytes).map_err(|error| error.to_string())
}

pub(super) fn load(source: &ImageSource, decoder: Option<ImageDecoder>) -> ImageLoad {
    let (sender, result) = channel();
    let wanted = Arc::new(());
    let (source, still_wanted): (_, Weak<()>) = (source.clone(), Arc::downgrade(&wanted));
    let job: Job = Box::new(move || {
        if still_wanted.strong_count() > 0 {
            let _ = sender.send(decode(&source, decoder));
        }
    });
    let _ = workers()
        .lock()
        .unwrap_or_else(|held| held.into_inner())
        .send(job);
    ImageLoad {
        result,
        _wanted: wanted,
    }
}
