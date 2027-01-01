use super::file::old_path;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const SEARCHED_BYTES: u64 = 512 * 1024;
const KEPT_LINES: usize = 50;
const RUN: &str = ",\"run\":\"";
const STOPPED: &str = "\"target\":\"choscorui.app\",\"message\":\"app stopped\"";
const PANIC: &str = "\"target\":\"choscorui.panic\",\"message\":\"";
const PANICKING: &str = "\"panicking\":true";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrashReport {
    pub run: String,
    pub panic: Option<String>,
    pub records: Vec<String>,
}

fn tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(SEARCHED_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(SEARCHED_BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let whole = match text.split_once('\n') {
        Some((_, rest)) if start > 0 => rest,
        _ => &text,
    };
    Ok(whole.to_owned())
}

fn run_of(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once(RUN)?;
    Some(rest.split_once('"')?.0)
}

fn process_of(run: &str) -> Option<u32> {
    u32::from_str_radix(run.split('-').nth(1)?, 16).ok()
}

fn unescaped(text: &str) -> String {
    let mut plain = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => break,
            '\\' => match characters.next() {
                Some('n') => plain.push('\n'),
                Some('r') => plain.push('\r'),
                Some('t') => plain.push('\t'),
                Some('u') => {
                    let code: String = characters.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&code, 16).ok();
                    plain.extend(code.and_then(char::from_u32));
                }
                Some(other) => plain.push(other),
                None => break,
            },
            other => plain.push(other),
        }
    }
    plain
}

pub(super) fn find(
    path: &Path,
    current: &str,
    is_running: impl FnOnce(u32) -> bool,
) -> Option<CrashReport> {
    let mut text = tail(&old_path(path, 1)).unwrap_or_default();
    text.push_str(&tail(path).unwrap_or_default());
    let mut runs: Vec<&str> = Vec::new();
    for run in text.lines().filter_map(run_of) {
        if run != current && !runs.contains(&run) {
            runs.push(run);
        }
    }
    let run = runs.pop()?;
    if process_of(run).is_some_and(is_running) {
        return None;
    }
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| run_of(line) == Some(run))
        .collect();
    let end = lines.iter().rfind(|line| line.contains(STOPPED));
    if end.is_some_and(|line| !line.contains(PANICKING)) {
        return None;
    }
    let panic = lines
        .iter()
        .rev()
        .find_map(|line| line.split_once(PANIC))
        .map(|(_, message)| unescaped(message));
    Some(CrashReport {
        run: run.to_owned(),
        panic,
        records: lines[lines.len().saturating_sub(KEPT_LINES)..]
            .iter()
            .map(|line| (*line).to_owned())
            .collect(),
    })
}
