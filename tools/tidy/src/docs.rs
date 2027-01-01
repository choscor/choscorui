const DOCUMENT_EXTENSIONS: &[&str] = &[
    "adoc", "asciidoc", "doc", "docx", "htm", "html", "markdown", "md", "mdx", "odt", "org", "pdf",
    "rst", "rtf", "tex", "txt",
];

const ALLOWED_FILES: &[&str] = &[
    ".github/pull_request_template.md",
    "CLAUDE.md",
    "CONTRIBUTING.md",
    "README.md",
    "SECURITY.md",
    "bench/budgets-linux.txt",
    "bench/budgets.txt",
];

const ALLOWED_CRATE_FILES: &[&str] = &["README.md", "THIRD-PARTY-NOTICES.txt"];

pub fn is_allowed(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let is_document = name.rsplit_once('.').is_some_and(|(_, extension)| {
        DOCUMENT_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
    });
    if !is_document || ALLOWED_FILES.contains(&path) {
        return true;
    }
    if path.starts_with(".claude/skills/") {
        return path.ends_with(".md");
    }
    if path.starts_with("crates/choscorui/tests/golden/") {
        return path.ends_with(".txt");
    }
    if path.starts_with("crates/choscorui-controls/tests/catalog/files/") {
        return true;
    }
    path.strip_prefix("crates/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, file)| ALLOWED_CRATE_FILES.contains(&file))
}
