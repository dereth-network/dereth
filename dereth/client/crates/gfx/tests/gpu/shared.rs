//! Textures sharing memory take it in turns: each reads back what its own last pass drew, and a
//! use that would overlap another's, in one pass or by reading after the other took the memory,
//! is refused.
//!
//! Behaviour: none (experimental)

use dereth_gfx::{
    Backend, ColorAttachment, Format, Load, RasterPass, TextureDesc, TextureUsage, Touch, Use,
};

fn cleared(d: &mut dereth_gfx::Device, t: dereth_gfx::Texture, color: [f32; 4]) {
    let mut r = d.begin().expect("a recording");
    r.raster(
        &RasterPass {
            name: "clear",
            color: &[ColorAttachment {
                texture: t,
                load: Load::Clear(color),
            }],
            depth: None,
            touches: &[],
            area: None,
        },
        |_| Ok(()),
    )
    .expect("the pass records");
    let ticket = r.submit().expect("submits");
    d.wait(ticket).expect("finishes");
}

/// Two targets in memory the size of one: each, cleared, reads back its own color; the other's
/// pixels are gone once it has drawn, so reading them is refused, as is a pass that would draw
/// into one while sampling the other; drawn again, the first reads back its new color.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "draws on the hardware GPU: --features retail-dats, one GPU run at a time"
)]
fn textures_sharing_memory_take_it_in_turns_and_never_overlap_in_use() {
    let mut d = crate::hardware();
    if d.backend() != Backend::Vulkan {
        // Direct3D 12 gives each its own memory.
        return;
    }
    let m = d.create_shared_memory(64 * 64 * 4);
    let mut make = |label| {
        d.create_texture_in(
            &TextureDesc {
                label,
                width: 64,
                height: 64,
                mips: 1,
                format: Format::Rgba8Unorm,
                usage: TextureUsage::COLOR_TARGET
                    | TextureUsage::SAMPLED
                    | TextureUsage::TRANSFER_SRC,
            },
            m,
        )
        .expect("a target in the memory")
    };
    let (a, b) = (make("first"), make("second"));
    cleared(&mut d, a, [1.0, 0.0, 0.0, 1.0]);
    let px = crate::pixels(&d.read_texture(a, 0).expect("the first reads back"));
    assert!(px.iter().all(|p| *p == [255, 0, 0, 255]), "the first's red");
    cleared(&mut d, b, [0.0, 1.0, 0.0, 1.0]);
    let px = crate::pixels(&d.read_texture(b, 0).expect("the second reads back"));
    assert!(
        px.iter().all(|p| *p == [0, 255, 0, 255]),
        "the second's green"
    );
    assert!(
        d.read_texture(a, 0).is_err(),
        "the first's pixels are read after the second took the memory"
    );
    {
        let mut r = d.begin().expect("a recording");
        let both = r.raster(
            &RasterPass {
                name: "both",
                color: &[ColorAttachment {
                    texture: a,
                    load: Load::Clear([0.0; 4]),
                }],
                depth: None,
                touches: &[Touch::Texture(b, Use::Sampled)],
                area: None,
            },
            |_| Ok(()),
        );
        assert!(
            both.is_err(),
            "one pass drew into the first and sampled the second"
        );
    }
    cleared(&mut d, a, [0.0, 0.0, 1.0, 1.0]);
    let px = crate::pixels(&d.read_texture(a, 0).expect("the first reads back again"));
    assert!(
        px.iter().all(|p| *p == [0, 0, 255, 255]),
        "the first's blue"
    );
    d.destroy_texture(a);
    d.destroy_texture(b);
    d.destroy_shared_memory(m);
    drop(d);
    crate::no_validation_errors();
}
