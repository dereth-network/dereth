//! A converted world's dungeon light reaches the screen with its own falloff
//! (`CD-ac2-dungeon-light`): the device lights a surface by a dungeon light over
//! `1 + 10 (d / reach)^2`, and by the game's lights over `d`, as each is written to it; and a
//! converted room's lit colour is doubled where its draw asks (`CD-ac2-room-light`), and only
//! there.

use dereth_primitives::{DataId, TextureData, TextureFormat};
use dereth_render::device::{Gpu, PerDrawConstants, PerFrameConstants};
use dereth_render::pso::{Blend, Cull, PipelineKey, ZFunc};
use dereth_render::{DrawConstants, StageOps, VertexFormat};

const N: u32 = 64;

/// A full-screen quad at depth 0.5 facing a light straight in front of it, white, with a white
/// picture, lit by one light of diffuse 1 at distance `d` and range `range`, of `light_type`, with
/// no ambient: the center pixel's red, 0 to 1.
fn lit(gpu: &mut Gpu, light_type: u32, d: f32, range: f32) -> f32 {
    lit_scaled(gpu, light_type, d, range, 0.0)
}

/// [`lit`], the draw's lit colour scaled by `scale` (0: as it is).
fn lit_scaled(gpu: &mut Gpu, light_type: u32, d: f32, range: f32, scale: f32) -> f32 {
    let mut draw = PerDrawConstants::identity();
    // One light, the emissive from no vertex, no emissive of its own.
    draw.lighting_params = [1.0, 1.0, 0.0, 0.0];
    draw.detail_params[2] = scale;
    draw.light_pos[0] = [0.0, 0.0, 0.5 - d, range];
    #[allow(clippy::cast_precision_loss)] // a light type
    {
        draw.light_diffuse[0] = [1.0, 1.0, 1.0, light_type as f32];
    }
    shade(gpu, &draw, 0xFFFF_FFFF, 0xFF)
}

