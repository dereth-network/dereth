// The land, the faces of what stands on it, and the marks of what is too far away to see.

@group(1) @binding(0) var<storage, read> lists: array<vec2<u32>>;
@group(1) @binding(1) var<storage, read> tally: array<u32>;
@group(1) @binding(2) var<storage, read> faces: array<Face>;
@group(1) @binding(3) var<storage, read> corners: array<Corner>;
@group(1) @binding(4) var ground: texture_2d<f32>;
@group(1) @binding(5) var slopes: texture_2d<f32>;
@group(1) @binding(6) var smoothly: sampler;
@group(1) @binding(7) var<storage, read> masks: array<Mask>;
// A bit for each landblock whose land is marked.
@group(1) @binding(8) var<storage, read> marked: array<u32>;

struct Corner {
    x: f32,
    y: f32,
    z: f32,
    normal: u32,
    spot: u32,
}

struct Face {
    a: u32,
    b: u32,
    c: u32,
    color: u32,
    mask: u32,
}

struct Mask {
    points: array<u32, 682>,
}

struct Shown {
    @location(0) color: vec4<f32>,
    @location(1) id: vec2<u32>,
}

fn shown(color: vec3<f32>, id: u32) -> Shown {
    return Shown(vec4<f32>(color, 1.0), vec2<u32>(id & 0xFFFFu, id >> 16u));
}

// `color` on something that faces `normal`: soft light from one side and a little from above.
// Level ground keeps its color.
fn lit(color: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let sun = max(dot(n, frame.light.xyz), 0.0);
    let light = 0.42 + 0.5 * sun + 0.205 * (n.z * 0.5 + 0.5);
    // Dungeons are made of dark stone, for a game that lights them with torches.
    return color * light * select(1.25, 1.0, frame.place == OUTDOORS);
}

// `color` as far away as `at`, for an eye in the world: paler, toward the sky.
fn hazy(color: vec3<f32>, at: vec3<f32>) -> vec3<f32> {
    if is_flat() {
        return color;
    }
    let far = max(length(at) - 400.0, 0.0);
    return mix(color, frame.sky.rgb, 0.6 * (1.0 - exp(-far * 0.0001)));
}

fn laid(under: vec3<f32>, paint: u32) -> vec3<f32> {
    let p = unpack4x8unorm(paint);
    return mix(under, p.rgb, p.a);
}

// What the thing `t` makes of the color `own`: the host's tints laid over it.
fn tinted(t: Thing, own: vec3<f32>) -> vec3<f32> {
    let flags = t.looks >> 24u;
    var color = own;
    if (flags & OWN) == 0u {
        color = laid(color, kind_look(t.model >> 24u).y);
        color = laid(color, frame.whens[when(t)].x);
    }
    if (flags & TINTED) != 0u {
        color = laid(color, (t.looks & 0xFFFFFFu) | 0xA0000000u);
    }
    return color;
}

// A faint thing's color: hardly one, and nearer to the middle, so that it steps back.
fn paled(color: vec3<f32>) -> vec3<f32> {
    let gray = dot(color, vec3<f32>(0.3, 0.59, 0.11));
    return mix(vec3<f32>(gray), color, 0.25) * 0.5 + 0.22;
}

fn is_marked(block: u32) -> bool {
    return ((marked[block / 32u] >> (block % 32u)) & 1u) != 0u;
}

// Whether what is on the landblock `block` steps back, because only marked land is meant.
fn is_beside(block: u32) -> bool {
    return (frame.shows & ALONE) != 0u && frame.place == OUTDOORS && !is_marked(block);
}

// How much of a line lies over the point `at` of the landblock `b`, both in landblocks, where that
// one is marked and the one beside it isn't. A point covers `wide` of a landblock.
fn rim(b: vec2<i32>, at: vec2<f32>, wide: vec2<f32>) -> f32 {
    let line = 1.6 * frame.ahead.w;
    let near = vec4<f32>(at, 1.0 - at) / vec4<f32>(wide, wide);
    var beside = array<vec2<i32>, 4>(vec2<i32>(-1, 0), vec2<i32>(0, -1), vec2<i32>(1, 0), vec2<i32>(0, 1));
    var out = 0.0;
    for (var i = 0; i < 4; i++) {
        let n = b + beside[i];
        let off = any(n < vec2<i32>(0)) || any(n > vec2<i32>(254));
        if off || !is_marked((u32(n.x) << 8u) | u32(n.y)) {
            out = max(out, clamp(line + 0.5 - near[i], 0.0, 1.0));
        }
    }
    return out;
}

