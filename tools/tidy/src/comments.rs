use crate::Finding;

const COMMENT: &str = "comment";
const DOC_ATTRIBUTE: &str = "documentation attribute";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Rust,
    CLike,
    Hash,
    HashLines,
    Lean,
    Tla,
    Luau,
}

impl Syntax {
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        if name == "Dockerfile" || matches!(path, "bench/budgets.txt" | "bench/budgets-linux.txt") {
            return Some(Self::Hash);
        }
        match name.rsplit_once('.')?.1 {
            "rs" => Some(Self::Rust),
            "c" | "cpp" | "frag" | "glsl" | "h" | "m" | "metal" | "mm" | "vert" | "wgsl" => {
                Some(Self::CLike)
            }
            "bash" | "py" | "sh" | "toml" | "yaml" | "yml" => Some(Self::Hash),
            "lua" | "luau" => Some(Self::Luau),
            "gitattributes" | "gitignore" | "lang" => Some(Self::HashLines),
            "lean" => Some(Self::Lean),
            "cfg" | "tla" => Some(Self::Tla),
            _ => None,
        }
    }
}

pub fn find(syntax: Syntax, source: &str) -> Vec<Finding> {
    match syntax {
        Syntax::Rust => slash_comments(source, true),
        Syntax::CLike => slash_comments(source, false),
        Syntax::Hash => hash_comments(source, true),
        Syntax::HashLines => hash_comments(source, false),
        Syntax::Lean => marked_comments(source, "--", ["/-", "-/"]),
        Syntax::Tla => marked_comments(source, "\\*", ["(*", "*)"]),
        Syntax::Luau => luau_comments(source),
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

fn word_end(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|byte| !is_word(*byte))
        .map_or(bytes.len(), |length| start + length)
}

fn quoted_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while at < bytes.len() && bytes[at] != bytes[start] {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

fn raw_string_end(source: &str, start: usize) -> Option<usize> {
    let rest = &source[start..];
    let body = ["br", "cr", "r"]
        .iter()
        .find_map(|prefix| rest.strip_prefix(prefix))?;
    let hashes = body.bytes().take_while(|byte| *byte == b'#').count();
    let text = body[hashes..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let text_start = source.len() - text.len();
    Some(
        text.find(&close)
            .map_or(source.len(), |at| text_start + at + close.len()),
    )
}

fn block_comment_end(bytes: &[u8], start: usize, [open, close]: [&str; 2], nested: bool) -> usize {
    let mut depth = 1;
    let mut at = start + 2;
    while at < bytes.len() && depth > 0 {
        if nested && bytes[at..].starts_with(open.as_bytes()) {
            depth += 1;
            at += 2;
        } else if bytes[at..].starts_with(close.as_bytes()) {
            depth -= 1;
            at += 2;
        } else {
            at += 1;
        }
    }
    at.min(bytes.len())
}

fn char_or_lifetime_end(source: &str, start: usize) -> usize {
    let mut rest = source[start + 1..].chars();
    match rest.next() {
        Some('\\') => quoted_end(source.as_bytes(), start),
        Some(character) if rest.next() == Some('\'') => start + character.len_utf8() + 2,
        _ => start + 1,
    }
}

#[derive(Clone, Copy)]
struct SafetyNote {
    marker: &'static str,
    last_line: usize,
}

impl SafetyNote {
    fn follow(previous: Option<Self>, line: usize, indent: &str, text: &str) -> Option<Self> {
        if !indent.trim().is_empty() {
            return None;
        }
        let marker = match text.as_bytes() {
            [b'/', b'/', b'/', rest @ ..] if rest.first() != Some(&b'/') => "///",
            [b'/', b'/', rest @ ..] if !matches!(rest.first(), Some(b'/' | b'!')) => "//",
            _ => return None,
        };
        let body = text[marker.len()..].trim();
        let starts = match marker {
            "///" => body == "# Safety",
            _ => body
                .strip_prefix("SAFETY:")
                .is_some_and(|reason| !reason.trim().is_empty()),
        };
        let continues = previous
            .is_some_and(|note| note.marker == marker && note.last_line + 1 == line)
            && !(marker == "///" && body.starts_with("# "));
        (starts || continues).then_some(Self {
            marker,
            last_line: line,
        })
    }
}

fn is_doc_attribute(rest: &str) -> bool {
    let attribute = rest[1..].trim_start();
    let attribute = attribute.strip_prefix('!').unwrap_or(attribute);
    attribute
        .trim_start()
        .strip_prefix('[')
        .and_then(|inner| inner.trim_start().strip_prefix("doc"))
        .is_some_and(|value| value.trim_start().starts_with('='))
}

fn slash_comments(source: &str, rust: bool) -> Vec<Finding> {
    let bytes = source.as_bytes();
    let mut findings = Vec::new();
    let mut safety = None;
    let mut line = 1;
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let mut message = None;
        if bytes[at..].starts_with(b"//") {
            message = Some(COMMENT);
            at = source[at..]
                .find('\n')
                .map_or(bytes.len(), |length| at + length);
        } else if bytes[at..].starts_with(b"/*") {
            message = Some(COMMENT);
            at = block_comment_end(bytes, at, ["/*", "*/"], rust);
        } else if bytes[at] == b'"' {
            at = quoted_end(bytes, at);
        } else if bytes[at] == b'\'' {
            at = if rust {
                char_or_lifetime_end(source, at)
            } else {
                quoted_end(bytes, at)
            };
        } else if is_word(bytes[at]) {
            at = rust
                .then(|| raw_string_end(source, at))
                .flatten()
                .unwrap_or_else(|| word_end(bytes, at));
        } else {
            if rust && bytes[at] == b'#' && is_doc_attribute(&source[at..]) {
                message = Some(DOC_ATTRIBUTE);
            }
            at += 1;
        }
        if message == Some(COMMENT) && rust {
            let indent = source[..start].rsplit('\n').next().unwrap_or_default();
            safety = SafetyNote::follow(safety, line, indent, &source[start..at]);
        }
        let is_safety = message == Some(COMMENT) && safety.is_some();
        if let Some(message) = message.filter(|_| !is_safety) {
            findings.push(Finding { line, message });
        }
        line += bytes[start..at]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
    }
    findings
}

fn marked_comments(source: &str, line_mark: &str, block: [&str; 2]) -> Vec<Finding> {
    let bytes = source.as_bytes();
    let mut findings = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if bytes[at..].starts_with(line_mark.as_bytes()) {
            at += source[at..].find('\n').unwrap_or(source.len() - at);
        } else if bytes[at..].starts_with(block[0].as_bytes()) {
            at = block_comment_end(bytes, at, block, true);
        } else {
            at = match bytes[at] {
                b'"' => quoted_end(bytes, at),
                b'\'' => char_or_lifetime_end(source, at),
                _ => at + 1,
            };
            continue;
        }
        findings.push(Finding {
            line: 1 + bytes[..start].iter().filter(|byte| **byte == b'\n').count(),
            message: COMMENT,
        });
    }
    findings
}

fn luau_comments(source: &str) -> Vec<Finding> {
    let bytes = source.as_bytes();
    let mut findings = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if bytes[at..].starts_with(b"--") {
            findings.push(Finding {
                line,
                message: COMMENT,
            });
            at = long_bracket_end(source, at + 2).unwrap_or_else(|| {
                source[at..]
                    .find('\n')
                    .map_or(bytes.len(), |length| at + length)
            });
        } else if matches!(bytes[at], b'"' | b'\'' | b'`') {
            at = quoted_end(bytes, at);
        } else {
            at = long_bracket_end(source, at).unwrap_or(at + 1);
        }
        line += bytes[start..at]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
    }
    findings
}

