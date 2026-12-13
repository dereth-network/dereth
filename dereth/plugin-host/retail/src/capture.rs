//! A picture of the client's frame for a test: what the client drew, with the plugins' windows
//! over it, read back from the graphics device at the frame flip and written as a PNG file. It
//! never depends on the desktop: a frame is captured whether or not anything shows it.

use std::path::Path;

/// `bgra` (four bytes a pixel, blue first, rows top to bottom, `width` by `height`) as a PNG
/// image, its colour only (every pixel opaque).
///
/// # Errors
/// The size does not match the pixels, or the encoder refused them.
pub fn png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    let n = width as usize * height as usize;
    if width == 0 || height == 0 || bgra.len() < n * 4 {
        return Err(format!(
            "{} bytes are not a picture of {width} by {height}",
            bgra.len()
        ));
    }
    let rgb: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .take(n)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, width, height);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgb).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// [`png()`], written to `path`.
///
/// # Errors
/// As [`png()`], or the file could not be written.
pub fn write_png(path: &Path, width: u32, height: u32, bgra: &[u8]) -> Result<(), String> {
    let bytes = png(width, height, bgra)?;
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}
