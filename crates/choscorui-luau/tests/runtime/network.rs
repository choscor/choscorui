use crate::harness::{App, Folder};
use crate::server::{Server, hold, respond};
use choscorui_luau::mlua::FromLuaMulti;
use choscorui_luau::{Failure, Kind, Permissions, Runtime};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tokio_rustls::rustls;

const LIBRARIES: &str = r#"
local errors = require("@choscorui/errors")
local http = require("@choscorui/http")
local socket = require("@choscorui/socket")
local task = require("@choscorui/task")
local websocket = require("@choscorui/websocket")
"#;

fn local() -> Permissions {
    Permissions::none().allow_host("127.0.0.1")
}

fn run<R: FromLuaMulti>(permissions: Permissions, port: u16, body: &str) -> Result<R, Failure> {
    let app = App::build(Runtime::builder().permissions(permissions));
    app.run(&format!(
        "{LIBRARIES}local port = {port}\nlocal base = `http://127.0.0.1:{{port}}`\n{body}"
    ))
}

fn kind(permissions: Permissions, port: u16, body: &str) -> Kind {
    run::<()>(permissions, port, body).expect_err(body).kind
}

#[test]
fn a_request_sends_json_and_reads_the_answer() {
    let server = Server::start(|request, stream| {
        let body = format!("{{\"got\":{}}}", String::from_utf8_lossy(&request.body));
        respond(
            stream,
            "201 Created",
            &["X-Tag: a", "X-Tag: b"],
            body.as_bytes(),
        );
    });
    let (status, ok, tags, name): (u16, bool, String, String) = run(
        local(),
        server.port,
        r#"
        local response = http.post(base .. "/notes", {
            headers = { Authorization = "Bearer 1" },
            json = { name = "é" },
        })
        return response.status, response.ok, response.headers["x-tag"], response:json().got.name
        "#,
    )
    .unwrap();
    assert_eq!(
        (status, ok, tags.as_str(), name.as_str()),
        (201, true, "a, b", "é")
    );
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests[0].line, "POST /notes HTTP/1.1");
    assert_eq!(requests[0].header("authorization"), Some("Bearer 1"));
    assert_eq!(requests[0].header("content-type"), Some("application/json"));
}

#[test]
fn an_error_status_is_an_answer_and_not_a_failure() {
    let server = Server::start(|_, stream| respond(stream, "404 Not Found", &[], b"gone"));
    let (status, ok, body): (u16, bool, String) = run(
        local(),
        server.port,
        "local response = http.get(base) return response.status, response.ok, response.body",
    )
    .unwrap();
    assert_eq!((status, ok, body.as_str()), (404, false, "gone"));
}

#[test]
fn files_and_forms_are_uploaded() {
    let server = Server::start(|_, stream| respond(stream, "200 OK", &[], b""));
    let folder = Folder::with(&[("photo.txt", "pixels")]);
    let file = folder.path().join("photo.txt");
    let permissions = local().allow_read(folder.path());
    run::<()>(
        permissions,
        server.port,
        &format!(
            r#"
            local file = [==[{}]==]
            http.post(base, {{ form = {{ q = "a b" }} }})
            http.request(base, {{ method = "PUT", file = file }})
            http.post(base, {{ parts = {{ {{ name = "title", value = "Sea" }}, {{ name = "photo", file = file }} }} }})
            "#,
            file.display()
        ),
    )
    .unwrap();
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests[0].body, b"q=a+b");
    assert_eq!(
        (requests[1].line.as_str(), requests[1].body.as_slice()),
        ("PUT / HTTP/1.1", b"pixels".as_slice())
    );
    let parts = String::from_utf8_lossy(&requests[2].body);
    assert!(parts.contains("name=\"title\"\r\n\r\nSea"), "{parts}");
    assert!(parts.contains("filename=\"photo.txt\""), "{parts}");
    assert!(parts.contains("pixels"), "{parts}");
}