// Land that isn't meant: gray and dark, with its hills still to be told.
fn receding(color: vec3<f32>) -> vec3<f32> {
    let gray = dot(color, vec3<f32>(0.3, 0.59, 0.11));
    return mix(vec3<f32>(gray), color, 0.12) * 0.5 + 0.08;
}

// ---- the land ----

struct Ground {
    @builtin(position) at: vec4<f32>,
    @location(0) around: vec3<f32>,
    // The place in its square, 0 to 1 each way.
    @location(1) spot: vec2<f32>,
    // Which corners of the square a road runs over; `FAR` on land too far away to tell.
    @location(2) @interpolate(flat) roads: u32,
}

const FAR: u32 = 16u;
// Floors that lie on the ground win over it by this much.
const UNDER: f32 = 0.03;
// How deep the edge of a patch hangs down, to close the gap to a coarser one beside it.
const SKIRT: f32 = 24.0;

@vertex
fn vs_land(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Ground {
    // Corners of a square as bits: 1 east, 2 north. Counterclockwise from above.
    var cut_up = array<u32, 6>(0u, 1u, 3u, 0u, 3u, 2u);
    var cut_down = array<u32, 6>(0u, 1u, 2u, 3u, 2u, 1u);
    var out: Ground;
    let entry = lists[PATCHES.first + n];
    let patch_at = vec2<u32>(entry.x >> 16u, entry.x & 0xFFFFu);
    // In a land's smallest squares.
    var step = STEPS << entry.y;
    var start = patch_at * 8u * step;
    if STEPS != 1u && entry.y >= PARTS {
        let k = entry.y - PARTS;
        step = 1u;
        start = patch_at * SQUARES + vec2<u32>(k / STEPS, k % STEPS) * 8u;
    }
    var square = vec2<u32>(0u);
    var corner = vec2<u32>(0u);
    var down = 0.0;
    if vertex < 384u {
        let i = vertex / 6u;
        square = vec2<u32>(i / 8u, i % 8u);
        var c = 0u;
        let at = start + square * step;
        var up = false;
        if STEPS != 1u && step == 1u {
            up = is_square_cut(at);
        } else {
            up = is_cut(at / STEPS);
        }
        if up {
            c = cut_up[vertex % 6u];
        } else {
            c = cut_down[vertex % 6u];
        }
        corner = vec2<u32>(c & 1u, c >> 1u);
    } else {
        // Around the edge: south, east, north, west, eight squares each.
        let i = (vertex - 384u) / 6u;
        let k = i % 8u;
        let c = cut_up[vertex % 6u];
        let along = c & 1u;
        down = f32(1u - (c >> 1u)) * SKIRT * f32(max(step / STEPS, 1u)) * frame.eye.w;
        switch i / 8u {
            case 0u: {
                square = vec2<u32>(k, 0u);
                corner = vec2<u32>(along, 0u);
            }
            case 1u: {
                square = vec2<u32>(7u, k);
                corner = vec2<u32>(1u, along);
            }
            case 2u: {
                square = vec2<u32>(k, 7u);
                corner = vec2<u32>(1u - along, 1u);
            }
            default: {
                square = vec2<u32>(0u, k);
                corner = vec2<u32>(0u, 1u - along);
            }
        }
    }
    let at = start + (square + corner) * step;
    let far = vec2<i32>(min(at, vec2<u32>(255u * SQUARES))) - frame.block * i32(SQUARES);
    let z = height(ground_at(at)) - frame.eye.z - UNDER - down;
    out.around = vec3<f32>(vec2<f32>(far) * SPAN - frame.eye.xy, z);
    out.at = frame.clip * vec4<f32>(out.around, 1.0);
    out.spot = vec2<f32>(corner);
    out.roads = FAR;
    if step == 1u {
        let s = start + square;
        let r = vec4<u32>(
            ground_at(s),
            ground_at(s + vec2<u32>(1u, 0u)),
            ground_at(s + vec2<u32>(0u, 1u)),
            ground_at(s + vec2<u32>(1u, 1u)),
        ) & vec4<u32>(3u);
        out.roads = dot(vec4<u32>(r != vec4<u32>(0u)), vec4<u32>(1u, 2u, 4u, 8u));
    }
    return out;
}

// How far `p`, in meters from a square's south-west corner, lies inside the road over it; below
// zero beside it. A road runs between the corners it is marked at.
fn in_road(roads: u32, p: vec2<f32>) -> f32 {
    let q = vec2<f32>(SPAN) - p;
    let diagonal = 0.70710678;
    let south = ROAD - p.y;
    let west = ROAD - p.x;
    let north = ROAD - q.y;
    let east = ROAD - q.x;
    switch roads {
        case 1u: { return (ROAD - p.x - p.y) * diagonal; }
        case 2u: { return (ROAD - q.x - p.y) * diagonal; }
        case 4u: { return (ROAD - p.x - q.y) * diagonal; }
        case 8u: { return (ROAD - q.x - q.y) * diagonal; }
        case 3u: { return south; }
        case 5u: { return west; }
        case 10u: { return east; }
        case 12u: { return north; }
        case 9u: { return (ROAD - abs(p.x - p.y)) * diagonal; }
        case 6u: { return (ROAD - abs(p.x - q.y)) * diagonal; }
        case 7u: { return max(south, west); }
        case 11u: { return max(south, east); }
        case 13u: { return max(west, north); }
        case 14u: { return max(east, north); }
        case 15u: { return ROAD; }
        default: { return -1e3; }
    }
}

// How much of a line lies over a point, for lines at every whole number of `at`, a point of the
// picture covering `wide` of it.
fn lines(at: vec2<f32>, wide: vec2<f32>) -> f32 {
    let off = abs(fract(at + 0.5) - 0.5) / wide;
    return 1.0 - smoothstep(0.4, 1.4, min(off.x, off.y) / frame.ahead.w);
}

@fragment
fn fs_land(v: Ground, @builtin(front_facing) above: bool) -> Shown {
    // From below, the land is looked through, but a level camera looks at a section of it.
    if !kept(v.around) || !(above || is_level()) {
        discard;
    }
    let cells = (v.around.xy + frame.eye.xy) / 24.0;
    let wide = max(fwidth(cells), vec2<f32>(1e-6));
    let at = ((cells + vec2<f32>(frame.block * 8)) * f32(STEPS) + 0.5) / f32(256u * SQUARES);
    let seen = textureSample(ground, smoothly, at);
    let rise = textureSample(slopes, smoothly, at).xy;
    let far = clamp(max(wide.x, wide.y) * 4.0, 0.0, 1.0);

    let inside = in_road(v.roads, v.spot * SPAN);
    let soft = max(fwidth(v.spot.x) + fwidth(v.spot.y), 1e-4) * (0.5 * SPAN);
    var road = smoothstep(-soft, soft, inside);
    if v.roads == FAR {
        road = seen.a * 0.75;
    }
    // From afar hills are told by their light alone, so it is made stronger.
    let normal = vec3<f32>(-rise * (1.0 + 1.5 * far), 1.0);
    var color = lit(mix(seen.rgb, frame.road.rgb, road), normal);

    if (frame.shows & GRID) != 0u {
        let size = max(wide.x, wide.y) * frame.ahead.w;
        let cell = lines(cells, wide) * (1.0 - smoothstep(0.03, 0.08, size));
        let block = lines(cells / 8.0, wide / 8.0) * (1.0 - smoothstep(0.2, 0.5, size));
        color *= 1.0 - max(cell * 0.07, block * 0.2);
    }
    if !above {
        return shown(EARTH, 0u);
    }
    let b = vec2<u32>(clamp(vec2<i32>(floor(cells / 8.0)) + frame.block, vec2<i32>(0), vec2<i32>(254)));
    let number = (b.x << 8u) | b.y;
    let paint = unpack4x8unorm(frame.housed.y);
    if is_marked(number) {
        // A landblock of a few points is found only when it stands out.
        let size = max(wide.x, wide.y) / 8.0 * frame.ahead.w;
        let small = smoothstep(0.02, 0.12, size) * step(0.001, paint.a);
        if (frame.shows & ALONE) == 0u {
            color = mix(color, paint.rgb, max(paint.a, 0.85 * small));
        } else {
            color = mix(color, paint.rgb, 0.45 * small);
            let edge = rim(vec2<i32>(b), cells / 8.0 + vec2<f32>(frame.block) - vec2<f32>(b), wide / 8.0);
            color = mix(color, paint.rgb, edge);
        }
    } else if is_beside(number) {
        color = receding(color);
    }
    return shown(hazy(color, v.around), IS_GROUND | number);
}

// ---- the things ----

struct Side {
    @builtin(position) at: vec4<f32>,
    @location(0) around: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // How solid it is comes last.
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) id: u32,
    @location(4) @interpolate(flat) is_own: u32,
    // The place in the picture that covers it, and the mask that says where that has holes.
    @location(5) spot: vec2<f32>,
    @location(6) @interpolate(flat) mask: u32,
}

