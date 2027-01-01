use crate::harness::{App, Folder};
use choscorui_luau::mlua::FromLuaMulti;
use choscorui_luau::{Failure, Kind, Permissions, Runtime, RuntimeError};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const LIBRARIES: &str = r#"
local errors = require("@choscorui/errors")
local fs = require("@choscorui/fs")
local os = require("@choscorui/os")
local path = require("@choscorui/path")
local process = require("@choscorui/process")
local task = require("@choscorui/task")
"#;

struct Sandbox {
    app: App,
    folder: Folder,
}

impl Sandbox {
    fn new(files: &[(&str, &str)], grant: impl Fn(Permissions, &Path) -> Permissions) -> Self {
        let folder = Folder::with(files);
        fs::create_dir_all(folder.path()).unwrap();
        let permissions = grant(Permissions::none(), folder.path());
        let app = App::build(Runtime::builder().permissions(permissions));
        Self { app, folder }
    }

    fn open(files: &[(&str, &str)]) -> Self {
        Self::new(files, |permissions, root| {
            permissions.allow_read(root).allow_write(root)
        })
    }

    fn run<R: FromLuaMulti>(&self, body: &str) -> Result<R, Failure> {
        let root = self.folder.path().to_str().unwrap();
        let root = format!("local root = [==[{root}]==]\n");
        self.app.run(&format!("{LIBRARIES}{root}{body}"))
    }

    fn kind(&self, body: &str) -> Kind {
        self.run::<()>(body).expect_err(body).kind
    }
}

#[test]
fn files_are_written_read_listed_moved_and_removed() {
    let sandbox = Sandbox::open(&[("old/keep.txt", "keep")]);
    let results: Vec<String> = sandbox
        .run(
            r#"
            local notes = path.join(root, "a", "b")
            local file = path.join(notes, "note.txt")
            fs.createFolder(notes)
            fs.write(file, "one")
            fs.append(file, buffer.fromstring(" two"))
            fs.copy(file, path.join(notes, "copy.txt"))
            fs.move(file, path.join(notes, "moved.txt"))
            local names = {}
            for _, entry in fs.list(notes) do
                table.insert(names, `{entry.name}:{entry.kind}`)
            end
            local info = fs.info(path.join(notes, "moved.txt"))
            local results = {
                table.concat(names, " "), fs.readText(path.join(notes, "copy.txt")),
                buffer.tostring(fs.readBytes(path.join(notes, "moved.txt"))),
                tostring(info.size), tostring(info.modified > 1e9), tostring(fs.exists(file)),
            }
            fs.remove(path.join(root, "a"), { recursive = true })
            table.insert(results, tostring(fs.exists(path.join(root, "a"))))
            return results
            "#,
        )
        .unwrap();
    assert_eq!(
        results,
        [
            "copy.txt:file moved.txt:file",
            "one two",
            "one two",
            "7",
            "true",
            "false",
            "false"
        ]
    );
    assert_eq!(
        fs::read_to_string(sandbox.folder.path().join("old/keep.txt")).unwrap(),
        "keep"
    );
}

#[test]
fn replacing_a_file_leaves_no_draft_behind() {
    let sandbox = Sandbox::open(&[("a.txt", "old")]);
    sandbox
        .run::<()>("for index = 1, 20 do fs.write(path.join(root, 'a.txt'), `new {index}`) end")
        .unwrap();
    let names: Vec<_> = fs::read_dir(sandbox.folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["a.txt"]);
    assert_eq!(
        fs::read_to_string(sandbox.folder.path().join("a.txt")).unwrap(),
        "new 20"
    );
}

#[test]
fn file_problems_have_distinct_kinds() {
    let sandbox = Sandbox::open(&[("a.txt", "a"), ("b.txt", "b"), ("full/c.txt", "c")]);
    fs::write(sandbox.folder.path().join("bytes"), [0xff]).unwrap();
    for (body, kind) in [
        ("fs.readText(path.join(root, 'missing'))", Kind::NotFound),
        ("fs.readText('a.txt')", Kind::Invalid),
        ("fs.readText(path.join(root, 'bytes'))", Kind::Invalid),
        (
            "fs.copy(path.join(root, 'a.txt'), path.join(root, 'b.txt'))",
            Kind::AlreadyExists,
        ),
        (
            "fs.move(path.join(root, 'a.txt'), path.join(root, 'b.txt'))",
            Kind::AlreadyExists,
        ),
        ("fs.remove(path.join(root, 'full'))", Kind::System),
    ] {
        assert_eq!(sandbox.kind(body), kind, "{body}");
    }
}

#[test]
fn an_app_reaches_only_the_folders_it_may_use() {
    let sandbox = Sandbox::new(
        &[("in/a.txt", "a"), ("ro/b.txt", "b"), ("out.txt", "x")],
        |permissions, root| {
            permissions
                .allow_read(root.join("in"))
                .allow_write(root.join("in"))
                .allow_read(root.join("ro"))
        },
    );
    for body in [
        "fs.readText(path.join(root, 'out.txt'))",
        "fs.readText(root .. '/in/../out.txt')",
        "fs.readText(path.join(root, 'in-other'))",
        "fs.write(path.join(root, 'ro', 'b.txt'), '')",
        "fs.remove(path.join(root, 'ro', 'b.txt'))",
        "fs.move(path.join(root, 'ro', 'b.txt'), path.join(root, 'in', 'b.txt'))",
        "fs.copy(path.join(root, 'in', 'a.txt'), path.join(root, 'ro', 'a.txt'))",
        "fs.list(root)",
        "fs.info(path.join(root, 'out.txt'))",
    ] {
        assert_eq!(sandbox.kind(body), Kind::Permission, "{body}");
    }
    sandbox
        .run::<()>(
            "fs.copy(path.join(root, 'ro', 'b.txt'), path.join(root, 'in', 'new', '..', 'b.txt'))",
        )
        .unwrap();
}

