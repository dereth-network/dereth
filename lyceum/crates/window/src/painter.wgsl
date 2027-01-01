// The interface: triangles in points, each corner with a color and a place in a picture.
// Colors are taken and written as they are stored, not as light: egui blends them so.

struct Screen {
    // The size of the picture in points.
    size: vec2<f32>,
    rest: vec2<f32>,
}

@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var between: sampler;

struct Corner {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn place(
    @location(0) at: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> Corner {
    var out: Corner;
    let share = at / screen.size;
    out.at = vec4<f32>(share.x * 2.0 - 1.0, 1.0 - share.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fill(in: Corner) -> @location(0) vec4<f32> {
    return in.color * textureSample(picture, between, in.uv);
}
