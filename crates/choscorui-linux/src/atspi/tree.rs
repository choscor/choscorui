use super::roles::{self, state};
use crate::dbus::Value;
use choscorui_core::{AccessibleChange, AccessibleTree, SemanticEntry, semantic_text as text};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Children {
        parent: Option<u64>,
        added: bool,
        index: usize,
        child: u64,
    },
    Focus {
        node: u64,
    },
    State {
        node: u64,
        state: u32,
        on: bool,
    },
    Property {
        node: u64,
        name: &'static str,
        value: Value,
    },
    Text {
        node: u64,
        inserted: bool,
        start: usize,
        text: String,
    },
    Caret {
        node: u64,
        offset: usize,
    },
    TextSelection {
        node: u64,
    },
}

pub fn events(tree: &AccessibleTree, changes: Vec<AccessibleChange>) -> Vec<Event> {
    let mut events = Vec::new();
    for change in changes {
        match change {
            AccessibleChange::Children {
                parent,
                added,
                index,
                child,
            } => events.push(Event::Children {
                parent,
                added,
                index,
                child,
            }),
            AccessibleChange::Entry { node, before } => {
                if let Some(after) = tree.node(node) {
                    events.extend(node_events(node, &before, &after.entry));
                }
            }
            AccessibleChange::Focus { node } => events.push(Event::Focus { node }),
        }
    }
    events
}

fn node_events(node: u64, old: &SemanticEntry, new: &SemanticEntry) -> Vec<Event> {
    let mut events = Vec::new();
    let property = |name, value| Event::Property { node, name, value };
    if old.node.name != new.node.name {
        events.push(property(
            "accessible-name",
            Value::from(new.node.name.as_str()),
        ));
    }
    if old.node.description != new.node.description {
        events.push(property(
            "accessible-description",
            Value::from(new.node.description.as_str()),
        ));
    }
    let multiline = |entry: &SemanticEntry| entry.node.text.as_ref().is_some_and(|t| t.multiline);
    let old_role = roles::atspi_role(old.node.role, multiline(old));
    let new_role = roles::atspi_role(new.node.role, multiline(new));
    if old_role != new_role {
        events.push(property("accessible-role", Value::from(new_role.number)));
    }
    let old_states = roles::states(old);
    let new_states = roles::states(new);
    for changed in old_states.changed(new_states) {
        if !state::name(changed).is_empty() {
            events.push(Event::State {
                node,
                state: changed,
                on: new_states.contains(changed),
            });
        }
    }
    match (text::content(old), text::content(new)) {
        (Some(old_text), Some(new_text)) => {
            if let Some((start, removed, inserted)) = text::change(old_text, new_text) {
                if !removed.is_empty() {
                    events.push(Event::Text {
                        node,
                        inserted: false,
                        start,
                        text: removed,
                    });
                }
                if !inserted.is_empty() {
                    events.push(Event::Text {
                        node,
                        inserted: true,
                        start,
                        text: inserted,
                    });
                }
            }
            let (old_selection, new_selection) = (text::selection(old), text::selection(new));
            if old_selection != new_selection
                && let Some(selection) = new_selection
            {
                if old_selection.as_ref().map(|range| range.end) != Some(selection.end) {
                    events.push(Event::Caret {
                        node,
                        offset: selection.end,
                    });
                }
                let empty = |range: &Option<std::ops::Range<usize>>| {
                    range.as_ref().is_none_or(|range| range.is_empty())
                };
                if !(empty(&old_selection) && selection.is_empty()) {
                    events.push(Event::TextSelection { node });
                }
            }
        }
        _ => {
            if old.node.value != new.node.value || old.node.state.range != new.node.state.range {
                let value = match (new.node.state.range, &new.node.value) {
                    (Some(range), _) => Value::from(range.value),
                    (None, Some(value)) => Value::from(value.as_str()),
                    (None, None) => Value::from(""),
                };
                events.push(property("accessible-value", value));
            }
        }
    }
    events
}
