//! Behaviour: none (tooling: AC1's physics on a built world's Heart of Darkness)
//! The ramp that spirals down round the shaft of Heart of Darkness (AC2 block 06DE, its cell
//! 0103), in a built New Dereth world, as AC1's physics moves a player there: walking or running
//! at the shaft, the body stops at the ramp's inner edge; jumping across the shaft, it lands on the
//! ramp beyond; jumping over the edge, it falls to the shaft's floor; and no jump from anywhere on
//! the ramp leaves it held in the air or where nothing moves it. Points are given in AC2's block,
//! as AC2's data has them.
//!
//! They read a whole built world, so they run only when asked:
//!
//! ```text
//! DERETH_ART_WORLD_OVERLAY=<dir>/overlay cargo test --profile test-release -p dereth-art \
//!     --lib spiral -- --ignored
//! ```
//!
//! The AC1 install is `DERETH_TEST_DAT_DIR`'s; the AC1 block the dungeon went under is the
//! overlay's `dungeon-names.tsv`'s.

use std::path::PathBuf;
use std::sync::Arc;

use dereth_assets::{Decode, Setup};
use dereth_dat::{DbType, RetailDatStore};
use dereth_physics::obj::WeenieRestrictions;
use dereth_physics::{LandSource, MotionSource, PhysHandle, PhysicsWorld, SetupGeometry};
use dereth_primitives::num::to_i32;
use dereth_primitives::Vec3;
use dereth_primitives::{CellId, DataId, Frame, LandblockId, LocalTime, ObjectId, Position, Quat};
use dereth_world_data::env_cells::{cell_statics, CellStatic, CellStaticObjects, EnvCellLoader};
use dereth_world_data::land_source::DatLandSource;

use crate::ac2_world::table::SEA;
use crate::ac2_world::vaults::CORNER;

/// Heart of Darkness's AC2 block, and the cell its spiral ramp and shaft are.
const HOD: &str = "06DE";
const SHAFT: u32 = 0x0103;
/// AC1's human.
const HUMAN: u32 = 0x0200_0001;
/// The shaft's floor, in AC2's heights.
const SHAFT_FLOOR: f32 = 81.8;
const HZ: f64 = 30.0;
/// A walk and a run, meters a second.
const WALK: f32 = 1.5;
const RUN: f32 = 4.0;
/// Eight ways round, north first, clockwise.
const WAYS: [(f32, f32); 8] = [
    (0.0, 1.0),
    (
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ),
    (1.0, 0.0),
    (
        std::f32::consts::FRAC_1_SQRT_2,
        -std::f32::consts::FRAC_1_SQRT_2,
    ),
    (0.0, -1.0),
    (
        -std::f32::consts::FRAC_1_SQRT_2,
        -std::f32::consts::FRAC_1_SQRT_2,
    ),
    (-1.0, 0.0),
    (
        -std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ),
];

/// How far apart two points are across the ground.
fn across(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

/// The world with Heart of Darkness loaded, and the block it went under.
struct Spiral {
    world: PhysicsWorld,
    land: Arc<DatLandSource>,
    block: u16,
    human: Arc<SetupGeometry>,
    clock: f64,
}

/// A walk at a steady velocity (meters a second, in the world), or standing still.
#[derive(Debug)]
struct Push(Vec3);

impl MotionSource for Push {
    fn advance(&mut self, quantum: f64) -> Frame {
        #[allow(clippy::cast_possible_truncation)]
        let q = quantum as f32;
        Frame::new(
            Vec3::new(self.0.x * q, self.0.y * q, self.0.z * q),
            Quat::IDENTITY,
        )
    }
    fn tick_movement(&mut self, _now: LocalTime) {}
    fn hit_ground(&mut self) {}
    fn leave_ground(&mut self) {}
    fn process_hooks(&mut self) {}
    fn has_collision_geometry(&self) -> bool {
        true
    }
}

fn spiral() -> Spiral {
    let overlay =
        PathBuf::from(std::env::var("DERETH_ART_WORLD_OVERLAY").expect("DERETH_ART_WORLD_OVERLAY"));
    let ac1 = dereth_dat::testing::dat_dir();
    let names = std::fs::read_to_string(overlay.join("dungeon-names.tsv"))
        .expect("the overlay's dungeon-names.tsv");
    let block = names
        .lines()
        .skip(1)
        .find_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.get(1) == Some(&HOD)).then(|| u16::from_str_radix(f[0], 16).expect("a block"))
        })
        .expect("Heart of Darkness is in the world");
    let dir = dereth_dat::overlay::OverlayDir::new(&overlay).expect("the overlay");
    let store = Arc::new(
        RetailDatStore::open_dir(&ac1)
            .expect("the install")
            .with_overlay(&dir, None)
            .expect("the overlay opens over the install"),
    );
    // The human as the install has it (the overlay may write over AC1's own setups).
    let base = RetailDatStore::open_dir(&ac1).expect("the install");
    let bytes = base
        .read_typed(DbType::Setup, DataId(HUMAN))
        .expect("the human");
    let human = Arc::new(dereth_world_data::setup::setup_geometry(
        &Setup::decode_payload(DataId(HUMAN), &bytes).expect("decodes"),
    ));
    let region = dereth_world_data::landblock::load_region(&store).expect("the region");
    let land = Arc::new(DatLandSource::new(Arc::clone(&store), &region).expect("the land"));
    let mut world = PhysicsWorld::new(Arc::clone(&land) as Arc<dyn LandSource>);
    land.load_block_cells(LandblockId(block));
    let placements: Vec<CellStatic> = EnvCellLoader::new()
        .load_block(&store, block)
        .iter()
        .flat_map(cell_statics)
        .collect();
    CellStaticObjects::new().init(&store, &mut world, &placements);
    Spiral {
        world,
        land,
        block,
        human,
        clock: 0.0,
    }
}

