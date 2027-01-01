use crate::{NodeId, Point, Rect, SemanticAction, SemanticEntry, SemanticRole};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct AccessibleNode {
    pub entry: SemanticEntry,
    pub parent: Option<u64>,
    pub children: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AccessibleChange {
    Children {
        parent: Option<u64>,
        added: bool,
        index: usize,
        child: u64,
    },
    Entry {
        node: u64,
        before: Box<SemanticEntry>,
    },
    Focus {
        node: u64,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccessibleRequest {
    pub node: NodeId,
    pub part: Option<u64>,
    pub action: SemanticAction,
    pub value: Option<String>,
}

#[derive(Default)]
pub struct AccessibleTree {
    next_identity: u64,
    identities: HashMap<(NodeId, Option<u64>), u64>,
    pub nodes: HashMap<u64, AccessibleNode>,
    pub roots: Vec<u64>,
    pub focused: Option<u64>,
}

impl AccessibleTree {
    pub fn identity(&self, id: NodeId) -> Option<u64> {
        self.identities.get(&(id, None)).copied()
    }

    pub fn children(&self, parent: Option<u64>) -> &[u64] {
        match parent {
            None => &self.roots,
            Some(parent) => self
                .nodes
                .get(&parent)
                .map_or(&[][..], |node| &node.children),
        }
    }

    pub fn reconcile(&mut self, snapshot: &[SemanticEntry]) -> Vec<AccessibleChange> {
        let live: HashSet<(NodeId, Option<u64>)> = snapshot
            .iter()
            .map(|entry| (entry.id, entry.part))
            .collect();
        self.identities.retain(|key, _| live.contains(key));
        for entry in snapshot {
            let next = &mut self.next_identity;
            self.identities
                .entry((entry.id, entry.part))
                .or_insert_with(|| {
                    *next += 1;
                    *next
                });
        }
        let mut nodes: HashMap<u64, AccessibleNode> = HashMap::with_capacity(snapshot.len());
        let mut roots = Vec::new();
        let mut order = Vec::with_capacity(snapshot.len());
        let mut focused = None;
        for entry in snapshot {
            let identity = self.identities[&(entry.id, entry.part)];
            let parent = entry
                .parent
                .and_then(|parent| self.identities.get(&(parent, entry.parent_part)).copied())
                .filter(|&parent| parent != identity);
            if entry.focused {
                focused = Some(identity);
            }
            order.push(identity);
            nodes.insert(
                identity,
                AccessibleNode {
                    entry: entry.clone(),
                    parent,
                    children: Vec::new(),
                },
            );
        }
        for &identity in &order {
            let parent = nodes[&identity].parent;
            match parent.and_then(|parent| nodes.get_mut(&parent)) {
                Some(parent) => parent.children.push(identity),
                None => roots.push(identity),
            }
        }
        for &identity in &roots {
            if let Some(node) = nodes.get_mut(&identity) {
                node.parent = None;
            }
        }
        let mut events = Vec::new();
        let mut known = HashMap::new();
        for &identity in &order {
            if let Some(old) = self.nodes.remove(&identity) {
                known.insert(identity, old.children);
                if old.entry != nodes[&identity].entry {
                    events.push(AccessibleChange::Entry {
                        node: identity,
                        before: Box::new(old.entry),
                    });
                }
            }
        }
        if focused != self.focused
            && let Some(node) = focused
        {
            events.push(AccessibleChange::Focus { node });
        }
        let mut parents: Vec<Option<u64>> = vec![None];
        parents.extend(
            order
                .iter()
                .filter(|identity| known.contains_key(identity))
                .map(|&identity| Some(identity)),
        );
        for parent in parents {
            let old = match parent {
                None => &self.roots,
                Some(parent) => &known[&parent],
            };
            let new = match parent {
                None => &roots,
                Some(parent) => &nodes[&parent].children,
            };
            if old == new {
                continue;
            }
            let kept: HashSet<u64> = new.iter().copied().collect();
            for (index, &child) in old.iter().enumerate().rev() {
                if !kept.contains(&child) {
                    events.push(AccessibleChange::Children {
                        parent,
                        added: false,
                        index,
                        child,
                    });
                }
            }
            let had: HashSet<u64> = old.iter().copied().collect();
            for (index, &child) in new.iter().enumerate() {
                if !had.contains(&child) {
                    events.push(AccessibleChange::Children {
                        parent,
                        added: true,
                        index,
                        child,
                    });
                }
            }
        }
        self.nodes = nodes;
        self.roots = roots;
        self.focused = focused;
        events
    }

    pub fn node(&self, node: u64) -> Option<&AccessibleNode> {
        self.nodes.get(&node)
    }

    pub fn request(
        &self,
        node: u64,
        action: SemanticAction,
        value: Option<String>,
    ) -> Option<AccessibleRequest> {
        let entry = &self.node(node)?.entry;
        if !entry.node.actions.contains(&action) {
            return None;
        }
        Some(AccessibleRequest {
            node: entry.id,
            part: entry.part,
            action,
            value,
        })
    }

    pub fn selected_children(&self, node: u64) -> Vec<u64> {
        self.children(Some(node))
            .iter()
            .copied()
            .filter(|&child| {
                self.node(child)
                    .is_some_and(|child| child.entry.node.state.selected == Some(true))
            })
            .collect()
    }

    pub fn deepest(&self, from: Option<u64>, point: Point) -> Option<u64> {
        let mut found = None;
        let mut level = self.children(from);
        loop {
            let hit = level.iter().rev().copied().find(|&child| {
                self.node(child).is_some_and(|node| {
                    !node.entry.node.state.hidden && contains(node.entry.bounds, point)
                })
            });
            match hit {
                Some(hit) => {
                    found = Some(hit);
                    level = self.children(Some(hit));
                }
                None => return found,
            }
        }
    }
}

fn contains(rect: Rect, point: Point) -> bool {
    point.x >= rect.min_x()
        && point.y >= rect.min_y()
        && point.x < rect.max_x()
        && point.y < rect.max_y()
}

pub struct AccessibleTable {
    rows: Vec<(usize, u64)>,
    pub headers: Vec<u64>,
    pub columns: usize,
    item_count: Option<usize>,
    selected: Vec<usize>,
    cells: Vec<Vec<u64>>,
}

impl AccessibleTable {
    pub fn new(tree: &AccessibleTree, node: &AccessibleNode) -> Self {
        let mut rows = Vec::new();
        let mut headers = Vec::new();
        let mut cells = Vec::new();
        let mut selected = Vec::new();
        let mut collect_headers = |children: &[u64]| {
            for &child in children {
                if tree
                    .node(child)
                    .is_some_and(|child| child.entry.node.role == SemanticRole::ColumnHeader)
                {
                    headers.push(child);
                }
            }
        };
        collect_headers(&node.children);
        for &child in &node.children {
            let Some(row) = tree.node(child) else {
                continue;
            };
            if row.entry.node.role != SemanticRole::Row {
                continue;
            }
            let number = row.entry.item_index.unwrap_or(rows.len());
            if row.children.iter().all(|&cell| {
                tree.node(cell)
                    .is_some_and(|cell| cell.entry.node.role == SemanticRole::ColumnHeader)
            }) && !row.children.is_empty()
            {
                collect_headers(&row.children);
                continue;
            }
            if row.entry.node.state.selected == Some(true) {
                selected.push(number);
            }
            rows.push((number, child));
            cells.push(row.children.clone());
        }
        let collection = node.entry.collection;
        let widest = cells.iter().map(Vec::len).max().unwrap_or(0);
        Self {
            columns: collection
                .and_then(|collection| collection.column_count)
                .unwrap_or(widest.max(headers.len())),
            item_count: collection.map(|collection| collection.item_count),
            rows,
            headers,
            selected,
            cells,
        }
    }

    pub fn row_count(&self) -> usize {
        self.item_count.unwrap_or(self.rows.len())
    }

    pub fn selected_rows(&self) -> &[usize] {
        &self.selected
    }

    pub fn row_number(&self, node: u64) -> Option<usize> {
        let row = self.rows.iter().find(|(_, row)| *row == node);
        row.map(|(number, _)| *number)
    }

    pub fn cell(&self, row: usize, column: usize) -> Option<u64> {
        let position = self.rows.iter().position(|&(number, _)| number == row)?;
        self.cells.get(position)?.get(column).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SemanticNode, SemanticState, SemanticTree, Size, Tree};

    fn rect() -> Rect {
        Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0))
    }

    fn node(role: SemanticRole, name: &str) -> SemanticNode {
        SemanticNode {
            role,
            name: name.to_owned(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    #[test]
    fn identities_last_while_nodes_live() {
        let mut tree = Tree::new(rect());
        let group = tree.attach(tree.root(), rect()).unwrap();
        let first = tree.attach(group, rect()).unwrap();
        let second = tree.attach(group, rect()).unwrap();
        let mut semantics = SemanticTree::new();
        semantics
            .set(group, node(SemanticRole::Group, "group"), &tree)
            .unwrap();
        semantics
            .set(first, node(SemanticRole::Checkbox, "first"), &tree)
            .unwrap();
        semantics
            .set(second, node(SemanticRole::Button, "second"), &tree)
            .unwrap();
        let mut window = AccessibleTree::default();
        let events = window.reconcile(&semantics.snapshot(&tree));
        let group_id = window.identity(group).unwrap();
        let first_id = window.identity(first).unwrap();
        let second_id = window.identity(second).unwrap();
        assert_eq!(window.roots, vec![group_id]);
        assert_eq!(window.children(Some(group_id)), &[first_id, second_id]);
        assert_eq!(
            events,
            vec![AccessibleChange::Children {
                parent: None,
                added: true,
                index: 0,
                child: group_id
            }]
        );

        let mut checked = node(SemanticRole::Checkbox, "first");
        checked.state.checked = Some(true);
        semantics.set(first, checked, &tree).unwrap();
        tree.detach(second).unwrap();
        semantics.prune(&tree);
        let events = window.reconcile(&semantics.snapshot(&tree));
        assert_eq!(window.identity(first), Some(first_id));
        assert_eq!(window.identity(second), None);
        assert!(events.iter().any(|event| matches!(
            event,
            AccessibleChange::Entry { node, before }
                if *node == first_id && before.node.state.checked.is_none()
        )));
        assert!(events.contains(&AccessibleChange::Children {
            parent: Some(group_id),
            added: false,
            index: 1,
            child: second_id
        }));
        assert!(!window.nodes.contains_key(&second_id));
    }
}
