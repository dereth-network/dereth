//! A converted world's surfaces under their own detail (`CD-ac2-surface-detail`): a surface the
//! world's surface detail names is detailed by its own picture, laid on by a signed add, in place
//! of its class's detail, under Environment Detail Textures. The game's own surfaces are the
//! shared guard's ([`super`]).

use super::{converted_world, detail_of, frame, moved, store, Place};

/// Behaviour: rendering.detail-textures.a-worlds-surface-detail-details-its-own-surfaces
/// **A named surface takes its own detail, under the same option.** With a surface detail naming
/// Holtburg's surfaces, each detailed by another picture than its class's and laid on by a signed
/// add, the environment detail moves Holtburg's pixels away from the frame its class's detail
/// draws; with the option off, the frame is the plain one byte for byte: no detail at all.
///
/// Oracle: the retail dats, a surface detail written for them; a GPU device.
#[test]
fn a_surface_the_world_details_takes_its_own_picture_only_with_the_option_on() {
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-surface-detail").expect("scratch");
    let mut gpu = crate::common::test_gpu(400, 300);
    let plain = std::sync::Arc::new(store());
    let (class_on, _) = frame(&plain, &mut gpu, Place::Holtburg, true);
    let (off, _) = frame(&plain, &mut gpu, Place::Holtburg, false);
    assert!(
        moved(&class_on, &off) > 0,
        "the class's detail moves nothing here, so this cannot see"
    );
    // The landscape class's picture, which no building or room is detailed by, for every surface
    // of the portal file's first 64 K surface ids: Holtburg's buildings' and rooms' among them.
    let world = std::sync::Arc::new(converted_world(
        &scratch,
        "every",
        &[(
            dereth_assets::ac2_content::SURFACE_DETAIL,
            detail_of(0x0800_0000..0x0801_0000, 0x0500_1786).encode(),
        )],
    ));
    let (own_on, _) = frame(&world, &mut gpu, Place::Holtburg, true);
    let (own_off, _) = frame(&world, &mut gpu, Place::Holtburg, false);
    let changed = moved(&class_on, &own_on);
    eprintln!(
        "surface detail: {changed} of {} bytes moved from the class's detail",
        class_on.len()
    );
    assert!(
        changed > 0,
        "the surfaces' own detail drew nothing of its own"
    );
    assert_eq!(
        moved(&off, &own_off),
        0,
        "with the option off, a surface's own detail was still drawn"
    );
}