/// The full-screen quad at depth 0.5, its normal toward the viewer, drawn with `draw`'s
/// constants, its vertices colored `vertex` (`0xAARRGGBB`) and its picture gray `texture`: the
/// center pixel's red, 0 to 1.
fn shade(gpu: &mut Gpu, draw: &PerDrawConstants, vertex: u32, texture: u8) -> f32 {
    let tex = TextureData {
        width: 4,
        height: 4,
        format: TextureFormat::Bgra8,
        levels: vec![[texture, texture, texture, 0xFF].repeat(16)],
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
        quad.extend_from_slice(&vertex.to_le_bytes());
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
    gpu.draw_dynamic(&key, &DrawConstants::default(), &per_frame, draw, &quad)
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

/// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
/// **A converted room's light is doubled, and nothing else's.** The same lit surface (a game light
/// 1 m away, its corners lit 0.333) reads 0.333 with the draw's scale left at 0, as every game
/// draw has it, and 0.667 with the scale of a converted room.
///
/// Oracle: the falloff above, doubled by hand; a GPU device.
#[test]
fn a_converted_rooms_lit_colour_is_doubled_and_no_other() {
    let mut gpu = crate::common::test_gpu(N, N);
    let game = dereth_world_render::lighting::D3DLIGHT_POINT;
    let plain = lit_scaled(&mut gpu, game, 1.0, 9.0, 0.0);
    let room = lit_scaled(
        &mut gpu,
        game,
        1.0,
        9.0,
        dereth_world_render::ac2_content::ROOM_LIGHT_SCALE,
    );
    eprintln!("lit colour: as it is {plain:.3}, a converted room's {room:.3}");
    assert!((plain - 1.0 / 3.0).abs() < 0.01, "{plain}");
    assert!((room - 2.0 / 3.0).abs() < 0.01, "{room}");
}

/// The retail lightning bolt's own light (setup `0x020015FD`, as the game's dat holds it), as the
/// device takes it from a projectile `d` meters in front of the quad: the game's light, or, with
/// `converted`, the same light marked as a converted world's.
fn bolt_light(d: f32, converted: bool) -> dereth_world_render::lighting::D3dLight {
    use dereth_assets::Decode as _;
    let id = DataId(0x0200_15FD);
    let store = crate::common::dat_store();
    let bytes = store
        .read_typed(dereth_dat::DbType::Setup, id)
        .expect("the lightning bolt's setup");
    let setup = dereth_assets::Setup::decode_payload(id, &bytes).expect("decode");
    let l = setup
        .lights
        .values()
        .next()
        .expect("the bolt carries a light");
    let [_, r, g, b] = l.color_argb.to_be_bytes();
    let info = dereth_world_render::lighting::LightInfo {
        color: [r, g, b].map(|c| f32::from(c) / 255.0),
        intensity: l.intensity,
        falloff: l.falloff,
        ..dereth_world_render::lighting::LightInfo::default()
    };
    let mut light = dereth_world_render::lighting::config_hardware_light(&info);
    light.position = [0.0, 0.0, 0.5 - d];
    light.converted = converted;
    light
}

/// A room drawn as the scene draws one (its own light in its vertices, white material), lit by
/// `light` and at the scale `scale` (0 as the game draws a room, 2 a converted world's): the
/// center pixel's red.
fn room_lit_by(
    gpu: &mut Gpu,
    light: Option<dereth_world_render::lighting::D3dLight>,
    scale: f32,
) -> f32 {
    let mut draw = PerDrawConstants::identity();
    let lights: Vec<_> = light.into_iter().collect();
    dereth_scene::world_scene::bind_lights(&mut draw, &lights, 0.0, true, scale);
    draw.material_lighting = [0.0, 1.0, 1.0, 0.0];
    // A dim room (its own light 0.125) with a gray floor (0.376).
    shade(gpu, &draw, 0xFF20_2020, 0x60)
}

/// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
/// **A light of the game's lights a converted room as it lights any room.** The retail lightning
/// bolt's light (intensity 100), 2 m from a gray floor in a dim room, saturates the floor's light
/// in the game's draw, so the floor reads its picture's own gray; in a converted room's draw,
/// which doubles the room's light, the same bolt reads the same gray, where the same light as a
/// converted world's own reads it doubled. A weak light of the game's (intensity 1) adds the
/// same amount to the floor in both draws.
///
/// Oracle: the device's lighting worked out by hand (`sat(0.125 + light)` times the picture, and
/// in the converted draw the room's light doubled with the game's light added once); a GPU device.
#[test]
fn a_game_light_lights_a_converted_room_as_it_lights_any_room() {
    let mut gpu = crate::common::test_gpu(N, N);
    let room = dereth_world_render::ac2_content::ROOM_LIGHT_SCALE;
    let gray = f32::from(0x60u8) / 255.0;
    let game = room_lit_by(&mut gpu, Some(bolt_light(2.0, false)), 0.0);
    let converted_room = room_lit_by(&mut gpu, Some(bolt_light(2.0, false)), room);
    let converted_light = room_lit_by(&mut gpu, Some(bolt_light(2.0, true)), room);
    eprintln!(
        "a bolt on the floor: the game's room {game:.3}, a converted room {converted_room:.3}, \
         as a converted world's light {converted_light:.3} (the picture {gray:.3})"
    );
    assert!((game - gray).abs() < 0.01, "the game's room: {game}");
    assert!(
        (converted_room - game).abs() < 0.01,
        "a converted room under the bolt: {converted_room}, the game's {game}"
    );
    assert!(
        (converted_light - 2.0 * gray).abs() < 0.01,
        "the bolt as a converted world's light: {converted_light}"
    );
    // A weak light of the game's adds the same in both draws.
    let weak = |d: f32| {
        let mut l = bolt_light(d, false);
        l.diffuse = [1.0, 1.0, 1.0];
        l
    };
    let added_game = room_lit_by(&mut gpu, Some(weak(3.0)), 0.0) - room_lit_by(&mut gpu, None, 0.0);
    let added_room =
        room_lit_by(&mut gpu, Some(weak(3.0)), room) - room_lit_by(&mut gpu, None, room);
    eprintln!(
        "a weak light adds {added_game:.3} to the game's room, {added_room:.3} to a converted one"
    );
    assert!(added_game > 0.02, "{added_game}");
    assert!(
        (added_room - added_game).abs() < 0.01,
        "{added_room} against {added_game}"
    );
}
