//! Over the retail files, what the pointer finds is what a ray meets among the faces the game
//! draws there.

use dereth_primitives::frame::localtoglobal;
use dereth_primitives::Vec3;
use dereth_terrain::land::mesh::ground_height;
use glam::{DVec2, DVec3};
use lyceum_stage::{landblock, world, Camera, Cut, Look, Place, Ray, Side, What};

use crate::bench::{Bench, SIZE};
use crate::game::{self, Face, Game, Placed, Room};

/// Something that stands there: its faces in the world, each with whether it hides what is
/// behind it.
struct Standing {
    what: What,
    faces: Vec<([DVec3; 3], bool)>,
    middle: DVec3,
    reach: f64,
}

/// Where a ray meets a face from the side it shows: how far along, which way the face looks, and
/// whether it hides what is behind it.
struct Met {
    far: f64,
    normal: DVec3,
    hides: bool,
}

impl Standing {
    fn of(placed: &Placed, faces: impl IntoIterator<Item = (Face, bool)>) -> Option<Self> {
        let Placed { what, stand } = *placed;
        let place = |p: Vec3| {
            let p = Vec3::new(p.x * stand.size, p.y * stand.size, p.z * stand.size);
            world(stand.cell, localtoglobal(&stand.frame, p))
        };
        let faces: Vec<_> = faces
            .into_iter()
            .map(|(f, hides)| (f.corners.map(place), hides))
            .collect();
        let corners = || faces.iter().flat_map(|f| f.0);
        let n = f64::from(u32::try_from(corners().count()).ok()?);
        let middle = corners().sum::<DVec3>() / n;
        let reach = corners().map(|p| p.distance(middle)).fold(0.0, f64::max);
        (n > 0.0).then_some(Self {
            what,
            faces,
            middle,
            reach,
        })
    }

    /// The faces `ray` meets at least `within` meters inside their sides, as it looks from
    /// where it comes; less than zero is beside them.
    fn met<'a>(&'a self, ray: &'a Ray, within: f64) -> impl Iterator<Item = Met> + 'a {
        let along = (self.middle - ray.from).dot(ray.toward);
        let near = ray.at(along).distance(self.middle) <= self.reach * 1.01 + 0.1;
        let faces = if near { self.faces.as_slice() } else { &[] };
        faces.iter().filter_map(move |&([a, b, c], hides)| {
            let normal = (b - a).cross(c - a);
            let facing = ray.toward.dot(normal);
            let far = (a - ray.from).dot(normal) / facing;
            let at = ray.at(far);
            let left = |p: DVec3, q: DVec3| {
                let side = (q - p).cross(ray.toward);
                (at - p).dot(side) >= within * side.length()
            };
            let inside = left(a, b) && left(b, c) && left(c, a);
            (facing < 0.0 && far > 0.0 && inside).then(|| Met {
                far,
                normal: normal.normalize(),
                hides,
            })
        })
    }
}

/// Where in a point of the picture the card looks: at its four samples.
const SAMPLES: [DVec2; 4] = [
    DVec2::new(0.375, 0.125),
    DVec2::new(0.875, 0.375),
    DVec2::new(0.125, 0.625),
    DVec2::new(0.625, 0.875),
];

