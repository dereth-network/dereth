//! The interface's own art, which names no game and so lives in its own crate
//! ([`dereth_horizon_art`]), shared with the second game's Horizon.

pub use dereth_horizon_art::*;

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental Horizon interface)
    use super::*;

    /// The art behind the interface is the files the host handed over: drawn from them when
    /// they are there, and plainly where they are not.
    #[test]
    fn the_art_draws_from_the_files_the_host_hands_over() {
        let built_in = Pieces::built_in().unwrap();
        let art = crate::art::Art::new(std::sync::Arc::new(built_in.clone()));
        assert!(art.has_piece("window.tl"));
        let sprite = art.piece("window.tl", 1.0).expect("the piece");
        assert!(art.image(sprite.tex).is_some(), "its atlas decoded");
        assert!(art.font(crate::art::Family::Body, 13.0).is_some());
        // Only the manifest: the piece is named, and its atlas is not there to draw it from.
        let mut manifest_only = Pieces::new();
        manifest_only.insert(MANIFEST, built_in.get(MANIFEST).unwrap().to_vec());
        let art = crate::art::Art::new(std::sync::Arc::new(manifest_only));
        assert!(art.has_piece("window.tl"));
        assert_eq!(art.piece("window.tl", 1.0), None);
        assert!(art.font(crate::art::Family::Body, 13.0).is_none());
        let empty = crate::art::Art::new(std::sync::Arc::new(Pieces::new()));
        assert!(!empty.has_piece("window.tl"));
    }

    #[test]
    fn the_built_in_fonts_cover_every_family_the_interface_draws_and_their_glyphs_fit_their_pages()
    {
        let pieces = Pieces::built_in().unwrap();
        let table = FontTable::parse(pieces.get(FONTS).unwrap()).unwrap();
        let mut pages = Vec::new();
        for page in 0..table.pages {
            let path = font_page_path(u16::try_from(page).unwrap());
            pages.push(decode_png(pieces.get(&path).unwrap()).unwrap());
        }
        for family in crate::art::Family::ALL {
            let fam = &table.families[family.file_stem()];
            assert!(!fam.sizes.is_empty(), "{family:?}");
            for size in &fam.sizes {
                let font = size.font(fam.factor);
                for ch in ['A', 'g', '0', '?'] {
                    assert!(font.glyph(ch).is_some(), "{family:?} {}: {ch}", size.size);
                }
                for g in font.glyphs.values() {
                    let page = &pages[usize::from(g.page)];
                    assert!(u32::from(g.x) + u32::from(g.w) <= page.width);
                    assert!(u32::from(g.y) + u32::from(g.h) <= page.height);
                }
            }
        }
        // Text asked for at 8.5 is drawn from the size nearest 8.5 times the factor, and that
        // size's table answers as 8.5 asks: drawn unscaled.
        let (size, factor) = table.nearest("Body", 8.53).unwrap();
        assert!((size.size - (8.53 * factor).round()).abs() < f32::EPSILON);
        let font = size.font(factor);
        assert!((font.point_size * factor - size.size).abs() < 1e-3);
    }

    /// Each glyph page is kept a byte a pixel, and is the page it was when it was kept four bytes
    /// a pixel: white, its alpha the PNG's grey, texel for texel.
    #[test]
    fn every_glyph_page_is_kept_a_byte_a_pixel_and_is_the_page_it_was_in_four() {
        let pieces = Pieces::built_in().unwrap();
        let table = FontTable::parse(pieces.get(FONTS).unwrap()).unwrap();
        let art = crate::art::Art::new(std::sync::Arc::new(pieces.clone()));
        let face = art.font(crate::art::Family::Body, 13.0).unwrap();
        for page in 0..u16::try_from(table.pages).unwrap() {
            let bytes = pieces.get(&font_page_path(page)).unwrap();
            let four = decode_png(bytes).unwrap();
            let mask = decode_mask(bytes).unwrap();
            assert_eq!((mask.width, mask.height), (four.width, four.height));
            assert_eq!(mask.alpha.len(), (mask.width * mask.height) as usize);
            let was: Vec<u8> = four.bgra.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
            assert!(mask.alpha == was, "page {page}");
            let tex = art.font_page(&face, page).unwrap();
            assert!(
                art.pixels(tex) == Some(crate::art::Pixels::White(std::sync::Arc::new(mask))),
                "page {page} as the art keeps it"
            );
        }
    }

    /// A glyph drawn at another size than its own is made from its page kept a byte a pixel
    /// exactly as from the same page four bytes a pixel, white: byte for byte, in every family
    /// at every size, drawn smaller and larger.
    #[test]
    fn a_glyph_resampled_from_its_page_in_one_byte_is_the_glyph_resampled_from_four() {
        use crate::resample::{resample, resample_pixels};
        let pieces = Pieces::built_in().unwrap();
        let table = FontTable::parse(pieces.get(FONTS).unwrap()).unwrap();
        let pages: Vec<(crate::art::Pixels, crate::art::Image)> = (0..table.pages)
            .map(|page| {
                let path = font_page_path(u16::try_from(page).unwrap());
                let mask = decode_mask(pieces.get(&path).unwrap()).unwrap();
                let four = mask.to_image();
                (crate::art::Pixels::White(std::sync::Arc::new(mask)), four)
            })
            .collect();
        let mut compared = 0;
        for family in crate::art::Family::ALL {
            let fam = &table.families[family.file_stem()];
            for size in &fam.sizes {
                let font = size.font(fam.factor);
                for ch in ('0'..='9').chain('A'..='Z').chain('a'..='z') {
                    let Some(g) = font.glyph(ch) else { continue };
                    let (one, four) = &pages[usize::from(g.page)];
                    let src = crate::draw::Rect::new(
                        f32::from(g.x),
                        f32::from(g.y),
                        f32::from(g.w),
                        f32::from(g.h),
                    );
                    for k in [0.75_f32, 1.3, 2.0] {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let out = (
                            (f32::from(g.w) * k).round().max(1.0) as u32,
                            (f32::from(g.h) * k).round().max(1.0) as u32,
                        );
                        let a = resample_pixels(one, src, out);
                        let b = resample(four, src, out);
                        assert!(a == b, "{family:?} {} {ch:?} at {k}", size.size);
                        compared += 1;
                    }
                }
            }
        }
        assert!(compared > 1000, "{compared} glyphs compared");
    }
}
