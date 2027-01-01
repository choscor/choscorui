use choscorui_luau::Failure;
use std::fmt;

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct Site {
    pub file: String,
    pub line: u32,
}

impl Site {
    pub(crate) fn is_known(&self) -> bool {
        !self.file.is_empty()
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub site: Site,
    pub message: String,
    pub traceback: Option<String>,
}

impl From<&Failure> for Problem {
    fn from(failure: &Failure) -> Self {
        Self {
            severity: Severity::Error,
            site: Site {
                file: failure.file.clone().unwrap_or_default(),
                line: failure
                    .line
                    .and_then(|line| u32::try_from(line).ok())
                    .unwrap_or_default(),
            },
            message: explain(&failure.message),
            traceback: Some(failure.traceback.clone()).filter(|trace| !trace.is_empty()),
        }
    }
}

impl Problem {
    pub(crate) fn error(site: &Site, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            site: site.clone(),
            message: message.into(),
            traceback: None,
        }
    }

    pub(crate) fn warning(site: &Site, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(site, message)
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.site.is_known() {
            write!(f, "{}: ", self.site)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

const READ_ONLY: &str = "attempt to modify a readonly table";
const READ_ONLY_HINT: &str = "attempt to modify a readonly table. A table held by a state is \
     read-only, so that every change updates the view; use state:update(function(draft) ... end) \
     or state:field(\"name\").value = ...";

fn explain(message: &str) -> String {
    message.replace(READ_ONLY, READ_ONLY_HINT)
}

pub(crate) fn closest<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    known
        .into_iter()
        .map(|candidate| (distance(name, candidate), candidate))
        .filter(|(distance, candidate)| *distance <= candidate.len().max(name.len()) / 3)
        .min()
        .map(|(_, candidate)| candidate)
}

pub(crate) fn unknown<'a>(
    what: &str,
    name: &str,
    known: impl IntoIterator<Item = &'a str> + Clone,
) -> String {
    match closest(name, known.clone()) {
        Some(close) => format!("unknown {what} \"{name}\"; did you mean \"{close}\"?"),
        None => {
            let known: Vec<&str> = known.into_iter().collect();
            if known.is_empty() {
                format!("unknown {what} \"{name}\"")
            } else {
                format!(
                    "unknown {what} \"{name}\"; use one of: {}",
                    known.join(", ")
                )
            }
        }
    }
}

fn distance(from: &str, to: &str) -> usize {
    let [from, to]: [Vec<char>; 2] =
        [from, to].map(|text| text.chars().flat_map(char::to_lowercase).collect());
    let mut before: Vec<usize> = Vec::new();
    let mut above: Vec<usize> = (0..=to.len()).collect();
    for (row, left) in from.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, right) in to.iter().enumerate() {
            let replaced = above[column] + usize::from(left != right);
            let mut best = replaced.min(above[column + 1] + 1).min(current[column] + 1);
            if row > 0 && column > 0 && *left == to[column - 1] && from[row - 1] == *right {
                best = best.min(before[column - 1] + 1);
            }
            current.push(best);
        }
        before = std::mem::replace(&mut above, current);
    }
    above[to.len()]
}

#[cfg(test)]
mod tests {
    use super::{closest, distance, unknown};

    #[test]
    fn distance_counts_edits_and_ignores_case() {
        assert_eq!(distance("colour", "color"), 1);
        assert_eq!(distance("Label", "label"), 0);
        assert_eq!(distance("titel", "title"), 1);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn a_suggestion_needs_a_close_name() {
        assert_eq!(closest("dangr", ["primary", "danger"]), Some("danger"));
        assert_eq!(closest("zebra", ["primary", "danger"]), None);
        assert_eq!(
            unknown("font", "zebra", ["title", "body"]),
            "unknown font \"zebra\"; use one of: title, body"
        );
    }
}
