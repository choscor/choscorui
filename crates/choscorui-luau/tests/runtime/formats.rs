use crate::harness::App;
use crate::sandbox::Sandbox;
use choscorui_luau::mlua::FromLuaMulti;
use choscorui_luau::{Field, Kind, Level, Runtime};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Write;
use std::rc::Rc;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn eval<R: FromLuaMulti>(body: &str) -> R {
    Sandbox::open(&[])
        .run(body)
        .unwrap_or_else(|failure| panic!("{failure}\n{body}"))
}

#[test]
fn toml_and_yaml_keep_types_dates_and_empty_lists() {
    let results: Vec<String> = eval(
        r#"
        local document = toml.decode("when = 2026-01-02T03:04:05Z\nlist = []\n[server]\nport = 80\nrate = 1.5\n")
        local copy = toml.decode(toml.encode(document))
        local settings = yaml.decode("name: 'on'\nlist: []\nnone: ~\nitems:\n  - 1\n  - {a: true}\n")
        local again = yaml.decode(yaml.encode(settings))
        return { json.encode(copy), json.encode(again) }
        "#,
    );
    assert_eq!(
        results,
        [
            r#"{"list":[],"server":{"port":80,"rate":1.5},"when":"2026-01-02T03:04:05Z"}"#,
            r#"{"items":[1,{"a":true}],"list":[],"name":"on","none":null}"#,
        ]
    );
}

#[test]
fn csv_quotes_fields_and_maps_named_columns() {
    let results: Vec<String> = eval(
        r#"
        local text = csv.encodeRows({ "name", "note" }, {
            { name = "a,b", note = 'say "hi"' },
            { name = "line\nbreak", note = 3 },
            { name = "empty" },
        })
        local rows = csv.decodeRows(text)
        local other = csv.decode("x;y\n1;2\n", { separator = ";" })
        return { text, rows[1].note, rows[2].name, rows[3].note, other[2][2] }
        "#,
    );
    assert_eq!(
        results,
        [
            "name,note\n\"a,b\",\"say \"\"hi\"\"\"\n\"line\nbreak\",3\nempty,\n",
            "say \"hi\"",
            "line\nbreak",
            "",
            "2",
        ]
    );
}

#[test]
fn malformed_documents_are_invalid() {
    let sandbox = Sandbox::open(&[]);
    for body in [
        "toml.decode('a = ')",
        "toml.decode('a = inf')",
        "toml.encode({ 1, 2 })",
        "toml.encode({ a = json.null })",
        "yaml.decode('a: [')",
        "csv.decodeRows('a,b\\n1\\n')",
        "csv.decode('a', { separator = ';;' })",
        "archive.gunzip('not gzip')",
        "archive.gunzip(archive.gzip(string.rep('a', 1000)), { maxSize = 999 })",
        "crypto.encrypt('short', 'text')",
        "crypto.decrypt(string.rep('k', 32), 'short')",
        "crypto.deriveKey('password', 'salt')",
    ] {
        assert_eq!(sandbox.kind(body), Kind::Invalid, "{body}");
    }
}

#[test]
fn encryption_detects_a_changed_message_key_or_context() {
    let results: Vec<String> = eval(
        r#"
        local key = crypto.deriveKey("password", "a longer salt")
        assert(key == crypto.deriveKey("password", "a longer salt") and #key == 32)
        local sealed = crypto.encrypt(key, "secret", "context")
        assert(sealed ~= crypto.encrypt(key, "secret", "context"))
        local changed = buffer.fromstring(sealed)
        buffer.writeu8(changed, 14, bit32.bxor(buffer.readu8(changed, 14), 1))
        local function outcome(...)
            local ok, result = pcall(crypto.decrypt, ...)
            return if ok then result else result.kind
        end
        return {
            outcome(key, sealed, "context"),
            outcome(key, sealed),
            outcome(key, changed, "context"),
            outcome(string.rep("k", 32), sealed, "context"),
        }
        "#,
    );
    assert_eq!(results, ["secret", "invalid", "invalid", "invalid"]);
}

#[test]
fn a_folder_survives_a_zip_round_trip() {
    let sandbox = Sandbox::open(&[("in/a.txt", "one"), ("in/deep/b.txt", "two")]);
    fs::create_dir(sandbox.folder.path().join("in/empty")).unwrap();
    let results: Vec<String> = sandbox
        .run(
            r#"
            local packed = path.join(root, "in", "out.zip")
            archive.zip(path.join(root, "in"), packed)
            archive.unzip(packed, path.join(root, "out"))
            return {
                table.concat(archive.list(packed), " "),
                fs.readText(path.join(root, "out", "deep", "b.txt")),
                fs.info(path.join(root, "out", "empty")).kind,
                archive.gunzip(archive.gzip("text\0")),
            }
            "#,
        )
        .unwrap();
    assert_eq!(
        results,
        ["a.txt deep/ deep/b.txt empty/", "two", "folder", "text\0"]
    );
}

#[test]
fn an_archive_cannot_write_outside_its_folder_or_over_its_limit() {
    let sandbox = Sandbox::open(&[]);
    let root = sandbox.folder.path();
    let options = SimpleFileOptions::default();
    for name in ["parent", "link", "large"] {
        let file = File::create(root.join(format!("{name}.zip"))).unwrap();
        let mut writer = ZipWriter::new(file);
        match name {
            "parent" => writer.start_file("../escaped.txt", options).unwrap(),
            "link" => writer.add_symlink("link", "../", options).unwrap(),
            _ => writer.start_file("large.txt", options).unwrap(),
        }
        if name != "link" {
            writer.write_all(&[b'x'; 100]).unwrap();
        }
        writer.finish().unwrap();
    }
    let unzip = |name: &str| {
        sandbox.kind(&format!(
            "archive.unzip(path.join(root, '{name}.zip'), path.join(root, 'out'), {{ maxSize = 99 }})"
        ))
    };
    assert_eq!(unzip("parent"), Kind::Permission);
    assert_eq!(unzip("link"), Kind::Permission);
    assert_eq!(unzip("large"), Kind::Invalid);
    assert!(!root.join("escaped.txt").exists());
    assert!(!root.join("out/link").exists());
}

#[test]
fn log_records_reach_the_host_with_their_fields() {
    let records = Rc::new(RefCell::new(Vec::new()));
    let sink = records.clone();
    let app = App::build(Runtime::builder().on_log(move |record| {
        sink.borrow_mut().push(record.clone());
    }));
    app.run::<()>(
        r#"
        local log = require("@choscorui/log")
        log.debug("start")
        log.error("failed\nfake line", { code = 7 })
        "#,
    )
    .unwrap();
    let records = records.borrow();
    assert_eq!(records[0].level, Level::Debug);
    assert_eq!(records[1].level, Level::Error);
    assert_eq!(records[1].target, "luau.test");
    assert_eq!(records[1].fields, [("code".to_owned(), Field::Number(7.0))]);
    assert!(
        records[1]
            .to_string()
            .ends_with(r"error luau.test failed\nfake line code=7")
    );
    let nested = app
        .run::<()>("require('@choscorui/log').info('a', { b = {} })")
        .unwrap_err();
    assert_eq!(nested.kind, Kind::Invalid);
}
