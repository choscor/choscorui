use std::path::Path;
use std::process::Command;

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

#[test]
fn an_app_opens_closes_and_shows_its_windows_again() {
    let gate = if cfg!(target_os = "macos") {
        "CHOSCORUI_RUN_MACOS_SMOKE"
    } else if cfg!(windows) {
        "CHOSCORUI_RUN_WINDOWS_SMOKE"
    } else {
        "CHOSCORUI_RUN_LINUX_SMOKE"
    };
    if std::env::var_os(gate).is_none() {
        return;
    }
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("windows");
    std::fs::create_dir_all(&folder).expect("the folder is created");
    let file = folder.join("main.luau");
    std::fs::write(&file, APP).expect("the file is written");
    let output = Command::new(env!("CARGO_BIN_EXE_choscorui"))
        .args(["run", "--quit-after", "4000"])
        .arg(&file)
        .output()
        .expect("the runner starts");
    let (said, problems) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{problems}");
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines,
        [
            "other\ttrue\ttrue",
            "closing",
            "left",
            "open\tfalse\tfalse",
            "main again"
        ],
        "{problems}"
    );
}