/// Hold what the pointer finds all over the picture against what stands `there`; `left` says how
/// far a place is within what the cut leaves. Says how often it found some of that.
fn holds(bench: &Bench, there: &[Standing], left: impl Fn(DVec3) -> f64) -> usize {
    let lens = bench.lens().expect("a picture");
    // The card rounds corners to a small part of a point.
    let hair = |at: DVec3| 0.02 / lens.points_a_meter(at);
    // What stands before the place `before` meters along the ray and hides it. A thing only a
    // few points wide isn't drawn.
    let solid = |ray: &Ray, before: f64, but: Option<What>| {
        there
            .iter()
            .filter(|s| Some(s.what) != but)
            .filter(|s| 2.0 * s.reach * lens.points_a_meter(s.middle) > 6.0)
            .find(|s| {
                s.met(ray, hair(s.middle))
                    .any(|m| m.far < before && m.hides && left(ray.at(m.far)) > 0.01)
            })
            .map(|s| s.what)
    };
    let mut found = 0;
    for i in 0..1_500_u32 {
        let at = [(i * 137) % SIZE[0], (i * 211) % SIZE[1]];
        let corner = DVec2::new(at[0].into(), at[1].into());
        let rays = SAMPLES.map(|s| lens.ray(corner + s));
        let Some(hit) = bench.pick(at) else {
            for ray in &rays {
                assert_eq!(
                    solid(ray, f64::INFINITY, None),
                    None,
                    "{at:?} shows nothing"
                );
            }
            continue;
        };
        // One of the four saw it, and says exactly where.
        let place = world(hit.cell, hit.at);
        let normal = DVec3::new(
            hit.normal.x.into(),
            hit.normal.y.into(),
            hit.normal.z.into(),
        );
        let far = |ray: &Ray| (place - ray.from).dot(ray.toward);
        let off = |ray: &Ray| ray.at(far(ray)).distance(place);
        let ray = rays
            .iter()
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .expect("four");
        assert!(off(ray) < 1e-3, "{at:?}: {place} is {} beside", off(ray));
        // The cut goes through a point as a whole, however steep what it shows is.
        let facing = normal.dot(ray.toward).abs();
        let steep = (1.0 - facing * facing).max(0.0).sqrt() / facing;
        let point = 0.6 * steep / lens.points_a_meter(place);
        assert!(left(place) > -0.01 - point, "{at:?}: {place} is cut off");
        let far = far(ray);
        if let Some(it) = there.iter().find(|s| s.what == hit.what) {
            let met = it
                .met(ray, -hair(place))
                .any(|m| (m.far - far).abs() < 0.01 && m.normal.dot(normal) > 0.999);
            assert!(met, "{at:?}: {:?} is not at {place}", hit.what);
            found += 1;
        }
        // Two faces in one place show either.
        let before = solid(ray, far - 0.05, Some(hit.what));
        assert_eq!(before, None, "{at:?} shows {:?} at {place}", hit.what);
    }
    found
}

/// Everything outdoors on the landblocks around `block`.
fn outdoors(game: &Game, block: u16, around: i32) -> Vec<Standing> {
    let (x, y) = (i32::from(block >> 8), i32::from(block & 0xFF));
    let mut out = Vec::new();
    for (bx, by) in
        (x - around..=x + around).flat_map(|bx| (y - around..=y + around).map(move |by| (bx, by)))
    {
        let block = u16::try_from(bx << 8 | by).expect("on the map");
        out.extend(game.outdoors(block).iter().filter_map(|p| stood(game, p)));
        for room in game.rooms(block).iter().filter(|r| r.housed) {
            out.extend(within(game, room));
        }
    }
    out
}

fn stood(game: &Game, placed: &Placed) -> Option<Standing> {
    let faces = game.model(placed.stand.model?);
    Standing::of(placed, faces.iter().map(|f| (*f, game.hides(f.surface))))
}

/// A room and what is fixed in it.
fn within<'a>(game: &'a Game, room: &'a Room) -> impl Iterator<Item = Standing> + 'a {
    let walls = room.walls.iter().map(|f| (*f, game.hides(f.surface)));
    // The view leaves the ways through open where nothing is pictured on them.
    let faces = walls.chain(room.ways.iter().map(|f| (*f, false)));
    let fixed = room.fixed.iter().filter_map(|p| stood(game, p));
    Standing::of(&room.placed, faces).into_iter().chain(fixed)
}

