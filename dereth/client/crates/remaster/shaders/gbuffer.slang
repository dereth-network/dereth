// The G-buffer pass for meshes: statics, objects and rooms, each drawn as a draw item (an
// instance and one surface's triangles) named by its indirect command's first instance.
//
// The light is worked out per vertex, from the item's class: the sun alone for what stands
// outdoors, the item's own set of at most eight lights indoors, and for a room's walls the static
// lights burned in plus every dynamic light. With the light worked out per vertex
// (`FRAME_SCREEN.y` 0) the light target holds it, interpolated as retail interpolates it; with
// the light worked out per pixel (1) it holds what the resolve cannot know: the surface's own
// glow. A converted world's room's walls take its own light in place of the burn, and its surfaces
// their own detail (`ac2_content`).
import ac2_content;
import bindless;
import intent;
import lift;
import lod;
import mip;
import retail;
import weather;

struct Push
{
    uint frame;
    uint items;
    uint instances;
    uint vertices;
    uint materials;
    uint lights;
    uint sets;
    uint blocks;
    uint overrides;
    // The samplers for a texture that repeats and one that is held at its edges.
    uint wrap;
    uint clamp;
    // The light set every room's walls take: every dynamic light.
    uint room_set;
    // Bit 0 to work the light out per vertex whatever the frame's mode: the forward pass. Bit 1
    // to leave a forward surface's color in display values whatever the frame's mode: the glow
    // layer, which the composite adds to the finished frame.
    uint lit_always;
    // The detail textures, by their index in the table (~0 for none), and their tilings: the
    // buildings' and the rooms'.
    uint building_detail;
    float building_tiling;
    uint room_detail;
    float room_tiling;
    // For the outdoor surfaces drawn over the frame when the viewer stands inside, the material
    // target, whose interior pixels they leave alone (~0 for none).
    uint interior_mask;
    // The materials' maps, two rows an entry: the normal map, the roughness map (each ~0 for
    // none), the normal's strength and the roughness; then a converted world's surface's own
    // detail picture (~0 for none) and its tiling.
    uint maps;
    // The weather's constants (~0 for none): what stands out in the rain is drawn wet.
    uint weather;
    // Where a draw's instances are several items of one mesh: each instance's item, from the
    // draw's first instance on (~0 where the first instance is the item itself).
    uint remap;
    // The room light pool: a converted world's rooms' own light, a word for each vertex of each
    // such room's piece.
    uint room_light;
};

// A vertex's rows: its position and normal, its texture coordinates, then its tangent and, in
// its fourth, the way its second texture coordinate runs from it, then its color.
static const uint VERTEX_ROWS = 4;

// The item flags: the texture repeats; a building's shell, under the building detail texture; a
// room's walls, under the rooms' detail texture.
static const uint ITEM_TILED = 1;
static const uint ITEM_BUILDING = 2;
static const uint ITEM_ROOM = 4;

// How an item is drawn: both its faces.
static const uint DRAW_TWO_SIDED = 2;

// The bucket of an item that adds to what is drawn.
static const uint BUCKET_ADDITIVE = 3;

// An override row's last value when a row of its object's tint follows it (`TINTED_OVERRIDE` in
// `render/scene.rs`); a bound material's is 1.
static const float TINTED_OVERRIDE = 2.0;

[[vk::push_constant]]
ConstantBuffer<Push> push;

struct Varyings
{
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
    // The light (rgb) and the fog factor (a).
    float4 light : TEXCOORD1;
    float3 normal : TEXCOORD2;
    // The vertex's alpha: the surface's, or the object's own translucency.
    float alpha : TEXCOORD3;
    // The tangent where the frame is, and in `w` the way the second texture coordinate runs.
    float4 tangent : TEXCOORD4;
    // The vertex's color, which a surface flagged for it is drawn under.
    float4 color : TEXCOORD5;
    // The color its object's tint multiplies it by: white for every object but a world's tinted
    // sky objects.
    float3 tint : TEXCOORD6;
    nointerpolation uint item : ITEM;
};

