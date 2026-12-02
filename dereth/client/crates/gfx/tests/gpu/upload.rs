//! Staged writes reach only the buffer they were made for, and a buffer copied into part of a
//! texture reaches only that part.
//!
//! Behaviour: none (experimental)

use dereth_gfx::{
    Buffer, BufferDesc, BufferUsage, Device, Format, Location, Rect, TextureDesc, TextureUsage,
    Touch, Use,
};

fn buffer(d: &mut Device, label: &'static str, size: u64) -> Buffer {
    d.create_buffer(&BufferDesc {
        label,
        size,
        usage: BufferUsage::STORAGE | BufferUsage::TRANSFER_SRC | BufferUsage::TRANSFER_DST,
        location: Location::Gpu,
    })
    .expect("a buffer")
}

/// **A write staged for a buffer destroyed before it is recorded lands nowhere**: a larger
/// buffer written and destroyed at once, and a smaller one made after it in its place and written
/// with its own bytes, read back hold only those bytes, and the validation layer reports nothing:
/// the destroyed buffer's write is not copied into whatever holds its place by then.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "draws on the hardware GPU: --features retail-dats, one GPU run at a time"
)]
fn a_write_staged_for_a_destroyed_buffer_lands_nowhere() {
    let mut d = crate::hardware();
    let gone = buffer(&mut d, "gone", 4096);
    d.write_buffer(gone, 0, &[0xAA; 4096]).expect("staged");
    d.destroy_buffer(gone);
    let kept = buffer(&mut d, "kept", 64);
    d.write_buffer(kept, 0, &[0x11; 64]).expect("staged");
    let back = d
        .create_buffer(&BufferDesc {
            label: "back",
            size: 64,
            usage: BufferUsage::TRANSFER_DST,
            location: Location::Readback,
        })
        .expect("a buffer");
    {
        let mut r = d.begin().expect("a recording");
        r.copy_buffer(kept, 0, back, 0, 64).expect("the copy");
        r.touch(&[Touch::Buffer(back, Use::HostRead)])
            .expect("the read");
        let ticket = r.submit().expect("submits");
        d.wait(ticket).expect("finishes");
    }
    let bytes = d.read_buffer(back, 0, 64).expect("reads back");
    assert!(bytes.iter().all(|b| *b == 0x11), "{bytes:?}");
    d.destroy_buffer(kept);
    d.destroy_buffer(back);
    crate::no_validation_errors();
}

/// **A buffer's bytes copied into part of a texture land in that part alone**: into a texture of
/// four bytes a texel, an area whose rows are not of a multiple of 256 bytes, from an offset that
/// is not of 512; into a BC7 texture, an area of whole blocks whose rows are, from the buffer's
/// start. Read back, each texture holds the buffer's bytes in the area, row by row, and what it
/// held before everywhere else, and the validation layer reports nothing.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "draws on the hardware GPU: --features retail-dats, one GPU run at a time"
)]
fn a_buffers_bytes_copied_into_part_of_a_texture_land_in_that_part_alone() {
    let mut d = crate::hardware();
    let cases = [
        (
            Format::Rgba8Unorm,
            (64, 16),
            Rect {
                x: 12,
                y: 4,
                width: 20,
                height: 8,
            },
            4,
        ),
        (
            Format::Bc7,
            (512, 16),
            Rect {
                x: 64,
                y: 8,
                width: 256,
                height: 8,
            },
            0,
        ),
    ];
    for (format, (width, height), area, offset) in cases {
        let t = d
            .create_texture(&TextureDesc {
                label: "copied into",
                width,
                height,
                mips: 1,
                format,
                usage: TextureUsage::SAMPLED | TextureUsage::TRANSFER_SRC,
            })
            .expect("a texture");
        let before = vec![0x5A; format.level_bytes(width, height) as usize];
        d.upload_texture(t, 0, &before).expect("uploads");
        // A row of texels, or of blocks four texels high.
        let block = if format.is_block() { 4 } else { 1 };
        let copied = format.level_bytes(area.width, area.height);
        let bytes: Vec<u8> = (0..copied).map(|i| (i % 251) as u8).collect();
        let src = buffer(&mut d, "copied from", offset + copied);
        d.write_buffer(src, offset, &bytes).expect("staged");
        {
            let mut r = d.begin().expect("a recording");
            r.copy_buffer_to_texture(src, offset, t, area)
                .expect("the copy");
            let ticket = r.submit().expect("submits");
            d.wait(ticket).expect("finishes");
        }
        let back = d.read_texture(t, 0).expect("reads back");
        let row = format.level_bytes(width, block) as usize;
        let unit = format.level_bytes(block, block) as usize;
        let area_row = format.level_bytes(area.width, block) as usize;
        let (x, y) = (
            area.x as usize / block as usize,
            area.y as usize / block as usize,
        );
        let mut want = before.clone();
        for (r, from) in bytes.chunks(area_row).enumerate() {
            let at = (y + r) * row + x * unit;
            want[at..at + area_row].copy_from_slice(from);
        }
        let wrong = back.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(back.len(), want.len(), "{format:?}: the level's bytes");
        assert_eq!(wrong, 0, "{format:?}: {wrong} bytes differ");
        d.destroy_texture(t);
        d.destroy_buffer(src);
    }
    crate::no_validation_errors();
}
