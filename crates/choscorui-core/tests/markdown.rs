use choscorui_core::{
    BlockAlignment, BlockKind, ListNumbers, MarkdownPart, RichDocument, find_text, read_markdown,
};

fn outline(source: &str) -> Vec<String> {
    read_markdown(source)
        .into_iter()
        .flat_map(|part| match part {
            MarkdownPart::Text(document) => document
                .blocks()
                .iter()
                .map(|block| format!("{:?}{}:{}", block.kind, block.level, block.text()))
                .collect(),
            MarkdownPart::Table(table) => {
                let text = |cells: &[RichDocument]| -> String {
                    let cells: Vec<String> = cells.iter().map(RichDocument::plain_text).collect();
                    cells.join("|")
                };
                let rows: Vec<String> = table.rows.iter().map(|row| text(row)).collect();
                vec![format!(
                    "table {} / {}",
                    text(&table.header),
                    rows.join(" / ")
                )]
            }
            MarkdownPart::Rule => vec!["rule".to_owned()],
        })
        .collect()
}

#[test]
fn reading_joins_soft_lines_and_drops_blank_ones() {
    assert_eq!(
        outline("# Title\nfirst\nline\n\nsecond\n\n- one\n  more\n  - deep\n- two\n\n> a\nb"),
        [
            "Heading(1)0:Title",
            "Paragraph0:first line",
            "Paragraph0:second",
            "Bullet0:one more",
            "Bullet1:deep",
            "Bullet0:two",
            "Quote0:a b",
        ]
    );
}

#[test]
fn reading_keeps_code_as_written_and_finds_rules() {
    assert_eq!(
        outline("```rust\n# no\n\n  a | b\n```\n\n---\nend\n```\nopen"),
        [
            "Code0:# no",
            "Code0:",
            "Code0:  a | b",
            "rule",
            "Paragraph0:end",
            "Code0:open",
        ]
    );
}

#[test]
fn a_table_fills_short_rows_and_keeps_escaped_bars() {
    let source = "| A | B |\n|:-:|--:|\n| **x** | a \\| b |\n| only |\nafter";
    assert_eq!(
        outline(source),
        ["table A|B / x|a | b / only|", "Paragraph0:after"]
    );
    let MarkdownPart::Table(table) = &read_markdown(source)[0] else {
        panic!("the first part is a table");
    };
    assert_eq!(
        table.alignments,
        [BlockAlignment::Center, BlockAlignment::End]
    );
    assert!(table.rows[0][0].blocks()[0].runs()[0].format.bold);
    assert_eq!(outline("a | b\nplain"), ["Paragraph0:a | b plain"]);
}

#[test]
fn an_underscore_inside_a_word_is_text() {
    let document = RichDocument::from_markdown("snake_case_name and _slanted_");
    assert_eq!(document.plain_text(), "snake_case_name and slanted");
    let runs = document.blocks()[0].runs();
    assert!(runs.last().unwrap().format.italic && !runs[0].format.italic);
}

#[test]
fn nested_lists_number_each_level_and_survive_a_round_trip() {
    let source = "1. a\n  1. b\n  2. c\n2. d\n  1. e";
    let document = RichDocument::from_markdown(source);
    assert_eq!(document.to_markdown(), source);
    let mut numbers = ListNumbers::default();
    let shown: Vec<usize> = document.blocks().iter().map(|b| numbers.next(b)).collect();
    assert_eq!(shown, [1, 1, 2, 2, 1]);
    assert!(
        document
            .blocks()
            .iter()
            .all(|b| b.kind == BlockKind::Numbered)
    );
}

#[test]
fn a_search_ignores_case_and_returns_source_ranges() {
    assert_eq!(find_text("Ab aB ab", "AB"), [0..2, 3..5, 6..8]);
    assert_eq!(find_text("aaaa", "aa"), [0..2, 2..4]);
    assert_eq!(find_text("Tiếng Việt", "việt").first(), Some(&(8..14)));
    assert_eq!(find_text("İx", "x").first(), Some(&(2..3)));
    assert!(find_text("text", "").is_empty());
    assert!(find_text("ab", "abc").is_empty());
}