// An item, two rows: its instance, its vertices' first index, its index count and its material;
// then its flags (bit 0 the texture repeats), how it is drawn (`DRAW_*`), its first index and its
// bucket. Its instance says the rest: its light class, its light set and its object's override
// (or ~0).
struct Item
{
    uint instance;
    uint vertex_base;
    uint material;
    uint flags;
    uint override_;
    uint set;
    uint class_;
};

// Whether item `it`'s light is doubled (`ac2_content`'s `doubled_light`): a converted world's room,
// or what stands in its dungeon, lit by one of its lights.
bool doubles_light(Item it)
{
    if (it.class_ == CLASS_CELL)
    {
        return own_light_at(push.instances, it.instance * INSTANCE_ROWS) != 0;
    }
    if (it.class_ == CLASS_INDOOR)
    {
        return set_doubles(push.lights, push.sets, it.set);
    }
    return false;
}

Item item_at(uint i)
{
    uint4 a = row_u(push.items, i * 2);
    uint4 b = row_u(push.items, i * 2 + 1);
    uint4 info = row_u(push.instances, a.x * INSTANCE_ROWS + 5);
    Item it;
    it.instance = a.x;
    it.vertex_base = a.y;
    it.material = a.w;
    it.flags = b.x;
    it.class_ = info.y;
    it.set = info.z;
    it.override_ = info.w;
    return it;
}

// How far a room's walls are drawn behind where they stand, along the view, meters: a static set
// against a wall, its back in the wall's own plane, is drawn in front of it as retail shows it,
// and nothing farther behind a wall than this shows through it.
static const float ROOM_WALL_SETBACK = 0.0005;

// `p`, or for a room's walls, the same point pushed `ROOM_WALL_SETBACK` farther from the eye.
float3 behind_its_statics(Item it, float3 p)
{
    if ((it.flags & ITEM_ROOM) == 0)
    {
        return p;
    }
    float3 eye = row(push.frame, FRAME_EYE).xyz;
    float3 d = p - eye;
    float n = length(d);
    return n > 1e-4 ? p + d * (ROOM_WALL_SETBACK / n) : p;
}