#[test]
fn hosts_need_permission_even_after_a_redirect() {
    let server = Server::start(|request, stream| {
        let port = request.header("host").unwrap().rsplit(':').next().unwrap();
        let location = format!("Location: http://localhost:{port}/inner");
        respond(stream, "302 Found", &[&location], b"");
    });
    let other = Permissions::none().allow_host("example.com");
    assert_eq!(
        kind(other.clone(), server.port, "http.get(base)"),
        Kind::Permission
    );
    assert_eq!(
        kind(
            other.clone(),
            server.port,
            "socket.connect('127.0.0.1', port)"
        ),
        Kind::Permission
    );
    assert_eq!(
        kind(
            other,
            server.port,
            "websocket.connect(`ws://127.0.0.1:{port}`)"
        ),
        Kind::Permission
    );
    assert!(server.requests.lock().unwrap().is_empty());
    assert_eq!(
        kind(local(), server.port, "http.get(base)"),
        Kind::Permission
    );
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[test]
fn host_rules_match_names_subdomains_and_ports() {
    for (rule, url, allowed) in [
        ("127.0.0.1:1", "http://127.0.0.1:1", true),
        ("127.0.0.1:2", "http://127.0.0.1:1", false),
        ("*", "http://127.0.0.1:1", true),
        ("*.0.0.1", "http://127.0.0.1:1", true),
        ("*0.0.1", "http://127.0.0.1:1", false),
        ("0.0.1", "http://127.0.0.1:1", false),
        ("[::1]", "http://[::1]:1", true),
        ("[::1]:2", "http://[::1]:1", false),
        ("LocalHost", "http://localhost:1", true),
        ("localhost", "http://localhost.evil.test:1", false),
        ("localhost", "http://localhost@evil.test:1", false),
    ] {
        let permissions = Permissions::none().allow_host(rule);
        let found = kind(permissions, 1, &format!("http.get('{url}')"));
        let expected = if allowed {
            Kind::Network
        } else {
            Kind::Permission
        };
        assert_eq!(found, expected, "{rule} {url}");
    }
}

#[test]
fn a_slow_server_times_out_and_cancelling_closes_the_connection() {
    let server = Server::start(|_, stream| hold(stream));
    let started = Instant::now();
    assert_eq!(
        kind(local(), server.port, "http.get(base, { timeout = 0.05 })"),
        Kind::Timeout
    );
    assert_eq!(
        kind(
            local(),
            server.port,
            "task.timeout(0.05, function() return http.get(base) end)"
        ),
        Kind::Timeout
    );
    while server.requests.lock().unwrap().len() < 2 {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_response_over_the_size_limit_is_stopped() {
    let server = Server::start(|_, stream| respond(stream, "200 OK", &[], &[b'x'; 5000]));
    assert_eq!(
        kind(local(), server.port, "http.get(base, { maxSize = 4999 })"),
        Kind::Network
    );
    run::<()>(local(), server.port, "http.get(base, { maxSize = 5000 })").unwrap();
}

#[test]
fn a_stream_delivers_lines_before_the_response_ends() {
    let server = Server::start(|_, stream| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 13\r\n\r\none\r\ntw");
        thread::sleep(Duration::from_millis(30));
        let _ = stream.write_all(b"o\n\nend");
    });
    let lines: Vec<String> = run(
        local(),
        server.port,
        r#"
        local stream = http.open(base)
        local lines = {}
        for line in function() return stream:readLine() end do
            table.insert(lines, line)
        end
        return lines
        "#,
    )
    .unwrap();
    assert_eq!(lines, ["one", "two", "", "end"]);
}

#[test]
fn a_download_reports_progress_and_an_incomplete_one_leaves_nothing() {
    let server = Server::start(|request, stream| {
        if request.line.contains("broken") {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\nhalf");
        } else if request.line.contains("missing") {
            respond(stream, "404 Not Found", &[], b"error page");
        } else {
            respond(stream, "200 OK", &[], &[b'x'; 300_000]);
        }
    });
    let folder = Folder::with(&[("old.bin", "old")]);
    let permissions = local().allow_write(folder.path());
    let root = folder.path().display();
    let (received, total): (usize, usize) = run(
        permissions.clone(),
        server.port,
        &format!(
            r#"
            local last, whole
            http.download(base, [==[{root}]==] .. "/new.bin", {{
                onProgress = function(received, total) last, whole = received, total end,
            }})
            return last, whole
            "#
        ),
    )
    .unwrap();
    assert_eq!((received, total), (300_000, 300_000));
    for page in ["broken", "missing"] {
        let body = format!("http.download(base .. '/{page}', [==[{root}]==] .. '/old.bin')");
        assert_eq!(kind(permissions.clone(), server.port, &body), Kind::Network);
    }
    let mut names: Vec<_> = fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["new.bin", "old.bin"]);
    assert_eq!(fs::read(folder.path().join("old.bin")).unwrap(), b"old");
}

#[test]
fn a_certificate_that_the_system_does_not_trust_is_refused() {
    let issued = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
    let key =
        rustls::pki_types::PrivateKeyDer::try_from(issued.signing_key.serialize_der()).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![issued.cert.der().clone()], key)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut session = rustls::ServerConnection::new(config.clone()).unwrap();
            while session.is_handshaking() && session.complete_io(&mut stream).is_ok() {}
            let _ = session
                .writer()
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
            let _ = session.complete_io(&mut stream);
        }
    });
    for body in [
        "http.get(`https://localhost:{port}`)",
        "websocket.connect(`wss://localhost:{port}`)",
        "socket.connect('localhost', port, { secure = true })",
    ] {
        let permissions = Permissions::none().allow_host("localhost");
        let failure = run::<()>(permissions, port, body).expect_err(body);
        assert_eq!(failure.kind, Kind::Network, "{failure}");
        assert!(failure.message.contains("certificate"), "{failure}");
    }
}

