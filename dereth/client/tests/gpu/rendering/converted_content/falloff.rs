//! A converted world's dungeon light reaches the screen with its own falloff
//! (`CD-ac2-dungeon-light`): the device lights a surface by a dungeon light over
//! `1 + 10 (d / reach)^2`, and by the game's lights over `d`, as each is written to it.

use dereth_primitives::{TextureData, TextureFormat};
use dereth_render::device::{Gpu, PerDrawConstants, PerFrameConstants};
use dereth_render::pso::{Blend, Cull, PipelineKey, ZFunc};
use dereth_render::{DrawConstants, StageOps, VertexFormat};

const N: u32 = 64;

/// A full-screen quad at depth 0.5 facing a light straight in front of it, white, with a white
/// picture, lit by one light of diffuse 1 at distance `d` and range `range`, of `light_type`, with
/// no ambient: the center pixel's red, 0 to 1.
fn lit(gpu: &mut Gpu, light_type: u32, d: f32, range: f32) -> f32 {
    let tex = TextureData {
        width: 4,
        height: 4,
        format: TextureFormat::Bgra8,
        levels: vec![[0xFFu8; 4].repeat(16)],
    };
    let slot = gpu.upload_texture(&tex).expect("upload");
    let identity = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let per_frame = PerFrameConstants {
        view_proj: identity,
        view: identity,
        fog_params: [0.0, 1.0, 0.0, 0.0],
        ambient: [0.0, 0.0, 0.0, 1.0],
        ..PerFrameConstants::default()
    };
    let mut draw = PerDrawConstants::identity();
    // One light, the emissive from no vertex, no emissive of its own.
    draw.lighting_params = [1.0, 1.0, 0.0, 0.0];
    draw.light_pos[0] = [0.0, 0.0, 0.5 - d, range];
    #[allow(clippy::cast_precision_loss)] // a light type
    {
        draw.light_diffuse[0] = [1.0, 1.0, 1.0, light_type as f32];
    }
    let mut quad = Vec::new();
    for (x, y, u, v) in [
        (-1.0f32, -1.0f32, 0.0f32, 1.0f32),
        (1.0, -1.0, 1.0, 1.0),
        (1.0, 1.0, 1.0, 0.0),
        (-1.0, -1.0, 0.0, 1.0),
        (1.0, 1.0, 1.0, 0.0),
        (-1.0, 1.0, 0.0, 0.0),
    ] {
        for f in [x, y, 0.5, 0.0, 0.0, -1.0] {
            quad.extend_from_slice(&f.to_le_bytes());
        }
        quad.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        quad.extend_from_slice(&u.to_le_bytes());
        quad.extend_from_slice(&v.to_le_bytes());
    }
    let key = PipelineKey {
        vertex_format: VertexFormat::XyzNormalDiffuseTex1,
        src_blend: Blend::One,
        dst_blend: Blend::Zero,
        alpha_blend: false,
        alpha_test: false,
        z_write: true,
        z_func: ZFunc::Less,
        cull: Cull::None,
        stage_ops: StageOps::BASE,
        fog: false,
        lighting: true,
    };
    gpu.begin_frame().expect("begin");
    gpu.bind_texture(slot, 0);
    gpu.draw_dynamic(&key, &DrawConstants::default(), &per_frame, &draw, &quad)
        .expect("draw");
    gpu.end_frame().expect("end");
    let rgba = gpu.capture().expect("capture").to_rgba();
    let at = ((N / 2) * N + N / 2) as usize * 4;
    f32::from(rgba[at]) / 255.0
}

/// Behaviour: rendering.lighting.a-worlds-own-dungeon-lights-what-stands-in-it-by-its-own-falloff
/// **The falloff reaches the pixels.** A white surface facing a light of diffuse 1 and range 9 (a
/// reach of 6) straight on is lit, at its corners, by the game's point light over the distance
/// and by a dungeon light over `1 + 10 (d / 6)^2`, the light written to the device with nothing
/// else between them but its type; the center takes the corners' light, as the device lights
/// each vertex. 6 m away the game's light gives 0.158 and the dungeon light 0.084; 1 m away, 0.333
/// and 0.315.
///
/// Oracle: the two falloffs, worked out by hand at the corners; a GPU device.
#[test]
fn a_dungeon_light_falls_off_on_the_screen_as_the_dungeon_lights_it() {
    let mut gpu = crate::common::test_gpu(N, N);
    let game = dereth_world_render::lighting::D3DLIGHT_POINT;
    let own = dereth_world_render::ac2_content::D3DLIGHT_DUNGEON_POINT;
    for d in [6.0f32, 1.0] {
        // A corner is sqrt(2) off the axis: its distance, and how squarely the light meets it.
        let far = (d * d + 2.0).sqrt();
        let facing = d / far;
        let want_game = facing / far;
        let want_own = facing / (1.0 + 10.0 * far * far / 36.0);
        let (g, o) = (lit(&mut gpu, game, d, 9.0), lit(&mut gpu, own, d, 9.0));
        eprintln!(
            "at {d} m: the game's light {g:.3} (want {want_game:.3}), a dungeon light {o:.3} \
             (want {want_own:.3})"
        );
        assert!(
            (g - want_game).abs() < 0.01,
            "the game's light at {d} m: {g}"
        );
        assert!((o - want_own).abs() < 0.01, "a dungeon light at {d} m: {o}");
    }
}
