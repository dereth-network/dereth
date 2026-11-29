// Tree pictures block-compressed: each 4x4 block of a picture written as one 16-byte BC7 block of
// mode 6, four channels between two end colors, sixteen steps between them. The end colors lie on
// the line through the block's colors that spreads them most, at the farthest two of them, each
// kept to seven bits a channel and a shared low bit; every texel takes the nearest step.
import bindless;

struct Push
{
    // The picture read, by its index in the table; the buffer the blocks are written to.
    uint source;
    uint blocks;
    // The blocks across and down, and the picture's texel the first block starts at.
    uint across;
    uint down;
    uint x;
    uint y;
};

[[vk::push_constant]]
ConstantBuffer<Push> push;

// The sixteen steps' weights, out of 64.
static const uint WEIGHTS[16] = { 0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64 };

// An end color kept: seven bits a channel and the low bit `p`, as the block holds it.
uint4 kept(float4 c, uint p)
{
    return uint4(clamp(round((c - float(p)) * 0.5), 0.0, 127.0));
}

// The color an end color kept stands for, eight bits a channel.
float4 widened(uint4 q, uint p)
{
    return float4(q * 2 + p);
}

// Step `k` between the end colors `a` and `b`, as a decoder makes it.
float4 step_of(float4 a, float4 b, uint k)
{
    uint w = WEIGHTS[k];
    return floor(((64.0 - float(w)) * a + float(w) * b + 32.0) / 64.0);
}

// Each texel's nearest step between `a` and `b`, and the squared error of them all.
float nearest(float4 texels[16], float4 a, float4 b, out uint idx[16])
{
    float4 steps[16];
    for (uint k = 0; k < 16; k++)
    {
        steps[k] = step_of(a, b, k);
    }
    float total = 0.0;
    for (uint i = 0; i < 16; i++)
    {
        float best = 1e30;
        uint at = 0;
        for (uint k = 0; k < 16; k++)
        {
            float4 d = texels[i] - steps[k];
            float e = dot(d, d);
            if (e < best)
            {
                best = e;
                at = k;
            }
        }
        idx[i] = at;
        total += best;
    }
    return total;
}

// `bits` bits of `value` written into the block from bit `at`.
void put(inout uint4 block, inout uint at, uint value, uint bits)
{
    uint word = at / 32;
    uint shift = at % 32;
    block[word] |= value << shift;
    if (shift + bits > 32)
    {
        block[word + 1] |= value >> (32 - shift);
    }
    at += bits;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void cs_encode(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= push.across || id.y >= push.down)
    {
        return;
    }
    Texture2D picture = textures[NonUniformResourceIndex(push.source)];
    int2 corner = int2(push.x + id.x * 4, push.y + id.y * 4);
    float4 texels[16];
    float4 mean = 0.0;
    for (uint i = 0; i < 16; i++)
    {
        texels[i] = round(picture.Load(int3(corner + int2(i % 4, i / 4), 0)) * 255.0);
        mean += texels[i];
    }
    mean /= 16.0;
    // The line that spreads the colors most, found by turning a guess toward it a few times.
    float4x4 spread = 0.0;
    for (uint i = 0; i < 16; i++)
    {
        float4 d = texels[i] - mean;
        spread += float4x4(d * d.x, d * d.y, d * d.z, d * d.w);
    }
    float4 axis = float4(1.0, 1.0, 1.0, 1.0);
    for (uint n = 0; n < 8; n++)
    {
        axis = mul(spread, axis);
        float len = length(axis);
        axis = len > 1e-6 ? axis / len : float4(0.5, 0.5, 0.5, 0.5);
    }
    float lo = 1e30;
    float hi = -1e30;
    for (uint i = 0; i < 16; i++)
    {
        float t = dot(texels[i] - mean, axis);
        lo = min(lo, t);
        hi = max(hi, t);
    }
    float4 a = clamp(mean + axis * lo, 0.0, 255.0);
    float4 b = clamp(mean + axis * hi, 0.0, 255.0);
    // The low bits that keep the end colors best, each tried both ways.
    uint best_pa = 0;
    uint best_pb = 0;
    float best = 1e30;
    uint idx[16];
    for (uint pa = 0; pa < 2; pa++)
    {
        for (uint pb = 0; pb < 2; pb++)
        {
            uint tried[16];
            float e = nearest(texels, widened(kept(a, pa), pa), widened(kept(b, pb), pb), tried);
            if (e < best)
            {
                best = e;
                best_pa = pa;
                best_pb = pb;
                idx = tried;
            }
        }
    }
    uint4 qa = kept(a, best_pa);
    uint4 qb = kept(b, best_pb);
    // The first texel's step must be in the lower half: where it is not, the ends swap.
    if (idx[0] >= 8)
    {
        uint4 q = qa;
        qa = qb;
        qb = q;
        uint p = best_pa;
        best_pa = best_pb;
        best_pb = p;
        for (uint i = 0; i < 16; i++)
        {
            idx[i] = 15 - idx[i];
        }
    }
    uint4 block = 0;
    uint at = 0;
    put(block, at, 1u << 6, 7);
    for (uint c = 0; c < 4; c++)
    {
        put(block, at, qa[c], 7);
        put(block, at, qb[c], 7);
    }
    put(block, at, best_pa, 1);
    put(block, at, best_pb, 1);
    put(block, at, idx[0], 3);
    for (uint i = 1; i < 16; i++)
    {
        put(block, at, idx[i], 4);
    }
    uint offset = (id.y * push.across + id.x) * 16;
    rw_buffers[NonUniformResourceIndex(push.blocks)].Store4(offset, block);
}