[shader("vertex")]
Varyings vs_main(uint vertex : SV_VertexID
#ifndef DERETH_DXIL
    , uint first : SV_StartInstanceLocation
    , uint instance : SV_InstanceID
#endif
)
{
#ifdef DERETH_DXIL
    uint item = draw_item.value;
#else
    uint item = push.remap != 0xFFFFFFFF
        ? buffers[NonUniformResourceIndex(push.remap)].Load((first + instance) * 4)
        : first;
#endif
    Item it = item_at(item);
    uint v = it.vertex_base + vertex;
    float4 r0 = row(push.vertices, v * VERTEX_ROWS);
    float4 r1 = row(push.vertices, v * VERTEX_ROWS + 1);
    float4 r2 = row(push.vertices, v * VERTEX_ROWS + 2);
    float3 position = r0.xyz;
    float3 normal = float3(r0.w, r1.x, r1.y);
    float2 uv = r1.zw;

    // The instance: its transform's four columns, its per-axis scale's inverse square, and the
    // block it stands in (~0 for one placed in the frame's space directly).
    uint at = it.instance * INSTANCE_ROWS;
    float4 p = transform(push.instances, at, float4(position, 1.0));
    float4 scale = row(push.instances, at + 4);
    uint4 info = row_u(push.instances, at + 5);
    if (info.x != 0xFFFFFFFF)
    {
        p.xyz += row(push.blocks, info.x).xyz;
    }
    // Drawn standing on the ground as it is drawn.
    float3 origin = instance_origin(push.instances, push.blocks, it.instance);
    p.z += lifted(push.frame, push.instances, it.instance, origin);
    // An art pack's growing model carries how far the wind bends each vertex, whole millimeters,
    // in its tangent's last value's length, above how deep in the crown the vertex lies: taken
    // out here, and the model swayed by it, its scale applied.
    float wa = abs(r2.w);
    float bent = floor((wa - 1.0) * 0.5 + 1e-3);
    float deep = clamp(wa - 1.0 - 2.0 * bent, 0.0, 1.0);
    r2.w = (r2.w < 0.0 ? -1.0 : 1.0) * (1.0 + deep);
    if (bent > 0.5)
    {
        uint4 mb = row_u(push.materials, it.material * 2);
        float s = length(row(push.instances, at).xyz);
        p.xyz += swayed(row(push.frame, FRAME_WIND), bent * 0.001 * s, origin, p.xyz,
                        (mb.y & PACK_FOLIAGE) != 0);
    }
    float3 nrm = scale.w > 0.5 ? normal * scale.xyz : normal;
    float3 N = normalize((row(push.instances, at) * nrm.x + row(push.instances, at + 1) * nrm.y
                          + row(push.instances, at + 2) * nrm.z).xyz);
    // A tangent runs along the surface, so it turns with the transform as it is.
    float3 T = (row(push.instances, at) * r2.x + row(push.instances, at + 1) * r2.y
                + row(push.instances, at + 2) * r2.z).xyz;

    uint4 m = row_u(push.materials, it.material * 2);
    float4 mf = row(push.materials, it.material * 2 + 1);
    float luminosity = mf.x;
    float4 o = it.override_ != 0xFFFFFFFF ? row(push.overrides, it.override_) : float4(0.0, 0.0, 0.0, 0.0);
    float bound = o.w;

    float3 sum = float3(0.0, 0.0, 0.0);
    float3 emissive;
    // A converted world's room and what stands in its dungeon double their light, but for the
    // game's own lights' share of it, `game`.
    bool doubles = false;
    float3 game = float3(0.0, 0.0, 0.0);
    if (it.class_ == CLASS_CELL)
    {
        // A converted world's room takes the light its record gives each vertex in place of the
        // burn.
        uint own = own_light_at(push.instances, at);
        if (own != 0)
        {
            emissive = own_room_light(push.room_light, own, vertex);
            doubles = true;
        }
        else
        {
            emissive = burn(push.lights, uint(row(push.frame, FRAME_SCREEN).w), p.xyz, N);
        }
        sum = ff_lights(push.lights, push.sets, push.room_set, p.xyz, N);
        if (doubles)
        {
            game = game_lights(push.lights, push.sets, push.room_set, p.xyz, N);
        }
    }
    else
    {
        float e = luminosity > 0.0 ? luminosity : o.x;
        emissive = float3(e, e, e);
        if (it.class_ == CLASS_INDOOR)
        {
            sum = ff_lights(push.lights, push.sets, it.set, p.xyz, N);
            doubles = set_doubles(push.lights, push.sets, it.set);
            if (doubles)
            {
                game = game_lights(push.lights, push.sets, it.set, p.xyz, N);
            }
        }
        else if (it.class_ == CLASS_SUN || it.class_ == CLASS_SKY)
        {
            sum = sun_light(push.frame, N);
        }
    }
    float md = bound > 0.5 ? o.y : 1.0;
    float3 ambient = row(push.frame, FRAME_OBJECT_AMBIENT).rgb;
    float3 lit = saturate(emissive + ambient + md * sum);
    if (doubles)
    {
        lit = doubled_light(saturate(emissive + ambient + md * (sum - game)), md * game);
    }

    float4 eye = transform(push.frame, FRAME_VIEW, float4(p.xyz, 1.0));
    // The sky is fogged only while retail fogs the whole of it (its set carries that); every
    // other surface as its material says.
    bool fogged = it.class_ == CLASS_SKY ? (it.set & 1) != 0 : (m.y & 8) != 0;
    float fog = fogged ? fog_factor(push.frame, length(eye.xyz)) : 1.0;

    Varyings out;
    out.position = transform(push.frame, FRAME_VIEW_PROJ, float4(behind_its_statics(it, p.xyz), 1.0));
    out.uv = uv + row(push.instances, at + 6).xy;
    bool per_pixel = row(push.frame, FRAME_SCREEN).y > 0.5 && push.lit_always == 0;
    out.light = float4(per_pixel ? emissive : lit, fog);
    out.normal = N;
    // A bound material's translucency replaces the surface's own alpha only when it is not the
    // default: a material that changes only the light leaves a translucent surface's alpha be.
    out.alpha = bound > 0.5 && o.z != 0.0 ? 1.0 - o.z : float(m.w) / 255.0;
    // A world's tint for a sky object rides in the override's next row: its color multiplies the
    // surface's, and its alpha the surface's opacity.
    out.tint = float3(1.0, 1.0, 1.0);
    if (it.override_ != 0xFFFFFFFF && o.w > TINTED_OVERRIDE - 0.5)
    {
        float4 tint = row(push.overrides, it.override_ + 1);
        out.tint = tint.rgb;
        out.alpha *= tint.a;
    }
    out.tangent = float4(T, r2.w);
    out.color = row(push.vertices, v * VERTEX_ROWS + 3);
    out.item = item;
    return out;
}

