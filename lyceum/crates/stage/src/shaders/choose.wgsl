// What of the world this picture shows, chosen on the card: every thing is asked once a picture
// whether it stands in the month, is wanted, lies in the picture, and is large enough to be
// more than a marker or a count.
//
// The things, the counts of what stands on each landblock and the patches of land are asked in
// this order, a group at a time, and each group says how much it has for each of the lists. Then
// all groups put it there at once, each where the one before it ends. So the lists keep their
// order whichever group is done first, and what lies in one place never flickers.

// A bit for each slot whose thing is faint. Then, from `frame.housed`, which rooms belong to
// buildings: for each landblock where its run begins, counted from there, zero for none; a run
// is how many rooms it covers, then a bit for each.
@group(1) @binding(0) var<storage, read> bits: array<u32>;
@group(1) @binding(1) var<storage, read_write> lists: array<vec2<u32>>;
@group(1) @binding(2) var<storage, read_write> tally: array<atomic<u32>>;
// How each that was asked is drawn.
@group(1) @binding(3) var<storage, read_write> ways: array<u32>;
// What each group has for the lists, and once that is added up, where in them it begins.
@group(1) @binding(4) var<storage, read_write> shares: array<Share>;

// So many entries in each of the lists.
struct Share {
    solid: u32,
    soft: u32,
    carried: u32,
    chosen: u32,
    marks: u32,
    patches: u32,
}

fn plus(a: Share, b: Share) -> Share {
    return Share(
        a.solid + b.solid,
        a.soft + b.soft,
        a.carried + b.carried,
        a.chosen + b.chosen,
        a.marks + b.marks,
        a.patches + b.patches,
    );
}

// The ways something is drawn: not at all, as a marker or a count, as a model with what hides
// first and what is see-through after it, as a ghost, held, or as a patch of land or several. `PICKED` is
// added to that of a model with an outline, and `PALE` to that of a faint thing.
const NOT: u32 = 0u;
const AS_MARK: u32 = 1u;
const AS_IS: u32 = 2u;
const AS_GHOST: u32 = 3u;
const AS_HELD: u32 = 4u;
const AS_PATCH: u32 = 5u;
// A landblock of a finer land in as many patches as show its smallest squares.
const AS_FINE: u32 = 6u;
const PICKED: u32 = 8u;
const PALE: u32 = 16u;

// A thing narrower than this many of the screen's units is a marker. One whose color says
// something, of the month or of what was asked for, is a marker for longer: on something small a
// color is hard to tell.
const MARKER: f32 = 12.0;
const TOLD: f32 = 26.0;
// One of the data files' own narrower than this many points isn't drawn, and a plant earlier.
const NOTHING: f32 = 1.5;
const SMALL_PLANT: f32 = 5.0;
// A square of land is at least about this many points wide.
const SQUARE: f32 = 9.0;
// What is fixed in a room and reaches farther than this, in meters, is a painted sky. It is left
// out: from outside it would hide everything.
const SKY: f32 = 192.0;

// Whether the room `cell` belongs to a building.
fn is_housed(cell: u32) -> bool {
    let first = frame.housed.x;
    let run = first + bits[first + (cell >> 16u)];
    let room = (cell & 0xFFFFu) - 0x100u;
    return run != first
        && room < bits[run]
        && ((bits[run + 1u + room / 32u] >> (room % 32u)) & 1u) != 0u;
}

fn is_faint(slot: u32) -> bool {
    return (frame.shows & FAINT) != 0u && ((bits[slot / 32u] >> (slot % 32u)) & 1u) != 0u;
}

fn own_shown(kind: u32) -> bool {
    var bit = OBJECTS;
    if kind == BUILDING || (kind == ROOM && frame.place == OUTDOORS) {
        bit = BUILDINGS;
    } else if kind == ROOM {
        return true;
    } else if kind == PLANT {
        bit = PLANTS;
    }
    return (frame.shows & bit) != 0u;
}

// Whether a ball around `at` reaches into the picture.
fn is_seen(at: vec3<f32>, radius: f32) -> bool {
    for (var i = 0; i < 4; i++) {
        if dot(frame.planes[i], vec4<f32>(at, 1.0)) < -radius {
            return false;
        }
    }
    return is_flat() || dot(frame.ahead.xyz, at) > -radius;
}

