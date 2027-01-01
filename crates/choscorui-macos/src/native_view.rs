use crate::ffi::appkit::{CONTENT_VIEW, INIT_WITH_FRAME, NSView, NSWindow, VIEW_FRAME};
use crate::ffi::class::Obj;
use crate::ffi::geometry::{NSPoint, NSRect, NSSize};
pub use crate::ffi::media::AppKitView;
use crate::ffi::media::{PINNED_TO_TOP, SET_CLIPS_TO_BOUNDS};
use crate::ffi::retained::{Retained, alloc};
use crate::ffi::window::{
    ADD_SUBVIEW, ADD_SUBVIEW_POSITIONED, ORDER_ABOVE, REMOVE_FROM_SUPERVIEW, SET_AUTORESIZING_MASK,
    SET_HIDDEN, SET_VIEW_FRAME, SUPERVIEW,
};
use crate::{Error, Pool, Window};
use choscorui_core::{NativeContent, NativeFrame, Rect, Size};

pub(crate) struct Placed {
    content: NativeContent,
    view: AppKitView,
    holder: Retained<NSView>,
    shown: Option<(Rect, Rect, NSRect)>,
}

impl Drop for Placed {
    fn drop(&mut self) {
        REMOVE_FROM_SUPERVIEW.send(self.view.view(), ());
        REMOVE_FROM_SUPERVIEW.send(&self.holder, ());
    }
}

fn upward(area: Rect, within: Size) -> NSRect {
    NSRect {
        origin: NSPoint {
            x: area.min_x(),
            y: within.height - area.max_y(),
        },
        size: NSSize {
            width: area.size.width,
            height: area.size.height,
        },
    }
}

impl Placed {
    fn new(frame: &NativeFrame, window: &Obj<NSWindow>) -> Result<Option<Self>, Error> {
        let Some(view) = frame.content.get::<AppKitView>() else {
            return Ok(None);
        };
        let content = CONTENT_VIEW
            .send(window, ())
            .ok_or(Error::AppKitUnavailable)?;
        let parent = SUPERVIEW
            .send(content, ())
            .ok_or(Error::AppKitUnavailable)?;
        let holder = INIT_WITH_FRAME
            .init(alloc::<NSView>()?, (NSRect::default(),))
            .ok_or(Error::AppKitUnavailable)?;
        SET_CLIPS_TO_BOUNDS.send(&holder, (true,));
        SET_AUTORESIZING_MASK.send(&holder, (PINNED_TO_TOP,));
        SET_HIDDEN.send(&holder, (true,));
        ADD_SUBVIEW.send(&holder, (view.view(),));
        ADD_SUBVIEW_POSITIONED.send(parent, (&holder, ORDER_ABOVE, Some(content)));
        Ok(Some(Self {
            content: frame.content.clone(),
            view: view.clone(),
            holder,
            shown: None,
        }))
    }

    fn place(&mut self, frame: &NativeFrame, canvas: NSRect) {
        let wanted = frame.visible.map(|visible| (visible, frame.frame, canvas));
        if self.shown == wanted {
            return;
        }
        SET_HIDDEN.send(&self.holder, (wanted.is_none(),));
        if let Some((visible, whole, canvas)) = wanted {
            let mut outer = upward(visible, Size::new(canvas.size.width, canvas.size.height));
            outer.origin.x += canvas.origin.x;
            outer.origin.y += canvas.origin.y;
            SET_VIEW_FRAME.send(&self.holder, (outer,));
            let inner = whole.translate(-visible.min_x(), -visible.min_y());
            SET_VIEW_FRAME.send(self.view.view(), (upward(inner, visible.size),));
        }
        self.shown = wanted;
    }
}

impl Window {
    pub fn set_native_views(&self, frames: &[NativeFrame]) -> Result<(), Error> {
        let mut placed = self.native_views.borrow_mut();
        if frames.is_empty() && placed.is_empty() {
            return Ok(());
        }
        let _pool = Pool::new()?;
        placed.retain(|known| frames.iter().any(|frame| frame.content == known.content));
        let canvas = CONTENT_VIEW
            .send(self.ns_window(), ())
            .map(|content| VIEW_FRAME.send(content, ()))
            .ok_or(Error::AppKitUnavailable)?;
        for frame in frames {
            let index = placed
                .iter()
                .position(|known| known.content == frame.content);
            let index = match index {
                Some(index) => index,
                None => {
                    let Some(new) = Placed::new(frame, self.ns_window())? else {
                        continue;
                    };
                    placed.push(new);
                    placed.len() - 1
                }
            };
            placed[index].place(frame, canvas);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_measured_from_the_top_lands_at_the_same_place_from_the_bottom() {
        let area = upward(
            Rect::from_xywh(20.0, 30.0, 120.0, 60.0),
            Size::new(400.0, 300.0),
        );
        assert_eq!((area.origin.x, area.origin.y), (20.0, 210.0));
        assert_eq!((area.size.width, area.size.height), (120.0, 60.0));
    }
}
