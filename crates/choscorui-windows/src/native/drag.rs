use super::transfer::{self, Payload};
use super::types::Error;
use super::window::WindowShared;
use crate::ffi::drag::{
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, DragData, DropHandler,
    Hover, MK_CONTROL, MK_SHIFT, accept_drops, refuse_drops,
};
use crate::ffi::input::{VK_LBUTTON, is_down};
use crate::ffi::window::WM_APP;
use crate::imaging::premultiplied_bgra;
use choscorui_core::{
    DragEvent, DragFormat, DragItem, DragOperation, DragOperations, DropTarget, Image, Point, Rect,
    WindowEvent, negotiate_drag,
};
use std::rc::{Rc, Weak};

pub(super) const START_DRAG: u32 = WM_APP + 2;

pub(super) struct Outgoing {
    payload: Payload,
    allowed: DragOperations,
    preview: Option<((u32, u32), Vec<u8>)>,
}

struct Drops(Weak<WindowShared>);

fn effects(operations: DragOperations) -> u32 {
    let effect = |allowed: bool, effect: u32| if allowed { effect } else { DROPEFFECT_NONE };
    effect(operations.copy, DROPEFFECT_COPY)
        | effect(operations.move_, DROPEFFECT_MOVE)
        | effect(operations.link, DROPEFFECT_LINK)
}

fn effect(operation: DragOperation) -> u32 {
    match operation {
        DragOperation::None => DROPEFFECT_NONE,
        DragOperation::Copy => DROPEFFECT_COPY,
        DragOperation::Move => DROPEFFECT_MOVE,
        DragOperation::Link => DROPEFFECT_LINK,
    }
}

fn operation(effect: u32) -> DragOperation {
    match effect {
        DROPEFFECT_COPY => DragOperation::Copy,
        DROPEFFECT_MOVE => DragOperation::Move,
        DROPEFFECT_LINK => DragOperation::Link,
        _ => DragOperation::None,
    }
}

struct Choice {
    position: Point,
    allowed: DragOperations,
    operation: DragOperation,
}

impl WindowShared {
    fn choose(&self, hover: &Hover) -> Choice {
        let target = self.drop_target.borrow();
        let offers = |effect: u32| hover.allowed & effect != 0;
        let allowed = DragOperations {
            copy: target.operations.copy && offers(DROPEFFECT_COPY),
            move_: target.operations.move_ && offers(DROPEFFECT_MOVE),
            link: target.operations.link && offers(DROPEFFECT_LINK),
        };
        let position = self.position(self.hwnd.get().to_client(hover.at));
        let held = |key: u32| hover.keys & key != 0;
        let operation = if target.covers(position) {
            let own = self.pump.is_dragging();
            negotiate_drag(allowed, held(MK_CONTROL), held(MK_SHIFT), own)
        } else {
            DragOperation::None
        };
        Choice {
            position,
            allowed,
            operation,
        }
    }

    pub(super) fn accept_drops(
        self: &Rc<Self>,
        formats: &[DragFormat],
        operations: DragOperations,
    ) -> Result<(), Error> {
        if !formats.iter().all(transfer::supported) {
            return Err(Error::UnsupportedFormat);
        }
        let accepts = !formats.is_empty() && !operations.is_empty();
        *self.drop_target.borrow_mut() = DropTarget {
            formats: formats.to_vec(),
            operations,
            regions: None,
        };
        if accepts && !self.takes_drops.replace(true) {
            accept_drops(self.hwnd.get(), Rc::new(Drops(Rc::downgrade(self))))
                .map_err(|_| Error::Window("the drop target"))?;
        }
        Ok(())
    }

    pub(super) fn stop_drops(&self) {
        if self.takes_drops.replace(false) {
            refuse_drops(self.hwnd.get());
        }
    }

