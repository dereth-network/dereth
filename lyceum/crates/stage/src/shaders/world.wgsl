// What every shader of the view knows: the picture being made, and the world the card keeps.
// Lengths are meters; a place "around the eye" is measured from it, so that near things are
// exact however far from the world's corner they stand.

struct Frame {
    clip: mat4x4<f32>,
    planes: array<vec4<f32>, 4>,
    right: vec4<f32>,
    up: vec4<f32>,
    ahead: vec4<f32>,
    eye: vec4<f32>,
    light: vec4<f32>,
    low: vec4<f32>,
    high: vec4<f32>,
    // The colors of roads, and of what lies behind everything.
    road: vec4<f32>,
    sky: vec4<f32>,
    size: vec2<f32>,
    block: vec2<i32>,
    month: u32,
    place: u32,
    shows: u32,
    slots: u32,
    // Where the bits of the rooms in buildings begin, and what is laid over marked land.
    housed: vec4<u32>,
    whens: array<vec4<u32>, 7>,
    kinds: array<vec4<u32>, 128>,
    heights: array<vec4<f32>, 64>,
}

struct Thing {
    cell: u32,
    x: f32,
    y: f32,
    z: f32,
    turn: vec4<f32>,
    size: f32,
    model: u32,
    months: u32,
    looks: u32,
}

struct Model {
    center: vec3<f32>,
    radius: f32,
    first: u32,
    solid: u32,
    count: u32,
    tone: u32,
}

// One of the lists of what is drawn: which draw it feeds, where it begins and what it holds.
struct List {
    draw: u32,
    first: u32,
    room: u32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> things: array<Thing>;
@group(0) @binding(2) var<storage, read> models: array<Model>;
@group(0) @binding(3) var<storage, read> land: array<u32>;

// How that land is laid out is said before this, in constants: `STEPS` squares along a cell's side,
// `SQUARES` along a landblock's and `SIDE` vertices, a square's side `SPAN` in meters, half of a
// road's width `ROAD`, the words of a landblock `WORDS`, and where among those of a finer land
// those of its ground begin, `LOOKS`. The last word of a landblock is for the whole of it.

const OUTDOORS: u32 = 0xFFFFFFFFu;

// Frame.shows
const GHOSTS: u32 = 1u;
const LAND: u32 = 2u;
const BUILDINGS: u32 = 4u;
const OBJECTS: u32 = 8u;
const PLANTS: u32 = 16u;
const GRID: u32 = 32u;
const OUTLINES: u32 = 64u;
const FAINT: u32 = 128u;
const ALONE: u32 = 256u;

// An entry of a list of things: a slot, and with it whether the thing there is faint.
const SLOT: u32 = 0x07FFFFFFu;
const IS_FAINT: u32 = 0x08000000u;

// Thing.looks
const GHOST: u32 = 1u;
const SELECTED: u32 = 2u;
const HIDDEN: u32 = 4u;
const CHANGED: u32 = 8u;
const REPLACED: u32 = 16u;
const TINTED: u32 = 32u;
const OWN: u32 = 64u;
const HELD: u32 = 128u;

// Thing.months, beside the two numbers: nothing happens in the first month, or after the last.
const SAME_BEFORE: u32 = 0x8000u;
const SAME_AFTER: u32 = 0x80000000u;

// The kinds of the data files' own things.
const OBJECT: u32 = 0u;
const BUILDING: u32 = 1u;
const ROOM: u32 = 2u;
const FIXTURE: u32 = 3u;
const PLANT: u32 = 4u;

// How a thing stands to the month, in the order of Frame.whens.
const IS_BEFORE: u32 = 0u;
const IS_NEW: u32 = 1u;
const IS_CHANGED: u32 = 2u;
const IS_GONE: u32 = 3u;
const IS_REPLACED: u32 = 4u;
const IS_LATER: u32 = 5u;
const IS_PAST: u32 = 6u;

// What a point of the picture shows: a slot's number after the first, or one of these with a
// slot's or a landblock's number, which for the count of a dungeon has the bit above it.
const IS_GROUND: u32 = 0x10000000u;
const IS_ROOM: u32 = 0x20000000u;
const IS_COUNT: u32 = 0x30000000u;
const NUMBER: u32 = 0x0FFFFFFFu;

// A landblock less than this many of the screen's units wide shows how much stands on it instead
// of what does.
const COUNT: f32 = 14.0;

// What the ground is made of, where a section shows it.
const EARTH: vec3<f32> = vec3<f32>(0.23, 0.2, 0.175);

fn is_flat() -> bool {
    return frame.up.w != 0.0;
}

// Whether the camera is flat and looks level: from the front or a side.
fn is_level() -> bool {
    return is_flat() && abs(frame.ahead.z) < 0.5;
}

fn place_of(t: Thing) -> vec3<f32> {
    return vec3<f32>(t.x, t.y, t.z);
}

// Where a place in landblock `block` is around the eye.
fn around(block: u32, at: vec3<f32>) -> vec3<f32> {
    let b = vec2<i32>(vec2<u32>(block >> 8u, block & 0xFFu)) - frame.block;
    return vec3<f32>(vec2<f32>(b) * 192.0, 0.0) + (at - frame.eye.xyz);
}

// Where the ground in the middle of landblock `block` is around the eye.
fn middle_of(block: u32) -> vec3<f32> {
    return around(block, vec3<f32>(96.0, 96.0, height(ground_of(block, (SIDE * SIDE) / 2u))));
}

// `v` turned by `q`, whose first value is its real part.
fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.yzw, cross(q.yzw, v) + q.x * v);
}

