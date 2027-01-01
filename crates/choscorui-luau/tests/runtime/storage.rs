use crate::harness::App;
use crate::sandbox::{LIBRARIES, Sandbox};
use choscorui_luau::{Kind, Runtime};
use std::fs;
use std::time::{Duration, Instant};

const OPEN: &str = r#"
local db = sqlite.open(path.join(root, "app.db"))
db:migrate({ "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT UNIQUE, data ANY)" })
"#;

#[test]
fn rows_keep_their_types_and_parameters_are_never_sql() {
    let results: Vec<String> = Sandbox::open(&[])
        .run(&format!(
            r#"{OPEN}
            local hostile = "'); DROP TABLE items; --"
            local first = db:execute("INSERT INTO items (name, data) VALUES (?, ?)", {{ hostile, buffer.fromstring("\0\xff") }})
            db:execute("INSERT INTO items (name, data) VALUES (:name, :data)", {{ name = "b", data = 1.5 }})
            db:execute("INSERT INTO items (name, data) VALUES (?, ?)", {{ "c", sqlite.null }})
            local rows = db:query("SELECT * FROM items ORDER BY id")
            return {{
                tostring(first.lastId == 1 and first.changes == 1),
                tostring(rows[1].name == hostile), tostring(buffer.len(rows[1].data)),
                tostring(rows[2].data), tostring(rows[3].data),
                tostring(db:first("SELECT * FROM items WHERE id = 9")),
            }}"#
        ))
        .unwrap();
    assert_eq!(results, ["true", "true", "2", "1.5", "nil", "nil"]);
}

#[test]
fn database_faults_have_kinds() {
    let sandbox = Sandbox::open(&[("text.db", "this is not a database at all, only text")]);
    for (body, kind) in [
        (
            "db:execute([[INSERT INTO items (name) VALUES ('a'), ('a')]])",
            Kind::AlreadyExists,
        ),
        ("db:query('SELEC')", Kind::Invalid),
        ("db:query('SELECT 1; SELECT 2')", Kind::Invalid),
        ("db:query('SELECT ?')", Kind::Invalid),
        ("db:query('SELECT ?, ?', { 1, nil, 2 })", Kind::Invalid),
        ("db:query('SELECT :a', { b = 1 })", Kind::Invalid),
        ("db:query('SELECT ?', { '\\xff' })", Kind::Invalid),
        ("db:query('SELECT 9007199254740993')", Kind::Invalid),
        ("db:execute('BEGIN')", Kind::Permission),
        ("db:close() db:query('SELECT 1')", Kind::Invalid),
        ("db:migrate({})", Kind::Invalid),
        (
            "db:transaction(function() db:query('SELECT 1') end)",
            Kind::Invalid,
        ),
        ("sqlite.open(path.join(root, 'text.db'))", Kind::Invalid),
        (
            "sqlite.open(path.join(root, '..', 'outside.db'))",
            Kind::Permission,
        ),
    ] {
        assert_eq!(sandbox.kind(&format!("{OPEN}{body}")), kind, "{body}");
    }
}

#[test]
fn sql_cannot_reach_files_outside_the_allowed_folder() {
    let sandbox = Sandbox::open(&[]);
    let outside = std::env::temp_dir().join(format!("choscorui-escape-{}.db", std::process::id()));
    let target = outside.to_str().unwrap();
    for sql in [
        format!("ATTACH '{target}' AS other"),
        format!("ATTACH ('{target}' || '') AS other"),
        format!("VACUUM INTO '{target}'"),
        format!("VACUUM INTO ('{target}' || '')"),
        "PRAGMA temp_store_directory = '/'".to_owned(),
        "SELECT load_extension('x')".to_owned(),
    ] {
        sandbox.kind(&format!("{OPEN}db:execute([==[{sql}]==])"));
        assert!(!outside.exists(), "{sql}");
    }
    sandbox.run::<()>(&format!("{OPEN}db:compact()")).unwrap();
}

