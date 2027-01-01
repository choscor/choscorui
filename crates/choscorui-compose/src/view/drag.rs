use super::gesture::{Entry, Gesture, offset};
use super::host::ViewHost;
use choscorui_core::{DragEvent, DragFormat, DragItem, DragOperation, NodeId, Point, Rect};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub position: Point,
    pub items: Vec<DragItem>,
    pub operation: DragOperation,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DragRequest {
    pub items: Vec<DragItem>,
    pub position: Point,
    pub frame: Rect,
}

#[derive(Default)]
pub(crate) struct DragAndDrop {
    request: Option<DragRequest>,
    source: Option<NodeId>,
    offered: Vec<DragFormat>,
}

impl ViewHost {
    pub fn drop_formats(&self) -> Vec<DragFormat> {
        let formats: BTreeSet<_> = self
            .drop_entries()
            .flat_map(|(_, formats)| formats.iter().cloned())
            .collect();
        formats.into_iter().collect()
    }

    pub fn drop_regions(&self) -> Vec<Rect> {
        self.drop_entries()
            .filter(|(entry, _)| self.inner.tree.visible(entry.node) == Some(true))
            .filter_map(|(entry, _)| self.inner.tree.window_bounds(entry.node))
            .collect()
    }

    fn drop_entries(&self) -> impl Iterator<Item = (&Entry, &Vec<DragFormat>)> {
        let entries = self.inner.gestures.entries.iter();
        entries.filter_map(|entry| match &entry.gesture {
            Gesture::Drop(formats, _) if entry.enabled.get() => Some((entry, formats)),
            _ => None,
        })
    }

    pub(crate) fn start_drag(&mut self, node: NodeId, position: Point, items: Vec<DragItem>) {
        if items.is_empty() {
            return;
        }
        let drag = &mut self.inner.gestures.drag;
        drag.source = Some(node);
        drag.request = Some(DragRequest {
            items,
            position,
            frame: self.inner.tree.window_bounds(node).unwrap_or_default(),
        });
    }

    pub fn take_drag_request(&mut self) -> Option<DragRequest> {
        self.inner.gestures.drag.request.take()
    }

    pub fn drag_ended(&mut self, operation: DragOperation) {
        let Some(source) = self.inner.gestures.drag.source.take() else {
            return;
        };
        for entry in self.inner.gestures.entries.clone() {
            if entry.node == source
                && let Gesture::SourceEnded(action) = &entry.gesture
            {
                action(operation);
            }
        }
        self.after_input();
    }

    pub fn drag(&mut self, event: DragEvent) -> bool {
        let target = match &event {
            DragEvent::Enter {
                position, formats, ..
            } => {
                self.inner.gestures.drag.offered.clone_from(formats);
                self.drop_target(*position)
            }
            DragEvent::Over { position, .. } | DragEvent::Drop { position, .. } => {
                self.drop_target(*position)
            }
            DragEvent::Leave => None,
        };
        let found = target.is_some();
        let dropped = matches!(event, DragEvent::Drop { .. });
        let over = target.as_ref().map(|(entry, _)| entry.node);
        self.hover_drop(over.filter(|_| !dropped));
        if let (
            Some((entry, origin)),
            DragEvent::Drop {
                position,
                items,
                operation,
            },
        ) = (target, event)
            && let Gesture::Drop(formats, action) = &entry.gesture
        {
            let items: Vec<_> = items
                .into_iter()
                .filter(|item| formats.contains(&item.format()))
                .collect();
            action(Dropped {
                position: offset(position, origin),
                items,
                operation,
            });
        }
        self.after_input();
        found
    }

    fn drop_target(&self, position: Point) -> Option<(Entry, Point)> {
        let offered = &self.inner.gestures.drag.offered;
        self.inner
            .gestures_at(position, |gesture| matches!(gesture, Gesture::Drop(..)))
            .into_iter()
            .find(|(entry, _)| match &entry.gesture {
                Gesture::Drop(formats, _) => formats.iter().any(|format| offered.contains(format)),
                _ => false,
            })
    }

    fn hover_drop(&self, over: Option<NodeId>) {
        for entry in self.inner.gestures.entries.clone() {
            if let Gesture::DropHover(action) = &entry.gesture {
                let inside = over == Some(entry.node);
                if entry.hovered.replace(inside) != inside {
                    action(inside);
                }
            }
        }
    }
}
