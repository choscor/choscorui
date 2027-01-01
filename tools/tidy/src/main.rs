#![forbid(unsafe_code)]

mod comments;
mod docs;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::process::{Command, ExitCode};

struct Finding {
    line: usize,
    message: &'static str,
}

fn repository_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others"])
        .arg("--exclude-standard")
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let listing = String::from_utf8(output.stdout)
        .map_err(|error| format!("a file name is not UTF-8: {error}"))?;
    let mut files: Vec<String> = listing
        .split_terminator('\0')
        .filter(|path| root.join(path).symlink_metadata().is_ok())
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    Ok(files)
}

fn check(root: &Path) -> Result<Vec<String>, String> {
    let mut report = Vec::new();
    for path in repository_files(root)? {
        if !docs::is_allowed(&path) {
            report.push(format!("{path}: document outside the allowed set"));
        }
        let Some(syntax) = comments::Syntax::of(&path) else {
            continue;
        };
        let source = std::fs::read_to_string(root.join(&path))
            .map_err(|error| format!("cannot read {path}: {error}"))?;
        for finding in comments::find(syntax, &source) {
            report.push(format!("{path}:{}: {}", finding.line, finding.message));
        }
    }
    Ok(report)
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match check(&root) {
        Ok(report) if report.is_empty() => ExitCode::SUCCESS,
        Ok(report) => {
            for line in &report {
                eprintln!("{line}");
            }
            eprintln!(
                "{} findings; see \"Comments and documents\" in CONTRIBUTING.md",
                report.len()
            );
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("choscorui-tidy: {error}");
            ExitCode::from(2)
        }
    }
}