#[test]
fn a_transaction_is_kept_whole_or_not_at_all() {
    let counts: Vec<u32> = Sandbox::open(&[])
        .run(&format!(
            r#"{OPEN}
            local counts = {{}}
            local function insert(target, name)
                target:execute("INSERT INTO items (name) VALUES (?)", {{ name }})
            end
            local function count()
                table.insert(counts, db:first("SELECT count(*) AS n FROM items").n)
            end
            local value = db:transaction(function(tx)
                insert(tx, "a")
                return 7
            end)
            assert(value == 7)
            count()
            local ok, failure = pcall(function()
                db:transaction(function(tx)
                    insert(tx, "b")
                    error("stop", 0)
                end)
            end)
            assert(not ok and failure == "stop")
            count()
            local work = task.spawn(function()
                db:transaction(function(tx)
                    insert(tx, "c")
                    table.insert(counts, 100)
                    task.sleep(60)
                end)
            end)
            while #counts < 3 do
                task.sleep(0.001)
            end
            work:cancel()
            count()
            local works = {{}}
            for index = 1, 20 do
                works[index] = function()
                    db:transaction(function(tx)
                        local n = tx:first("SELECT count(*) AS n FROM items").n
                        insert(tx, `n{{n}}`)
                    end)
                end
            end
            task.all(works)
            count()
            return counts"#
        ))
        .unwrap();
    assert_eq!(counts, [1, 1, 100, 1, 21]);
}

#[test]
fn a_failed_migration_changes_nothing_and_a_fixed_one_continues() {
    let names: Vec<String> = Sandbox::open(&[])
        .run(
            r#"
            local file = path.join(root, "app.db")
            local db = sqlite.open(file)
            local one = "CREATE TABLE one (id INTEGER)"
            db:migrate({ one })
            assert(not pcall(db.migrate, db, { one, "CREATE TABLE two (id INTEGER)", "CREATE TABLE" }))
            assert(#db:query("SELECT name FROM sqlite_schema") == 1)
            db:close()
            db = sqlite.open(file)
            db:migrate({ one, "CREATE TABLE two (id INTEGER); CREATE TABLE three (id INTEGER)" })
            local names = {}
            for _, row in db:query("SELECT name FROM sqlite_schema ORDER BY name") do
                table.insert(names, row.name)
            end
            return names
            "#,
        )
        .unwrap();
    assert_eq!(names, ["one", "three", "two"]);
}

#[test]
fn cancelling_a_long_query_frees_the_database() {
    let started = Instant::now();
    Sandbox::open(&[])
        .run::<()>(
            r#"
            local db = sqlite.memory()
            local endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n"
            local ok, failure = pcall(task.timeout, 0.05, function()
                return db:query(endless)
            end)
            assert(not ok and failure.kind == "timeout")
            db:query("SELECT 1")
            "#,
        )
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_watcher_reports_changed_files_until_it_is_closed() {
    let sandbox = Sandbox::open(&[("deep/old.txt", "old")]);
    let root = sandbox.folder.path().clone();
    let task = sandbox.start(
        r#"
        local watcher = watch.open(root)
        fs.write(path.join(root, "ready"), "")
        local seen = false
        while not seen do
            for _, changed in watcher:next() or {} do
                seen = seen or changed == path.join(root, "deep", "new.txt")
            end
        end
        local waiting = task.spawn(function()
            return watcher:next() == nil
        end)
        watcher:close()
        while waiting:status() == "running" do
            task.sleep(0.001)
        end
        return waiting:await()
        "#,
    );
    while !root.join("ready").exists() {
        sandbox.app.wait();
    }
    fs::write(root.join("deep/new.txt"), "new").unwrap();
    assert!(sandbox.app.finish::<bool>(&task).unwrap());
    assert_eq!(
        sandbox.kind("watch.open(path.join(root, 'none'))"),
        Kind::NotFound
    );
}

#[test]
fn secrets_need_an_app_identifier() {
    assert_eq!(
        Sandbox::open(&[]).kind("secrets.get('token')"),
        Kind::Invalid
    );
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn secrets_round_trip_through_the_system_store() {
    let identifier = format!("com.choscorui.test-{}", std::process::id());
    let app = App::build(Runtime::builder().identifier(identifier));
    let results: Vec<String> = app
        .run(&format!(
            r#"{LIBRARIES}
            local before = tostring(secrets.get("token"))
            secrets.set("token", "pässword")
            secrets.set("token", "pässword 2")
            local stored = secrets.get("token") :: string
            secrets.remove("token")
            secrets.remove("token")
            return {{ before, stored, tostring(secrets.get("token")) }}"#
        ))
        .unwrap();
    assert_eq!(results, ["nil", "pässword 2", "nil"]);
}

#[cfg(target_os = "linux")]
#[test]
fn secrets_without_a_system_store_fail_clearly() {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return;
    }
    let app = App::build(Runtime::builder().identifier("com.choscorui.test"));
    let failure = app
        .run::<()>(&format!("{LIBRARIES}secrets.get('token')"))
        .unwrap_err();
    assert!(
        matches!(failure.kind, Kind::Unsupported | Kind::System),
        "{failure}"
    );
}