#[test]
fn a_websocket_exchanges_text_and_bytes_until_it_closes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut server = tokio_tungstenite::tungstenite::accept(stream).unwrap();
        while let Ok(message) = server.read() {
            if message.is_text() || message.is_binary() {
                let _ = server.send(message);
            }
        }
    });
    let results: Vec<String> = run(
        local(),
        port,
        r#"
        local connection = websocket.connect(`ws://127.0.0.1:{port}/live`)
        local first = task.spawn(function() return connection:receive() end)
        task.sleep(0.02)
        connection:send("héllo")
        connection:sendBytes("\0\1")
        local text = first:await()
        local bytes = connection:receive()
        connection:close()
        local closed = connection:receive()
        local ok, problem = pcall(connection.send, connection, "late")
        return { text, `{typeof(bytes)} {buffer.len(bytes)}`, tostring(closed), errors.from(problem).kind }
        "#,
    )
    .unwrap();
    assert_eq!(results, ["héllo", "buffer 2", "nil", "invalid"]);
}

#[test]
fn sockets_exchange_streams_and_datagrams() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        stream.write_all(text.to_uppercase().as_bytes()).unwrap();
    });
    let (answer, ended, message, matches): (String, bool, String, bool) = run(
        local(),
        port,
        r#"
        local connection = socket.connect("127.0.0.1", port)
        connection:write("ping")
        connection:close()
        local answer = connection:read()
        local first, second = socket.datagrams(), socket.datagrams()
        first:send("127.0.0.1", second.port, "hello")
        local message, _, from = second:receive()
        return answer, connection:read() == nil, message, from == first.port
        "#,
    )
    .unwrap();
    assert_eq!((answer.as_str(), ended), ("PING", true));
    assert_eq!((message.as_str(), matches), ("hello", true));
}
