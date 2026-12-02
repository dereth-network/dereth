//! Tree pictures packed as BC7 blocks read back close to the pictures drawn: a row of pictures
//! with the sharp edges of a crown's coverage, smooth shading and fine noise, packed into a page,
//! then read from the page on the device texel for texel.

use dereth_gfx::{
    ColorAttachment, ColorTarget, Cull, Format, GraphicsDesc, Load, RasterPass, Rect, Shader,
    TextureDesc, TextureUsage, Touch, Use,
};
use dereth_remaster::render::pack::{Packer, PACKED};
use dereth_remaster::shaders::{spirv, Entry};

const WIDTH: u32 = 4096;
const HEIGHT: u32 = 256;

/// A row of sixteen pictures: in each, a crown of overlapping discs with hard coverage edges,
/// shaded from one side, with a texel's worth of noise; outside it, nothing.
fn row() -> Vec<u8> {
    let mut px = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (tx, ty) = ((x % 256) as f32 - 128.0, y as f32 - 128.0);
            let view = (x / 256) as f32;
            let lobes = [
                (0.0, -40.0, 70.0),
                (-35.0, 20.0, 50.0),
                (40.0 - view, 25.0, 45.0),
            ];
            let inside = lobes
                .iter()
                .any(|(cx, cy, r)| (tx - cx) * (tx - cx) + (ty - cy) * (ty - cy) < r * r);
            if !inside {
                continue;
            }
            let noise = ((x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) >> 13) % 17;
            let shade = (0.5 + 0.5 * ((tx + ty) / 256.0)).clamp(0.0, 1.0);
            let i = ((y * WIDTH + x) * 4) as usize;
            px[i] = (40.0 + 60.0 * shade) as u8 + noise as u8;
            px[i + 1] = (70.0 + 120.0 * shade) as u8 + noise as u8;
            px[i + 2] = (30.0 + 40.0 * shade) as u8;
            px[i + 3] = 255;
        }
    }
    px
}

fn shader(e: Entry) -> Shader<'static> {
    Shader {
        spirv: spirv(e),
        dxil: e.dxil_bytes(),
        entry: e.name(),
    }
}

/// A row packed into a page reads back from it within a few levels of what was drawn, on average
/// and at nearly every texel; the coverage outside the crowns stays nothing.
///
/// Behaviour: remaster.memory.tree-pictures-are-kept-packed-close-to-their-drawing
#[test]
#[cfg_attr(
    not(all(feature = "retail-dats", feature = "gpu")),
    ignore = "draws on the hardware GPU: --features retail-dats,gpu, one GPU run at a time"
)]
fn a_packed_row_of_tree_pictures_reads_back_within_a_few_levels() {
    let mut d = crate::hardware();
    let Some(packer) = Packer::new(&mut d).expect("the packer") else {
        assert!(
            !d.caps().block_compression,
            "a device that samples BC7 packs the pictures"
        );
        return;
    };
    let source = row();
    let mut make = |label, format, usage| {
        d.create_texture(&TextureDesc {
            label,
            width: WIDTH,
            height: if format == PACKED { HEIGHT * 8 } else { HEIGHT },
            mips: 1,
            format,
            usage,
        })
        .expect("a texture")
    };
    let drawn = make("drawn", Format::Rgba8Unorm, TextureUsage::SAMPLED);
    let normals = make("normals", Format::Rgba8Unorm, TextureUsage::SAMPLED);
    let page = make("page", PACKED, TextureUsage::SAMPLED);
    let normal_page = make("normal page", PACKED, TextureUsage::SAMPLED);
    let read = make(
        "read",
        Format::Rgba8Unorm,
        TextureUsage::COLOR_TARGET | TextureUsage::TRANSFER_SRC,
    );
    d.upload_texture(drawn, 0, &source).expect("uploads");
    d.upload_texture(normals, 0, &source).expect("uploads");
    let index = [drawn, normals, page].map(|t| d.bind_texture(t).expect("an index"));
    let copy = d
        .create_graphics_pipeline(&GraphicsDesc {
            label: "read the page",
            vertex: dereth_gfx_passes::shaders::fullscreen(),
            fragment: Some(shader(Entry::CopyFsMain)),
            color: &[ColorTarget {
                format: Format::Rgba8Unorm,
                blend: None,
                write_alpha: true,
            }],
            depth: None,
            cull: Cull::None,
        })
        .expect("the pipeline");
    {
        let mut r = d.begin().expect("a recording");
        packer
            .record(
                &mut r,
                [(drawn, index[0]), (normals, index[1])],
                Rect {
                    x: 0,
                    y: 0,
                    width: WIDTH,
                    height: HEIGHT,
                },
                [page, normal_page],
                (0, 0),
            )
            .expect("packs");
        r.raster(
            &RasterPass {
                name: "read",
                color: &[ColorAttachment {
                    texture: read,
                    load: Load::Clear([0.0; 4]),
                }],
                depth: None,
                touches: &[Touch::Texture(page, Use::Sampled)],
                area: None,
            },
            |draw| {
                draw.set_pipeline(copy)?;
                draw.push(0, &index[2].to_le_bytes())?;
                draw.draw(3, 1, 0, 0);
                Ok(())
            },
        )
        .expect("reads the page");
        let ticket = r.submit().expect("submits");
        d.wait(ticket).expect("finishes");
    }
    let back = d.read_texture(read, 0).expect("reads back");
    let mut errors: Vec<u32> = source
        .iter()
        .zip(&back)
        .map(|(a, b)| u32::from(a.abs_diff(*b)))
        .collect();
    let mean = errors.iter().sum::<u32>() as f64 / errors.len() as f64;
    let empty_kept = source
        .chunks(4)
        .zip(back.chunks(4))
        .filter(|(a, _)| a[3] == 0)
        .all(|(_, b)| b[3] <= 8);
    errors.sort_unstable();
    let p99 = errors[errors.len() * 99 / 100];
    let worst = *errors.last().unwrap_or(&0);
    eprintln!("packed row: mean {mean:.2} levels, 99% within {p99}, worst {worst}");
    assert!(mean < 1.0, "mean {mean:.2} levels");
    assert!(p99 <= 4, "99% within {p99} levels");
    assert!(empty_kept, "the coverage outside the crowns stays nothing");
    drop(d);
    crate::no_validation_errors();
}