// Corner `vertex` of the run of faces that entry `n` of `list` names. A run past its model's
// end is filled up with nothing.
fn side(list: List, n: u32, vertex: u32, only_solid: bool) -> Side {
    var out: Side;
    let run = lists[list.first + n];
    let slot = run.x & SLOT;
    let t = things[slot];
    let m = models[t.model & 0xFFFFFFu];
    let i = run.y + vertex / 3u;
    if i >= m.first + select(m.count, m.solid, only_solid) {
        return out;
    }
    let face = faces[i];
    let corner = corners[vec3<u32>(face.a, face.b, face.c)[vertex % 3u]];
    let flags = t.looks >> 24u;
    let own = (flags & OWN) != 0u;
    let color = unpack4x8unorm(face.color);
    let place = around(t.cell >> 16u, place_of(t));
    out.around = place + turned(t.turn, vec3<f32>(corner.x, corner.y, corner.z) * t.size);
    out.at = frame.clip * vec4<f32>(out.around, 1.0);
    out.normal = turned(t.turn, unpack4x8snorm(corner.normal).xyz);
    out.spot = unpack2x16float(corner.spot);
    out.mask = face.mask;
    var solid = color.a;
    if !own && is_ghost(t, when(t)) {
        solid *= 0.5;
    }
    var seen = tinted(t, color.rgb);
    if is_beside(t.cell >> 16u) {
        seen = receding(seen);
    } else if (run.x & IS_FAINT) != 0u {
        seen = paled(seen);
    }
    out.color = vec4<f32>(seen, solid);
    let is_room = own && (t.model >> 24u) == ROOM;
    out.id = select(0u, IS_ROOM, is_room) | (slot + 1u);
    out.is_own = u32(own);
    return out;
}

