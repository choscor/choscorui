#[derive(Clone, Debug, PartialEq)]
pub struct UndoGroup<T> {
    pub label: String,
    pub entries: Vec<T>,
}

#[derive(Clone, Debug)]
pub struct UndoStack<T> {
    groups: Vec<UndoGroup<T>>,
    applied: usize,
    limit: usize,
    clean: Option<usize>,
    open: Option<(UndoGroup<T>, usize)>,
    mergeable: bool,
}

impl<T> UndoStack<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            groups: Vec::new(),
            applied: 0,
            limit: limit.max(1),
            clean: Some(0),
            open: None,
            mergeable: false,
        }
    }

    pub fn push(&mut self, label: impl Into<String>, entry: T) {
        if let Some((group, _)) = &mut self.open {
            group.entries.push(entry);
            return;
        }
        self.commit(UndoGroup {
            label: label.into(),
            entries: vec![entry],
        });
        self.mergeable = true;
    }

    pub fn push_merging(
        &mut self,
        label: impl Into<String>,
        entry: T,
        merge: impl FnOnce(&mut T, &T) -> bool,
    ) {
        let label = label.into();
        let can_merge = self.open.is_none()
            && self.mergeable
            && self.applied == self.groups.len()
            && self.clean != Some(self.applied);
        if can_merge
            && let Some(last) = self.groups.last_mut()
            && last.label == label
            && let Some(previous) = last.entries.last_mut()
            && merge(previous, &entry)
        {
            return;
        }
        self.push(label, entry);
    }

    pub fn break_merge(&mut self) {
        self.mergeable = false;
    }

    pub fn begin_group(&mut self, label: impl Into<String>) {
        match &mut self.open {
            Some((_, depth)) => *depth += 1,
            None => {
                self.open = Some((
                    UndoGroup {
                        label: label.into(),
                        entries: Vec::new(),
                    },
                    1,
                ));
            }
        }
    }

    pub fn end_group(&mut self) {
        let Some((_, depth)) = &mut self.open else {
            return;
        };
        *depth -= 1;
        if *depth > 0 {
            return;
        }
        let (group, _) = self.open.take().expect("open group");
        if !group.entries.is_empty() {
            self.commit(group);
            self.mergeable = false;
        }
    }

    fn commit(&mut self, group: UndoGroup<T>) {
        self.groups.truncate(self.applied);
        if self.clean.is_some_and(|clean| clean > self.applied) {
            self.clean = None;
        }
        self.groups.push(group);
        self.applied += 1;
        if self.groups.len() > self.limit {
            self.groups.remove(0);
            self.applied -= 1;
            self.clean = match self.clean {
                Some(0) | None => None,
                Some(clean) => Some(clean - 1),
            };
        }
    }

    pub fn undo(&mut self) -> Option<&UndoGroup<T>> {
        if self.open.is_some() || self.applied == 0 {
            return None;
        }
        self.applied -= 1;
        self.mergeable = false;
        self.groups.get(self.applied)
    }

    pub fn redo(&mut self) -> Option<&UndoGroup<T>> {
        if self.open.is_some() || self.applied == self.groups.len() {
            return None;
        }
        self.applied += 1;
        self.mergeable = false;
        self.groups.get(self.applied - 1)
    }

    pub fn can_undo(&self) -> bool {
        self.open.is_none() && self.applied > 0
    }
    pub fn can_redo(&self) -> bool {
        self.open.is_none() && self.applied < self.groups.len()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.can_undo()
            .then(|| self.groups[self.applied - 1].label.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.can_redo()
            .then(|| self.groups[self.applied].label.as_str())
    }

    pub fn set_clean(&mut self) {
        let inside_group = self
            .open
            .as_ref()
            .is_some_and(|(group, _)| !group.entries.is_empty());
        self.clean = (!inside_group).then_some(self.applied);
        self.mergeable = false;
    }
    pub fn is_clean(&self) -> bool {
        self.clean == Some(self.applied) && self.open.is_none()
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
    pub fn applied(&self) -> usize {
        self.applied
    }
    pub fn label(&self, index: usize) -> Option<&str> {
        self.groups.get(index).map(|group| group.label.as_str())
    }

    pub fn clear(&mut self) {
        self.groups.clear();
        self.applied = 0;
        self.clean = Some(0);
        self.open = None;
        self.mergeable = false;
    }
}
