use crate::comments::{Syntax, find};
use crate::docs::is_allowed;

fn lines(path: &str, source: &str) -> Vec<usize> {
    let syntax = Syntax::of(path).expect("a checked file type");
    find(syntax, source)
        .iter()
        .map(|finding| finding.line)
        .collect()
}

#[test]
fn every_rust_comment_form_is_found() {
    let source = "//! a\n/// b\nfn f() {} // c\n/* d /* e */\n */ fn g() {}\n/** h */\n";
    assert_eq!(lines("a.rs", source), [1, 2, 3, 4, 6]);
}

#[test]
fn safety_notes_are_allowed() {
    for source in [
        "// SAFETY: a\n// b\nunsafe { f() };\n",
        "f(|| {\n    // SAFETY: a\n    unsafe { f() }\n});\n",
        "/// # Safety\n///\n/// a\nunsafe fn f() {}\n",
    ] {
        assert!(lines("a.rs", source).is_empty(), "{source}");
    }
}

#[test]
fn a_safety_note_excuses_no_other_comment() {
    assert_eq!(lines("a.rs", "// a\n// SAFETY: b\n\n// c\n"), [1, 4]);
    assert_eq!(lines("a.rs", "// SAFETY: a\nf(); // b\n// c\n"), [2, 3]);
    assert_eq!(lines("a.rs", "// SAFETY: a\n/// b\n"), [2]);
    assert_eq!(lines("a.rs", "// SAFETY:\n// a\n"), [1, 2]);
    assert_eq!(
        lines(
            "a.rs",
            "/// a\n///\n/// # Safety\n/// b\n/// # Panics\n/// c\n"
        ),
        [1, 2, 5, 6]
    );
    assert_eq!(lines("a.metal", "// SAFETY: a\n"), [1]);
}

#[test]
fn documentation_attributes_are_found() {
    let source = "#![doc = \"a\"]\n#[doc(hidden)]\n#[doc = include_str!(\"b\")]\n#[ doc=\"c\" ]\n";
    assert_eq!(lines("a.rs", source), [1, 3, 4]);
}

#[test]
fn rust_literals_are_not_comments() {
    for source in [
        r#"let a = "https://example.com /* x */";"#,
        r##"let a = r#"a " // b"#;"##,
        r#"let a = br"\"; let b = c"//";"#,
        r#"let a = "\" // b";"#,
        r"let a = ('/', '\'', '\\', '\u{2F}', '→');",
        "let a = \"first\n// second\";",
        "fn f<'a>(a: &'a str) -> &'a str { a }",
        "let r = 1 / 2; let doc = 3;",
    ] {
        assert!(lines("a.rs", source).is_empty(), "{source}");
    }
}

#[test]
fn a_comment_after_a_literal_is_found() {
    for source in [
        r#"let a = "//"; // b"#,
        r##"let a = r#"""#; // b"##,
        r"let a = '\''; // b",
        "let a = '\"'; // b",
        "fn f<'a>() {} // b",
    ] {
        assert_eq!(lines("a.rs", source), [1], "{source}");
    }
}

#[test]
fn shader_comments_are_found() {
    let source = "float a = 1.0 / 2.0;\n/* b */\nfloat c; // d\n";
    assert_eq!(lines("a.metal", source), [2, 3]);
}

#[test]
fn hash_comments_are_found_except_the_shebang() {
    let source = "#!/bin/sh\n# a\nb=${#c} # d\necho \"e # f\" 'g # h'\n  # i\n#!j\n";
    assert_eq!(lines("a.sh", source), [2, 3, 5, 6]);
    assert_eq!(lines("a.toml", "a = \"# b\"\nc = 1 # d\n"), [2]);
    assert_eq!(lines("bench/budgets.txt", "# a\nb <= 1\n"), [1]);
    assert_eq!(lines("bench/budgets-linux.txt", "# a\nb <= 1\n"), [1]);
    assert_eq!(lines("scripts/linux/Dockerfile", "FROM a\n# b\n"), [2]);
    assert_eq!(lines(".gitignore", "a\n# b\n"), [2]);
}

#[test]
fn model_and_proof_comments_are_found() {
    let lean = "import A -- b\n/- c /- d -/\n -/ def e := 1\n/-- f -/\ndef g := \"-- h\"\n";
    assert_eq!(lines("a.lean", lean), [1, 2, 4]);
    assert!(lines("a.lean", "theorem a' : 1 - 1 = 0 := by simp [← b', '\"']\n").is_empty());
    let tla =
        "---- MODULE A ----\nB == x' \\* c\n(* d (* e *)\n*) F == {1} \\ {2}\nG == \"(* h\"\n";
    assert_eq!(lines("a.tla", tla), [2, 3]);
    assert_eq!(lines("a.cfg", "INIT Init\n\\* b\n"), [2]);
}

#[test]
fn translations_may_contain_a_hash() {
    assert_eq!(lines("en.lang", "a = Channel # one\n# b\n"), [2]);
}

#[test]
fn only_a_pinned_action_may_name_its_version() {
    let commit = "3d3c42e5aac5ba805825da76410c181273ba90b1";
    let pinned = format!("- uses: actions/checkout@{commit} # v7.0.1\n");
    assert!(lines("ci.yml", &pinned).is_empty());
    let note = format!("- uses: actions/checkout@{commit} # vendored\n");
    assert_eq!(lines("ci.yml", &note), [1]);
    assert_eq!(lines("ci.yml", "- uses: actions/checkout@v7 # v7\n"), [1]);
}

#[test]
fn only_the_named_documents_are_allowed() {
    for path in [
        "README.md",
        "CONTRIBUTING.md",
        "CLAUDE.md",
        "SECURITY.md",
        ".claude/skills/verify/SKILL.md",
        ".github/pull_request_template.md",
        "crates/choscorui-macos/README.md",
        "crates/choscorui-core/THIRD-PARTY-NOTICES.txt",
        "crates/choscorui/tests/golden/views.txt",
        "crates/choscorui-controls/tests/catalog/files/report.md",
        "bench/budgets-linux.txt",
        "LICENSE-MIT",
        "gallery/src/main.rs",
    ] {
        assert!(is_allowed(path), "{path}");
    }
    for path in [
        "NOTES.md",
        "docs/README.md",
        "docs/guide.MD",
        "crates/choscorui/docs/README.md",
        "crates/choscorui/DESIGN.md",
        "crates/choscorui/tests/golden/notes.md",
        "crates/choscorui-controls/tests/catalog/notes.md",
        ".claude/plan.md",
        "plan.txt",
        "spec.pdf",
    ] {
        assert!(!is_allowed(path), "{path}");
    }
}

#[test]
fn luau_comments_are_found_outside_strings() {
    let source = concat!(
        "local a = \"-- text\" .. '--' .. `-- {a}`\n",
        "local b = [[\n-- long text ]]\n",
        "local c = [==[ ]] -- ]==]\n",
        "local d = list[1] - -2 -- trailing\n",
        "--[[ block\nblock ]] local e = 1\n",
        "--!strict\n",
        "return a --[=[ inline ]=]\n",
    );
    assert_eq!(lines("ui.luau", source), [5, 6, 8, 9]);
}
