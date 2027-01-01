use crate::platform;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub struct Usage {
    pub cpu: Duration,
    pub peak_rss: u64,
    pub resident: u64,
    pub footprint: u64,
    pub wakeups: u64,
}

pub fn usage() -> Usage {
    platform::usage()
}

pub fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

pub fn command(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}

pub fn manifest() -> Vec<(String, String)> {
    let dirty = !command("git", &["status", "--porcelain", "--untracked-files=no"]).is_empty();
    let revision = command("git", &["rev-parse", "--short", "HEAD"]);
    let mut lines = platform::machine();
    lines.extend([
        ("rust.version".into(), command("rustc", &["-V"])),
        (
            "git.revision".into(),
            if dirty {
                format!("{revision}-dirty")
            } else {
                revision
            },
        ),
        (
            "build.profile".into(),
            if cfg!(debug_assertions) {
                "debug".into()
            } else {
                "release".into()
            },
        ),
    ]);
    lines
}