// How the thing in `slot` is drawn. One that is only counted is counted here; a faint one isn't.
fn way_of(slot: u32) -> u32 {
    let t = things[slot];
    let flags = t.looks >> 24u;
    let place = t.model & 0xFFFFFFu;
    if place == 0u || (flags & HIDDEN) != 0u {
        return NOT;
    }
    let block = t.cell >> 16u;
    let indoors = (t.cell & 0xFFFFu) >= 0x100u;
    let own = (flags & OWN) != 0u;
    // Of a dungeon, the land shows a mark: the way in, and how much stands there.
    let below = indoors && frame.place == OUTDOORS && !is_housed(t.cell);
    let elsewhere = frame.place != OUTDOORS && (block != frame.place || !indoors);
    if elsewhere || (below && own) {
        return NOT;
    }
    let kind = t.model >> 24u;
    var ghost = false;
    var w = IS_BEFORE;
    if own {
        if !own_shown(kind) {
            return NOT;
        }
    } else {
        w = when(t);
        if frame.whens[w].y == 0u || (kind_look(kind).x >> 24u) == 0u {
            return NOT;
        }
        ghost = is_ghost(t, w);
        if ghost && (frame.shows & GHOSTS) == 0u {
            return NOT;
        }
    }
    let at = around(block, place_of(t));
    let unit = frame.ahead.w;
    let selected = is_chosen(t, w);
    let faint = !own && !selected && is_faint(slot);
    if !own && frame.place == OUTDOORS {
        let middle = middle_of(block);
        let far = 192.0 * points(length(middle)) < COUNT * unit;
        if below || (far && !selected) {
            // From a side, the middle of the land says nothing of where a dungeon is.
            let is_left = select(left(at), !is_level(), below);
            if !faint && is_left && is_seen(middle, 136.0) {
                let sum = COUNTS + 4u * (block | (u32(below) << 16u));
                atomicAdd(&tally[sum], 1u);
                if w >= IS_NEW && w <= IS_GONE {
                    atomicAdd(&tally[sum + w], 1u);
                }
            }
            return NOT;
        }
    }
    let m = models[place];
    let middle = at + turned(t.turn, m.center * t.size);
    let radius = m.radius * t.size;
    // The cut goes through walls and trees, and takes a host's thing whole or not at all.
    if own {
        let is_cut = any(middle + radius < frame.low.xyz) || any(middle - radius > frame.high.xyz);
        if is_cut || (kind == FIXTURE && radius > SKY) {
            return NOT;
        }
    } else if !left(at) {
        return NOT;
    }
    let scale = points(length(middle));
    if !is_seen(middle, max(radius, 8.0 * unit / scale)) {
        return NOT;
    }
    let wide = 2.0 * radius * scale;
    if own {
        if wide < select(NOTHING, SMALL_PLANT, kind == PLANT) && !selected {
            return NOT;
        }
    } else {
        let asked = (frame.shows & FAINT) != 0u;
        let told = !faint && (asked || (w >= IS_NEW && w <= IS_GONE));
        if m.count == 0u || wide < select(MARKER, TOLD, told) * unit {
            return AS_MARK | select(0u, PALE, faint);
        }
    }
    var way = AS_IS;
    if (flags & HELD) != 0u {
        way = AS_HELD;
    } else if ghost {
        way = AS_GHOST;
    }
    return way | select(0u, PICKED, selected) | select(0u, PALE, faint);
}

struct Box {
    low: vec3<f32>,
    high: vec3<f32>,
    there: bool,
}

// The box around the patch of land `at`, each way in patches of `1 << level` landblocks.
fn patch_box(at: vec2<u32>, level: u32) -> Box {
    let side = 1u << level;
    let start = at * side;
    var low = 255u;
    var high = 0u;
    var there = false;
    for (var i = 0u; i < side * side; i++) {
        let b = start + vec2<u32>(i / side, i % side);
        let word = land[((b.x << 8u) | b.y) * WORDS + WORDS - 1u];
        if (word >> 31u) != 0u {
            there = true;
            low = min(low, word & 0xFFu);
            high = max(high, (word >> 8u) & 0xFFu);
        }
    }
    let corner = around((start.x << 8u) | start.y, vec3<f32>(0.0));
    let wide = f32(side) * 192.0;
    return Box(
        corner + vec3<f32>(0.0, 0.0, height(low << 16u)),
        corner + vec3<f32>(wide, wide, height(high << 16u)),
        there,
    );
}

// How many cells wide a square is at least that is fine enough for something as near as the box.
fn cells_for(b: Box) -> f32 {
    let near = length(max(max(b.low, -b.high), vec3<f32>(0.0)));
    return SQUARE / (24.0 * points(near));
}

