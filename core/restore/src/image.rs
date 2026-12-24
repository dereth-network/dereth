//! A picture no data file holds, from an image file: a month's login picture that only a player's
//! capture of it is left of. The file is known by its address and its SHA-256, and a build that
//! doesn't have it, or has another, goes on with a picture the month does hold.

use std::path::Path;

use dereth_dat::overlay::record_hash;
use dereth_primitives::DataId;

/// The picture format of a JPEG kept as it is; its size is the JPEG's own.
const JPEG: u32 = 0x1F4;
/// The picture format of three bytes a pixel, blue first.
const BGR: u32 = 20;
/// The largest file read as an image.
const LARGEST: u64 = 16 << 20;
/// The most pixels an image is wide or high.
const WIDEST: usize = 4096;

/// A picture record made from an image file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The picture record it becomes.
    pub id: u32,
    /// Where the file is got.
    pub url: String,
    /// The file's SHA-256, in lowercase hex.
    pub sha256: String,
    /// The part of the image that is the picture (left, top, width, height), when not all of it.
    pub cut: Option<[u32; 4]>,
    /// The picture the month holds that is shown instead when the file isn't to hand.
    pub or: u32,
}

/// Whether `s` is a SHA-256 in lowercase hex.
pub(crate) fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `bytes` are the file whose SHA-256 is `sha256`.
fn is_file(bytes: &[u8], sha256: &str) -> bool {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for b in record_hash(bytes) {
        let _ = write!(hex, "{b:02x}");
    }
    hex == sha256
}

impl Image {
    /// The picture record, of the category `category`, from the file at `path`.
    ///
    /// # Errors
    /// Why there is none, in words: no file, another file, or an image that won't read.
    pub(crate) fn record(&self, path: Option<&Path>, category: u32) -> Result<Vec<u8>, String> {
        let path = path.ok_or("its file isn't to hand")?;
        let read = std::fs::metadata(path)
            .and_then(|m| {
                if m.len() > LARGEST {
                    return Err(std::io::Error::other("too large"));
                }
                std::fs::read(path)
            })
            .map_err(|e| format!("its file won't read ({e})"))?;
        if !is_file(&read, &self.sha256) {
            return Err("its file has another SHA-256".into());
        }
        // Nothing of the file is read as an image before its SHA-256 is right. Decoded even when it is kept as it is, so a picture the client can't draw is never used.
        let image = dereth_render_cpu::jpeg::decode_within(&read, WIDEST)
            .map_err(|e| format!("its file is no picture the game reads ({e})"))?;
        let (width, height, format, pixels) = match self.cut {
            None => (0, 0, JPEG, read),
            Some([left, top, width, height]) => {
                let inside = |from: u32, size: u32, all: u32| {
                    size > 0 && from.checked_add(size).is_some_and(|end| end <= all)
                };
                if !inside(left, width, image.width) || !inside(top, height, image.height) {
                    return Err(format!(
                        "its file is {} by {}, without the part named",
                        image.width, image.height
                    ));
                }
                let bytes = |pixels: u32| pixels as usize * 3;
                let part = image
                    .bgr
                    .chunks_exact(bytes(image.width))
                    .skip(top as usize)
                    .take(height as usize)
                    .flat_map(|row| &row[bytes(left)..bytes(left + width)])
                    .copied()
                    .collect();
                (width, height, BGR, part)
            }
        };
        let size = u32::try_from(pixels.len()).map_err(|_| "its file is too large")?;
        let mut out: Vec<u8> = [self.id, category, width, height, format, size]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        out.extend(pixels);
        Ok(out)
    }

    /// The line a build says when it goes on without the file, for `why`.
    pub(crate) fn without(&self, why: &str) -> String {
        format!(
            "picture {} is {} instead: {why} ({})",
            DataId(self.id),
            DataId(self.or),
            self.url
        )
    }
}