impl Spiral {
    /// AC2's point `(x, y, z)` of Heart of Darkness's block, in the shaft's cell of the AC1 block.
    fn at(&self, x: f32, y: f32, z: f32) -> Position {
        Position::new(
            CellId(u32::from(self.block) << 16 | SHAFT),
            Frame::new(Vec3::new(x + CORNER, y + CORNER, z - SEA), Quat::IDENTITY),
        )
    }

    /// AC2's height of a point of the AC1 block.
    fn height(z: f32) -> f32 {
        z + SEA
    }

    /// A player's body standing at AC2's point `(x, y, z)`, its feet on the floor there.
    fn stand(&mut self, x: f32, y: f32, z: f32) -> PhysHandle {
        self.try_stand(x, y, z)
            .unwrap_or_else(|| panic!("stands at ({x}, {y}, {z})"))
    }

    /// [`Self::stand`], or `None` (and no body) where a body put there does not stand.
    fn try_stand(&mut self, x: f32, y: f32, z: f32) -> Option<PhysHandle> {
        let h = self
            .world
            .create(ObjectId(0x5000_0001), Arc::clone(&self.human), true);
        self.world.set_player(h);
        self.world.set_weenie_restrictions(
            h,
            Some(WeenieRestrictions {
                is_player: true,
                ..WeenieRestrictions::default()
            }),
        );
        let mut at = self.at(x, y, z);
        at.frame.origin.z += 0.02;
        let placed = self.world.set_position(h, &at);
        if let Some(o) = self.world.get_mut(h) {
            o.state.set_edge_slide(true);
        }
        self.run(h, 0.3, Vec3::ZERO);
        if placed && self.standing(h) {
            Some(h)
        } else {
            self.world.destroy(h);
            None
        }
    }

    /// Runs the world for `seconds`, the body walking at `walk`; each frame's point, in AC2's
    /// heights, and whether it stood.
    fn run(&mut self, h: PhysHandle, seconds: f64, walk: Vec3) -> Vec<(Vec3, bool)> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let frames = (seconds * HZ) as u32;
        let mut track = Vec::new();
        for _ in 0..frames {
            if let Some(o) = self.world.get_mut(h) {
                o.set_motion(Box::new(Push(walk)));
                o.transient_state.set_active_bit(true);
            }
            self.clock += 1.0 / HZ;
            self.world.use_time(LocalTime(self.clock), false);
            let o = self.world.get(h).expect("live");
            let p = o.position.frame.origin;
            track.push((
                Vec3::new(p.x - CORNER, p.y - CORNER, Self::height(p.z)),
                self.standing(h),
            ));
        }
        track
    }

    /// Off the ground at `velocity`, as a jump leaves it; where it comes to rest after `seconds`.
    fn jump(&mut self, h: PhysHandle, velocity: Vec3, seconds: f64) -> Vec3 {
        if let Some(o) = self.world.get_mut(h) {
            o.velocity_vector = velocity;
            o.transient_state.set_contact(false);
            o.set_on_walkable(false);
            o.calc_acceleration();
        }
        self.run(h, seconds, Vec3::ZERO).last().expect("a frame").0
    }

    fn standing(&self, h: PhysHandle) -> bool {
        let o = self.world.get(h).expect("live");
        o.transient_state.in_contact() && o.transient_state.on_walkable()
    }
}