@vertex
fn vs_solid(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Side {
    return side(SOLID, n, vertex, true);
}

@vertex
fn vs_soft(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Side {
    return side(SOFT, n, vertex, false);
}

@vertex
fn vs_carried(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Side {
    return side(CARRIED, n, vertex, false);
}

@vertex
fn vs_chosen(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Side {
    return side(CHOSEN, n, vertex, false);
}

@fragment
fn fs_side(v: Side) -> Shown {
    if v.is_own != 0u && !left(v.around) {
        discard;
    }
    return shown(hazy(lit(v.color.rgb, v.normal), v.around), v.id);
}

struct Veil {
    @location(0) color: vec4<f32>,
    @location(1) id: vec2<u32>,
    @builtin(sample_mask) samples: u32,
}

// Something see-through covers some of a point's four samples and leaves the rest to what is
// behind it, so nothing has to be drawn in order. Which ones differs from thing to thing, so
// that one shows through another.
fn veil(solid: f32, id: u32) -> u32 {
    let n = u32(clamp(round(solid * 4.0), 1.0, 4.0));
    let some = (1u << n) - 1u;
    let turn = (id * 7u) & 3u;
    return ((some << turn) | (some >> (4u - turn))) & 15u;
}

// The bit of a face's mask that says its picture lies on it more than once.
const REPEATED: u32 = 0x80000000u;

// How solid a mask is at `spot`, by the copy of it that is `64 >> size` points wide.
fn mask_at(mask: u32, size: u32, spot: vec2<f32>) -> f32 {
    let side = i32(64u >> size);
    let at = spot * f32(side) - 0.5;
    let f = at - floor(at);
    // The larger copies lie before it, of 512 words, 128, 32 and 8.
    let first = i32((2048u - (2048u >> (2u * size))) / 3u);
    var row = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let p = clamp(vec2<i32>(floor(at)) + vec2<i32>(i & 1, i >> 1u), vec2<i32>(0), vec2<i32>(side - 1));
        let n = p.y * side + p.x;
        let solid = f32((masks[mask].points[first + n / 8] >> (4u * u32(n % 8))) & 15u) / 15.0;
        row[i >> 1u] += solid * select(1.0 - f.x, f.x, (i & 1) == 1);
    }
    return mix(row.x, row.y, f.y);
}

// How much of a point of the picture a face covers at `spot` of the picture that covers it, a
// point being `wide` points of its mask.
fn covered(face_mask: u32, spot: vec2<f32>, wide: f32) -> f32 {
    let mask = face_mask & ~REPEATED;
    // At the edge of a picture that lies there once, its other side must not show.
    let once = clamp(spot, vec2<f32>(0.0), vec2<f32>(1.0));
    let at = select(once, fract(spot), (face_mask & REPEATED) != 0u);
    if wide <= 1.0 {
        // Near by, a clear outline.
        return clamp((mask_at(mask, 0u, at) - 0.5) / max(wide, 0.15) + 0.5, 0.0, 1.0);
    }
    // From afar, how much of what lies in the point is solid.
    let size = min(log2(wide), 3.99);
    let coarse = u32(size);
    return mix(mask_at(mask, coarse, at), mask_at(mask, coarse + 1u, at), fract(size));
}

@fragment
fn fs_soft(v: Side) -> Veil {
    let wide = max(fwidth(v.spot.x), fwidth(v.spot.y)) * 64.0;
    if v.is_own != 0u && !left(v.around) {
        discard;
    }
    var solid = v.color.a;
    if v.mask != 0u {
        let here = covered(v.mask, v.spot, wide);
        if here < 0.125 {
            discard;
        }
        solid *= here;
    }
    let s = shown(hazy(lit(v.color.rgb, v.normal), v.around), v.id);
    return Veil(s.color, s.id, veil(solid, v.id));
}

@fragment
fn fs_chosen(v: Side) -> @location(0) vec4<f32> {
    let wide = max(fwidth(v.spot.x), fwidth(v.spot.y)) * 64.0;
    if v.is_own != 0u && !left(v.around) {
        discard;
    }
    if v.mask != 0u && covered(v.mask, v.spot, wide) < 0.5 {
        discard;
    }
    return vec4<f32>(1.0);
}

// ---- the marks ----

struct Mark {
    @builtin(position) at: vec4<f32>,
    @location(0) @interpolate(flat) color: vec3<f32>,
    @location(1) @interpolate(flat) id: u32,
    @location(2) @interpolate(flat) solid: f32,
}

// A mark's two rounds, the dark rim and what it holds, are 16 triangles each.
const ROUND: u32 = 16u;

// It has one way out, at its end: of several, the compiler that is part of Windows makes an
// optimized shader that loses the mark's number and how solid it is.
fn mark(n: u32, vertex: u32, only_selected: bool) -> Mark {
    let entry = lists[MARKS.first + n];
    var is_shown = true;
    var id = 0u;
    let unit = frame.ahead.w;
    var at = vec3<f32>(0.0);
    var radius = 4.5 * unit;
    var rim = 1.2 * unit;
    var color = vec3<f32>(0.0);
    var front = 0.0;
    var solid = 1.0;
    var below = false;
    if entry.x >= IS_COUNT {
        is_shown = !only_selected && !is_beside(entry.x & 0xFFFFu);
        let sum = COUNTS + 4u * (entry.x & NUMBER);
        below = (entry.x & 0x10000u) != 0u;
        let fresh = vec3<u32>(tally[sum + 1u], tally[sum + 2u], tally[sum + 3u]);
        let some = fresh.x + fresh.y + fresh.z;
        at = middle_of(entry.x & 0xFFFFu);
        // From near a dungeon's is the way in, and large enough to press.
        let wide = 192.0 * points(length(at)) / unit;
        let near = select(0.0, smoothstep(COUNT, 4.0 * COUNT, wide), below);
        color = vec3<f32>(0.72, 0.75, 0.78);
        radius = (1.0 + 0.42 * log2(1.0 + f32(entry.y))) * unit;
        rim = 0.8 * unit;
        solid = 0.6;
        if (frame.shows & FAINT) != 0u {
            // Only what was asked for is counted.
            color = vec3<f32>(0.95, 0.96, 0.97);
            radius = (2.4 + 0.6 * log2(1.0 + f32(entry.y))) * unit;
            rim = 1.1 * unit;
            solid = 1.0;
        } else if below {
            // From afar they lie side by side, a thousand of them: quiet unless something happens
            // there.
            color = mix(vec3<f32>(0.42, 0.45, 0.53), color, near);
            radius = 1.8 * unit;
            rim = 0.4 * unit;
            solid = 1.0;
        }
        if some != 0u {
            // Something happens here this month: the color of most of it, before all others.
            var w = IS_GONE;
            if fresh.x >= max(fresh.y, fresh.z) {
                w = IS_NEW;
            } else if fresh.y >= fresh.z {
                w = IS_CHANGED;
            }
            let paint = unpack4x8unorm(frame.whens[w].x);
            if paint.a > 0.0 {
                color = paint.rgb;
                radius = (2.6 + 0.75 * log2(1.0 + f32(some))) * unit;
                rim = 1.2 * unit;
                front = 1.0;
                solid = 1.0;
            }
        }
        radius = max(radius, 6.5 * near * unit);
        rim = max(rim, 1.6 * near * unit);
        id = entry.x;
    } else {
        let slot = entry.x & SLOT;
        let t = things[slot];
        let w = when(t);
        is_shown = !only_selected || is_chosen(t, w);
        let m = models[t.model & 0xFFFFFFu];
        at = around(t.cell >> 16u, place_of(t)) + turned(t.turn, m.center * t.size);
        let paint = unpack4x8unorm(frame.whens[w].x);
        color = unpack4x8unorm(kind_look(t.model >> 24u).x).rgb;
        if paint.a > 0.0 {
            color = mix(color, paint.rgb, 0.5 + 0.5 * paint.a);
        }
        if ((t.looks >> 24u) & TINTED) != 0u {
            color = unpack4x8unorm(t.looks).rgb;
        }
        if is_ghost(t, w) {
            solid = 0.5;
        }
        front = 0.5;
        if (entry.x & IS_FAINT) != 0u || is_beside(t.cell >> 16u) {
            color = paled(color) * 0.8;
            radius = 2.4 * unit;
            rim = 0.7 * unit;
            front = 0.25;
        }
        // The pointer looks through what is held.
        id = select(slot + 1u, 0u, ((t.looks >> 24u) & HELD) != 0u);
    }
    var place = frame.clip * vec4<f32>(at, 1.0);
    is_shown = is_shown && (is_flat() || place.w >= 0.05);
    let inner = vertex >= 3u * ROUND;
    let k = vertex % (3u * ROUND);
    var off = vec2<f32>(0.0);
    if k % 3u != 0u {
        let turn = f32(k / 3u + k % 3u - 1u) * 6.2831853 / f32(ROUND);
        off = vec2<f32>(cos(turn), sin(turn)) * select(radius, radius - rim, inner);
        if below {
            // A dungeon's is square.
            off *= 0.85 / max(abs(cos(turn)), abs(sin(turn)));
        }
    }
    if is_flat() {
        // Before everything that is as large as it is.
        place.z = 0.97 + 0.01 * front + 0.005 * place.z;
    } else {
        // Stood on its place, not sunk into the ground behind it.
        off.y += radius;
    }
    var out: Mark;
    if is_shown {
        out.at = vec4<f32>(place.xy + off * 2.0 / frame.size * place.w, place.zw);
        out.color = select(color * 0.22, color, inner);
        out.id = id;
        out.solid = solid;
    }
    return out;
}

@vertex
fn vs_mark(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Mark {
    return mark(n, vertex, false);
}

@vertex
fn vs_mark_chosen(@builtin(vertex_index) vertex: u32, @builtin(instance_index) n: u32) -> Mark {
    return mark(n, vertex, true);
}

@fragment
fn fs_mark(v: Mark) -> Veil {
    let s = shown(v.color, v.id);
    return Veil(s.color, s.id, veil(v.solid, v.id));
}

@fragment
fn fs_mark_chosen(v: Mark) -> @location(0) vec4<f32> {
    return vec4<f32>(1.0);
}
