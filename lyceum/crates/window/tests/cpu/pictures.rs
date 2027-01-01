//! Pictures are written as PNG files and read from them.

use lyceum_window::Picture;

#[test]
fn a_picture_comes_back_from_its_file_as_it_was() -> Result<(), String> {
    let size = [5u32, 3];
    let picture = Picture {
        size,
        pixels: (0..4 * 5 * 3u8).map(|i| i.wrapping_mul(17)).collect(),
    };
    let own = std::env::temp_dir().join(format!("lyceum-window-picture-{}", std::process::id()));
    let path = own.join("made on the way").join("small.png");
    picture.save(&path)?;
    let file = std::fs::read(&path).map_err(|e| e.to_string())?;
    assert_eq!(Picture::read(&file)?, picture);
    assert_eq!(
        picture.at(2, 1),
        [28, 29, 30, 31].map(|i: u8| i.wrapping_mul(17))
    );
    std::fs::remove_dir_all(&own).map_err(|e| e.to_string())
}

/// Icons are often drawn with a palette or without anything see-through.
#[test]
fn every_kind_of_file_is_read_as_red_green_blue_and_how_solid() -> Result<(), String> {
    let read = |color: png::ColorType, depth, palette: Option<Vec<u8>>, data: &[u8]| {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(palette) = palette {
            encoder.set_palette(palette);
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(data).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Picture::read(&file).map(|p| p.pixels)
    };
    let eight = png::BitDepth::Eight;
    assert_eq!(
        read(png::ColorType::Rgb, eight, None, &[1, 2, 3, 4, 5, 6])?,
        [1, 2, 3, 255, 4, 5, 6, 255]
    );
    assert_eq!(
        read(png::ColorType::Grayscale, eight, None, &[9, 200])?,
        [9, 9, 9, 255, 200, 200, 200, 255]
    );
    let palette = Some(vec![10, 20, 30, 40, 50, 60]);
    assert_eq!(
        read(
            png::ColorType::Indexed,
            png::BitDepth::One,
            palette,
            &[0b0100_0000]
        )?,
        [10, 20, 30, 255, 40, 50, 60, 255]
    );
    let deep = [1, 0, 2, 0, 3, 0, 255, 255, 4, 0, 5, 0, 6, 0, 0, 0];
    assert_eq!(
        read(png::ColorType::Rgba, png::BitDepth::Sixteen, None, &deep)?,
        [1, 2, 3, 255, 4, 5, 6, 0]
    );
    assert!(Picture::read(b"no picture").is_err());
    Ok(())
}
