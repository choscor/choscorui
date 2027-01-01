use crate::harness::{Folder, Running, open_with};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Key, Log, LogBuffer, LogLevel, LogValue};
use choscorui_luau::Permissions;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const SOURCES: [(&str, &str); 4] = [
    (
        "main.luau",
        include_str!("../../examples/repositories/main.luau"),
    ),
    (
        "github.luau",
        include_str!("../../examples/repositories/github.luau"),
    ),
    (
        "store.luau",
        include_str!("../../examples/repositories/store.luau"),
    ),
    (
        "theme.luau",
        include_str!("../../examples/repositories/theme.luau"),
    ),
];
const PATIENCE: Duration = Duration::from_secs(20);

struct GitHub {
    port: u16,
    stars: Arc<AtomicU32>,
}

impl GitHub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        let stars = Arc::new(AtomicU32::new(7));
        let counted = stars.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, counted.load(Ordering::Relaxed));
            }
        });
        Self { port, stars }
    }
}

fn answer(mut stream: TcpStream, stars: u32) {
    let lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let head: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
    let name = head
        .first()
        .and_then(|line| line.strip_prefix("GET /repos/"))
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or_default();
    let (status, body) = match name {
        "luau-lang/luau" | "choscor/choscorui" if stars > 0 => (
            "200 OK",
            format!(
                "{{\"full_name\":\"{name}\",\"description\":null,\"stargazers_count\":{stars},\"open_issues_count\":2,\"pushed_at\":\"2020-01-01T00:00:00Z\"}}"
            ),
        ),
        "luau-lang/luau" => ("503 Service Unavailable", String::new()),
        _ => ("404 Not Found", String::new()),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn start(github: &GitHub, data: &Path, log: Log) -> Running {
    let config = format!(
        "return {{ api = \"http://127.0.0.1:{}\", file = function(): string return {:?} end }}",
        github.port,
        data.join("saved/list.json").to_string_lossy()
    );
    let folder = Folder::with(&SOURCES);
    folder.write("config.luau", &config);
    let permissions = Permissions::none()
        .allow_host("127.0.0.1")
        .allow_read(data)
        .allow_write(data);
    open_with(folder, |app| app.permissions(permissions).log(log)).expect("the app opens")
}

#[track_caller]
fn wait_for(app: &mut Running, text: &str) {
    let start = Instant::now();
    while busy(app) || !app.texts().iter().any(|shown| shown.contains(text)) {
        assert!(
            start.elapsed() < PATIENCE,
            "{text:?} does not show: {:?}",
            app.texts()
        );
        std::thread::sleep(Duration::from_millis(2));
        app.ui.update();
    }
}

fn busy(app: &mut Running) -> bool {
    let button = app.node("Add");
    let node = app.host().semantic(button).expect("a semantic node");
    node.state.disabled
}

fn add(app: &mut Running, name: &str) {
    app.type_into("Repository", name);
    app.key(Key::Enter, ShortcutModifiers::default());
}

#[test]
fn the_repositories_example_follows_saves_and_refreshes() {
    let (github, data) = (GitHub::start(), Folder::with(&[]));
    let mut app = start(&github, &data.0, Log::none());
    wait_for(&mut app, "Add a GitHub repository");
    add(&mut app, "https://github.com/luau-lang/luau");
    wait_for(&mut app, "7 stars, 2 open issues");
    assert!(app.texts().iter().any(|text| text == "luau-lang/luau"));
    add(&mut app, "choscor/choscorui");
    wait_for(&mut app, "choscor/choscorui");
    app.press("Remove choscor/choscorui");
    wait_for(&mut app, "luau-lang/luau");
    app.assert_clean();
    drop(app);

    github.stars.store(8, Ordering::Relaxed);
    let mut again = start(&github, &data.0, Log::none());
    wait_for(&mut again, "8 stars");
    assert!(!again.texts().iter().any(|text| text == "choscor/choscorui"));

    github.stars.store(0, Ordering::Relaxed);
    again.press("Refresh");
    wait_for(&mut again, "GitHub answered with the status 503");
    wait_for(&mut again, "8 stars");
    again.assert_clean();
}

#[test]
fn the_repositories_example_shows_and_logs_a_failure() {
    let (github, data) = (GitHub::start(), Folder::with(&[]));
    let buffer = LogBuffer::new(8);
    let log = Log::new([(LogLevel::Trace, Box::new(buffer.clone()) as _)]);
    let mut app = start(&github, &data.0, log);
    wait_for(&mut app, "Add a GitHub repository");
    add(&mut app, "nobody/nothing");
    wait_for(&mut app, "GitHub has no public repository nobody/nothing");
    let records = buffer.records();
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].level, LogLevel::Warn);
    assert_eq!(records[0].target, "luau.main");
    assert_eq!(
        records[0].value("kind"),
        Some(&LogValue::Text("notFound".to_owned()))
    );
    app.assert_clean();
}
