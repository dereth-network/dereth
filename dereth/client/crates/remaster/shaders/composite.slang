// The remaster's world composited into the frame: its colors and its depth written into the
// frame's own target within the world's rectangle, so the interface draws over it as it draws
// over the ordinary world. An upscaler leaves the colors at the display's size and the depth at the
// render size, which is read scaled. A frame drawn smaller than the display without one has its
// colors read scaled too, and filtered. The glow layer, at the render size, is added to the colors
// in display values, read as the depth is.
import bindless;

struct Push
{
    uint color;
    uint depth;
    // The world's rectangle's top-left corner on the frame's target.
    int x;
    int y;
    // The depth's size over the colors', each way.
    float depth_x;
    float depth_y;
    // The colors' size over the world's rectangle's, each way: 1 where they are the display's.
    float color_x;
    float color_y;
    // The colors' size, from their target's top-left corner, the size their target was made at,
    // and the sampler they are read with where they are scaled.
    float shown_x;
    float shown_y;
    float made_x;
    float made_y;
    uint sampler;
    // The glow layer (~0 for none).
    uint glow;
};

[[vk::push_constant]]
ConstantBuffer<Push> push;

struct Out
{
    float4 color : SV_Target0;
    float depth : SV_Depth;
};

[shader("fragment")]
Out fs_main(float4 position : SV_Position)
{
    int2 p = int2(position.xy) - int2(push.x, push.y);
    Out o;
    if (push.color_x == 1.0 && push.color_y == 1.0)
    {
        o.color = textures[NonUniformResourceIndex(push.color)].Load(int3(p, 0));
    }
    else
    {
        float2 shown = float2(push.shown_x, push.shown_y);
        float2 at = clamp((float2(p) + 0.5) * float2(push.color_x, push.color_y), 0.5, shown - 0.5);
        o.color = textures[NonUniformResourceIndex(push.color)].SampleLevel(
            samplers[NonUniformResourceIndex(push.sampler)], at / float2(push.made_x, push.made_y),
            0.0);
    }
    int2 q = int2((float2(p) + 0.5) * float2(push.depth_x, push.depth_y));
    o.depth = textures[NonUniformResourceIndex(push.depth)].Load(int3(q, 0)).x;
    if (push.glow != 0xFFFFFFFF)
    {
        float3 g = textures[NonUniformResourceIndex(push.glow)].Load(int3(q, 0)).rgb;
        o.color.rgb = saturate(o.color.rgb + g);
    }
    return o;
}