fn long_bracket_end(source: &str, start: usize) -> Option<usize> {
    let inner = source.get(start..)?.strip_prefix('[')?;
    let level = inner.bytes().take_while(|byte| *byte == b'=').count();
    inner.get(level..)?.strip_prefix('[')?;
    let close = format!("]{}]", "=".repeat(level));
    Some(
        source[start..]
            .find(&close)
            .map_or(source.len(), |length| start + length + close.len()),
    )
}

fn hash_comments(source: &str, trailing: bool) -> Vec<Finding> {
    source
        .lines()
        .enumerate()
        .filter(|(index, line)| {
            let text = line.trim_start();
            if text.starts_with('#') {
                return !(*index == 0 && line.starts_with("#!"));
            }
            trailing && has_trailing_comment(line)
        })
        .map(|(index, _)| Finding {
            line: index + 1,
            message: COMMENT,
        })
        .collect()
}

fn has_trailing_comment(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut quote = None;
    let mut at = 0;
    while at < bytes.len() {
        let previous = at.checked_sub(1).map_or(b' ', |index| bytes[index]);
        match (quote, bytes[at]) {
            (Some(b'"'), b'\\') => at += 1,
            (Some(open), byte) if byte == open => quote = None,
            (None, byte @ (b'"' | b'\'')) if !is_word(previous) => quote = Some(byte),
            (None, b'#') if previous.is_ascii_whitespace() => {
                return !is_action_version(&line[..at], &line[at..]);
            }
            _ => {}
        }
        at += 1;
    }
    false
}

fn is_action_version(code: &str, comment: &str) -> bool {
    let pinned = code.contains("uses:")
        && code.trim_end().rsplit_once('@').is_some_and(|(_, commit)| {
            commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
    let version = comment.trim_start_matches('#').trim();
    pinned
        && version.strip_prefix('v').is_some_and(|number| {
            !number.is_empty()
                && number
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
        })
}
