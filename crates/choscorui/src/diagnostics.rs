use crate::backend;
use choscorui_core::{
    DesktopEvent, Log, LogFile, LogFileOptions, LogLevel, LogRecord, LogSink, StderrLog,
};
use std::path::Path;
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

const LEVEL_VARIABLE: &str = "CHOSCORUI_LOG";
pub(crate) const SLOW_FRAME: Duration = Duration::from_millis(33);
pub(crate) const SLOW_UPDATE: Duration = Duration::from_millis(100);
const QUIET: Duration = Duration::from_secs(5);

static PANIC_LOGS: Mutex<Vec<Log>> = Mutex::new(Vec::new());
static PANIC_HOOK: Once = Once::new();

fn levels(setting: Option<&str>) -> (LogLevel, LogLevel) {
    match setting.and_then(|name| name.parse().ok()) {
        Some(level) => (level, level),
        None => (LogLevel::Info, LogLevel::Warn),
    }
}

pub(crate) fn default_log(path: Option<&Path>) -> Log {
    let setting = std::env::var(LEVEL_VARIABLE).ok();
    let (file_level, console_level) = levels(setting.as_deref());
    let mut sinks: Vec<(LogLevel, Box<dyn LogSink>)> = vec![(console_level, Box::new(StderrLog))];
    let opened = path.map(|path| LogFile::open(path, LogFileOptions::default()));
    let failure = match opened {
        Some(Ok(file)) => {
            sinks.push((file_level, Box::new(file)));
            None
        }
        Some(Err(error)) => Some(error),
        None => None,
    };
    let log = Log::new(sinks);
    if let Some(error) = failure {
        log.write(
            &LogRecord::new(LogLevel::Warn, "choscorui.app", "the log file did not open")
                .field("error", error.to_string()),
        );
    }
    log
}

fn panic_logs() -> std::sync::MutexGuard<'static, Vec<Log>> {
    PANIC_LOGS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn panic_record(info: &std::panic::PanicHookInfo<'_>) -> LogRecord {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic without a text message");
    let thread = std::thread::current();
    let mut record = LogRecord::new(LogLevel::Error, "choscorui.panic", message)
        .field("thread", thread.name().unwrap_or("unnamed"));
    if let Some(location) = info.location() {
        record = record.field("location", location.to_string());
    }
    let backtrace = std::backtrace::Backtrace::capture();
    if backtrace.status() == std::backtrace::BacktraceStatus::Captured {
        record = record.field("backtrace", backtrace.to_string());
    }
    record
}

fn watch_panics(log: &Log) {
    panic_logs().push(log.clone());
    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let logs = panic_logs().clone();
            if !logs.is_empty() {
                let record = panic_record(info);
                for log in &logs {
                    log.write(&record);
                }
            }
            previous(info);
        }));
    });
}

pub(crate) struct Session {
    log: Log,
    started: Instant,
}

impl Session {
    pub(crate) fn start(log: Log) -> Self {
        watch_panics(&log);
        log.write(
            &LogRecord::new(LogLevel::Info, "choscorui.app", "app started")
                .field("choscorui", env!("CARGO_PKG_VERSION"))
                .field("backend", backend::capabilities().backend)
                .field("os", std::env::consts::OS)
                .field("arch", std::env::consts::ARCH)
                .field("debug_build", cfg!(debug_assertions)),
        );
        Self {
            log,
            started: Instant::now(),
        }
    }

    pub(crate) fn log(&self) -> &Log {
        &self.log
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let panicking = std::thread::panicking();
        self.log.write(
            &LogRecord::new(LogLevel::Info, "choscorui.app", "app stopped")
                .field("seconds", self.started.elapsed().as_secs_f64())
                .field("panicking", panicking),
        );
        let mut logs = panic_logs();
        if let Some(index) = logs.iter().position(|log| log.run() == self.log.run()) {
            logs.swap_remove(index);
        }
    }
}

pub(crate) fn desktop_record(event: &DesktopEvent) -> LogRecord {
    let record = |message: &str| LogRecord::new(LogLevel::Debug, "choscorui.desktop", message);
    match event {
        DesktopEvent::Activated => record("activated"),
        DesktopEvent::Deactivated => record("deactivated"),
        DesktopEvent::QuitRequested => record("the system asked to quit"),
        DesktopEvent::Reopen {
            has_visible_windows,
        } => record("reopened").field("has_visible_windows", *has_visible_windows),
        DesktopEvent::OpenFiles(files) => record("asked to open files").field("count", files.len()),
        DesktopEvent::OpenUrls(urls) => record("asked to open URLs").field("count", urls.len()),
        DesktopEvent::NotificationActivated { .. } => record("notification activated"),
        DesktopEvent::NotificationPosted { result: Ok(()), .. } => record("notification posted"),
        DesktopEvent::NotificationPosted {
            result: Err(error), ..
        } => LogRecord::new(
            LogLevel::Warn,
            "choscorui.desktop",
            "a notification was not posted",
        )
        .field("error", error.to_string()),
        DesktopEvent::StatusMenu(_) => record("status menu chosen"),
        DesktopEvent::StatusClicked { .. } => record("status item clicked"),
        DesktopEvent::DockMenu(_) => record("dock menu chosen"),
        DesktopEvent::Sleeping => record("the computer goes to sleep"),
        DesktopEvent::Woke => record("the computer woke"),
        DesktopEvent::Authenticated { granted } => {
            record("the user was asked to authenticate").field("granted", *granted)
        }
        _ => record("other desktop event"),
    }
}