// The coarsest level whose squares are fine enough for something as near as the box.
fn level_for(b: Box) -> u32 {
    let cells = cells_for(b);
    return u32(clamp(ceil(log2(cells)), 0.0, 3.0));
}

// Patch `n` of all there are, those of the finest level first: where it is, in patches of its
// level, and its level.
fn patch_of(n: u32) -> vec3<u32> {
    var i = n;
    var level = 0u;
    while level < 3u && i >= (65536u >> (2u * level)) {
        i -= 65536u >> (2u * level);
        level++;
    }
    let side = 256u >> level;
    return vec3<u32>(i / side, i % side, level);
}

// How this picture shows patch `n`.
fn way_of_patch(n: u32) -> u32 {
    if (frame.shows & LAND) == 0u || frame.place != OUTDOORS {
        return NOT;
    }
    let p = patch_of(n);
    let level = p.z;
    let b = patch_box(p.xy, level);
    let middle = (b.low + b.high) * 0.5;
    if !b.there || !is_seen(middle, length(b.high - middle)) {
        return NOT;
    }
    // A patch is drawn when it is fine enough and the larger one it is part of is not. A larger
    // one is never farther away than its parts, so every place is drawn once.
    let is_shown = level_for(b) >= level
        && (level == 3u || level_for(patch_box(p.xy / 2u, level + 1u)) <= level);
    if STEPS != 1u && level == 0u && is_shown && cells_for(b) <= 0.5 {
        return AS_FINE;
    }
    return select(NOT, AS_PATCH, is_shown);
}

// ---- the lists ----

// How many entries draw `count` faces.
fn runs(count: u32) -> u32 {
    return (count + RUN - 1u) / RUN;
}

// What something drawn this way, with the model `m` if it has one, has for the lists.
fn share_of(way: u32, m: Model) -> Share {
    var out = Share();
    let all = runs(m.count);
    switch way & 7u {
        case AS_MARK: {
            out.marks = 1u;
        }
        case AS_IS: {
            out.solid = runs(m.solid);
            out.soft = runs(m.count - m.solid);
        }
        case AS_GHOST: {
            out.soft = all;
        }
        case AS_HELD: {
            out.carried = all;
        }
        case AS_PATCH: {
            out.patches = 1u;
        }
        case AS_FINE: {
            out.patches = STEPS * STEPS;
        }
        default: {
        }
    }
    if (way & PICKED) != 0u {
        out.chosen = all;
    }
    return out;
}

// The first group of the counts, after the things'; then the first of the patches, and then how
// many groups there are.
fn ends() -> vec3<u32> {
    let things = (frame.slots + GROUP - 1u) / GROUP;
    let counts = things + COUNTED / GROUP;
    return vec3<u32>(things, counts, counts + ALL_PATCHES / GROUP);
}

fn model_of(slot: u32) -> Model {
    return models[things[slot].model & 0xFFFFFFu];
}

// A share that all of a group add to.
struct Sum {
    solid: atomic<u32>,
    soft: atomic<u32>,
    carried: atomic<u32>,
    chosen: atomic<u32>,
    marks: atomic<u32>,
    patches: atomic<u32>,
}

var<workgroup> sum: Sum;

// Write down the `way` that number `i` of `group` is drawn, and what all of the group have.
fn answer(group: u32, i: u32, way: u32, m: Model) {
    ways[group * GROUP + i] = way;
    if way != NOT {
        let its = share_of(way, m);
        atomicAdd(&sum.solid, its.solid);
        atomicAdd(&sum.soft, its.soft);
        atomicAdd(&sum.carried, its.carried);
        atomicAdd(&sum.chosen, its.chosen);
        atomicAdd(&sum.marks, its.marks);
        atomicAdd(&sum.patches, its.patches);
    }
    workgroupBarrier();
    if i == 0u {
        shares[group] = Share(
            atomicLoad(&sum.solid),
            atomicLoad(&sum.soft),
            atomicLoad(&sum.carried),
            atomicLoad(&sum.chosen),
            atomicLoad(&sum.marks),
            atomicLoad(&sum.patches),
        );
    }
}

@compute @workgroup_size(GROUP)
fn ask_things(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) i: u32,
) {
    var way = NOT;
    if id.x < frame.slots {
        way = way_of(id.x);
    }
    answer(group.x, i, way, model_of(id.x));
}