// The surface's own color at `uv`: its texture, or white where it has none, under its detail
// texture where it takes one: the detail's color plus its inverse alpha, faded out as the
// vertex's alpha does. A converted world's surface with a detail of its own takes that in place
// of its class's, while its class's is drawn: a room's walls' while the rooms' is, anything
// else's while the buildings' is.
float4 texel(Item it, uint4 m, float2 uv, float alpha)
{
    float4 t = float4(1.0, 1.0, 1.0, 1.0);
    if ((m.y & 64) != 0)
    {
        uint s = (it.flags & ITEM_TILED) != 0 ? push.wrap : push.clamp;
        t = sample_surface(m.x, s, uv);
    }
    uint class_detail = (it.flags & ITEM_ROOM) != 0 ? push.room_detail : push.building_detail;
    if (own_detail(push.maps, asuint(row(push.materials, it.material * 2 + 1).w), push.wrap, uv,
                   alpha, class_detail != 0xFFFFFFFF, t))
    {
        return t;
    }
    uint detail = 0xFFFFFFFF;
    float tiling = 1.0;
    if ((it.flags & ITEM_BUILDING) != 0)
    {
        detail = push.building_detail;
        tiling = push.building_tiling;
    }
    else if ((it.flags & ITEM_ROOM) != 0)
    {
        detail = push.room_detail;
        tiling = push.room_tiling;
    }
    if (detail != 0xFFFFFFFF)
    {
        float4 d = sample_surface(detail, push.wrap, uv * tiling);
        t.rgb *= lerp(float3(1.0, 1.0, 1.0), d.rgb + (1.0 - d.a), alpha);
    }
    return t;
}

// Leave the pixel alone where the interior is drawn, for an outdoor surface drawn when the
// viewer stands inside: the interior covers the outdoors there.
void masked(float4 position)
{
    if (push.interior_mask == 0xFFFFFFFF)
    {
        return;
    }
    float4 m = textures[NonUniformResourceIndex(push.interior_mask)].Load(int3(int2(position.xy), 0));
    uint cls = uint(m.x * 255.0 + 0.5);
    if (cls == CLASS_INDOOR || cls == CLASS_CELL)
    {
        discard;
    }
}

// Whether a blended cut-out keeps the pixel in the G-buffer: only where it is fully opaque; the
// edge pass blends the rest over what is behind, as retail blends it.
bool partial(uint4 m, float a)
{
    return (m.y & 1) != 0 && (m.y & 32) != 0 && a < 254.5 / 255.0;
}

