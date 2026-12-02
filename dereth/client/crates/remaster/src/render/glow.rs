//! The glow layer: the additive surfaces of the cards drawn apart
//! ([`crate::scene::ParticleDraw::glow`]), added in display values into a target of their own,
//! which the composite adds to the finished frame after the post passes. The classic look adds a
//! glow to what is drawn in display values; drawn so, the remaster's glow adds the same light
//! whatever the frame's linear light, exposure and smoothing do to everything else.
//!
//! What goes in is the caller's choice, card by card; the layer itself is the same for any.

use dereth_gfx::{
    ColorAttachment, DepthAttachment, Device, Format, Load, RasterPass, Recorder, Rect, Texture,
    TextureDesc, TextureUsage, Touch, Use,
};

/// The glow layer's format: unclamped, so the cards add as far as they reach before the composite
/// holds the frame to display values.
pub const GLOW: Format = Format::Rgba16Float;

/// The glow layer's target, made at the world's size when a frame first draws into it and kept
/// while that size holds.
#[derive(Debug, Default)]
pub(crate) struct GlowLayer {
    target: Option<(Texture, u32, (u32, u32))>,
}

impl GlowLayer {
    /// The target at `made`, the world's size, and its index in the table: made, or made again
    /// at a new size.
    ///
    /// # Errors
    /// What the device refuses.
    pub(crate) fn target(
        &mut self,
        gfx: &mut Device,
        made: (u32, u32),
    ) -> Result<(Texture, u32), dereth_gfx::Error> {
        match self.target {
            Some((tex, index, size)) if size == made => Ok((tex, index)),
            old => {
                if let Some((tex, ..)) = old {
                    gfx.destroy_texture(tex);
                }
                let tex = gfx.create_texture(&TextureDesc {
                    label: "remaster glow layer",
                    width: made.0,
                    height: made.1,
                    mips: 1,
                    format: GLOW,
                    usage: TextureUsage::COLOR_TARGET
                        | TextureUsage::SAMPLED
                        | TextureUsage::TRANSFER_SRC,
                })?;
                let index = gfx.bind_texture(tex)?;
                self.target = Some((tex, index, made));
                Ok((tex, index))
            }
        }
    }
}

/// One frame's glow layer: its target and its index in the table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlowPlan {
    pub target: Texture,
    pub index: u32,
}

impl GlowPlan {
    /// Record one of the layer's passes over `area`: cleared first when `first`, then the cards
    /// `draw` draws, each tested against `depth` and writing none.
    ///
    /// # Errors
    /// What the layer refuses.
    pub(crate) fn record(
        &self,
        r: &mut Recorder<'_>,
        area: Rect,
        depth: Texture,
        first: bool,
        touches: &[Touch],
        draw: impl FnOnce(&mut dereth_gfx::Draw<'_>) -> Result<(), dereth_gfx::Error>,
    ) -> Result<(), dereth_gfx::Error> {
        r.raster(
            &RasterPass {
                name: "glow layer",
                color: &[ColorAttachment {
                    texture: self.target,
                    load: if first {
                        Load::Clear([0.0; 4])
                    } else {
                        Load::Keep
                    },
                }],
                depth: Some(DepthAttachment {
                    texture: depth,
                    clear: None,
                    write: false,
                }),
                touches,
                area: Some(area),
            },
            draw,
        )
    }

    /// What the composite does with the layer: read it.
    pub(crate) fn read(&self) -> Touch {
        Touch::Texture(self.target, Use::Sampled)
    }
}
