use super::Renderer;
use super::shapes::rect_f;
use crate::ffi::com::HResult;
use crate::ffi::direct2d::{Bitmap, BitmapUse, D2D_POINT_2F, D2D_RECT_U};
use choscorui_core::{Image, ImageSampling, Rect, Shadow};
use std::cell::RefCell;
use std::collections::HashMap;

const IMAGE_CACHE_LIMIT: usize = 256;
const SHADOW_CACHE_LIMIT: usize = 128;

type ShadowKey = [u64; 13];

#[derive(Default)]
pub(super) struct Cache {
    images: RefCell<HashMap<u64, Bitmap>>,
    shadows: RefCell<HashMap<ShadowKey, Option<Bitmap>>>,
}

fn premultiplied(image: &Image) -> Vec<u8> {
    image
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let [r, g, b, a] = pixel.map(u32::from);
            let mul = |c: u32| ((c * a + 127) / 255) as u8;
            [mul(b), mul(g), mul(r), a as u8]
        })
        .collect()
}

pub(crate) fn pixels(rect: Rect, margin: f64, (width, height): (u32, u32)) -> D2D_RECT_U {
    let side = |value: f64, limit: u32| value.clamp(0.0, f64::from(limit)) as u32;
    D2D_RECT_U {
        left: side(rect.min_x().floor() - margin, width),
        top: side(rect.min_y().floor() - margin, height),
        right: side(rect.max_x().ceil() + margin, width),
        bottom: side(rect.max_y().ceil() + margin, height),
    }
}

impl Renderer {
    fn upload(&self, image: &Image) -> Result<Bitmap, HResult> {
        self.canvas.bitmap(
            (image.width(), image.height()),
            Some(&premultiplied(image)),
            BitmapUse::Draw,
        )
    }

    pub(super) fn draw_image(
        &self,
        image: &Image,
        rect: Rect,
        sampling: ImageSampling,
    ) -> Result<(), HResult> {
        if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
            return Ok(());
        }
        let known = self.cache.images.borrow().get(&image.id()).cloned();
        let bitmap = match known {
            Some(bitmap) => bitmap,
            None => {
                let bitmap = self.upload(image)?;
                let mut images = self.cache.images.borrow_mut();
                if images.len() >= IMAGE_CACHE_LIMIT {
                    images.clear();
                }
                images.insert(image.id(), bitmap.clone());
                bitmap
            }
        };
        let smooth = sampling == ImageSampling::Linear;
        self.canvas.draw_bitmap(&bitmap, rect_f(rect), smooth);
        Ok(())
    }

    pub(super) fn draw_shadow(
        &self,
        rect: Rect,
        radii: [f64; 4],
        shadow: Shadow,
        scale: f64,
    ) -> Result<(), HResult> {
        let scale = scale.max(1.0);
        let color = shadow.color;
        let key = [
            rect.size.width.to_bits(),
            rect.size.height.to_bits(),
            radii[0].to_bits(),
            radii[1].to_bits(),
            radii[2].to_bits(),
            radii[3].to_bits(),
            shadow.offset.x.to_bits(),
            shadow.offset.y.to_bits(),
            shadow.blur.to_bits(),
            shadow.spread.to_bits(),
            u64::from(shadow.inset),
            scale.to_bits(),
            u64::from_le_bytes([color.red, color.green, color.blue, color.alpha, 0, 0, 0, 0]),
        ];
        let known = self.cache.shadows.borrow().get(&key).cloned();
        let bitmap = match known {
            Some(bitmap) => bitmap,
            None => {
                let bitmap = shadow
                    .mask_corners(rect, radii, scale)
                    .map(|mask| self.upload(&mask))
                    .transpose()?;
                let mut shadows = self.cache.shadows.borrow_mut();
                if shadows.len() >= SHADOW_CACHE_LIMIT {
                    shadows.clear();
                }
                shadows.insert(key, bitmap.clone());
                bitmap
            }
        };
        if let Some(bitmap) = bitmap {
            let bounds = rect_f(shadow.bounds(rect));
            self.canvas.draw_bitmap(&bitmap, bounds, true);
        }
        Ok(())
    }

    pub(super) fn copy_region(
        &self,
        rect: Rect,
        deviation: f64,
        size: (u32, u32),
    ) -> Result<Option<(Bitmap, D2D_POINT_2F)>, HResult> {
        let region = pixels(rect, (deviation * 3.0).ceil(), size);
        if region.right <= region.left || region.bottom <= region.top {
            return Ok(None);
        }
        let size = (region.right - region.left, region.bottom - region.top);
        let bitmap = self.canvas.bitmap(size, None, BitmapUse::TargetCopy)?;
        self.canvas.copy_target(&bitmap, region)?;
        let at = D2D_POINT_2F {
            x: region.left as f32,
            y: region.top as f32,
        };
        Ok(Some((bitmap, at)))
    }
}