#[cfg(unix)]
#[test]
fn a_link_does_not_widen_the_allowed_folders() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new(
        &[("in/a.txt", "a"), ("out/x.txt", "x")],
        |permissions, root| {
            permissions
                .allow_read(root.join("in"))
                .allow_write(root.join("in"))
        },
    );
    let root = sandbox.folder.path();
    symlink(root.join("out"), root.join("in/folder")).unwrap();
    symlink(root.join("out/x.txt"), root.join("in/file")).unwrap();
    symlink(root.join("out/new.txt"), root.join("in/dangling")).unwrap();
    for body in [
        "fs.readText(path.join(root, 'in', 'file'))",
        "fs.readText(path.join(root, 'in', 'folder', 'x.txt'))",
        "fs.write(path.join(root, 'in', 'folder', 'new.txt'), '')",
        "fs.remove(path.join(root, 'in', 'folder', 'x.txt'))",
    ] {
        assert_eq!(sandbox.kind(body), Kind::Permission, "{body}");
    }
    assert!(
        sandbox
            .run::<()>("fs.write(path.join(root, 'in', 'dangling'), '')")
            .is_err()
    );
    assert!(!root.join("out/new.txt").exists());
    sandbox
        .run::<()>("fs.remove(path.join(root, 'in', 'folder'), { recursive = true })")
        .unwrap();
    assert!(root.join("out/x.txt").exists());
}

#[cfg(unix)]
#[test]
fn replacing_a_file_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::open(&[("secret", "a")]);
    let file = sandbox.folder.path().join("secret");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    sandbox
        .run::<()>("fs.write(path.join(root, 'secret'), 'b')")
        .unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn an_identifier_gives_the_app_its_own_folders() {
    let identifier = format!("com.choscorui.test-{}", std::process::id());
    let app = App::build(Runtime::builder().identifier(&identifier));
    let folder: String = app
        .run(&format!(
            r#"{LIBRARIES}
            local file = path.join(os.folder("data"), "state.json")
            fs.createFolder(os.folder("data"))
            fs.write(file, "1")
            return os.folder("data")"#
        ))
        .unwrap();
    assert!(folder.contains(&identifier));
    assert_eq!(
        fs::read_to_string(Path::new(&folder).join("state.json")).unwrap(),
        "1"
    );
    fs::remove_dir_all(folder).unwrap();
    for bad in ["notes", "com..notes", "com/notes.app", "../com.notes"] {
        let built = Runtime::builder().identifier(bad).build();
        assert!(matches!(built, Err(RuntimeError::Identifier(_))), "{bad}");
    }
}

#[test]
fn programs_and_variables_need_permission() {
    let sandbox = Sandbox::new(&[], |permissions, _| permissions.allow_variable("PATH"));
    assert!(
        sandbox
            .run::<bool>("return os.variable('PATH') ~= nil")
            .unwrap()
    );
    assert_eq!(sandbox.kind("os.variable('HOME')"), Kind::Permission);
    assert_eq!(sandbox.kind("process.run('rustc')"), Kind::Permission);
    assert_eq!(sandbox.kind("process.start('rustc')"), Kind::Permission);
}

#[test]
fn a_program_returns_its_output_and_exit_code() {
    let sandbox = Sandbox::new(&[], |permissions, _| {
        permissions
            .allow_program("rustc")
            .allow_program("no-such-program")
    });
    let (ok, output, failed, code, problem): (bool, String, bool, i32, bool) = sandbox
        .run(
            r#"
            local good = process.run("rustc", { arguments = { "--version" } })
            local bad = process.run("rustc", { arguments = { "--crate-type", "a b" } })
            return good.ok, good.output, bad.ok, bad.code, #bad.errors > 0
            "#,
        )
        .unwrap();
    assert!(ok && output.starts_with("rustc "));
    assert!(!failed && code != 0 && problem);
    assert_eq!(
        sandbox.kind("process.run('no-such-program')"),
        Kind::NotFound
    );
}

#[cfg(unix)]
#[test]
fn a_running_program_exchanges_lines_and_large_input() {
    let sandbox = Sandbox::new(&[], |permissions, _| permissions.allow_program("cat"));
    let (first, second, ended, ok, size): (String, String, bool, bool, usize) = sandbox
        .run(
            r#"
            local cat = process.start("cat", { input = "one\n" })
            local first = cat:readLine()
            cat:write("two")
            cat:closeInput()
            local second = cat:readLine()
            local ended = cat:readLine() == nil
            local echoed = process.run("cat", { input = string.rep("x", 1000000) })
            return first, second, ended, cat:wait().ok, #echoed.output
            "#,
        )
        .unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("one", "two"));
    assert!(ended && ok);
    assert_eq!(size, 1_000_000);
}

#[cfg(unix)]
#[test]
fn stopping_or_cancelling_ends_the_program() {
    let sandbox = Sandbox::new(&[], |permissions, _| permissions.allow_program("sleep"));
    let started = Instant::now();
    let (ok, kind): (bool, String) = sandbox
        .run(
            r#"
            local sleeper = process.start("sleep", { arguments = { "60" } })
            local waiting = task.spawn(function() return sleeper:wait() end)
            task.sleep(0.05)
            sleeper:stop()
            local _, problem = pcall(task.timeout, 0.05, function()
                process.run("sleep", { arguments = { "60" } })
            end)
            return waiting:await().ok, errors.from(problem).kind
            "#,
        )
        .unwrap();
    assert!(!ok);
    assert_eq!(kind, "timeout");
    assert!(started.elapsed() < Duration::from_secs(20));
}
