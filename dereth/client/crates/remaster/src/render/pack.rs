//! Tree pictures kept block-compressed: a picture drawn into a target of four bytes a texel,
//! written on the device as BC7 blocks (`shaders/bc7.slang`) and copied into a page of them,
//! which holds a quarter of the bytes. Where the device cannot, the pages keep four bytes a texel
//! and are drawn into directly.

use dereth_gfx::{
    Backend, Buffer, BufferDesc, BufferUsage, ComputeDesc, Device, Format, Location, Pipeline,
    Recorder, Rect, Texture, Touch, Use,
};

use super::shader;
use crate::shaders::Entry;

/// The pages' format where they are compressed.
pub const PACKED: Format = Format::Bc7;

/// The bytes of one block, four texels by four.
const BLOCK: u64 = 16;

/// The blocks of the largest area packed at once: an atlas row, its sixteen views across.
const MOST: u64 = (4096 / 4) * (256 / 4);

/// What packs pictures: its pipeline, and the buffers a color's blocks and a normal's are written
/// to, each with its index in the table.
#[derive(Debug, Clone, Copy)]
pub struct Packer {
    pipeline: Pipeline,
    blocks: [(Buffer, u32); 2],
}

impl Packer {
    /// A packer on `gfx`, or `None` where the device does not sample BC7 or does not copy into
    /// part of a texture from a buffer (Direct3D 12): its pages then keep four bytes a texel.
    ///
    /// # Errors
    /// What the device refuses.
    pub fn new(gfx: &mut Device) -> Result<Option<Self>, dereth_gfx::Error> {
        if gfx.backend() != Backend::Vulkan || !gfx.caps().block_compression {
            return Ok(None);
        }
        let pipeline = gfx.create_compute_pipeline(&ComputeDesc {
            label: "remaster tree pictures packed",
            shader: shader(Entry::Bc7CsEncode),
        })?;
        let buffer = |gfx: &mut Device| -> Result<(Buffer, u32), dereth_gfx::Error> {
            let b = gfx.create_buffer(&BufferDesc {
                label: "remaster tree pictures' blocks",
                size: MOST * BLOCK,
                usage: BufferUsage::STORAGE | BufferUsage::TRANSFER_SRC,
                location: Location::Gpu,
            })?;
            Ok((b, gfx.bind_buffer(b)?))
        };
        Ok(Some(Self {
            pipeline,
            blocks: [buffer(gfx)?, buffer(gfx)?],
        }))
    }

    /// The bytes it holds on the device.
    #[must_use]
    pub const fn bytes() -> u64 {
        MOST * BLOCK * 2
    }

    /// Record `area` of the color and normal pictures `from` (each with its index in the table)
    /// packed into the pages `into` at `to`, the area's corner there: an area of whole blocks.
    ///
    /// # Errors
    /// What the layer refuses, or an area past the most packed at once.
    pub fn record(
        &self,
        r: &mut Recorder<'_>,
        from: [(Texture, u32); 2],
        area: Rect,
        into: [Texture; 2],
        to: (u32, u32),
    ) -> Result<(), dereth_gfx::Error> {
        let (across, down) = (area.width / 4, area.height / 4);
        if u64::from(across) * u64::from(down) > MOST {
            return Err(dereth_gfx::Error::Invalid(format!(
                "{}x{} texels packed at once",
                area.width, area.height
            )));
        }
        for ((source, blocks), page) in from.into_iter().zip(self.blocks).zip(into) {
            r.compute(
                &[
                    Touch::Texture(source.0, Use::Sampled),
                    Touch::Buffer(blocks.0, Use::StorageWrite),
                ],
                |c| {
                    c.set_pipeline(self.pipeline)?;
                    c.push(
                        0,
                        &super::push_words(&[
                            source.1,
                            blocks.1,
                            across,
                            down,
                            u32::try_from(area.x).unwrap_or(0),
                            u32::try_from(area.y).unwrap_or(0),
                        ]),
                    )?;
                    c.dispatch(across.div_ceil(8), down.div_ceil(8), 1);
                    Ok(())
                },
            )?;
            r.copy_buffer_to_texture(
                blocks.0,
                0,
                page,
                Rect {
                    x: i32::try_from(to.0).unwrap_or(0),
                    y: i32::try_from(to.1).unwrap_or(0),
                    width: area.width,
                    height: area.height,
                },
            )?;
        }
        Ok(())
    }
}
