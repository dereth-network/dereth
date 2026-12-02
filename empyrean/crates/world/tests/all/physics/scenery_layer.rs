//! A world whose portal holds a scenery layer: the server grows the layer's scenery as the client
//! does, a body for every object but the frills, and creatures meet them.
//! Fixture: the retail dats, with a scenery layer written into an overlay over them.

#[cfg(feature = "real-content")]
mod real_content {
    use std::sync::Arc;
    use std::time::Duration;

    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    use dereth_primitives::frame::V3;
    use dereth_primitives::{CellId, DataId, Frame, Position, Quat, Vec3};
    use dereth_scenery::layer::{tile_record, Head, HEAD};
    use dereth_scenery::{Group, Member, Scene, SceneLevel, SceneryKind, Tile, WeightedScene};
    use empyrean_common::clock::ClockSnapshot;
    use empyrean_common::dotnet::datetime::DotNetDateTime;
    use empyrean_dat::{DatManager, RealDats};
    use empyrean_world::physics::phys_ext::{self, DatStaticKind};
    use empyrean_world::World;

    /// A retail tree, whose setup has a trunk to walk into.
    const TREE: u32 = 0x0200_0258;
    /// A frill: any object; it is never a body.
    const FRILL: u32 = 0x0200_0001;
    /// The open land west of Holtburg.
    const BLOCK: u16 = 0xA8B4;

    fn group(at: (f32, f32), object: u32) -> Group {
        Group {
            min_location: Vec3::new(at.0, at.1, 0.0),
            max_location: Vec3::new(at.0, at.1, 0.0),
            frequency: 1.0,
            min_scale: Vec3::new(1.0, 1.0, 1.0),
            max_scale: Vec3::new(1.0, 1.0, 1.0),
            min_slope: 1.0,
            max_slope: 0.0,
            above_dry_land_type: 3,
            members: vec![Member::Object(object)],
            ..Group::default()
        }
    }

    /// The retail dats with a layer over [`BLOCK`]'s west: one tile, every other point of its one
    /// kind growing a tree two meters east of the point and a frill five east. The overlay's
    /// folder, kept while the test runs.
    fn layered() -> (dereth_dat::testing::ScratchDir, std::path::PathBuf) {
        let kinds = (0..256u32).map(|k| u8::from(k % 2 == 0)).collect();
        let scratch =
            dereth_dat::testing::ScratchDir::new("server-scenery-layer").expect("scratch");
        let path = scratch.path().join("world");
        write_layer(&path, Tile { water: None, kinds });
        (scratch, path)
    }

    /// The layer's overlay written into folder `path`, its one tile `tile`.
    fn write_layer(path: &std::path::Path, tile: Tile) {
        let (bx, by) = (f32::from(BLOCK >> 8), f32::from(BLOCK & 0xFF));
        let head = Head {
            spacing: 10.0,
            origin: [bx * 192.0, by * 192.0],
            squares: 16,
            kinds: vec![(
                "Grove".to_owned(),
                SceneryKind {
                    scenes: vec![WeightedScene {
                        scene: 5,
                        frequency: 1.0,
                    }],
                },
            )],
            scenes: vec![(
                5,
                Scene {
                    levels: vec![SceneLevel {
                        min_distance: 1.0,
                        ideal_distance: 1.0,
                        max_distance: 1.0,
                        members: vec![Member::Group(Box::new(group((2.0, 0.0), TREE)))],
                    }],
                    decoration: Some(group((5.0, 0.0), FRILL)),
                },
            )],
            variants: Vec::new(),
            clearances: Vec::new(),
        };
        let store = dereth_dat::testing::open_store_or_fail();
        let dir = OverlayDir::new(path).expect("an overlay folder");
        let base = store.portal().base();
        let mut w = OverlayWriter::open_or_create(
            &dir.container(dereth_dat::ModernDat::Portal),
            &base,
            "portal.dat",
            "a world",
            1,
        )
        .expect("the overlay");
        w.save(&base, DataId(HEAD), &head.encode(), 1, 1_000_000, 1)
            .expect("the head");
        let id = tile_record(0, 0).expect("a tile");
        w.save(&base, DataId(id), &tile.encode(), 1, 1_000_000, 1)
            .expect("the tile");
        w.flush(1).expect("flushed");
    }

