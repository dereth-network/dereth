//! A plugin's textures for its windows of its own drawing, by ids of its own: RGBA, 8 bits a
//! channel, straight alpha. Made whole, or made cleared and filled region by region, so no one
//! upload need be larger than a plugin process's attachment may be; released by id, and all of
//! them when the plugin goes. What changed since the presentation last took it is kept for it.

use std::collections::{BTreeMap, BTreeSet};

/// The widest and the tallest a texture may be.
pub const MAX_SIDE: u32 = 4096;
/// The most texture memory one plugin may hold.
pub const MAX_BYTES: usize = 64 << 20;

/// One texture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// RGBA, rows from the top, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// A plugin's textures, and what changed since the presentation took them.
#[derive(Debug, Clone, Default)]
pub struct Textures {
    by_id: BTreeMap<u32, Texture>,
    bytes: usize,
    changed: BTreeSet<u32>,
    released: BTreeSet<u32>,
}

impl Textures {
    /// Make texture `id` `width` by `height`: from `pixels` when given (exactly its size), else
    /// cleared to transparent. A texture of the same id is replaced.
    ///
    /// # Errors
    /// No size, a side past [`MAX_SIDE`], pixels that are not the size, or more than
    /// [`MAX_BYTES`] in all.
    pub fn make(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        pixels: Option<&[u8]>,
    ) -> Result<(), String> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(format!(
                "a texture is 1 to {MAX_SIDE} pixels each way, not {width} by {height}"
            ));
        }
        let size = width as usize * height as usize * 4;
        if let Some(p) = pixels {
            if p.len() != size {
                return Err(format!(
                    "{width} by {height} is {size} bytes of pixels, not {}",
                    p.len()
                ));
            }
        }
        let held = self.by_id.get(&id).map_or(0, |t| t.rgba.len());
        if self.bytes - held + size > MAX_BYTES {
            return Err(format!(
                "a plugin's textures hold at most {} MiB",
                MAX_BYTES >> 20
            ));
        }
        let rgba = pixels.map_or_else(|| vec![0; size], <[u8]>::to_vec);
        self.bytes = self.bytes - held + size;
        self.by_id.insert(
            id,
            Texture {
                width,
                height,
                rgba,
            },
        );
        self.released.remove(&id);
        self.changed.insert(id);
        Ok(())
    }

    /// Replace the part `[x, y, w, h]` of texture `id` with `pixels` (exactly its size).
    ///
    /// # Errors
    /// No such texture, a region not inside it, or pixels that are not the region's size.
    pub fn region(&mut self, id: u32, region: [u32; 4], pixels: &[u8]) -> Result<(), String> {
        let [x, y, w, h] = region;
        let t = self
            .by_id
            .get_mut(&id)
            .ok_or_else(|| format!("there is no texture {id}"))?;
        if w == 0
            || h == 0
            || x.checked_add(w).is_none_or(|r| r > t.width)
            || y.checked_add(h).is_none_or(|b| b > t.height)
        {
            return Err(format!(
                "the region {x}, {y}, {w} by {h} is not inside texture {id}, {} by {}",
                t.width, t.height
            ));
        }
        let row = w as usize * 4;
        if pixels.len() != row * h as usize {
            return Err(format!(
                "{w} by {h} is {} bytes of pixels, not {}",
                row * h as usize,
                pixels.len()
            ));
        }
        let stride = t.width as usize * 4;
        for (r, src) in pixels.chunks_exact(row).enumerate() {
            let at = (y as usize + r) * stride + x as usize * 4;
            t.rgba[at..at + row].copy_from_slice(src);
        }
        self.changed.insert(id);
        Ok(())
    }

    /// Free texture `id`. Answers whether there was one.
    pub fn release(&mut self, id: u32) -> bool {
        match self.by_id.remove(&id) {
            Some(t) => {
                self.bytes -= t.rgba.len();
                self.changed.remove(&id);
                self.released.insert(id);
                true
            }
            None => false,
        }
    }

    /// Free them all, as when the plugin goes.
    pub fn clear(&mut self) {
        let ids: Vec<u32> = self.by_id.keys().copied().collect();
        for id in ids {
            self.release(id);
        }
    }

    /// Every texture's id, in order.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.by_id.keys().copied()
    }

    /// Texture `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Texture> {
        self.by_id.get(&id)
    }

    /// How many bytes its textures hold.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Count every texture as changed, for a presentation that has none of them.
    pub fn offer_again(&mut self) {
        self.changed = self.by_id.keys().copied().collect();
    }

    /// What changed since the last call, for the presentation to upload and release: the ids
    /// made or changed (each as it is now) and the ids released.
    pub fn take_changes(&mut self) -> (Vec<(u32, &Texture)>, Vec<u32>) {
        let changed = std::mem::take(&mut self.changed);
        let released = std::mem::take(&mut self.released).into_iter().collect();
        let made = changed
            .into_iter()
            .filter_map(|id| self.by_id.get(&id).map(|t| (id, t)))
            .collect();
        (made, released)
    }
}
