use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};

const APP: &str = r#"
local ui = require("@choscorui/ui")
local task = require("@choscorui/task")

local function later(work)
	task.spawn(function()
		task.sleep(0.5)
		work()
	end)
end

local started = false
return ui.App({
	title = "Main",
	stayOpen = true,
	menus = { "app", { title = "File", items = { { label = "Go", shortcut = "cmd+g", action = print } } } },
	body = function()
		if started then
			print("main again")
			return ui.Text("again")
		end
		started = true
		later(function()
			local other = ui.openWindow({
				title = "Other",
				modal = true,
				width = 300,
				height = 200,
				onClose = function() print("closing") end,
				body = function()
					ui.onCleanup(function() print("left") end)
					return ui.Text("hello")
				end,
			})
			later(function()
				local now = other.state()
				print("other", now.open, now.visible)
				other.close()
				later(function()
					ui.window.close()
					later(function()
						print("open", other.state().open, ui.window.state().open)
						ui.window.show()
					end)
				end)
			end)
		end)
		return ui.Text("main")
	end,
})
"#;

const DOCUMENTS: &str = r#"
local ui = require("@choscorui/ui")
local task = require("@choscorui/task")

local started = false
local notes
notes = ui.documents({
	types = { "txt" },
	blank = "",
	body = function(document, window)
		if started then
			print("second", document.title())
			return ui.Text("second")
		end
		started = true
		task.spawn(function()
			task.sleep(0.5)
			notes.open([[FILE]])
			task.sleep(0.5)
			print(document.title(), document.content:peek())
			document.replace("new")
			notes.save()
			print(document.isEdited(), #notes.recent())
			notes.create()
			task.sleep(0.5)
			window.close()
			task.sleep(0.5)
			print((pcall(document.title)))
		end)
		return ui.TextEditor("Note", document.content)
	end,
})
return ui.App({ title = "Notes", documents = notes })
"#;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn said_by(name: &str, source: &str) -> Option<(PathBuf, Vec<String>)> {
    let gate = if cfg!(target_os = "macos") {
        "CHOSCORUI_RUN_MACOS_SMOKE"
    } else if cfg!(windows) {
        "CHOSCORUI_RUN_WINDOWS_SMOKE"
    } else {
        "CHOSCORUI_RUN_LINUX_SMOKE"
    };
    std::env::var_os(gate)?;
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("the folder is created");
    let document = folder.join("a.txt");
    std::fs::write(&document, "old").expect("the file is written");
    let source = source.replace("FILE", &document.to_string_lossy());
    let file = folder.join("main.luau");
    std::fs::write(&file, source).expect("the file is written");
    let output = Command::new(env!("CARGO_BIN_EXE_choscorui"))
        .args(["run", "--quit-after", "4000"])
        .arg("--allow-read")
        .arg(&folder)
        .arg("--allow-write")
        .arg(&folder)
        .arg(&file)
        .output()
        .expect("the runner starts");
    let problems = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problems}");
    print!("{problems}");
    let said = String::from_utf8_lossy(&output.stdout);
    Some((folder, said.lines().map(str::to_owned).collect()))
}

#[test]
fn an_app_opens_closes_and_shows_its_windows_again() {
    let Some((_, lines)) = said_by("windows", APP) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "other\ttrue\ttrue",
            "closing",
            "left",
            "open\tfalse\tfalse",
            "main again"
        ]
    );
}

#[test]
fn a_document_app_opens_saves_and_closes_files() {
    let Some((folder, lines)) = said_by("documents", DOCUMENTS) else {
        return;
    };
    assert_eq!(lines, ["a\told", "false\t1", "second\tUntitled", "false"]);
    let saved = std::fs::read(folder.join("a.txt")).expect("the file exists");
    assert_eq!(saved, b"new");
}
