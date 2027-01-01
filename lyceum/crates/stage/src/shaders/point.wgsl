// What the picture shows at a point, and everything it shows in a box.

@group(0) @binding(0) var<uniform> area: vec4<u32>;
@group(0) @binding(1) var ids: texture_multisampled_2d<u32>;
@group(0) @binding(2) var depths: texture_depth_multisampled_2d;
@group(0) @binding(3) var<storage, read_write> found: array<atomic<u32>>;

fn id_at(at: vec2<u32>, sample: i32) -> u32 {
    let v = textureLoad(ids, at, sample).xy;
    return v.x | (v.y << 16u);
}

// The nearest of what covers the point: its number, its depth, and in which sample it is seen.
// After these, what shows around it: the number in each point that is up to `area.z` points
// beside or below it, row by row.
@compute @workgroup_size(1)
fn find_one() {
    var depth = -1.0;
    for (var s = 0; s < 4; s++) {
        let id = id_at(area.xy, s);
        let d = textureLoad(depths, area.xy, s);
        if id != 0u && d > depth {
            depth = d;
            atomicStore(&found[0], id);
            atomicStore(&found[1], bitcast<u32>(d));
            atomicStore(&found[2], u32(s));
        }
    }
    let reach = area.z;
    if reach == 0u {
        return;
    }
    let side = 2u * reach + 1u;
    let size = textureDimensions(ids);
    for (var i = 0u; i < side * side; i++) {
        // Before the first row or column is after the last.
        let at = area.xy + vec2<u32>(i % side, i / side) - reach;
        if all(at < size) {
            atomicStore(&found[3u + i], id_at(at, 0));
        }
    }
}

// A bit for every slot that shows between the corners `area.xy` and `area.zw`.
@compute @workgroup_size(8, 8)
fn find_all(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = area.xy + id.xy;
    if any(at >= area.zw) {
        return;
    }
    for (var s = 0; s < 4; s++) {
        let id = id_at(at, s);
        if id != 0u && (id < 0x10000000u || (id >> 28u) == 2u) {
            let slot = (id & 0x0FFFFFFFu) - 1u;
            atomicOr(&found[slot / 32u], 1u << (slot % 32u));
        }
    }
}