/// Running at the spiral's top toward the shaft and jumping over the ramp's inner edge, the
/// body falls past the edge to the shaft's floor, 15 m down, and stands there.
#[test]
#[ignore = "walks a built world: set DERETH_ART_WORLD_OVERLAY (see the module's doc)"]
fn a_jump_over_the_spirals_inner_edge_falls_to_the_shafts_floor() {
    let mut s = spiral();
    let h = s.stand(-23.0, -13.0, 97.75);
    let south = Vec3::new(0.0, -RUN, 0.0);
    s.run(h, 0.1, south);
    let end = s.jump(h, Vec3::new(0.0, -RUN, 5.0), 5.0);
    assert!(s.standing(h), "stands: {end:?}");
    assert!(
        (end.z - SHAFT_FLOOR).abs() < 0.5,
        "on the shaft's floor: {end:?}"
    );
}

/// Running east from the ramp's west side and jumping across the shaft, the body lands on the
/// ramp where it turns down the shaft's east side, more than 4 m above the shaft's floor, and
/// stands there.
#[test]
#[ignore = "walks a built world: set DERETH_ART_WORLD_OVERLAY (see the module's doc)"]
fn a_jump_across_the_shaft_lands_on_the_ramp_beyond() {
    let mut s = spiral();
    let h = s.stand(-25.5, -21.5, 95.05);
    let east = Vec3::new(RUN, 0.0, 0.0);
    s.run(h, 0.1, east);
    let end = s.jump(h, Vec3::new(RUN, 0.0, 7.0), 5.0);
    assert!(s.standing(h), "stands: {end:?}");
    assert!(end.x > -18.0, "across the shaft: {end:?}");
    assert!(
        end.z > SHAFT_FLOOR + 4.0,
        "on the ramp, not the floor: {end:?}"
    );
}

/// Walking or running straight at the shaft from the ramp, the spiral's top and the ramp's
/// inner edge where the stuck player stood among them, the body stops at the edge or turns
/// down the ramp along it: it stands every frame and never drops, and it is still on the
/// ramp, high over the shaft's floor, when the five seconds are up.
#[test]
#[ignore = "walks a built world: set DERETH_ART_WORLD_OVERLAY (see the module's doc)"]
fn walking_at_the_shaft_from_the_ramp_stops_at_its_inner_edge() {
    let mut s = spiral();
    // Each start (AC2's point) and the way to the shaft from it.
    let starts = [
        ((-26.0, -18.0, 95.8), (1.0, 0.0)),
        ((-26.0, -22.0, 95.05), (1.0, 0.0)),
        ((-26.0, -25.0, 94.6), (1.0, 0.0)),
        ((-25.95, -18.9, 95.65), (1.0, 0.0)),
        ((-23.0, -13.0, 97.75), (0.0, -1.0)),
        ((-24.0, -14.0, 97.25), (0.6, -0.8)),
    ];
    for ((x, y, z), (dx, dy)) in starts {
        for speed in [WALK, RUN] {
            let h = s.stand(x, y, z);
            let track = s.run(h, 5.0, Vec3::new(dx * speed, dy * speed, 0.0));
            let mut last = track[0].0;
            for (k, &(p, stood)) in track.iter().enumerate() {
                assert!(
                    stood,
                    "from ({x}, {y}) at {speed} m/s, frame {k}: off the ground at {p:?}"
                );
                assert!(
                    last.z - p.z < 0.5,
                    "from ({x}, {y}) at {speed} m/s, frame {k}: dropped to {p:?}"
                );
                last = p;
            }
            assert!(
                last.z > SHAFT_FLOOR + 4.0,
                "from ({x}, {y}) at {speed} m/s: ended at {last:?}"
            );
            s.world.destroy(h);
        }
    }
}