// How many points of the picture a meter `far` meters away covers.
fn points(far: f32) -> f32 {
    return select(frame.right.w / max(far, 0.05), frame.right.w, is_flat());
}

// Whether the cut's box has `at`, around the eye.
fn kept(at: vec3<f32>) -> bool {
    return all(at >= frame.low.xyz) && all(at <= frame.high.xyz);
}

fn when(t: Thing) -> u32 {
    let first = t.months & 0x7FFFu;
    let last = (t.months >> 16u) & 0x7FFFu;
    let flags = t.looks >> 24u;
    if first > frame.month {
        return IS_LATER;
    }
    if last >= frame.month {
        if first < frame.month || (t.months & SAME_BEFORE) != 0u {
            return IS_BEFORE;
        }
        return select(IS_NEW, IS_CHANGED, (flags & CHANGED) != 0u);
    }
    if last + 1u < frame.month || (t.months & SAME_AFTER) != 0u {
        return IS_PAST;
    }
    return select(IS_GONE, IS_REPLACED, (flags & REPLACED) != 0u);
}

// Whether a thing is outlined: as it is, not as it was before the month changed it.
fn is_chosen(t: Thing, when: u32) -> bool {
    return ((t.looks >> 24u) & SELECTED) != 0u && when != IS_REPLACED;
}

// A kind's marker with whether it is shown, and its tint.
fn kind_look(kind: u32) -> vec2<u32> {
    let two = frame.kinds[kind >> 1u];
    return select(two.xy, two.zw, (kind & 1u) == 1u);
}

// Whether a thing of the host's is drawn see-through.
fn is_ghost(t: Thing, when: u32) -> bool {
    return ((t.looks >> 24u) & GHOST) != 0u || when >= IS_GONE;
}

fn height_number(h: u32) -> f32 {
    return frame.heights[h >> 2u][h & 3u];
}

// The height a land word stands for. In a finer land its last byte is how far it is from there to
// the next height up or down, in 128ths.
fn height(word: u32) -> f32 {
    let own = height_number((word >> 16u) & 0xFFu);
    if STEPS == 1u {
        return own;
    }
    let part = bitcast<i32>(word) >> 24u;
    let next = clamp(i32((word >> 16u) & 0xFFu) + sign(part), 0, 255);
    return own + (height_number(u32(next)) - own) * (f32(abs(part)) / 128.0);
}

// The word of vertex `i` of landblock `block`: a finer land keeps it in two pieces.
fn ground_of(block: u32, i: u32) -> u32 {
    let first = block * WORDS;
    if STEPS == 1u {
        return land[first + i];
    }
    let high = (land[first + i / 2u] >> (16u * (i & 1u))) & 0xFFFFu;
    let look = (land[first + LOOKS + i / 4u] >> (8u * (i & 3u))) & 0xFFu;
    return look | (high << 16u);
}

// The word of the land's vertex `at`, counted from the world's corner; past the far edges the
// last there is.
fn ground_at(at: vec2<u32>) -> u32 {
    let v = min(at, vec2<u32>(255u * SQUARES));
    let b = min(v / SQUARES, vec2<u32>(254u));
    let i = v - b * SQUARES;
    return ground_of((b.x << 8u) | b.y, i.x * SIDE + i.y);
}

// Whether the square `at`, in cells from the world's corner, is cut from its south-west corner
// to its north-east, as the game cuts it.
fn is_cut(at: vec2<u32>) -> bool {
    let v = (at.x * 0x0CCAC033u + 0x6C1AC587u) * at.y + at.x * 0xBDE41C43u + 0xAE6470DBu;
    return (v >> 31u) != 0u;
}

// The same of the smallest square `at`, counted in those: a finer land says it itself.
fn is_square_cut(at: vec2<u32>) -> bool {
    if STEPS == 1u {
        return is_cut(at);
    }
    return (ground_at(at) & 0x80u) != 0u;
}

// How high `at`, around the eye, is above the ground under it.
fn above_ground(at: vec3<f32>) -> f32 {
    let p = (at.xy + frame.eye.xy) / SPAN;
    let corner = floor(p);
    let v = vec2<u32>(clamp(vec2<i32>(corner) + frame.block * i32(SQUARES), vec2<i32>(0), vec2<i32>(i32(255u * SQUARES) - 1)));
    let f = p - corner;
    let sw = height(ground_at(v));
    let se = height(ground_at(v + vec2<u32>(1u, 0u)));
    let nw = height(ground_at(v + vec2<u32>(0u, 1u)));
    let ne = height(ground_at(v + vec2<u32>(1u, 1u)));
    var z = 0.0;
    if is_square_cut(v) {
        z = select(sw + (ne - nw) * f.x + (nw - sw) * f.y, sw + (se - sw) * f.x + (ne - se) * f.y, f.x >= f.y);
    } else {
        z = select(ne + (nw - ne) * (1.0 - f.x) + (se - ne) * (1.0 - f.y), sw + (se - sw) * f.x + (nw - sw) * f.y, f.x + f.y <= 1.0);
    }
    return at.z + frame.eye.z - z;
}

// Whether the cut leaves something that stands on the ground at `at`.
fn left(at: vec3<f32>) -> bool {
    if !kept(at) {
        return false;
    }
    return frame.low.w > 1e8 || frame.place != OUTDOORS || above_ground(at) <= frame.low.w;
}
