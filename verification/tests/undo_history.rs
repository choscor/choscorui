use choscorui_core::UndoStack;
use choscorui_verification::traces;

struct Editor {
    history: UndoStack<Vec<usize>>,
    document: Vec<usize>,
}

impl Editor {
    fn apply(&mut self, operation: char, edit: usize) {
        match operation {
            'p' => {
                self.history.push("edit", vec![edit]);
                self.document.push(edit);
            }
            'm' => {
                let merge = |last: &mut Vec<usize>, next: &Vec<usize>| {
                    last.extend(next);
                    true
                };
                self.history.push_merging("edit", vec![edit], merge);
                self.document.push(edit);
            }
            'k' => self.history.break_merge(),
            'b' => self.history.begin_group("edit"),
            'e' => self.history.end_group(),
            'u' => {
                if let Some(group) = self.history.undo() {
                    for entry in group.entries.iter().rev() {
                        let kept = self.document.len() - entry.len();
                        assert_eq!(self.document.split_off(kept), *entry);
                    }
                }
            }
            'r' => {
                if let Some(group) = self.history.redo() {
                    self.document.extend(group.entries.iter().flatten());
                }
            }
            's' => self.history.set_clean(),
            'c' => self.history.clear(),
            _ => panic!("unknown operation {operation}"),
        }
    }

    fn observe(&self) -> String {
        let document: Vec<String> = self.document.iter().map(usize::to_string).collect();
        format!(
            "{} {} {} {} {} [{}]",
            self.history.is_clean(),
            self.history.can_undo(),
            self.history.can_redo(),
            self.history.len(),
            self.history.applied(),
            document.join(",")
        )
    }
}

#[test]
fn undo_stack_follows_the_lean_model() {
    let mut replayed = 0;
    for line in traces("undo_history.txt") {
        let (limit, rest) = line.split_once(' ').unwrap();
        let (operations, expected) = rest.split_once(' ').unwrap();
        let mut editor = Editor {
            history: UndoStack::new(limit.parse().unwrap()),
            document: Vec::new(),
        };
        for (edit, operation) in operations.chars().enumerate() {
            editor.apply(operation, edit);
        }
        assert_eq!(editor.observe(), expected, "limit {limit}: {operations}");
        replayed += 1;
    }
    assert!(replayed > 100_000, "only {replayed} traces");
}
