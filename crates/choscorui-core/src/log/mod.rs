mod crash;
mod file;
mod record;

pub use crash::CrashReport;
pub use file::{LogFile, LogFileOptions, user_log_path};
pub use record::{LogLevel, LogRecord, LogValue};

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub trait LogSink: Send + Sync {
    fn write(&self, run: &str, record: &LogRecord);

    fn path(&self) -> Option<&Path> {
        None
    }
}

struct Sinks {
    run: String,
    entries: Vec<(LogLevel, Box<dyn LogSink>)>,
}

#[derive(Clone)]
pub struct Log(Arc<Sinks>);

thread_local! {
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

struct Writing;

impl Writing {
    fn begin() -> Option<Self> {
        (!WRITING.replace(true)).then_some(Self)
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.set(false);
    }
}

impl Default for Log {
    fn default() -> Self {
        Self::none()
    }
}

impl std::fmt::Debug for Log {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Log")
            .field("run", &self.0.run)
            .field("sinks", &self.0.entries.len())
            .finish()
    }
}

static RUNS: AtomicU64 = AtomicU64::new(0);

fn run_id() -> String {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let count = RUNS.fetch_add(1, Ordering::Relaxed);
    format!("{started:x}-{:x}-{count}", std::process::id())
}

impl Log {
    pub fn new(sinks: impl IntoIterator<Item = (LogLevel, Box<dyn LogSink>)>) -> Self {
        Self(Arc::new(Sinks {
            run: run_id(),
            entries: sinks.into_iter().collect(),
        }))
    }

    pub fn none() -> Self {
        Self::new([])
    }

    pub fn run(&self) -> &str {
        &self.0.run
    }

    pub fn path(&self) -> Option<&Path> {
        self.0.entries.iter().find_map(|(_, sink)| sink.path())
    }

    pub fn last_crash(&self, is_running: impl FnOnce(u32) -> bool) -> Option<CrashReport> {
        crash::find(self.path()?, self.run(), is_running)
    }

    pub fn enabled(&self, level: LogLevel) -> bool {
        self.0.entries.iter().any(|(least, _)| level >= *least)
    }

    pub fn write(&self, record: &LogRecord) {
        let Some(_writing) = Writing::begin() else {
            return;
        };
        for (least, sink) in &self.0.entries {
            if record.level >= *least {
                sink.write(&self.0.run, record);
            }
        }
    }

    pub fn trace(&self, target: &str, message: &str) {
        self.say(LogLevel::Trace, target, message);
    }

    pub fn debug(&self, target: &str, message: &str) {
        self.say(LogLevel::Debug, target, message);
    }

    pub fn info(&self, target: &str, message: &str) {
        self.say(LogLevel::Info, target, message);
    }

    pub fn warn(&self, target: &str, message: &str) {
        self.say(LogLevel::Warn, target, message);
    }

    pub fn error(&self, target: &str, message: &str) {
        self.say(LogLevel::Error, target, message);
    }

    fn say(&self, level: LogLevel, target: &str, message: &str) {
        if self.enabled(level) {
            self.write(&LogRecord::new(level, target, message));
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StderrLog;

impl LogSink for StderrLog {
    fn write(&self, _run: &str, record: &LogRecord) {
        eprintln!("{record}");
    }
}

#[derive(Clone, Debug)]
pub struct LogBuffer {
    capacity: usize,
    records: Arc<Mutex<VecDeque<LogRecord>>>,
}

impl LogBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            records: Arc::default(),
        }
    }

    pub fn records(&self) -> Vec<LogRecord> {
        self.records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}

impl LogSink for LogBuffer {
    fn write(&self, _run: &str, record: &LogRecord) {
        let mut records = self.records.lock().unwrap_or_else(PoisonError::into_inner);
        if records.len() == self.capacity {
            records.pop_front();
        }
        records.push_back(record.clone());
    }
}
