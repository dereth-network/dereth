//! Behaviour: none (tooling: the world editor's spawns drawn, clicked and written to its scratch overlay at their classes' sizes)

use std::collections::BTreeMap;

use dereth_assets::geometry::{Placement, SetupOrder};
use dereth_assets::{Animation, Decode, GfxObj, Polygon, Setup, SwVertex, VertexArray};
use dereth_dat::ModernDat;
use dereth_primitives::shape::{CylSphere, Sphere};
use dereth_primitives::{DataId, Vec3};
use lyceum_foundry::edit::{Op, Session, Weenie};
use lyceum_foundry::pick::{block_origin, pick, Hit, Mask, Models, Ray};
use lyceum_foundry::scratch::Scratch;

use crate::common::{frame, Fixture, HOME};

use super::scratch::held;

/// A post 1 m square and 1 m high standing on the origin, the setup that stands two of them one
/// on the other, and the animation it plays.
const POST: u32 = 0x0100_0100;
const TOTEM: u32 = 0x0200_0100;
const SWAY: u32 = 0x0300_0100;

fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn post() -> GfxObj {
    let corner = |i: u16| {
        let bit = |b: u16| if i & (1 << b) == 0 { 0.0_f32 } else { 1.0 };
        at(bit(0) - 0.5, bit(1) - 0.5, bit(2))
    };
    let vertex_array = VertexArray {
        vertex_type: 1,
        vertices: (0..8)
            .map(|i| SwVertex {
                id: i16::try_from(i).unwrap(),
                position: corner(i),
                normal: Vec3::ZERO,
                uvs: Vec::new(),
            })
            .collect(),
    };
    let faces: [[u16; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
    ];
    let physics_polygons: Vec<Polygon> = faces
        .iter()
        .zip(0..)
        .map(|(f, poly_id)| Polygon {
            poly_id,
            num_pts: 4,
            // No texture coordinates on either side.
            stippling: 4 | 8,
            sides_type: 0,
            pos_surface: 0,
            neg_surface: 0,
            vertex_ids: f.to_vec(),
            pos_uv_indices: None,
            neg_uv_indices: None,
        })
        .collect();
    let tree = lyceum_foundry::bsp::physics(&vertex_array, &physics_polygons, true);
    GfxObj {
        id: DataId(POST),
        flags: 1,
        surfaces: Vec::new(),
        vertex_array,
        physics_polygons,
        physics_bsp: Some(tree),
        sort_center: Vec3::ZERO,
        polygons: Vec::new(),
        drawing_bsp: None,
        did_degrade: None,
    }
}

fn totem() -> Setup {
    let ball = Sphere::new(at(0.0, 0.0, 1.0), 1.0);
    Setup {
        id: DataId(TOTEM),
        flags: 0,
        parts: vec![DataId(POST), DataId(POST)],
        parent_index: None,
        default_scale: None,
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: [(
            0,
            Placement {
                frames: vec![frame(0.0, 0.0, 0.0), frame(0.0, 0.0, 1.0)],
                hooks: Vec::new(),
            },
        )]
        .into(),
        cylspheres: vec![CylSphere {
            low_pt: at(0.0, 0.0, 0.25),
            radius: 0.5,
            height: 2.0,
        }],
        spheres: vec![ball],
        height: 2.0,
        radius: 0.5,
        step_up_height: 0.4,
        step_down_height: 0.4,
        sorting_sphere: ball,
        selection_sphere: ball,
        lights: BTreeMap::new(),
        default_anim_id: DataId(SWAY),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: SetupOrder::default(),
    }
}

fn sway() -> Animation {
    let step = |x: f32| dereth_assets::geometry::AnimFrame {
        frames: vec![frame(x, 0.0, 0.0), frame(-x, 0.0, 1.0)],
        hooks: Vec::new(),
    };
    Animation {
        id: DataId(SWAY),
        flags: 0,
        num_parts: 2,
        num_frames: 2,
        has_hooks: false,
        pos_frames: None,
        part_frames: vec![step(0.0), step(0.25)],
    }
}

fn fixture(tag: &str) -> Fixture {
    let post = post();
    let read = GfxObj::decode_payload(post.id, &post.encode()).unwrap();
    assert_eq!(read.physics_polygons.len(), 6);
    Fixture::with_portal(
        tag,
        &[
            (POST, post.encode()),
            (TOTEM, totem().encode()),
            (SWAY, sway().encode()),
        ],
    )
}

/// Three classes drawn with the totem, one of its size, one three times and one half, each with
/// one instance in `HOME`, on the ground of nothing in particular.
const SERVER: &str = "\
CREATE TABLE `weenie` (`class_Id` int, `class_Name` varchar(100), `type` int, `last_Modified` datetime);
INSERT INTO `weenie` VALUES (501,'totem',1,'2005-02-09 10:00:00'),(502,'tall',1,'2005-02-09 10:00:00'),(503,'small',1,'2005-02-09 10:00:00');
CREATE TABLE `weenie_properties_d_i_d` (`id` int, `object_Id` int, `type` smallint, `value` int);
INSERT INTO `weenie_properties_d_i_d` VALUES (1,501,1,33554688),(2,502,1,33554688),(3,503,1,33554688);
CREATE TABLE `weenie_properties_float` (`id` int, `object_Id` int, `type` smallint, `value` double);
INSERT INTO `weenie_properties_float` VALUES (1,501,39,1),(2,502,39,3),(3,503,39,0.5);
CREATE TABLE `landblock_instance` (`guid` int, `weenie_Class_Id` int, `obj_Cell_Id` int, `origin_X` float, `origin_Y` float, `origin_Z` float, `angles_W` float, `angles_X` float, `angles_Y` float, `angles_Z` float, `is_Link_Child` bit(1), `last_Modified` datetime);
INSERT INTO `landblock_instance` VALUES (1879113728,501,16842777,40,100,94,1,0,0,0,'\\0','2019-05-16 00:00:00'),(1879113729,502,16842777,80,100,94,1,0,0,0,'\\0','2019-05-16 00:00:00'),(1879113730,503,16842777,120,100,94,1,0,0,0,'\\0','2019-05-16 00:00:00');
";

/// The setup record `id` as the scratch overlay of `s` holds it.
fn setup_in(s: &Session, id: DataId) -> Setup {
    let records = s.scratch_records_in(Some(&[HOME].into()));
    let r = &records[&ModernDat::Portal][&id.raw()];
    Setup::decode_payload(id, &r.bytes).unwrap()
}

fn shown(f: &Fixture) -> Session {
    let mut s = Session::open(&f.world(), &f.dats(), None).unwrap();
    s.set_today("2026-12-26 00:00:00");
    s.learn_weenies(SERVER);
    s.show_server_spawns([HOME]);
    s
}

#[test]
fn a_spawn_stands_in_the_scratch_overlay_at_its_classs_size() {
    let f = fixture("looks-size");
    let s = shown(&f);
    let spawns = s.spawns();
    assert!(spawns.iter().all(|x| x.setup == Some(DataId(TOTEM))));
    let model = |k: usize| spawns[k].drawn.unwrap();
    assert_eq!(model(0), DataId(TOTEM), "one of the setup's own size is it");
    assert!(model(1) != model(2) && model(1) != DataId(TOTEM) && model(2) != DataId(TOTEM));
    // The landblock's statics are the drawn models.
    let records = s.scratch_records_in(Some(&[HOME].into()));
    let id = (u32::from(HOME) << 16) | 0xFFFE;
    let info = dereth_assets::world::LandblockInfo::decode_payload(
        DataId(id),
        &records[&ModernDat::Cell][&id].bytes,
    )
    .unwrap();
    let stand: Vec<DataId> = info
        .objects
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(|o| o.id)
        .collect();
    assert_eq!(stand, [model(0), model(1), model(2)]);
    // Everything in the setup is three times as large, its parts and where they stand too.
    let tall = setup_in(&s, model(1));
    assert_eq!(tall.parts, [DataId(POST), DataId(POST)]);
    assert_eq!(tall.default_scale, Some(vec![at(3.0, 3.0, 3.0); 2]));
    assert_eq!(
        tall.placement_frames[&0].frames[1].origin,
        at(0.0, 0.0, 3.0)
    );
    assert_eq!(tall.cylspheres[0].low_pt, at(0.0, 0.0, 0.75));
    assert_eq!(
        (tall.cylspheres[0].radius, tall.cylspheres[0].height),
        (1.5, 6.0)
    );
    let ball = Sphere::new(at(0.0, 0.0, 3.0), 3.0);
    assert_eq!((tall.sorting_sphere, tall.selection_sphere), (ball, ball));
    assert_eq!(tall.spheres, [ball]);
    assert_eq!((tall.height, tall.radius), (6.0, 1.5));
    // It sways three times as wide.
    let plays = tall.default_anim_id;
    assert_ne!(plays, DataId(SWAY));
    let a =
        Animation::decode_payload(plays, &records[&ModernDat::Portal][&plays.raw()].bytes).unwrap();
    assert_eq!(a.part_frames[1].frames[1].origin, at(-0.75, 0.0, 3.0));
    // A build has none of it.
    assert!(s
        .compiled()
        .records
        .get(&ModernDat::Portal)
        .is_none_or(|r| !r.contains_key(&model(1).raw())));
}

#[test]
fn a_ray_meets_a_spawn_where_it_stands_at_its_classs_size() {
    let f = fixture("looks-pick");
    let s = shown(&f);
    let spawns = s.spawns();
    let o = block_origin(HOME);
    // Looking north from the south, 20 m off, at `side` meters east of a spawn and `up` above
    // its foot.
    let met = |k: usize, side: f32, up: f32| {
        let p = spawns[k].frame.origin;
        let ray = Ray {
            origin: at(o.x + p.x + side, o.y + p.y - 20.0, p.z + up),
            dir: at(0.0, 1.0, 0.0),
        };
        let mask = Mask {
            ground: false,
            statics: false,
            ..Mask::ALL
        };
        pick(&s, &mut Models::default(), &ray, &[HOME], mask).map(|p| (p.hit, p.distance))
    };
    // The plain totem: 1 m wide, its front half a meter before its place.
    let (hit, d) = met(0, 0.0, 1.5).unwrap();
    assert_eq!(hit, Hit::Spawn { index: 0 });
    assert!((d - 19.5).abs() < 1e-3, "{d}");
    // Three times that: met 5 m up and 1.4 m to a side, where the plain one is not.
    let (hit, d) = met(1, 1.4, 5.0).unwrap();
    assert_eq!(hit, Hit::Spawn { index: 1 });
    assert!((d - 18.5).abs() < 1e-3, "{d}");
    assert_eq!(met(0, 1.4, 5.0), None);
    // Half: nothing where the plain one's top is.
    let (hit, d) = met(2, 0.2, 0.9).unwrap();
    assert_eq!(hit, Hit::Spawn { index: 2 });
    assert!((d - 19.75).abs() < 1e-3, "{d}");
    assert_eq!(met(2, 0.0, 1.9), None);
    assert!(met(0, 0.0, 1.9).is_some());
}

/// The pack's weenie `sample:idol`, the totem at `size`.
fn idol(size: f32) -> String {
    format!(
        "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES ({{{{wcid:idol}}}}, 'idol', 1, '2005-02-09 10:00:00');
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES ({{{{wcid:idol}}}}, 1, 0x02000100) /* Setup */;
INSERT INTO `weenie_properties_float` (`object_Id`, `type`, `value`)
VALUES ({{{{wcid:idol}}}}, 39, {size}) /* DefaultScale */;
"
    )
}

#[test]
fn a_weenies_new_size_is_drawn_and_the_scratch_folders_hold_what_a_whole_write_holds() {
    let f = fixture("looks-edit");
    let mut s = shown(&f);
    let (mut scratch, _) = Scratch::create(&f.path().join("scratch"), &s).unwrap();
    let file = f.path().join("sample/server/sql/weenies/idol.sql");
    let write = |s: &mut Session, size: f32| {
        let text = Some(idol(size));
        let file = file.clone();
        s.apply(&Op::WriteSql { file, text }).unwrap();
    };
    let mut n = 0;
    let mut check = |s: &Session, scratch: &mut Scratch| {
        // Both folders in turn, each caught up on what it missed.
        for _ in 0..2 {
            n += 1;
            let w = scratch.update(s, &[HOME].into()).unwrap();
            assert!(!w.whole);
            let whole = f.path().join(format!("whole-{n}"));
            s.write_scratch(&whole).unwrap();
            assert_eq!(held(&w.dir), held(&whole), "write {n}");
        }
    };
    let drawn = |s: &Session| {
        let w = Weenie::Symbol("sample:idol".into());
        let of = s
            .spawns()
            .into_iter()
            .find(|x| s.spawn_weenie(x) == Some(w.clone()));
        let of = of.expect("the idol").drawn.unwrap();
        assert_eq!(s.drawn(&w), Some(of));
        of
    };
    write(&mut s, 2.0);
    s.apply(&Op::PlaceSpawn {
        landblock: HOME,
        weenie: Weenie::Symbol("sample:idol".into()),
        origin: at(60.0, 60.0, 0.0),
        heading: 0.0,
    })
    .unwrap();
    let two = drawn(&s);
    assert_eq!(setup_in(&s, two).height, 4.0);
    check(&s, &mut scratch);
    write(&mut s, 1.0);
    assert_eq!(drawn(&s), DataId(TOTEM));
    check(&s, &mut scratch);
    // The size another class has already: the one stand-in for both.
    write(&mut s, 3.0);
    let tall = s.spawns().iter().find(|x| x.weenie == "502").unwrap().drawn;
    assert_eq!(Some(drawn(&s)), tall);
    check(&s, &mut scratch);
    write(&mut s, 2.0);
    assert_eq!(drawn(&s), two, "as it was made before");
    check(&s, &mut scratch);
}
