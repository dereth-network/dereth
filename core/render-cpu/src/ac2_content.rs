//! What a converted world's content needs of the stage chain that the game's never does: a surface
//! a world converted from Asheron's Call 2 details with a picture of its own takes it by a signed
//! add, as Asheron's Call 2 lays its detail on, where the game multiplies its class picture over
//! every building and room alike. Only a surface the world's own surface detail names is drawn
//! with it; the game's content never is.

use crate::pso::{StageOp, StageOps, TexArg, TexOp};

impl StageOps {
    /// [`Self::SINGLE_PASS_DETAIL`] with the surface's own detail picture laid on by a signed add,
    /// stage 1 COLOROP `ADDSIGNED(TEXTURE, CURRENT)`. The detail is added to the surface's picture
    /// before it is lit, as Asheron's Call 2 orders its stages, so the pixel shader adds it ahead
    /// of stage 0's light.
    pub const SINGLE_PASS_SIGNED_DETAIL: Self = Self {
        stages: [
            Self::SINGLE_PASS_DETAIL.stages[0],
            StageOp {
                color_op: TexOp::AddSigned,
                color_arg1: TexArg::Texture,
                color_arg2: TexArg::Current,
                alpha_op: TexOp::Modulate,
                alpha_arg1: TexArg::Texture,
                alpha_arg2: TexArg::Current,
            },
        ],
    };
}
