// The level bias the shaders lay on a surface's samples themselves. The upscaler draws on fewer
// pixels than the display has and sharpens what the surfaces' textures show by as many levels as
// it leaves out; a device's samplers carry that bias, but a device whose samplers take none of
// their own (a portability implementation over Metal) has its shaders lay it on instead, from the
// frame's constants. Elsewhere the bias here is 0 and every sample is the one it was.
//
// A fragment or compute entry point that samples a surface takes the frame's bias first
// (`take_mip_bias`); the samples read it through `surface_bias`.
module mip;

import bindless;
import frame;

// The frame constants' row of the bias, x in levels (never above 0).
public static const uint FRAME_MIP_BIAS = 25;

// This invocation's bias, 0 until its entry point takes the frame's.
public static float surface_bias = 0.0;

// Take the bias of the frame's constants `frame` for this invocation's samples.
public void take_mip_bias(uint frame)
{
    surface_bias = row(frame, FRAME_MIP_BIAS).x;
}

// `sample`, with this invocation's bias laid on.
public float4 sample_surface(uint texture, uint sampler, float2 uv)
{
    return textures[NonUniformResourceIndex(texture)].SampleBias(
        samplers[NonUniformResourceIndex(sampler)], uv, surface_bias);
}

// A step across a picture, as a sample whose level is worked out from its steps takes it with
// this invocation's bias laid on: the level grows by the steps' log, so `bias` more levels is the
// step scaled by two to its power.
public float2 surface_step(float2 d)
{
    return d * exp2(surface_bias);
}