struct Targets
{
    float4 albedo : SV_Target0;
    float2 normal : SV_Target1;
    float4 light : SV_Target2;
    float4 material : SV_Target3;
};

[shader("fragment")]
Targets fs_main(Varyings in)
{
    take_mip_bias(push.frame);
    if (faded(push.items, push.instances, in.item, in.position.xy)) discard;
    Item it = item_at(in.item);
    uint4 m = row_u(push.materials, it.material * 2);
    float4 mf = row(push.materials, it.material * 2 + 1);
    float4 t = texel(it, m, in.uv, in.alpha);
    t.rgb *= in.tint;
    if ((m.y & VERTEX_COLORED) != 0)
    {
        t *= in.color;
    }
    float a = t.a * in.alpha;
    // The alpha test, where the surface has one: kept at or above the reference.
    if ((m.y & 1) != 0 && a - float(m.z) / 255.0 + 1e-6 < 0.0)
    {
        discard;
    }
    if (partial(m, a))
    {
        discard;
    }
    // The normal, bent by the material's normal map where it has one, and its roughness (1,
    // the most, for retail's surfaces, which have no maps). A material's maps are two rows: its
    // normal and roughness maps, then its own detail.
    float3 n = normalize(in.normal);
    float roughness = 1.0;
    uint maps = asuint(mf.w);
    if (maps != 0xFFFFFFFF)
    {
        uint4 mp = row_u(push.maps, maps * 2);
        uint s = (it.flags & ITEM_TILED) != 0 ? push.wrap : push.clamp;
        if (mp.x != 0xFFFFFFFF)
        {
            float2 xy = (sample_surface(mp.x, s, in.uv).rg * 2.0 - 1.0) * asfloat(mp.z);
            float3 bent = float3(xy, sqrt(saturate(1.0 - dot(xy, xy))));
            float3 t3 = in.tangent.xyz - n * dot(n, in.tangent.xyz);
            if (dot(t3, t3) > 1e-12)
            {
                t3 = normalize(t3);
                float3 b3 = cross(n, t3) * (in.tangent.w < 0.0 ? -1.0 : 1.0);
                n = normalize(t3 * bent.x + b3 * bent.y + n * bent.z);
            }
        }
        // The roughness's factor, times the map's green where there is a map.
        roughness = asfloat(mp.w);
        if (mp.y != 0xFFFFFFFF)
        {
            roughness *= sample_surface(mp.y, s, in.uv).g;
        }
    }
    Targets o;
    o.albedo = wetted(push.weather, push.frame, in.position, it.class_, n, 0.0, float4(t.rgb, roughness));
    o.normal = oct_encode(n);
    o.light = in.light;
    // A leaf's set holds no lights: it carries how deep in its crown it lies, which an art pack's
    // leaves bring in the length of their tangent's last value.
    bool leaf = it.class_ == CLASS_SUN && uint(mf.z) == KIND_FOLIAGE;
    uint deep = uint(saturate(abs(in.tangent.w) - 1.0) * 255.0 + 0.5);
    uint kind = uint(mf.z);
    if (doubles_light(it))
    {
        kind |= KIND_DOUBLED;
    }
    o.material = material_bytes(it.class_, kind, leaf ? deep : it.set);
    return o;
}

// The forward pass's color for translucent and additive surfaces: the surface's own color times
// its light, fogged unless it adds, with the screen ramp, blended over what is drawn.
[shader("fragment")]
float4 fs_forward(Varyings in) : SV_Target0
{
    take_mip_bias(push.frame);
    return forward_color(in);
}

// Whether the pixel is a one-sided item's front face, which a pass drawing both sidednesses with
// one pipeline leaves alone, as one culling front faces away does.
bool culled_face(uint item, bool front)
{
    return front && (row_u(push.items, item * 2 + 1).y & DRAW_TWO_SIDED) == 0;
}