    fn server(overlay: &std::path::Path) -> World {
        let real = RealDats::open_era(
            &dereth_dat::testing::dat_dir(),
            dereth_primitives::ContainerEra::Modern,
        )
        .expect("the retail dats")
        .with_overlay(overlay)
        .expect("the overlay over them");
        World::new(
            ClockSnapshot {
                portal_year_ticks: 0.0,
                unix_time: 0.0,
                utc: DotNetDateTime::new(2026, 1, 1),
                monotonic: Duration::ZERO,
            },
            DatManager::initialize(Arc::new(real)).expect("the world's dats"),
        )
    }

    /// The server's scenery bodies on a layer world are the client's layer scenery but its
    /// frills: the same objects, at the same places and scales; no frill has a body.
    ///
    /// Divergence: V583
    #[test]
    fn a_layer_worlds_scenery_bodies_are_the_clients_layer_scenery_but_its_frills() {
        let (_scratch, overlay) = layered();
        let mut w = server(&overlay);
        assert!(
            phys_ext::scenery_layer(&w).is_some(),
            "the server reads the layer"
        );
        phys_ext::load_landblock(&mut w, BLOCK);
        let bodies: Vec<_> = phys_ext::landblock_dat_statics(&w, BLOCK)
            .iter()
            .filter(|s| s.kind == DatStaticKind::Scenery)
            .map(|s| (s.placement.id, s.placement.cell, s.placement.frame, s.scale))
            .collect();
        // The client's, over the same files.
        let store = dereth_dat::testing::open_store_or_fail();
        let folder = OverlayDir::new(&overlay).expect("the overlay");
        let world = store
            .with_overlay(&folder, Some("a world"))
            .expect("the overlay opens");
        let region = dereth_world_data::landblock::load_region(&world).expect("the region");
        let (bx, by) = (i32::from(BLOCK >> 8), i32::from(BLOCK & 0xFF));
        let lb = dereth_client_runtime::world_build::read_landblock(&world, bx, by)
            .expect("the landblock");
        let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
            &lb,
            &region,
            &dereth_terrain::land::mesh::height_table(&region),
            bx,
            by,
            1,
            dereth_landscape::Direction::InViewerBlock,
        );
        let c = dereth_client_runtime::world_build::land_content(
            &world, &region, &lb, &mesh, bx, by, true,
        );
        assert!(
            c.placed.len() > c.frills_from,
            "the client grows frills too"
        );
        let client: Vec<_> = c.placed[..c.frills_from]
            .iter()
            .map(|p| (p.gfxobj, p.cell, p.frame, p.scale))
            .collect();
        assert!(!bodies.is_empty(), "the layer grows trees");
        assert!(
            bodies.iter().all(|b| b.0 == DataId(TREE)),
            "no frill is a body"
        );
        assert_eq!(
            bodies, client,
            "the server's bodies are the client's solid scenery"
        );
    }

    /// The world's overlay read again after a world builder wrote its tile anew: the landblocks
    /// built again grow the tile as written then, whatever grew before.
    ///
    /// Divergence: V583
    #[test]
    fn a_tile_written_anew_and_reloaded_grows_as_written() {
        let (scratch, overlay) = layered();
        let mut w = server(&overlay);
        let trees = |w: &World| {
            phys_ext::landblock_dat_statics(w, BLOCK)
                .iter()
                .filter(|s| s.kind == DatStaticKind::Scenery && s.placement.id == DataId(TREE))
                .count()
        };
        phys_ext::load_landblock(&mut w, BLOCK);
        assert!(trees(&w) > 0, "the layer grows trees");
        // Written anew again and again, each reloaded: a reload's files never take an earlier
        // one's grown tiles.
        for (n, grows) in [
            (1, false),
            (2, false),
            (3, true),
            (4, true),
            (5, false),
            (6, false),
        ] {
            let path = scratch.path().join(format!("world-{n}"));
            let kinds = vec![u8::from(grows); 256];
            write_layer(&path, Tile { water: None, kinds });
            empyrean_world::managers::dat_overlay::reopen(&mut w, Some(&path))
                .expect("the overlay read again");
            phys_ext::reload_landblock(&mut w, BLOCK);
            assert_eq!(trees(&w) > 0, grows, "after write {n}");
        }
    }

    /// A creature walking at a tree the layer grows stops at its trunk, and a missile flown at it
    /// meets it as the environment.
    ///
    /// Divergence: V583
    #[test]
    fn a_creature_or_a_missile_meets_a_tree_the_layer_grows() {
        let (_scratch, overlay) = layered();
        let mut w = server(&overlay);
        let (bx, by) = (i32::from(BLOCK >> 8), i32::from(BLOCK & 0xFF));
        for dx in -1..=1 {
            for dy in -1..=1 {
                #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                phys_ext::load_landblock(&mut w, (((bx + dx) as u16) << 8) | (by + dy) as u16);
            }
        }
        // A tree in from the block's west and south edges, so the walk stays on the block.
        let tree = phys_ext::landblock_dat_statics(&w, BLOCK)
            .iter()
            .find(|s| {
                s.kind == DatStaticKind::Scenery
                    && s.placement.id == DataId(TREE)
                    && s.placement.frame.origin.x > 20.0
                    && s.placement.frame.origin.y > 20.0
            })
            .copied()
            .expect("a layer tree");
        let o = w.physics.get(tree.body).expect("its body");
        let c = o.geometry.cyl_spheres[0];
        let trunk =
            dereth_primitives::frame::localtoglobal(&o.position.frame, c.low_pt.mul(o.scale));
        let r = c.radius * o.scale;
        let at = |x: f32, y: f32, z: f32| {
            let cell = (u32::from(BLOCK) << 16)
                | u32::from(dereth_terrain::scenery::outside_cell_index(x, y));
            Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
        };
        let ground = w
            .physics
            .terrain_height_at(&at(trunk.x, trunk.y, 0.0))
            .expect("land");
        let to = Vec3::new(trunk.x + r + 3.0, trunk.y, ground);
        // A missile flown level at the trunk, a meter over the ground, meets it.
        let m = phys_ext::make_object(&mut w, 0x0200_0124, 0x7100_0002, true);
        let state = phys_ext::state(&w, m);
        phys_ext::set_state(
            &mut w,
            m,
            state | empyrean_entity::enums::PhysicsState::Missile,
        );
        let from = at(trunk.x - r - 3.0, trunk.y, ground + 1.0);
        if let Some(o) = w.physics.get_mut(m) {
            o.cell = Some(from.cell);
            o.position = from;
        }
        let t = w
            .physics
            .transition(
                m,
                &from,
                &at(trunk.x + r + 3.0, trunk.y, ground + 1.0),
                false,
            )
            .expect("a transition");
        phys_ext::destroy_object(&mut w, m);
        assert!(
            t.collision_info.collided_with_environment,
            "the missile meets the tree"
        );
        assert!(
            t.sphere_path.curr_pos.frame.origin.x < trunk.x - r + 0.01,
            "and stops at its trunk"
        );
        let h = phys_ext::make_object(&mut w, 0x0200_07DD, 0x7100_0001, true);
        assert!(
            phys_ext::enter_world(&mut w, h, &at(trunk.x - r - 3.0, trunk.y, ground)),
            "the drudge is placed"
        );
        // Eight steps of 0.8 m reach the trunk; a creature held there slides round it slowly.
        for _ in 0..8 {
            let cur = phys_ext::position(&w, h).expect("a body");
            let d = to.sub(cur.frame.origin);
            let len = (d.x * d.x + d.y * d.y).sqrt();
            if len < 0.01 {
                break;
            }
            let step = len.min(0.8);
            let mut next = cur;
            next.frame.origin.x += d.x / len * step;
            next.frame.origin.y += d.y / len * step;
            let Some(t) = w.physics.transition(h, &cur, &next, false) else {
                break;
            };
            phys_ext::set_position_internal(&mut w, h, &t);
        }
        let end = phys_ext::position(&w, h).expect("a body").frame.origin;
        let gap = trunk.x - end.x;
        assert!(
            gap > r && gap < r + 1.0,
            "stopped against the trunk (radius {r}): {gap} m short of its axis"
        );
    }

    /// A layer holds a tile only where something grows: a block reaching into tiles the layer
    /// lacks loads with no record logged as missing, and still grows the tile it has.
    ///
    /// Divergence: V583
    #[test]
    fn a_tile_the_layer_lacks_is_not_logged_as_a_missing_record() {
        let (_scratch, overlay) = layered();
        let mut w = server(&overlay);
        let ((), lines) = crate::log_capture::capture_at(log::Level::Info, || {
            phys_ext::load_landblock(&mut w, BLOCK);
        });
        let missing: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains("Unable to find"))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
        assert!(
            phys_ext::landblock_dat_statics(&w, BLOCK)
                .iter()
                .any(|s| s.kind == DatStaticKind::Scenery && s.placement.id == DataId(TREE)),
            "the tile it has grows"
        );
    }
}
