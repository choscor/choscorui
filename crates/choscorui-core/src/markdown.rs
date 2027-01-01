use crate::{BlockAlignment, RichDocument};

#[derive(Clone, Debug, PartialEq)]
pub enum MarkdownPart {
    Text(RichDocument),
    Table(MarkdownTable),
    Rule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownTable {
    pub header: Vec<RichDocument>,
    pub alignments: Vec<BlockAlignment>,
    pub rows: Vec<Vec<RichDocument>>,
}

#[derive(Default)]
struct Reader {
    parts: Vec<MarkdownPart>,
    lines: Vec<String>,
    open: bool,
}

impl Reader {
    fn finish_text(&mut self) {
        self.open = false;
        if !self.lines.is_empty() {
            let source = std::mem::take(&mut self.lines).join("\n");
            let document = RichDocument::from_markdown(&source);
            self.parts.push(MarkdownPart::Text(document));
        }
    }

    fn push(&mut self, part: MarkdownPart) {
        self.finish_text();
        self.parts.push(part);
    }

    fn line(&mut self, line: &str) {
        if line.trim().is_empty() {
            self.open = false;
        } else if let Some(last) = self.lines.last_mut()
            && self.open
            && !starts_block(line)
        {
            last.push(' ');
            last.push_str(line.trim());
        } else {
            self.lines.push(if starts_block(line) {
                line.trim_end().to_owned()
            } else {
                line.trim().to_owned()
            });
            self.open = !line.trim_start().starts_with('#');
        }
    }
}

pub fn read_markdown(source: &str) -> Vec<MarkdownPart> {
    let mut reader = Reader::default();
    let lines: Vec<&str> = source.lines().collect();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if is_fence(line) {
            reader.open = false;
            let close = (at + 1..lines.len())
                .find(|index| is_fence(lines[*index]))
                .unwrap_or(lines.len());
            let body = lines[at + 1..close].iter().map(|line| (*line).to_owned());
            reader.lines.push("```".to_owned());
            reader.lines.extend(body);
            reader.lines.push("```".to_owned());
            at = close + 1;
        } else if let Some((table, used)) = table(&lines[at..]) {
            reader.push(MarkdownPart::Table(table));
            at += used;
        } else if is_rule(line) {
            reader.push(MarkdownPart::Rule);
            at += 1;
        } else {
            reader.line(line);
            at += 1;
        }
    }
    reader.finish_text();
    reader.parts
}

fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

fn is_rule(line: &str) -> bool {
    let mut marks = line.chars().filter(|c| !c.is_whitespace());
    let Some(first) = marks.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let rest: Vec<char> = marks.collect();
    rest.len() >= 2 && rest.iter().all(|c| *c == first)
}

fn starts_block(line: &str) -> bool {
    let line = line.trim_start();
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    let heading = (1..=6).contains(&hashes) && line[hashes..].starts_with(' ');
    let numbered = line.split_once(". ").is_some_and(|(number, _)| {
        !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
    });
    heading || numbered || ["- ", "* ", "> "].iter().any(|mark| line.starts_with(mark))
}

fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if !line.contains('|') {
        return None;
    }
    let mut cells = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        let cell = cells.last_mut()?;
        match c {
            '|' if escaped => {
                cell.pop();
                cell.push('|');
            }
            '|' => cells.push(String::new()),
            _ => cell.push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    if line.starts_with('|') {
        cells.remove(0);
    }
    if line.ends_with('|') && cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    Some(cells.iter().map(|cell| cell.trim().to_owned()).collect())
}

fn alignment(cell: &str) -> Option<BlockAlignment> {
    let (start, end) = (cell.starts_with(':'), cell.ends_with(':'));
    let dashes = cell.trim_matches(':');
    (!dashes.is_empty() && dashes.bytes().all(|byte| byte == b'-')).then_some(match (start, end) {
        (true, true) => BlockAlignment::Center,
        (false, true) => BlockAlignment::End,
        _ => BlockAlignment::Start,
    })
}

fn table(lines: &[&str]) -> Option<(MarkdownTable, usize)> {
    let header = cells(lines.first()?)?;
    let alignments: Vec<BlockAlignment> = cells(lines.get(1)?)?
        .iter()
        .map(|cell| alignment(cell))
        .collect::<Option<_>>()?;
    if header.len() != alignments.len() {
        return None;
    }
    let fill = |cells: Vec<String>| -> Vec<RichDocument> {
        (0..alignments.len())
            .map(|column| {
                let text = cells.get(column).map_or("", String::as_str);
                let mut document = RichDocument::from_inline_markdown(text);
                document.set_alignment(0, alignments[column]);
                document
            })
            .collect()
    };
    let rows: Vec<Vec<RichDocument>> = lines[2..]
        .iter()
        .map_while(|line| cells(line))
        .map(fill)
        .collect();
    let used = rows.len() + 2;
    let header = fill(header);
    Some((
        MarkdownTable {
            header,
            alignments,
            rows,
        },
        used,
    ))
}
