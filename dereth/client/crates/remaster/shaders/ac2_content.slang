// What the remaster draws only for a world converted from Asheron's Call 2 (`src/ac2_content.rs`):
// its dungeons' lights falling off on what stands in them as they do there, its rooms' walls in
// their own baked light, and its surfaces under their own detail pictures. Nothing here reaches a
// retail world: none of its lights is of the fourth kind, none of its rooms' rows names a light
// of its own, and none of its materials a detail of its own.
module ac2_content;

import bindless;
import frame;

// The kind a point light of a converted world's own dungeon is, after retail's point (1), spot
// (2) and directional (3): it falls off by its own attenuation.
public static const float OWN_FALLOFF = 4.0;

// The light at a point `p` with unit normal `n` of light `l` in the light pools `lights` (four
// float4 rows a light), a point light of a converted world's own dungeon: its diffuse times N.L
// over its attenuation, `a0 + a1 d + a2 d^2` at distance `d`, inside its range. The attenuation's
// constant is in its third row's last value and the rest in its fourth row's last two.
public float3 own_falloff_light(uint lights, uint l, float3 p, float3 n)
{
    float4 lp = row(lights, l * 4);
    float4 ld = row(lights, l * 4 + 1);
    float3 d = lp.xyz - p;
    float dist = length(d);
    if (dist >= lp.w)
    {
        return float3(0.0, 0.0, 0.0);
    }
    float3 L = d / max(dist, 1e-6);
    float a0 = row(lights, l * 4 + 2).w;
    float4 b = row(lights, l * 4 + 3);
    return ld.rgb * max(dot(n, L), 0.0) / max(a0 + b.z * dist + b.w * dist * dist, 1e-6);
}

// Where the own light of the room whose instance's rows start at `at` in `instances` starts in the
// room light pool, one more than its place; 0 for a room without one, as every retail room is: its
// eighth row's third value, as a word.
public uint own_light_at(uint instances, uint at)
{
    return row_u(instances, at + 7).z;
}

// A converted world's room's own light at vertex `vertex` of the room's piece, its words from
// `start` (one more than their place) in the room light pool `pool`: the vertex's color as the
// world's record gives it, red in the lowest byte. It is the room's walls' baked light, in place of
// retail's burn of the static lights about it. Where the room's own light is also to be doubled
// and turned with the wall's facing, as Asheron's Call 2 lights its rooms, it is here.
public float3 own_room_light(uint pool, uint start, uint vertex)
{
    uint w = buffers[NonUniformResourceIndex(pool)].Load((start - 1 + vertex) * 4);
    return float3(float(w & 0xFF), float((w >> 8) & 0xFF), float((w >> 16) & 0xFF)) / 255.0;
}

// A converted world's surface's own detail laid on `t`, the surface's own color, as Asheron's Call
// 2 lays it, before the light: its picture at `uv` times its tiling, less a half, added, faded out
// as the vertex's `alpha` does, each channel kept to 0 to 1. Only where the material's maps
// (`material_maps`, its entry in the maps table `maps`, the detail in the entry's second row) name
// one and the class detail it takes the place of is drawn (`class_on`). Whether it was laid on.
public bool own_detail(uint maps, uint material_maps, uint sampler, float2 uv, float alpha,
                       bool class_on, inout float4 t)
{
    if (!class_on || material_maps == 0xFFFFFFFF)
    {
        return false;
    }
    uint4 d = row_u(maps, material_maps * 2 + 1);
    if (d.x == 0xFFFFFFFF)
    {
        return false;
    }
    float4 p = sample(d.x, sampler, uv * asfloat(d.y));
    t.rgb = saturate(t.rgb + (p.rgb - 0.5) * alpha);
    return true;
}