    pub(super) fn begin_drag(
        &self,
        items: &[DragItem],
        allowed: DragOperations,
        preview: Option<&Image>,
    ) -> Result<(), Error> {
        if items.is_empty() || allowed.is_empty() {
            return Err(Error::UnsupportedFormat);
        }
        if !is_down(VK_LBUTTON) || self.pump.is_dragging() {
            return Err(Error::NoDragEvent);
        }
        let outgoing = Outgoing {
            payload: transfer::encode(items)?,
            allowed,
            preview: preview
                .map(|image| ((image.width(), image.height()), premultiplied_bgra(image))),
        };
        *self.outgoing.borrow_mut() = Some(outgoing);
        self.hwnd.get().post(START_DRAG, 0, 0);
        Ok(())
    }

    pub(super) fn run_drag(&self) {
        let Some(outgoing) = self.outgoing.borrow_mut().take() else {
            return;
        };
        let window = self.hwnd.get();
        let ended = DragData::new(&outgoing.payload).map_or(DROPEFFECT_NONE, |data| {
            self.pump.drag(window, || {
                data.drag(window, effects(outgoing.allowed), outgoing.preview)
            })
        });
        self.push(WindowEvent::DragEnded(operation(ended)));
    }
}

impl DropHandler for Drops {
    fn enter(&self, data: &DragData, hover: &Hover) -> u32 {
        let Some(window) = self.0.upgrade() else {
            return DROPEFFECT_NONE;
        };
        let formats: Vec<DragFormat> = (window.drop_target.borrow().formats.iter())
            .filter(|format| transfer::is_offered(format, |kind| data.has(kind)))
            .cloned()
            .collect();
        window.drop_offered.set(!formats.is_empty());
        if formats.is_empty() {
            return DROPEFFECT_NONE;
        }
        let choice = window.choose(hover);
        window.push(WindowEvent::Drag(DragEvent::Enter {
            position: choice.position,
            formats,
            allowed: choice.allowed,
        }));
        effect(choice.operation)
    }

    fn over(&self, hover: &Hover) -> u32 {
        let Some(window) = (self.0.upgrade()).filter(|window| window.drop_offered.get()) else {
            return DROPEFFECT_NONE;
        };
        let choice = window.choose(hover);
        window.push(WindowEvent::Drag(DragEvent::Over {
            position: choice.position,
            allowed: choice.allowed,
        }));
        effect(choice.operation)
    }

    fn leave(&self) {
        if let Some(window) = self.0.upgrade()
            && window.drop_offered.replace(false)
        {
            window.push(WindowEvent::Drag(DragEvent::Leave));
        }
    }

    fn dropped(&self, data: &DragData, hover: &Hover) -> u32 {
        let Some(window) = (self.0.upgrade()).filter(|window| window.drop_offered.replace(false))
        else {
            return DROPEFFECT_NONE;
        };
        let choice = window.choose(hover);
        let formats = window.drop_target.borrow().formats.clone();
        let items = transfer::read(&formats, |kind| {
            data.has(kind).then(|| data.get(kind)).flatten()
        });
        if items.is_empty() || choice.operation == DragOperation::None {
            window.push(WindowEvent::Drag(DragEvent::Leave));
            return DROPEFFECT_NONE;
        }
        window.push(WindowEvent::Drag(DragEvent::Drop {
            position: choice.position,
            items,
            operation: choice.operation,
        }));
        effect(choice.operation)
    }
}

impl super::Window {
    pub fn accept_drops(
        &self,
        formats: &[DragFormat],
        operations: DragOperations,
    ) -> Result<(), Error> {
        self.open()?;
        self.shared.accept_drops(formats, operations)
    }

    pub fn set_drop_regions(&self, regions: Vec<Rect>) {
        self.shared.drop_target.borrow_mut().regions = Some(regions);
    }

    pub fn begin_drag(
        &self,
        items: &[DragItem],
        allowed: DragOperations,
        preview: Option<&Image>,
    ) -> Result<(), Error> {
        self.open()?.begin_drag(items, allowed, preview)
    }
}