#[test]
fn the_pointer_finds_what_a_ray_meets_in_a_town() {
    const HOLTBURG: u16 = 0xA9B4;
    let game = Game::new(game::last());
    let mut bench = Bench::of(game::last().clone());
    let there = outdoors(&game, HOLTBURG, 2);
    let inn = world(u32::from(HOLTBURG) << 16, Vec3::new(108.0, 37.0, 94.0));
    let free = |x, y, z, heading, pitch| Camera::Free {
        eye: inn + DVec3::new(x, y, z),
        heading,
        pitch,
        fov: 60.0,
    };
    let flat = |side, height| Camera::Flat {
        side,
        turns: 1,
        center: inn,
        height,
    };
    let whole = Cut::default();
    // With the roofs off, into the houses; and from the west, past the hills before them.
    let mut roofless = whole;
    roofless.above_ground = Some(3.0);
    let mut slice = whole;
    slice.low.x = inn.x - 30.0;
    let looks = [
        (free(-35.0, -40.0, 25.0, 41.0, -24.0), whole),
        (free(-10.0, -30.0, 1.7, 20.0, 5.0), whole),
        (free(60.0, 80.0, 45.0, 217.0, -25.0), whole),
        (flat(Side::Top, 65.0), whole),
        (flat(Side::Top, 65.0), roofless),
        (flat(Side::Front, 40.0), slice),
    ];
    for (camera, cut) in looks {
        let look = Look {
            camera,
            cut,
            ..Look::default()
        };
        bench.settle(&look);
        let left = |at: DVec3| {
            let ground = || bench.ground(at.truncate()).map_or(0.0, |g| f64::from(g.0));
            let under = cut.above_ground.map(|up| ground() + f64::from(up) - at.z);
            under.unwrap_or(f64::INFINITY).min(at.x - cut.low.x)
        };
        let found = holds(&bench, &there, left);
        assert!(found > 100, "{found} at {camera:?}");
    }
}

#[test]
fn the_pointer_finds_what_a_ray_meets_in_a_dungeon() {
    let game = Game::new(game::last());
    let mut bench = Bench::of(game::last().clone());
    for block in [0x01D9, 0x8803, 0x5360] {
        let rooms = game.rooms(block);
        let mut there: Vec<_> = rooms.iter().flat_map(|r| within(&game, r)).collect();
        // What reaches across the landblock is a painted sky, which is left out.
        there.retain(|s| matches!(s.what, What::Room { .. }) || s.reach < 192.0);
        let mut look = Look {
            place: Place::Dungeon(block),
            ..Look::default()
        };
        bench.settle(&look);
        let (low, high) = bench.dungeon(block).expect("its rooms");
        let center = (low + high) * 0.5;
        look.camera = Camera::Flat {
            side: Side::Top,
            turns: 0,
            center,
            height: (high.y - low.y).max((high.x - low.x) * 0.625),
        };
        bench.settle(&look);
        let found = holds(&bench, &there, |_| f64::INFINITY);
        assert!(found > 200, "{found} of {block:04X} from above");
        // From within its first room.
        let first = &rooms[0].placed.stand;
        let eye = world(first.cell, first.frame.origin) + DVec3::Z * 1.7;
        look.camera = Camera::Free {
            eye,
            heading: 30.0,
            pitch: -5.0,
            fov: 75.0,
        };
        bench.settle(&look);
        let found = holds(&bench, &there, |_| f64::INFINITY);
        assert!(found > 1_000, "{found} of {block:04X} from within");
    }
}

#[test]
fn the_ground_under_the_pointer_is_as_high_as_the_game_has_it() {
    let game = Game::new(game::last());
    let mut bench = Bench::of(game::last().clone());
    let mut look = Look::default();
    look.own.buildings = false;
    look.own.objects = false;
    look.own.growth = false;
    let mut met = 0;
    // Hills, from a height.
    for (x, y, heading) in [(33_000.0, 34_500.0, 20.0), (12_000.0, 14_000.0, 140.0)] {
        let eye = DVec3::new(x, y, 600.0);
        look.camera = Camera::Free {
            eye,
            heading,
            pitch: -20.0,
            fov: 60.0,
        };
        bench.settle(&look);
        for i in 0..300_u32 {
            let at = [(i * 137) % SIZE[0], (i * 211) % SIZE[1]];
            let Some(hit) = bench.pick(at) else { continue };
            let (block, p) = landblock(world(hit.cell, hit.at));
            assert_eq!(hit.what, What::Ground { block });
            let land = game.land(block).expect("land");
            let height = ground_height(&land, &game.region, block, p.x, p.y);
            assert!((height - p.z).abs() < 0.01, "{block:04X} {p:?}: {height}");
            met += 1;
        }
    }
    assert!(met > 300, "{met}");
}