pub(crate) fn milliseconds(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 1e5).round() / 100.0
}

pub(crate) struct Stopwatch {
    last: Instant,
    outside: Duration,
    parts: Vec<(&'static str, Duration)>,
}

impl Stopwatch {
    pub(crate) fn start(outside: Duration) -> Self {
        Self {
            last: Instant::now(),
            outside,
            parts: Vec::with_capacity(5),
        }
    }

    pub(crate) fn lap(&mut self, name: &'static str) {
        self.lap_without(name, self.outside);
    }

    pub(crate) fn lap_without(&mut self, name: &'static str, outside: Duration) {
        let now = Instant::now();
        let waited = outside.saturating_sub(self.outside);
        self.parts
            .push((name, (now - self.last).saturating_sub(waited)));
        self.last = now;
        self.outside = outside;
    }

    pub(crate) fn parts(&self) -> &[(&'static str, Duration)] {
        &self.parts
    }
}

pub(crate) struct SlowWork {
    message: &'static str,
    limit: Duration,
    quiet_until: Option<Duration>,
    unreported: u32,
    worst_unreported: Duration,
}

impl SlowWork {
    pub(crate) fn new(message: &'static str, limit: Duration) -> Self {
        Self {
            message,
            limit,
            quiet_until: None,
            unreported: 0,
            worst_unreported: Duration::ZERO,
        }
    }

    pub(crate) fn observe(
        &mut self,
        now: Duration,
        parts: &[(&'static str, Duration)],
    ) -> Option<LogRecord> {
        let total: Duration = parts.iter().map(|(_, part)| *part).sum();
        if total <= self.limit {
            return None;
        }
        if self.quiet_until.is_some_and(|until| now < until) {
            self.unreported += 1;
            self.worst_unreported = self.worst_unreported.max(total);
            return None;
        }
        self.quiet_until = Some(now + QUIET);
        let mut record = LogRecord::new(LogLevel::Warn, "choscorui.slow", self.message)
            .field("ms", milliseconds(total));
        for (name, part) in parts {
            record = record.field(format!("{name}_ms"), milliseconds(*part));
        }
        let unreported = std::mem::take(&mut self.unreported);
        if unreported > 0 {
            let worst = std::mem::take(&mut self.worst_unreported);
            record = record
                .field("unreported", unreported)
                .field("worst_unreported_ms", milliseconds(worst));
        }
        Some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::{SLOW_FRAME, Session, SlowWork, desktop_record, levels};
    use choscorui_core::{DesktopEvent, Log, LogBuffer, LogLevel, LogSink, LogValue};
    use std::time::Duration;

    const fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    #[test]
    fn the_variable_sets_both_levels_and_a_bad_name_is_ignored() {
        assert_eq!(levels(None), (LogLevel::Info, LogLevel::Warn));
        assert_eq!(levels(Some("loud")), (LogLevel::Info, LogLevel::Warn));
        assert_eq!(levels(Some("trace")), (LogLevel::Trace, LogLevel::Trace));
    }

    #[test]
    fn slow_work_names_its_parts_and_reports_a_burst_once() {
        let mut frames = SlowWork::new("slow frame", SLOW_FRAME);
        assert_eq!(frames.observe(ms(0), &[("layout", ms(33))]), None);
        let first = frames
            .observe(ms(10), &[("layout", ms(30)), ("paint", ms(10))])
            .unwrap();
        assert_eq!(first.value("ms"), Some(&LogValue::Number(40.0)));
        assert_eq!(first.value("paint_ms"), Some(&LogValue::Number(10.0)));
        assert_eq!(first.value("unreported"), None);
        assert_eq!(frames.observe(ms(100), &[("layout", ms(90))]), None);
        assert_eq!(frames.observe(ms(200), &[("layout", ms(50))]), None);
        let next = frames.observe(ms(5010), &[("layout", ms(60))]).unwrap();
        assert_eq!(next.value("unreported"), Some(&LogValue::Integer(2)));
        assert_eq!(
            next.value("worst_unreported_ms"),
            Some(&LogValue::Number(90.0))
        );
    }

    #[test]
    fn a_panic_reaches_the_log_only_while_the_session_lives() {
        let buffer = LogBuffer::new(8);
        let log = Log::new([(LogLevel::Info, Box::new(buffer.clone()) as Box<dyn LogSink>)]);
        let crash = |text: &'static str| {
            std::thread::Builder::new()
                .name("worker".to_owned())
                .spawn(move || panic!("{text}"))
                .unwrap()
                .join()
                .unwrap_err()
        };
        let session = Session::start(log);
        crash("lost the file");
        drop(session);
        crash("after the end");
        let records = buffer.records();
        let messages: Vec<_> = records.iter().map(|r| r.message.as_str()).collect();
        assert_eq!(messages, ["app started", "lost the file", "app stopped"]);
        assert_eq!(
            records[1].value("thread"),
            Some(&LogValue::Text("worker".to_owned()))
        );
        assert!(records[1].value("location").is_some());
    }

    #[test]
    fn desktop_records_leave_out_what_the_user_opened() {
        let record = desktop_record(&DesktopEvent::OpenUrls(vec![
            "https://private.example/token".to_owned(),
        ]));
        assert!(!record.to_json("run").contains("private"));
        assert_eq!(record.value("count"), Some(&LogValue::Integer(1)));
    }
}
