//! Horizon's text drawn from glyph pages kept a byte a texel is the text drawn from the same pages
//! kept four bytes a texel, white: pixel for pixel, on every renderer this build has. The device
//! samples a one-byte white texture as white with that byte its alpha, under the point filter the
//! interface draws text at its own size with and the linear filter it draws turned text with.
//!
//! Fixtures, on each renderer this build has, on a hardware device: Horizon's own art, built in,
//! and a line of its body text in a colour, drawn at its own size, larger (made at the size it is
//! drawn) and turned, through the client's presentation.
//!
//! Behaviour: none (experimental Horizon interface)

#![cfg(gpu)]

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_client_runtime::present::Presentation;
use dereth_client_shell::gpu::Renderer;
use dereth_horizon::art::{Art, Face, Family, Pixels, TexId};
use dereth_horizon::draw::{Argb, DrawList, Overlay, Rect};
use dereth_horizon::pieces::Pieces;
use dereth_render::device::{AdapterKind, Backend};

const W: u32 = 480;
const H: u32 = 160;
const GOLD: Argb = 0xFFE0_C070;
const TEXT: &str = "Quests 8:02 PM Wgjy";

/// A renderer on `backend`, off screen, on a real GPU.
fn renderer(backend: Backend) -> Renderer {
    let r = Renderer::new_on(backend, None, W, H)
        .unwrap_or_else(|e| panic!("{backend:?}: these frames need a device and none opened: {e}"));
    assert_eq!(
        r.gpu.adapter_kind(),
        AdapterKind::Hardware,
        "{backend:?}: {} is a software rasteriser",
        r.gpu.adapter_name()
    );
    r
}

/// [`TEXT`] in `face`, its glyphs' pages named by `page`: at its own size from `(8, 8)`, half as
/// large again from `(8, 40)` and turned a little from `(8, 100)`.
fn line(face: &Face, page: &dyn Fn(u16) -> TexId) -> DrawList {
    let mut list = DrawList::default();
    for (y, k, turn) in [(8.0, 1.0, 0.0), (40.0, 1.5, 0.0), (100.0, 1.0, 0.2)] {
        let mut pen = 8.0;
        for ch in TEXT.chars() {
            let g = *face.font.glyph(ch).expect("the face has the character");
            #[allow(clippy::cast_precision_loss)]
            let advance = g.advance() as f32;
            if g.w > 0 && g.h > 0 {
                let src = Rect::new(
                    f32::from(g.x),
                    f32::from(g.y),
                    f32::from(g.w),
                    f32::from(g.h),
                );
                let dst = Rect::new(
                    pen + f32::from(g.x_offset) * k,
                    y + f32::from(g.y_offset) * k,
                    f32::from(g.w) * k,
                    f32::from(g.h) * k,
                );
                if turn == 0.0 {
                    list.image(page(g.page), src, dst, GOLD);
                } else {
                    list.image_turned(page(g.page), src, dst, GOLD, turn);
                }
            }
            pen += advance * k;
        }
    }
    list
}

/// `list` drawn from `art` over an empty frame, read back.
fn frame(r: &mut Renderer, art: &Art, list: &DrawList) -> Vec<u8> {
    let mut overlay = Overlay::default();
    // Twice: a picture drawn at another size is made once it has been asked for two frames running.
    for _ in 0..2 {
        overlay.compose(r, art, list, false, &[]);
    }
    Presentation::start_frame(r).expect("the frame starts");
    overlay.draw(r).expect("the text is drawn");
    Presentation::end_frame(r).expect("the frame ends");
    let (w, h, bgra) = r.capture_bgra().expect("the frame is read back");
    assert_eq!((w, h), (W, H));
    overlay.release(r);
    bgra
}

#[test]
fn horizon_text_from_one_byte_glyph_pages_is_the_text_from_four_byte_pages() {
    let _gpu = crate::common::gpu_lock();
    let pieces = Arc::new(Pieces::built_in().expect("the built-in art"));
    for backend in Backend::compiled() {
        let mut r = renderer(backend);
        // The art as the interface keeps it: its glyph pages a byte a texel.
        let one = Art::new(Arc::clone(&pieces) as Arc<dyn dereth_horizon::art::ArtFiles>);
        let face = one.font(Family::Body, 14.0).expect("the body face");
        let pages: BTreeMap<u16, TexId> = TEXT
            .chars()
            .filter_map(|ch| face.font.glyph(ch))
            .map(|g| (g.page, one.font_page(&face, g.page).expect("the page")))
            .collect();
        for tex in pages.values() {
            assert!(
                matches!(one.pixels(*tex), Some(Pixels::White(_))),
                "the page is kept a byte a texel"
            );
        }
        // The same pages four bytes a texel, white.
        let four = Art::empty();
        let wide: BTreeMap<u16, TexId> = pages
            .iter()
            .map(|(page, tex)| {
                let image = one.pixels(*tex).expect("the page").to_image();
                (*page, four.add_image((*image).clone()))
            })
            .collect();

        let from_one = frame(&mut r, &one, &line(&face, &|p| pages[&p]));
        let from_four = frame(&mut r, &four, &line(&face, &|p| wide[&p]));
        let inked = from_four
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] != [0, 0, 0])
            .count();
        assert!(
            inked > 1000,
            "{backend:?}: the text is drawn ({inked} pixels)"
        );
        let differing = from_one
            .as_chunks::<4>()
            .0
            .iter()
            .zip(from_four.as_chunks::<4>().0)
            .filter(|(a, b)| a[..3] != b[..3])
            .count();
        assert_eq!(differing, 0, "{backend:?}: pixels that differ");
    }
}
