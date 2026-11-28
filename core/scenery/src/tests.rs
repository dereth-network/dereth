//! Behaviour: none (the scenery layer's records and its generator's own arithmetic; the growth itself is held to the world it came from by its sources' tests)

use std::sync::Arc;

use dereth_primitives::{Quat, Vec3};

use crate::layer::{aspect, tile_record, Clearance, Head, Layer, LayerError, Tile, Variant, HEAD};
use crate::model::{Group, Member, Scene, SceneLevel, SceneryKind, WeightedScene};
use crate::{grow_tile, pick_scene, ClearCylinder, Facet, Ground, KeptClear, Source, TileInput};

fn kind(scenes: &[(u32, f32)]) -> SceneryKind {
    SceneryKind {
        scenes: scenes
            .iter()
            .map(|&(scene, frequency)| WeightedScene { scene, frequency })
            .collect(),
    }
}

fn group(members: Vec<Member>) -> Group {
    Group {
        min_location: Vec3::new(2.0, 3.0, 0.0),
        max_location: Vec3::new(2.0, 3.0, 0.0),
        frequency: 1.0,
        min_scale: Vec3::new(1.0, 1.0, 1.0),
        max_scale: Vec3::new(1.0, 1.0, 1.0),
        min_slope: 1.0,
        max_slope: 0.0,
        above_dry_land_type: 3,
        members,
        ..Group::default()
    }
}

fn head() -> Head {
    let scene = Scene {
        levels: vec![SceneLevel {
            min_distance: 1.0,
            ideal_distance: 1.0,
            max_distance: 1.0,
            members: vec![
                Member::Group(Box::new(group(vec![Member::Object(0x0200_0001)]))),
                Member::Scene(0x7),
            ],
        }],
        decoration: Some(group(vec![Member::Object(0x0200_0002)])),
    };
    Head {
        spacing: 10.0,
        origin: [0.0, 0.0],
        squares: 16,
        kinds: vec![("Lawn".to_owned(), kind(&[(5, 1.0)]))],
        scenes: vec![(5, scene), (7, Scene::default())],
        variants: vec![(
            Variant {
                object: 0x0200_0001,
                aspect: [1500, 1000],
            },
            0x0200_0009,
        )],
        clearances: vec![(
            0x0200_0003,
            Clearance {
                boxes: vec![(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0))],
                cylinders: vec![ClearCylinder {
                    low: Vec3::new(0.0, 0.0, 0.0),
                    height: 4.0,
                    radius: 8.0,
                }],
            },
        )],
    }
}

#[test]
fn a_layers_head_reads_back_as_written_and_another_version_is_refused() {
    let h = head();
    let mut bytes = h.encode();
    assert_eq!(Head::decode(&bytes), Ok(h));
    bytes[4] = 9;
    assert_eq!(Head::decode(&bytes), Err(LayerError::Version(9)));
    assert_eq!(Head::decode(b"nope"), Err(LayerError::NotALayer));
    let short = &head().encode()[..40];
    assert_eq!(Head::decode(short), Err(LayerError::Malformed));
}

#[test]
fn a_tile_reads_back_as_written_in_runs_that_cover_it_exactly() {
    let mut kinds = vec![0u8; 256];
    kinds[17] = 3;
    kinds[200..].fill(1);
    let t = Tile {
        water: Some(70.95),
        kinds,
    };
    let bytes = t.encode();
    assert!(bytes.len() < 30, "runs of one kind: {} bytes", bytes.len());
    assert_eq!(Tile::decode(&bytes, 16), Ok(t));
    let mut long = bytes.clone();
    long.extend_from_slice(&[1, 0]);
    assert_eq!(Tile::decode(&long, 16), Err(LayerError::Malformed));
    assert_eq!(
        Tile::decode(&bytes[..bytes.len() - 2], 16),
        Err(LayerError::Malformed)
    );
}

#[test]
fn a_tiles_record_lies_in_the_layers_range_apart_from_its_head() {
    assert_eq!(tile_record(0, 0), Some(0x1800_1000));
    assert_eq!(tile_record(0x74, 0xB7), Some(0x1807_50B7));
    assert_eq!(tile_record(0xFFE, 0xFFE), Some(0x18FF_FFFE));
    assert_eq!(tile_record(0xFFF, 0), None);
    assert!((0..0xFFF).all(|t| tile_record(t, t) != Some(HEAD)));
}

#[test]
fn a_kind_picks_its_scenes_by_weight_and_a_scene_of_zero_grows_nothing() {
    let k = kind(&[(1, 1.0), (0, 2.0), (3, 1.0)]);
    assert_eq!(pick_scene(&k, 0.0), Some(1));
    assert_eq!(pick_scene(&k, 0.2499), Some(1));
    assert_eq!(pick_scene(&k, 0.25), None, "the second, which is none");
    assert_eq!(pick_scene(&k, 0.75), Some(3), "the last takes the rest");
    assert_eq!(pick_scene(&kind(&[]), 0.5), None);
}