@compute @workgroup_size(GROUP)
fn ask_counts(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) i: u32,
) {
    let count = atomicLoad(&tally[COUNTS + 4u * id.x]);
    answer(ends().x + group.x, i, select(NOT, AS_MARK, count != 0u), Model());
}

@compute @workgroup_size(GROUP)
fn ask_land(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) i: u32,
) {
    answer(ends().y + group.x, i, way_of_patch(id.x), Model());
}

// Have `list` drawn as far as the `count` entries meant for it go.
fn draw(list: List, count: u32) {
    atomicStore(&tally[4u * list.draw + 1u], min(count, list.room));
}

const ROWS: u32 = 128u;
var<workgroup> rows: array<Share, ROWS>;

// Let each group's share say where its entries begin, and tell the draws how many there are.
@compute @workgroup_size(ROWS)
fn add_up(@builtin(local_invocation_index) i: u32) {
    // Each adds up a row of groups, then one adds up the rows there are, and then each knows
    // where its own begins.
    let groups = ends().z;
    let long = (groups + ROWS - 1u) / ROWS;
    let used = (groups + long - 1u) / long;
    let first = i * long;
    let end = min(first + long, groups);
    var at = Share();
    for (var g = first; g < end; g++) {
        at = plus(at, shares[g]);
    }
    rows[i] = at;
    workgroupBarrier();
    if i == 0u {
        at = Share();
        for (var k = 0u; k < used; k++) {
            let row = rows[k];
            rows[k] = at;
            at = plus(at, row);
        }
        draw(SOLID, at.solid);
        draw(SOFT, at.soft);
        draw(CARRIED, at.carried);
        draw(CHOSEN, at.chosen);
        draw(MARKS, at.marks);
        draw(PATCHES, at.patches);
    }
    workgroupBarrier();
    at = rows[i];
    for (var g = first; g < end; g++) {
        let its = shares[g];
        shares[g] = at;
        at = plus(at, its);
    }
}

fn put(list: List, at: u32, entry: vec2<u32>) {
    if at < list.room {
        lists[list.first + at] = entry;
    }
}

// Put what draws `count` faces of `thing`, from the one `first`, into `list` at `at`.
fn put_runs(list: List, at: u32, thing: u32, first: u32, count: u32) {
    for (var k = 0u; k < runs(count); k++) {
        put(list, at + k, vec2<u32>(thing, first + k * RUN));
    }
}

var<workgroup> mine: array<Share, GROUP>;

@compute @workgroup_size(GROUP)
fn fill(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) i: u32,
) {
    let end = ends();
    let way = ways[id.x];
    var m = Model();
    if group.x < end.x {
        m = model_of(id.x);
    }
    mine[i] = share_of(way, m);
    workgroupBarrier();
    if way == NOT {
        return;
    }
    var at = shares[group.x];
    for (var k = 0u; k < i; k++) {
        at = plus(at, mine[k]);
    }
    let thing = id.x | select(0u, IS_FAINT, (way & PALE) != 0u);
    if (way & PICKED) != 0u {
        put_runs(CHOSEN, at.chosen, thing, m.first, m.count);
    }
    switch way & 7u {
        case AS_MARK: {
            if group.x < end.x {
                put(MARKS, at.marks, vec2<u32>(thing, 0u));
            } else {
                let n = id.x - end.x * GROUP;
                put(MARKS, at.marks, vec2<u32>(IS_COUNT | n, atomicLoad(&tally[COUNTS + 4u * n])));
            }
        }
        case AS_IS: {
            put_runs(SOLID, at.solid, thing, m.first, m.solid);
            put_runs(SOFT, at.soft, thing, m.first + m.solid, m.count - m.solid);
        }
        case AS_GHOST: {
            put_runs(SOFT, at.soft, thing, m.first, m.count);
        }
        case AS_HELD: {
            put_runs(CARRIED, at.carried, thing, m.first, m.count);
        }
        case AS_PATCH: {
            let p = patch_of(id.x - end.y * GROUP);
            put(PATCHES, at.patches, vec2<u32>((p.x << 16u) | p.y, p.z));
        }
        case AS_FINE: {
            let p = patch_of(id.x - end.y * GROUP);
            for (var k = 0u; k < STEPS * STEPS; k++) {
                put(PATCHES, at.patches + k, vec2<u32>((p.x << 16u) | p.y, PARTS + k));
            }
        }
        default: {
        }
    }
}
