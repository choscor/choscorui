use choscorui_core::{
    Log, LogBuffer, LogFile, LogFileOptions, LogLevel, LogRecord, LogSink, LogValue, user_log_path,
};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("choscorui-log-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn a_record_is_one_line_of_json() {
    let mut record = LogRecord::new(LogLevel::Warn, "app.sync", "read \"a\\b\"\nthen\u{1} é")
        .field("items", 3_usize)
        .field("ms", 1.5)
        .field("lost", f64::NAN)
        .field("retry", true)
        .field("name", "x\ty");
    record.time = UNIX_EPOCH + Duration::from_millis(951_782_400_000 + 3_723_004);
    assert_eq!(
        record.to_json("run-1"),
        concat!(
            r#"{"time":"2000-02-29T01:02:03.004Z","level":"warn","target":"app.sync","#,
            r#""message":"read \"a\\b\"\nthen\u0001 é","run":"run-1","#,
            r#""fields":{"items":3,"ms":1.5,"lost":null,"retry":true,"name":"x\ty"}}"#
        )
    );
}

#[test]
fn each_sink_keeps_only_its_own_levels() {
    let (all, problems) = (LogBuffer::new(8), LogBuffer::new(8));
    let log = Log::new([
        (LogLevel::Debug, Box::new(all.clone()) as Box<dyn LogSink>),
        (LogLevel::Warn, Box::new(problems.clone())),
    ]);
    log.trace("app", "hidden");
    log.debug("app", "detail");
    log.error("app", "broken");
    let messages = |buffer: &LogBuffer| -> Vec<String> {
        buffer.records().into_iter().map(|r| r.message).collect()
    };
    assert_eq!(messages(&all), ["detail", "broken"]);
    assert_eq!(messages(&problems), ["broken"]);
    assert!(log.enabled(LogLevel::Debug) && !log.enabled(LogLevel::Trace));
    assert!(!Log::none().enabled(LogLevel::Error));
    assert_ne!(Log::none().run(), Log::none().run());
}

fn run(path: &std::path::Path, records: &[LogRecord]) -> String {
    let file = LogFile::open(path, LogFileOptions::default()).unwrap();
    let log = Log::new([(LogLevel::Info, Box::new(file) as Box<dyn LogSink>)]);
    for record in records {
        log.write(record);
    }
    log.run().to_owned()
}

#[test]
fn a_crash_report_names_the_last_run_that_did_not_stop() {
    let folder = folder("crash");
    let path = folder.join("app.log");
    let record = |target: &str, message: &str| LogRecord::new(LogLevel::Info, target, message);
    let started = record("choscorui.app", "app started");
    let stopped =
        |panicking: bool| record("choscorui.app", "app stopped").field("panicking", panicking);
    let panic = record("choscorui.panic", "lost \"a\"\nat \\b\u{1}");
    let report = |process: Option<u32>| {
        let file = LogFile::open(&path, LogFileOptions::default()).unwrap();
        let log = Log::new([(LogLevel::Info, Box::new(file) as Box<dyn LogSink>)]);
        log.write(&started);
        let found = log.last_crash(|other| Some(other) == process);
        log.write(&stopped(false));
        found
    };
    assert_eq!(report(None), None, "a first run has no crash");

    let crashed = run(&path, &[started.clone(), panic.clone(), stopped(true)]);
    let found = report(None).unwrap();
    assert_eq!(found.run, crashed);
    assert_eq!(found.panic.as_deref(), Some("lost \"a\"\nat \\b\u{1}"));
    assert_eq!(found.records.len(), 3);
    assert!(found.records[1].contains("choscorui.panic"));
    assert_eq!(report(None), None, "a clean run ends the report");

    run(&path, &[started.clone(), panic, stopped(false)]);
    assert_eq!(report(None), None, "the app continued after this panic");

    let vanish = || run(&path, &[started.clone(), record("app", ",\"run\":\"x\"")]);
    let vanished = vanish();
    let found = report(None).unwrap();
    assert_eq!((found.run, found.panic), (vanished, None));
    assert_eq!(found.records.len(), 2);
    vanish();
    assert_eq!(
        report(Some(std::process::id())),
        None,
        "the other copy still runs"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_buffer_keeps_the_newest_records() {
    let buffer = LogBuffer::new(2);
    let log = Log::new([(LogLevel::Info, Box::new(buffer.clone()) as Box<dyn LogSink>)]);
    for count in 0..5_u32 {
        log.write(&LogRecord::new(LogLevel::Info, "app", "tick").field("count", count));
    }
    let counts: Vec<_> = buffer
        .records()
        .iter()
        .map(|record| record.value("count").cloned())
        .collect();
    assert_eq!(
        counts,
        [Some(LogValue::Integer(3)), Some(LogValue::Integer(4))]
    );
}

#[test]
fn a_sink_that_logs_does_not_recurse() {
    #[derive(Clone)]
    struct Echo {
        log: Arc<OnceLock<Log>>,
        seen: LogBuffer,
    }
    impl LogSink for Echo {
        fn write(&self, run: &str, record: &LogRecord) {
            self.seen.write(run, record);
            if let Some(log) = self.log.get() {
                log.error("echo", "again");
            }
        }
    }
    let echo = Echo {
        log: Arc::default(),
        seen: LogBuffer::new(8),
    };
    let log = Log::new([(LogLevel::Info, Box::new(echo.clone()) as Box<dyn LogSink>)]);
    assert!(echo.log.set(log.clone()).is_ok());
    log.info("app", "first");
    log.info("app", "second");
    assert_eq!(echo.seen.records().len(), 2);
}

#[test]
fn a_file_appends_across_runs_and_rotates_whole_lines() {
    let folder = folder("rotate");
    let path = folder.join("nested/app.log");
    let options = LogFileOptions {
        max_bytes: 400,
        old_files: 2,
    };
    for _ in 0..2 {
        let file = LogFile::open(&path, options).unwrap();
        let log = Log::new([(LogLevel::Info, Box::new(file) as Box<dyn LogSink>)]);
        for _ in 0..8 {
            log.info("app", "a message of some length to fill the file");
        }
    }
    let file = LogFile::open(&path, options).unwrap();
    for kept in [path.clone(), file.old_path(1), file.old_path(2)] {
        let text = std::fs::read_to_string(&kept).unwrap();
        assert!(text.len() <= 400, "{} is too large", kept.display());
        assert!(text.ends_with('\n'));
        assert!(
            text.lines()
                .all(|line| line.starts_with("{\"time\":\"") && line.ends_with('}'))
        );
    }
    assert!(!file.old_path(3).exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn threads_do_not_mix_their_lines() {
    let folder = folder("threads");
    let path = folder.join("app.log");
    let file = LogFile::open(&path, LogFileOptions::default()).unwrap();
    let log = Log::new([(LogLevel::Info, Box::new(file) as Box<dyn LogSink>)]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let log = log.clone();
            scope.spawn(move || (0..50).for_each(|_| log.info("worker", "done")));
        }
    });
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 200);
    assert!(
        text.lines()
            .all(|line| line.starts_with('{') && line.ends_with('}') && line.contains(log.run()))
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn levels_parse_and_bad_app_ids_have_no_path() {
    assert_eq!(" Debug".parse(), Ok(LogLevel::Debug));
    assert!("loud".parse::<LogLevel>().is_err());
    assert_eq!(user_log_path("../escape"), None);
    assert_eq!(user_log_path("a/b"), None);
}