/// Whether the body rests on its cell's own floor: its contact plane is the plane of one of the
/// cell's polygons, not the flat floor the game makes up under a body that cannot move.
fn on_a_real_floor(s: &Spiral, h: PhysHandle) -> bool {
    let o = s.world.get(h).expect("live");
    let Some(cell) = s.land.env_cell(o.position.cell) else {
        return false;
    };
    let plane = o.contact_plane;
    let m = dereth_physics::math::l2g(cell.frame.rotation);
    cell.physics_polygons.iter().any(|p| {
        let n = dereth_physics::math::localtoglobalvec(m, p.plane.normal);
        let on = dereth_physics::math::localtoglobal(&cell.frame, p.vertices[0]);
        n.dot(plane.normal) > 0.999 && (plane.normal.dot(on) + plane.d).abs() < 0.05
    })
}

/// The jump search: AC1's human standing anywhere on the ramp, the spiral's top and the shaft's
/// floor (every other place of a half-meter grid over the shaft, at each level a body comes to
/// rest on), running a tenth of a second and jumping 4 m/s across at 3, 5 or 7 m/s up in each of
/// eight ways. Each jump's end is sorted: walked away from; left only by a jump (a rock too
/// small to walk off, ringed by drops and steep stone); held in the air, on the flat floor the
/// game makes up under a body that cannot move; or left by nothing. Prints the counts; none may
/// be held in the air or left by nothing.
#[test]
#[ignore = "walks a built world: set DERETH_ART_WORLD_OVERLAY (see the module's doc)"]
fn no_jump_on_the_spiral_ends_held_in_the_air_or_where_nothing_moves_it() {
    let mut s = spiral();
    // The places a body comes to rest on, each level of each point of the grid.
    let mut starts: Vec<Vec3> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..=34 {
        for j in 0..=36 {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (-29.0 + 0.5 * i as f32, -28.0 + 0.5 * j as f32);
            for top in [84.0, 87.0, 90.0, 93.0, 96.0, 99.0, 101.5] {
                let h = s
                    .world
                    .create(ObjectId(0x5000_0001), Arc::clone(&s.human), true);
                let at = s.at(x, y, top);
                let placed = s.world.set_position(h, &at);
                let end = if placed {
                    s.run(h, 1.5, Vec3::ZERO).last().map(|t| t.0)
                } else {
                    None
                };
                let stands = placed && s.standing(h) && on_a_real_floor(&s, h);
                let cell = s.world.get(h).expect("live").position.cell.0 & 0xFFFF;
                s.world.destroy(h);
                if let Some(e) = end.filter(|_| stands && cell == SHAFT) {
                    let key = (to_i32(e.x * 4.0), to_i32(e.y * 4.0), to_i32(e.z * 2.0));
                    if seen.insert(key) {
                        starts.push(e);
                    }
                }
            }
        }
    }
    let starts: Vec<Vec3> = starts.into_iter().step_by(2).collect();
    let mut counts = [0usize; 4];
    for p in &starts {
        for (ux, uy) in WAYS {
            for up in [3.0, 5.0, 7.0] {
                let Some(h) = s.try_stand(p.x, p.y, p.z) else {
                    continue;
                };
                s.run(h, 0.1, Vec3::new(ux * RUN, uy * RUN, 0.0));
                let end = s.jump(h, Vec3::new(ux * RUN, uy * RUN, up), 5.0);
                let held = !on_a_real_floor(&s, h);
                let mut walks = false;
                for (wx, wy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let track = s.run(h, 0.5, Vec3::new(wx * 3.0, wy * 3.0, 0.0));
                    let last = track.last().expect("a frame").0;
                    if across(last, end) > 0.1 {
                        walks = true;
                        break;
                    }
                }
                let mut jumps = walks;
                for (bx, by) in WAYS {
                    if jumps {
                        break;
                    }
                    let last = s.jump(h, Vec3::new(bx * 3.0, by * 3.0, 5.0), 2.0);
                    jumps = across(last, end) > 0.5 || (last.z - end.z).abs() > 0.5;
                }
                let class = if held {
                    2
                } else if walks {
                    0
                } else if jumps {
                    1
                } else {
                    3
                };
                counts[class] += 1;
                s.world.destroy(h);
            }
        }
    }
    println!(
        "{} starts, {} jumps: walked away from {}, left only by a jump {}, held in the air {}, left by nothing {}",
        starts.len(),
        counts.iter().sum::<usize>(),
        counts[0],
        counts[1],
        counts[2],
        counts[3]
    );
    assert_eq!(
        (counts[2], counts[3]),
        (0, 0),
        "none held in the air or left by nothing"
    );
}