// The forward pass's color and its blend's factors, for a list of one-sided and two-sided items,
// blended and added, in one pipeline whose blend takes its factors from the second output:
// a blended surface's own alpha over one less it, as the blended pipeline blends it; an added
// one's color whole over all of what is drawn, as the added pipeline adds it.
struct Blend2
{
    [[vk::location(0)]] float4 color : SV_Target0;
    [[vk::location(0), vk::index(1)]] float4 factor : SV_Target1;
};

[shader("fragment")]
Blend2 fs_forward_any(Varyings in, bool front : SV_IsFrontFace)
{
    take_mip_bias(push.frame);
    if (culled_face(in.item, front)) discard;
    float4 o = forward_color(in);
    Blend2 out;
    out.color = o;
    out.factor = row_u(push.items, in.item * 2 + 1).w == BUCKET_ADDITIVE
        ? float4(0.0, 0.0, 0.0, 1.0)
        : o.aaaa;
    return out;
}

// The edge pass for a list of one-sided and two-sided blended cut-outs, in one pipeline.
[shader("fragment")]
float4 fs_edge_any(Varyings in, bool front : SV_IsFrontFace) : SV_Target0
{
    take_mip_bias(push.frame);
    if (culled_face(in.item, front)) discard;
    return edge_color(in);
}

float4 forward_color(Varyings in)
{
    if (faded(push.items, push.instances, in.item, in.position.xy)) discard;
    masked(in.position);
    Item it = item_at(in.item);
    uint4 m = row_u(push.materials, it.material * 2);
    float4 t = texel(it, m, in.uv, in.alpha);
    t.rgb *= in.tint;
    float a = t.a * in.alpha;
    if ((m.y & 1) != 0 && a - float(m.z) / 255.0 + 1e-6 < 0.0)
    {
        discard;
    }
    float3 c = t.rgb * in.light.rgb;
    float4 o = (push.lit_always & 2) != 0
        ? blended_displayed(push.frame, c, in.light.a, a)
        : blended(push.frame, c, in.light.a, a);
    // An additive surface adds its color whole, or weighted by its alpha or by one less it, as
    // retail's blend for it says.
    if ((m.y & 128) != 0)
    {
        o.rgb *= a;
    }
    else if ((m.y & 256) != 0)
    {
        o.rgb *= 1.0 - a;
    }
    return o;
}

// The edge pass for blended cut-outs: where their texels are partly transparent, blended over
// what is drawn behind them, as retail blends a cut-out; their opaque texels are in the G-buffer.
[shader("fragment")]
float4 fs_edge(Varyings in) : SV_Target0
{
    take_mip_bias(push.frame);
    return edge_color(in);
}

float4 edge_color(Varyings in)
{
    if (faded(push.items, push.instances, in.item, in.position.xy)) discard;
    masked(in.position);
    Item it = item_at(in.item);
    uint4 m = row_u(push.materials, it.material * 2);
    float4 t = texel(it, m, in.uv, in.alpha);
    t.rgb *= in.tint;
    float a = t.a * in.alpha;
    if (a - float(m.z) / 255.0 + 1e-6 < 0.0 || !partial(m, a))
    {
        discard;
    }
    float3 c = t.rgb * in.light.rgb;
    return blended(push.frame, c, air_frame(push.frame) ? 1.0 : in.light.a, a);
}

// A caster in the sun's shadow maps: only its depth, where its texels are solid enough. A
// cut-out casts where it stands at or above its alpha reference, as it is drawn.
[shader("fragment")]
void fs_caster(Varyings in)
{
    take_mip_bias(push.frame);
    Item it = item_at(in.item);
    uint4 m = row_u(push.materials, it.material * 2);
    if ((m.y & 1) == 0)
    {
        return;
    }
    float4 t = texel(it, m, in.uv, in.alpha);
    if (t.a * in.alpha - float(m.z) / 255.0 + 1e-6 < 0.0)
    {
        discard;
    }
}