#[test]
fn a_tiles_east_and_north_edge_points_are_the_next_tiles_first() {
    let layer = Layer::from_head(head());
    let tile = |tx: u32, ty: u32| {
        let mut kinds = vec![0u8; 256];
        #[allow(clippy::cast_possible_truncation)]
        kinds.fill((1 + tx * 2 + ty) as u8);
        (tx < 2 && ty < 2).then_some(Tile {
            water: (tx, ty).eq(&(0, 0)).then_some(1.5),
            kinds,
        })
    };
    let (k, water) = layer.tile_kinds(0, 0, &tile);
    assert_eq!(k.len(), 17 * 17);
    assert_eq!(water, Some(1.5));
    assert_eq!(k[0], Some(1));
    assert_eq!(k[16 * 17], Some(3), "the east edge is the east tile's");
    assert_eq!(k[16], Some(2), "the north edge is the north tile's");
    assert_eq!(k[16 * 17 + 16], Some(4), "the corner is the corner tile's");
    let (k, _) = layer.tile_kinds(1, 1, &tile);
    assert_eq!(k[16 * 17 + 16], None, "no tile past the layer");
}

#[test]
fn an_object_at_an_uneven_scale_is_drawn_by_its_variant() {
    let layer = Layer::from_head(head());
    assert_eq!(aspect(Vec3::new(2.0, 2.0005, 2.0)), [1000, 1000]);
    assert_eq!(aspect(Vec3::new(3.0, 1.0, 2.0)), [1500, 500]);
    assert_eq!(
        layer.drawn(0x0200_0001, Vec3::new(3.0, 2.0, 2.0)),
        0x0200_0009
    );
    assert_eq!(
        layer.drawn(0x0200_0001, Vec3::new(2.0, 2.0, 2.0)),
        0x0200_0001
    );
    assert_eq!(
        layer.drawn(0x0200_0001, Vec3::new(4.0, 2.0, 2.0)),
        0x0200_0001,
        "no variant at that shape"
    );
    let k = layer.kept_clear(0x0200_0003, Vec3::new(5.0, 5.0, 0.0), Quat::IDENTITY);
    assert_eq!((k.boxes.len(), k.cylinders.len()), (1, 1));
    assert!(layer
        .kept_clear(0x0200_0004, Vec3::new(5.0, 5.0, 0.0), Quat::IDENTITY)
        .boxes
        .is_empty());
}

/// Flat ground at height 7 over the whole tile.
struct Flat;

impl Ground for Flat {
    fn facet_at(&self, x: f32, y: f32) -> Option<Facet> {
        (0.0..160.0).contains(&x).then_some(())?;
        (0.0..160.0).contains(&y).then_some(())?;
        Some(Facet::new(
            Vec3::new(0.0, 0.0, 7.0),
            Vec3::new(160.0, 0.0, 7.0),
            Vec3::new(160.0, 160.0, 7.0),
        ))
    }
    fn facets_near(
        &self,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: &mut dyn FnMut(&Facet) -> bool,
    ) -> bool {
        true
    }
    fn on_road(&self, _: f32, _: f32) -> bool {
        false
    }
    fn point_height(&self, _: usize, _: usize) -> f32 {
        7.0
    }
}

#[test]
fn a_point_grows_its_kinds_scene_at_its_groups_offset_clear_of_what_stands_there() {
    let layer = Layer::from_head(head());
    let mut kinds = vec![None; 17 * 17];
    kinds[3 * 17 + 4] = Some(1);
    let input = TileInput {
        tile: (0, 0),
        squares: 16,
        spacing: 10.0,
        kinds: &kinds,
        obstacles: &[],
        degrade: 1.0,
        water: None,
    };
    let out = grow_tile(&input, &Flat, &layer);
    let step = 10.0 - 0.0002;
    let at = Vec3::new(3.0 * step + 2.0, 4.0 * step + 3.0, 7.0);
    assert_eq!(
        out.len(),
        1,
        "the decoration's frill, at the object's spot, is kept from it: {out:?}"
    );
    assert_eq!(out[0].object, 0x0200_0001);
    assert_eq!(out[0].origin, at);
    assert!(!out[0].frill);
    // A placed object at that spot keeps the group, and the frill, away.
    let obstacles = [KeptClear {
        origin: at,
        rotation: Quat::IDENTITY,
        boxes: Vec::new(),
        cylinders: Vec::new(),
    }];
    let out = grow_tile(
        &TileInput {
            obstacles: &obstacles,
            ..input
        },
        &Flat,
        &layer,
    );
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_source_with_no_such_kind_grows_nothing_there() {
    let layer = Layer::from_head(head());
    assert!(layer.kind(0).is_none());
    assert!(layer.kind(2).is_none());
    assert!(layer.kind(1).is_some());
    assert!(Arc::ptr_eq(
        &layer.scene(5).expect("a scene"),
        &layer.scene(5).expect("a scene")
    ));
}
