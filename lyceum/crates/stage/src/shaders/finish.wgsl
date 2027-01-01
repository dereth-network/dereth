// The picture as it is shown: what was drawn, before the sky or the earth, with a fine dark line
// where one thing ends and another begins and a bright one around what is selected.

@group(1) @binding(0) var drawn: texture_2d<f32>;
@group(1) @binding(1) var ids: texture_multisampled_2d<u32>;
@group(1) @binding(2) var chosen: texture_2d<f32>;
@group(1) @binding(3) var smoothly: sampler;

@vertex
fn vs_finish(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 4.0 - 1.0;
    return vec4<f32>(corner, 0.0, 1.0);
}

// What stands at a point, for the lines between things: the ground is one thing, and so are the
// rooms.
fn stands(at: vec2<i32>, sample: i32) -> u32 {
    let last = vec2<i32>(frame.size) - 1;
    let v = textureLoad(ids, clamp(at, vec2<i32>(0), last), sample).xy;
    let id = v.x | (v.y << 16u);
    return select(id, id & ~NUMBER, id >= IS_GROUND && id < IS_COUNT);
}

// How much of a point is ground cut through where a level camera begins to see: at its cut, or
// at the edge of the land.
fn earth(aside: vec3<f32>) -> f32 {
    if !is_level() || (frame.shows & LAND) == 0u {
        return 0.0;
    }
    let corner = -vec2<f32>(frame.block) * 192.0 - frame.eye.xy;
    let low = max(frame.low.xy, corner);
    let high = min(frame.high.xy, corner + 255.0 * 192.0);
    let first = select(high, low, frame.ahead.xy > vec2<f32>(0.0));
    let at = aside + vec3<f32>(frame.ahead.xy * dot(frame.ahead.xy, first), 0.0);
    if any(at.xy < low - 0.01) || any(at.xy > high + 0.01) || at.z < frame.low.z || at.z > frame.high.z {
        return 0.0;
    }
    return clamp(0.5 - above_ground(at) * frame.right.w, 0.0, 1.0);
}

// What is seen at `at` where nothing stands.
fn behind(at: vec2<f32>) -> vec3<f32> {
    if frame.place != OUTDOORS {
        return frame.sky.rgb;
    }
    let v = (at - frame.size * 0.5) / frame.right.w;
    let aside = frame.right.xyz * v.x - frame.up.xyz * v.y;
    if is_flat() {
        return mix(frame.sky.rgb, EARTH, earth(aside));
    }
    // Paler toward the horizon.
    let up = normalize(frame.ahead.xyz + aside).z;
    return mix(frame.sky.rgb, frame.sky.rgb * vec3<f32>(0.62, 0.74, 0.88), smoothstep(0.0, 0.6, up));
}

@fragment
fn fs_finish(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let seen = textureLoad(drawn, p, 0);
    var color = seen.rgb + (1.0 - seen.a) * behind(at.xy);

    var edge = 0.0;
    for (var s = 0; s < 4; s++) {
        let here = stands(p, s);
        let differs = here != stands(p + vec2<i32>(1, 0), s) || here != stands(p + vec2<i32>(0, 1), s);
        edge += f32(differs) * 0.25;
    }
    color *= 1.0 - 0.38 * edge;

    if (frame.shows & OUTLINES) != 0u {
        let unit = frame.ahead.w;
        let inside = textureLoad(chosen, p, 0).r;
        var beside = 0.0;
        for (var i = 0; i < 16; i++) {
            let turn = f32(i) * 0.39269908;
            let far = select(1.1, 2.2, (i & 1) == 0) * unit;
            let there = (at.xy + vec2<f32>(cos(turn), sin(turn)) * far) / frame.size;
            beside = max(beside, textureSampleLevel(chosen, smoothly, there, 0.0).r);
        }
        let line = clamp(beside - inside, 0.0, 1.0);
        color = mix(color, vec3<f32>(1.0, 0.86, 0.32), line);
        color = mix(color, vec3<f32>(1.0, 0.86, 0.32), inside * 0.14);
    }
    return vec4<f32>(color, 1.0);
}
