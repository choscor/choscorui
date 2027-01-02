use super::window::WindowShared;
use crate::PaintError;
use crate::ffi::direct2d::D2D_RECT_U;
use crate::ffi::graphics::SwapChain;
use crate::ffi::window::{Hwnd, RECT};
use crate::paint::{Renderer, effects};
use choscorui_core::{DisplayList, Point, Rect, Size};
use std::rc::Rc;
use std::time::Instant;

pub(super) struct Picture {
    chain: SwapChain,
    renderer: Rc<Renderer>,
    size: (u32, u32),
    previous: Option<D2D_RECT_U>,
}

fn union(a: D2D_RECT_U, b: D2D_RECT_U) -> D2D_RECT_U {
    D2D_RECT_U {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn is_empty(rect: D2D_RECT_U) -> bool {
    rect.left >= rect.right || rect.top >= rect.bottom
}

fn pixels(region: Rect, scale: f64, size: (u32, u32)) -> D2D_RECT_U {
    let scaled = Rect::new(
        Point::new(region.origin.x * scale, region.origin.y * scale),
        Size::new(region.size.width * scale, region.size.height * scale),
    );
    effects::pixels(scaled, 0.0, size)
}

impl Picture {
    fn prepare(
        window: Hwnd,
        size: (u32, u32),
        current: Option<Self>,
    ) -> Result<(Self, bool), PaintError> {
        let renderer = Renderer::current()?;
        if let Some(mut picture) = current
            && Rc::ptr_eq(&picture.renderer, &renderer)
        {
            let resized = picture.size != size;
            if resized {
                picture.chain.resize(size)?;
                picture.size = size;
            }
            return Ok((picture, resized));
        }
        let chain = renderer.graphics.swap_chain(window, size)?;
        Ok((
            Self {
                chain,
                renderer,
                size,
                previous: None,
            },
            true,
        ))
    }

    fn draw(
        &mut self,
        list: &DisplayList,
        scale: f64,
        changed: Option<D2D_RECT_U>,
    ) -> Result<(), PaintError> {
        let stale = changed
            .zip(self.previous)
            .map(|(changed, previous)| union(changed, previous));
        let target = self.renderer.canvas.window_target(&self.chain)?;
        self.renderer
            .paint(&target, self.size, list, scale, stale)?;
        drop(target);
        let dirty = changed.map(|rect| RECT {
            left: rect.left as i32,
            top: rect.top as i32,
            right: rect.right as i32,
            bottom: rect.bottom as i32,
        });
        self.chain.present(dirty)?;
        self.previous = changed;
        Ok(())
    }
}

impl WindowShared {
    pub(super) fn paint_now(&self) {
        let window = self.hwnd.get();
        if self.closed.get() || !self.visible.get() || window.is_minimized() {
            return;
        }
        let list = Rc::clone(&self.paint.borrow().list);
        if self.revealing.get() && list.commands().is_empty() && !self.waited.replace(true) {
            return;
        }
        let pending = self.paint.borrow_mut().pending.take();
        if let Some(pending) = pending {
            let size = window.client_size();
            if size.0 > 0 && size.1 > 0 {
                self.draw(&list, size, pending);
            }
        }
        if self.revealing.replace(false) {
            self.reveal();
        }
    }

    fn draw(&self, list: &DisplayList, size: (u32, u32), pending: Rect) {
        let start = Instant::now();
        let scale = self.scale.get();
        let mut picture = self.picture.take();
        for _ in 0..2 {
            let drawn = Picture::prepare(self.hwnd.get(), size, picture.take()).and_then(
                |(mut picture, fresh)| {
                    let changed = pixels(pending, scale, size);
                    let whole = fresh || changed == pixels(self.bounds(), scale, size);
                    if !whole && is_empty(changed) {
                        return Ok(picture);
                    }
                    picture.draw(list, scale, (!whole).then_some(changed))?;
                    Ok(picture)
                },
            );
            match drawn {
                Ok(picture) => {
                    self.picture.set(Some(picture));
                    self.paint.borrow_mut().painted(start);
                    return;
                }
                Err(PaintError::TextUnavailable) => {
                    self.paint.borrow_mut().painted(start);
                    return;
                }
                Err(error) => eprintln!("DIAGNOSIS paint failed: {error:?}"),
            }
        }
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_covers_its_pixels_inside_the_window() {
        let change = pixels(Rect::from_xywh(-1.0, 9.5, 13.0, 200.0), 1.5, (300, 150));
        assert_eq!(
            [change.left, change.top, change.right, change.bottom],
            [0, 14, 18, 150]
        );
        let outside = pixels(Rect::from_xywh(400.0, 0.0, 10.0, 10.0), 1.0, (300, 150));
        assert!(is_empty(outside));
        let both = union(
            change,
            pixels(Rect::from_xywh(50.0, 0.0, 10.0, 1.0), 1.0, (300, 150)),
        );
        assert_eq!(
            [both.left, both.top, both.right, both.bottom],
            [0, 0, 60, 150]
        );
    }
}
