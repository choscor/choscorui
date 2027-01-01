use crate::ffi::gles::{Gl, Texture, TextureFormat};
use crate::paint::mask::Mask;
use std::collections::HashMap;

pub(super) const PHASES: f64 = 4.0;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct RunKey {
    pub(super) font: String,
    pub(super) size: u64,
    pub(super) matrix: [u64; 4],
}

type GlyphKey = (u16, u8, u8);

#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) left: i32,
    pub(super) top: i32,
}

struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

pub(super) struct Atlas {
    pub(super) texture: Texture,
    pub(super) size: u32,
    shelves: Vec<Shelf>,
    glyphs: HashMap<RunKey, HashMap<GlyphKey, Option<Slot>>>,
}

pub(super) struct Full(pub(super) Mask);

impl Atlas {
    pub(super) fn new(gl: &Gl, size: u32) -> Option<Self> {
        Some(Self {
            texture: gl.texture(TextureFormat::R8, size, size, None, false)?,
            size,
            shelves: Vec::new(),
            glyphs: HashMap::new(),
        })
    }

    pub(super) fn get(&self, run: &RunKey, glyph: GlyphKey) -> Option<Option<Slot>> {
        self.glyphs.get(run)?.get(&glyph).copied()
    }

    pub(super) fn clear(&mut self) {
        self.shelves.clear();
        self.glyphs.clear();
    }

    pub(super) fn insert(
        &mut self,
        gl: &Gl,
        run: &RunKey,
        glyph: GlyphKey,
        mask: Option<Mask>,
        (left, top): (i32, i32),
    ) -> Result<Option<Slot>, Full> {
        let slot = match mask {
            None => None,
            Some(mask) => {
                let Some((x, y)) = self.allocate(mask.width, mask.height) else {
                    return Err(Full(mask));
                };
                gl.update_texture(
                    self.texture,
                    TextureFormat::R8,
                    [x, y, mask.width, mask.height],
                    &mask.coverage,
                );
                Some(Slot {
                    x,
                    y,
                    width: mask.width,
                    height: mask.height,
                    left: mask.x - left,
                    top: mask.y - top,
                })
            }
        };
        if let Some(glyphs) = self.glyphs.get_mut(run) {
            glyphs.insert(glyph, slot);
        } else {
            self.glyphs
                .insert(run.clone(), HashMap::from([(glyph, slot)]));
        }
        Ok(slot)
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let (width, height) = (width + 1, height + 1);
        if width > self.size || height > self.size {
            return None;
        }
        let size = self.size;
        if let Some(shelf) = self
            .shelves
            .iter_mut()
            .filter(|shelf| shelf.height >= height && shelf.x + width <= size)
            .min_by_key(|shelf| shelf.height)
        {
            let x = shelf.x;
            shelf.x += width;
            return Some((x, shelf.y));
        }
        let y = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.y + shelf.height);
        if y + height > size {
            return None;
        }
        self.shelves.push(Shelf {
            y,
            height,
            x: width,
        });
        Some((0, y))
    }
}
