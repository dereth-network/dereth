//! A scripted travel for the plugin driver: journeys planned over a case's own portals and
//! carried out on the scripted body.
//!
//! The scripted world has no game data: a walking leg runs the body at
//! [`crate::plugins::RUN_SPEED`] along the walking route round the case's walls (below), corner by
//! corner, and straight to its end where there is none. A portal leg walks to the portal and,
//! a second later, lands the body at the portal's destination, or (a portal the case marks as
//! refusing) leaves it standing, which the travel learns as a refusal before planning again. A
//! recall the case lists lands the body at its destination two seconds after it is used. The
//! journey search is the client's own ([`dereth_navigation::plan_journey`]); what the travel
//! tells is what the client's travel tells.
//!
//! A walking route (`nav.path`) is planned round the case's walls: the shortest way from the
//! character to the target over the corners just off each wall's ends, each leg clear of every
//! wall; a closed door on a leg is a door the route opens. A target no way reaches has none.
//!
//! A ledge of the case is a wall to a walking route. A walking leg that only a drop off a ledge
//! carries on (a way round the walls alone crosses it) fails as the client's own does, naming the
//! drop: where to stand at the ledge's edge and where the body lands.

use std::collections::{BTreeSet, VecDeque};

use dereth_client_runtime::travel::{
    DoorWhy, Learned, ShutDoor, TravelAllow, TravelEvent, TravelLeg, TravelPlan, TravelRequest,
    TravelRoute, TravelStatus, TravelTarget, TripStats, TripView,
};
use dereth_navigation::{
    land_realm, plan_journey, EdgeSource, Journey, JourneyConfig, Leg, PortalEdge, PortalSighting,
    PortalStore, Realm, Recall, Teleport,
};
use dereth_primitives::Position;

use crate::plugins::{ScriptedPlaces, RUN_SPEED, WORLD_NAME};

/// A portal of a scripted case.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptedPortal {
    pub name: String,
    pub class: u32,
    /// Where it stands, and where it sends.
    pub at: Position,
    pub to: Position,
    /// How the store knows it.
    pub source: EdgeSource,
    /// The server refuses the character at it.
    pub refuses: bool,
}

/// A recall of a scripted case: by command, landing there.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptedRecall {
    pub recall: Recall,
    pub to: Position,
}

/// How far off a wall's ends a walking route turns, and how near a wall a leg may pass, metres.
const ROUND: f64 = 1.0;
const LEG_CLEAR: f64 = 0.3;

/// A straight stretch on the ground between two points, metres from the world's corner.
type Segment = ((f64, f64), (f64, f64));

/// A place's ground point in metres from the world's corner.
fn flat(p: &Position) -> (f64, f64) {
    let (x, y, _) = dereth_plugin_host::places::global(p);
    (x, y)
}

/// The outdoor place at the ground point `(x, y)` (metres from the world's corner), at height `z`.
fn unflat((x, y): (f64, f64), z: f64) -> Option<Position> {
    use dereth_plugin_host::places::{from_coords, ORIGIN, UNIT};
    from_coords(y / UNIT - ORIGIN, x / UNIT - ORIGIN, z)
}

/// A way of the scripted rooms as it is found: the room it leads from, the one it leads to (none
/// out to the land), its middle on the ground and its width.
type FoundWay = (usize, Option<usize>, (f64, f64), f64);

/// The most a floor rises from one room to the next that a body steps up: more is a drop.
const ROOM_STEP: f64 = 1.0;

/// How near a wall lies to a room's edge to stand along it, and a door to a way's middle to stand
/// in it, metres.
const ON_EDGE: f64 = 0.05;
const DOOR_IN_WAY: f64 = 1.0;

/// The rooms of the scripted world joined to the one `at` is in, and the ways between them: each
/// room a rectangle, each way an opening in an edge two rooms share, or in one no other room
/// shares (out to the land), less the walls lying along it, its widest gap. A closed door within
/// a metre of a way's middle stands in it; floors more than a step apart make it a drop, one way,
/// from the higher. The land's (none) for a place in no room; a building where a way leads out, a
/// dungeon where none does.
fn scripted_rooms(at: &Position, places: &ScriptedPlaces) -> dereth_navigation::rooms::Rooms {
    use dereth_navigation::rooms::{Room, Rooms, RoomsKind, Way};
    // Each room's rectangle: x from, x to, y from, y to.
    let rects: Vec<(f64, f64, f64, f64)> = places
        .rooms
        .iter()
        .map(|r| {
            let (a, b) = (flat(&r.from), flat(&r.to));
            (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1))
        })
        .collect();
    let (px, py) = flat(at);
    let Some(home) = rects
        .iter()
        .position(|r| (r.0..=r.1).contains(&px) && (r.2..=r.3).contains(&py))
    else {
        return Rooms::outdoors();
    };
    // Each edge: whether it runs along x (`true`: y fixed), the fixed coordinate, and its span.
    let edges = |r: &(f64, f64, f64, f64)| {
        [
            (true, r.2, (r.0, r.1)),
            (true, r.3, (r.0, r.1)),
            (false, r.0, (r.2, r.3)),
            (false, r.1, (r.2, r.3)),
        ]
    };
    // What of `span` along a line is left once `covered` is taken out: each gap.
    let gaps = |span: (f64, f64), mut covered: Vec<(f64, f64)>| -> Vec<(f64, f64)> {
        covered.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Vec::new();
        let mut from = span.0;
        for (a, b) in covered {
            if a > from {
                out.push((from, a.min(span.1)));
            }
            from = from.max(b);
        }
        if from < span.1 {
            out.push((from, span.1));
        }
        out.retain(|(a, b)| b - a > ON_EDGE);
        out
    };
    // The walls lying along a line, as spans of it.
    let walls_along = |along_x: bool, fixed: f64| -> Vec<(f64, f64)> {
        places
            .walls
            .iter()
            .filter_map(|(c, d)| {
                let (c, d) = (flat(c), flat(d));
                let (cf, df, cv, dv) = if along_x {
                    (c.1, d.1, c.0, d.0)
                } else {
                    (c.0, d.0, c.1, d.1)
                };
                ((cf - fixed).abs() < ON_EDGE && (df - fixed).abs() < ON_EDGE)
                    .then(|| (cv.min(dv), cv.max(dv)))
            })
            .collect()
    };
    let point = |along_x: bool, fixed: f64, v: f64| if along_x { (v, fixed) } else { (fixed, v) };
    // Every way, between two rooms (indices) or out of one.
    let mut found: Vec<FoundWay> = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        for (along_x, fixed, span) in edges(r) {
            let mut shared = Vec::new();
            for (j, s) in rects.iter().enumerate() {
                if j == i {
                    continue;
                }
                for (other_x, other_fixed, other_span) in edges(s) {
                    if other_x != along_x || (other_fixed - fixed).abs() > ON_EDGE {
                        continue;
                    }
                    let (a, b) = (span.0.max(other_span.0), span.1.min(other_span.1));
                    if b - a <= ON_EDGE {
                        continue;
                    }
                    shared.push((a, b));
                    if j > i {
                        let open = gaps((a, b), walls_along(along_x, fixed));
                        if let Some((ga, gb)) = open
                            .into_iter()
                            .max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
                        {
                            found.push((
                                i,
                                Some(j),
                                point(along_x, fixed, (ga + gb) / 2.0),
                                gb - ga,
                            ));
                        }
                    }
                }
            }
            let mut covered = walls_along(along_x, fixed);
            covered.extend(shared);
            for (ga, gb) in gaps(span, covered) {
                found.push((i, None, point(along_x, fixed, (ga + gb) / 2.0), gb - ga));
            }
        }
    }
    // The rooms joined to the one `at` is in.
    let mut joined = vec![home];
    let mut k = 0;
    while k < joined.len() {
        let i = joined[k];
        k += 1;
        for (a, b, ..) in &found {
            for (x, y) in [(Some(*a), *b), (*b, Some(*a))] {
                if x == Some(i) {
                    if let Some(y) = y.filter(|y| !joined.contains(y)) {
                        joined.push(y);
                    }
                }
            }
        }
    }
    joined.sort_unstable();
    let id_of = |i: usize| -> u32 {
        u32::try_from(joined.iter().position(|j| *j == i).unwrap_or(0) + 1).unwrap_or(0)
    };
    let rooms = joined
        .iter()
        .map(|&i| {
            let (r, room) = (rects[i], &places.rooms[i]);
            Room {
                id: id_of(i),
                cells: room.cell.map(dereth_primitives::CellId).into_iter().collect(),
                middle: unflat(((r.0 + r.1) / 2.0, (r.2 + r.3) / 2.0), room.floor),
                #[allow(clippy::cast_possible_truncation)] // LINT-OK: square metres
                size: ((r.1 - r.0) * (r.3 - r.2)) as f32,
            }
        })
        .collect();
    let mut ways = Vec::new();
    for (a, b, mid, width) in found {
        if !joined.contains(&a) {
            continue;
        }
        let floor = |i: usize| places.rooms[i].floor;
        let Some(at) = unflat(mid, floor(a)) else {
            continue;
        };
        let door = places
            .doors_between(&at, &at)
            .find(|(_, d)| {
                let d = flat(d);
                dereth_primitives::num::math::hypot(d.0 - mid.0, d.1 - mid.1) <= DOOR_IN_WAY
            })
            .map(|(id, _)| dereth_primitives::ObjectId(*id));
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres
        let mut way = Way {
            a: id_of(a),
            b: b.map(id_of),
            at,
            width: width as f32,
            door,
            drop: None,
            one_way: false,
            blocked: false,
        };
        if let Some(b) = b {
            let fall = floor(a) - floor(b);
            if fall.abs() > ROOM_STEP {
                if fall < 0.0 {
                    (way.a, way.b) = (id_of(b), Some(id_of(a)));
                }
                #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres
                {
                    way.drop = Some(fall.abs() as f32);
                }
                way.one_way = true;
            }
        }
        ways.push(way);
    }
    let kind = if ways.iter().any(|w| w.b.is_none()) {
        RoomsKind::Building
    } else {
        RoomsKind::Dungeon
    };
    Rooms { kind, rooms, ways }
}

/// The walking route from `from` to `goal` round the walls and ledges of `places`: the shortest
/// over the corners off each one's ends, each leg clear of every one.
fn walking_route(from: &Position, goal: &Position, places: &ScriptedPlaces) -> Option<TravelRoute> {
    let walls: Vec<Segment> = places
        .walls
        .iter()
        .map(|(a, b)| (flat(a), flat(b)))
        .chain(places.ledges.iter().map(|(a, b, _)| (flat(a), flat(b))))
        .collect();
    route_round(from, goal, &walls, places)
}

/// What `nav.where` answers of a place in the scripted world: the outdoors everywhere, and as its
/// area the first point of a lattice round the start (every four metres, forty either way) a walk
/// from it reaches, so places a walk joins share one and a place walled in another. A place off
/// the loaded ground has none.
fn scripted_where(
    at: &Position,
    places: &ScriptedPlaces,
) -> dereth_client_runtime::travel::TravelWhere {
    use dereth_client_runtime::travel::{GroundKind, TravelWhere};
    let area = places.is_loaded(at).then(|| {
        let start = dereth_plugin_host::places::from_coords(
            crate::plugins::START_NS,
            crate::plugins::START_EW,
            0.0,
        )?;
        let (sx, sy) = flat(&start);
        let mut index = 0_u32;
        for i in -10..=10 {
            for j in -10..=10 {
                index += 1;
                let Some(p) = unflat((sx + f64::from(i) * 4.0, sy + f64::from(j) * 4.0), 0.0)
                else {
                    continue;
                };
                if places.is_loaded(&p) && walking_route(at, &p, places).is_some() {
                    return Some(format!("scripted:{index}"));
                }
            }
        }
        None
    });
    TravelWhere {
        at: *at,
        kind: Some(GroundKind::Outdoors),
        area: area.flatten(),
    }
}

/// The route `nav.path` asks for, from `from` to `goal`: round the walls; to the place nearest
/// `goal` a walk reaches within `near` metres when given and none reaches `goal` itself; and, for
/// a goal off the loaded ground, provisional, to the last loaded place on the straight way there,
/// not complete.
fn asked_route(
    from: &Position,
    goal: &Position,
    near: Option<f32>,
    places: &ScriptedPlaces,
) -> Result<TravelRoute, String> {
    use dereth_primitives::num::math::hypot;
    if !places.is_loaded(from) {
        return Err(String::from("no_position"));
    }
    let (end, complete) = if places.is_loaded(goal) {
        (*goal, true)
    } else {
        let (a, b) = (flat(from), flat(goal));
        let len = hypot(b.0 - a.0, b.1 - a.1);
        let z = f64::from(goal.frame.origin.z);
        let mut last = *from;
        let mut step = 1.0;
        while step < len {
            let t = step / len;
            match unflat((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), z) {
                Some(p) if places.is_loaded(&p) => last = p,
                _ => break,
            }
            step += 1.0;
        }
        (last, false)
    };
    let mut route = walking_route(from, &end, places).or_else(|| {
        let near = f64::from(near?);
        let g = flat(&end);
        let z = f64::from(end.frame.origin.z);
        let mut r = 1.0;
        while r <= near {
            let best = (0..16_u8)
                .filter_map(|k| {
                    let a = f64::from(k) * std::f64::consts::TAU / 16.0;
                    let (sin, cos) = dereth_primitives::num::math::sin_cos(a);
                    let p = unflat((g.0 + r * sin, g.1 + r * cos), z)?;
                    places.is_loaded(&p).then_some(())?;
                    walking_route(from, &p, places)
                })
                .min_by(|x, y| x.length.total_cmp(&y.length));
            if best.is_some() {
                return best;
            }
            r += 1.0;
        }
        None
    });
    if let Some(r) = route.as_mut() {
        r.complete = complete;
    }
    route.ok_or_else(|| String::from("no_route"))
}

/// Where a walking leg from `from` to `goal` goes on only by a drop: the way round the walls
/// alone crosses a ledge. Answers the failure naming the first such drop, as the client's travel
/// names it.
fn drop_on_the_way(from: &Position, goal: &Position, places: &ScriptedPlaces) -> Option<String> {
    let walls: Vec<Segment> = places
        .walls
        .iter()
        .map(|(a, b)| (flat(a), flat(b)))
        .collect();
    let route = route_round(from, goal, &walls, places)?;
    let place = |p: &Position| {
        let o = p.frame.origin;
        format!("{:08X} ({:.1}, {:.1}, {:.1})", p.cell.0, o.x, o.y, o.z)
    };
    route.points.windows(2).find_map(|w| {
        let (a, b) = (flat(&w[0]), flat(&w[1]));
        places.ledges.iter().find_map(|(c, d, height)| {
            let t = crossing(a, b, flat(c), flat(d))?;
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dereth_primitives::num::math::hypot(dx, dy).max(f64::EPSILON);
            let at = |metres: f64| {
                (
                    a.0 + dx * t + dx / len * metres,
                    a.1 + dy * t + dy / len * metres,
                )
            };
            let stand = unflat(at(-0.5), *height)?;
            let land = unflat(at(1.0), 0.0)?;
            Some(format!(
                "only_by_drop: a drop of {height:.1} m, off the ledge at {} to {}",
                place(&stand),
                place(&land)
            ))
        })
    })
}

/// How far along `a`–`b` it crosses `c`–`d`, as a fraction of it, or None.
fn crossing(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> Option<f64> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() <= f64::EPSILON {
        return None;
    }
    let (qx, qy) = (c.0 - a.0, c.1 - a.1);
    let t = (qx * s.1 - qy * s.0) / den;
    let u = (qx * r.1 - qy * r.0) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// The shortest walking route from `from` to `goal` round `walls`: over the corners off each
/// one's ends, each leg clear of every one.
fn route_round(
    from: &Position,
    goal: &Position,
    walls: &[Segment],
    places: &ScriptedPlaces,
) -> Option<TravelRoute> {
    use crate::plugins::{point_segment_distance, segment_distance, DOOR_RADIUS};
    use dereth_primitives::num::math::hypot;
    let clear = |a: (f64, f64), b: (f64, f64)| {
        walls
            .iter()
            .all(|(c, d)| segment_distance(a, b, *c, *d) >= LEG_CLEAR)
    };
    let mut nodes = vec![flat(from), flat(goal)];
    for (a, b) in walls {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = hypot(dx, dy).max(f64::EPSILON);
        let (ux, uy) = (dx / len, dy / len);
        for (end, out) in [(*a, -1.0), (*b, 1.0)] {
            for side in [-1.0, 1.0] {
                let p = (
                    end.0 + (ux * out - uy * side) * ROUND,
                    end.1 + (uy * out + ux * side) * ROUND,
                );
                if walls
                    .iter()
                    .all(|(c, d)| point_segment_distance(p, *c, *d) >= LEG_CLEAR)
                {
                    nodes.push(p);
                }
            }
        }
    }
    // The shortest way from node 0 to node 1, over the legs clear of the walls.
    let n = nodes.len();
    let mut best = vec![f64::INFINITY; n];
    let mut came = vec![usize::MAX; n];
    let mut done = vec![false; n];
    best[0] = 0.0;
    while let Some(i) = (0..n)
        .filter(|i| !done[*i] && best[*i].is_finite())
        .min_by(|a, b| best[*a].total_cmp(&best[*b]))
    {
        done[i] = true;
        if i == 1 {
            break;
        }
        for j in 0..n {
            if done[j] || !clear(nodes[i], nodes[j]) {
                continue;
            }
            let d = best[i] + hypot(nodes[j].0 - nodes[i].0, nodes[j].1 - nodes[i].1);
            if d < best[j] {
                best[j] = d;
                came[j] = i;
            }
        }
    }
    if !best[1].is_finite() {
        return None;
    }
    let mut chain = vec![1];
    while let Some(&last) = chain.last() {
        if last == 0 {
            break;
        }
        chain.push(came[last]);
    }
    chain.reverse();
    let z = f64::from(goal.frame.origin.z);
    let mut points = vec![*from];
    for &i in &chain[1..] {
        points.push(if i == 1 { *goal } else { unflat(nodes[i], z)? });
    }
    // A closed door on a leg is opened from the corner the leg starts at.
    let mut doors = Vec::new();
    for (i, leg) in points.windows(2).enumerate() {
        let (a, b) = (flat(&leg[0]), flat(&leg[1]));
        for (id, d) in places.doors_between(&leg[0], &leg[1]) {
            if point_segment_distance(flat(d), a, b) < DOOR_RADIUS + LEG_CLEAR {
                doors.push((dereth_primitives::ObjectId(*id), i));
            }
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(TravelRoute {
        length: best[1] as f32,
        points,
        doors,
        complete: true,
    })
}

/// Seconds a portal takes to land or be refused, and a recall to land.
const PORTAL_SECS: f64 = 1.0;
const RECALL_SECS: f64 = 2.0;
/// A walk ends this close to its end, and a portal is used from this close.
const REACH: f64 = 0.5;

#[derive(Debug, Clone)]
enum Phase {
    /// Running to `to`.
    Walk { to: Position },
    /// A teleport lands (`Some`) or is refused (`None`) at `at`.
    Teleport {
        at: f64,
        to: Option<Position>,
        from: Option<PortalSighting>,
        recall: Option<Recall>,
    },
}

#[derive(Debug)]
struct Trip {
    id: u64,
    goal: Position,
    allow: TravelAllow,
    journey: Journey,
    leg: usize,
    phase: Option<Phase>,
    stats: TripStats,
    started: f64,
}

/// The scripted travel.
#[derive(Debug)]
pub struct ScriptedTravel {
    pub store: PortalStore,
    refusing: BTreeSet<u32>,
    recalls: Vec<ScriptedRecall>,
    requests: VecDeque<TravelRequest>,
    /// What the last journey asked for was allowed.
    last_allow: Option<TravelAllow>,
    /// Where the last journey asked for went, as the travel was given it.
    last_target: Option<TravelTarget>,
    trip: Option<Trip>,
    /// What it told this frame, and the journey in progress, for the next frame's hook.
    pub status: TravelStatus,
    /// What it did, as lines.
    pub moves: Vec<String>,
    /// The door that stopped the journey ending now: what its failure carries.
    shut_door: Option<ShutDoor>,
    /// The creature that stopped it.
    blocker: Option<(dereth_primitives::ObjectId, String)>,
}

impl Default for ScriptedTravel {
    fn default() -> Self {
        Self {
            store: PortalStore::new(WORLD_NAME),
            refusing: BTreeSet::new(),
            recalls: Vec::new(),
            requests: VecDeque::new(),
            last_allow: None,
            last_target: None,
            trip: None,
            status: TravelStatus::default(),
            moves: Vec::new(),
            shut_door: None,
            blocker: None,
        }
    }
}

/// Outdoors on land cells; each landblock's interior cells a dungeon of their own.
fn realm(p: &Position) -> Option<Realm> {
    land_realm(p.cell).or_else(|| u16::try_from(p.cell.0 >> 16).ok().map(Realm::Dungeon))
}

/// How near the character comes to a creature that lets nobody by before it is stopped, metres.
const BLOCKER_REACH: f64 = 2.0;

/// The distance between two places, in metres: across the map outdoors, within the cell's space
/// in a dungeon.
fn distance(a: &Position, b: &Position) -> f64 {
    f64::from(dereth_navigation::global_distance(a, b))
}

/// `from` moved `step` metres toward `to`, in `to`'s cell.
fn toward(from: &Position, to: &Position, step: f64) -> Position {
    let d = distance(from, to);
    if d <= step || d <= f64::EPSILON {
        return *to;
    }
    let (a, b) = (
        dereth_navigation::global(from),
        dereth_navigation::global(to),
    );
    #[allow(clippy::cast_possible_truncation)]
    let k = (step / d) as f32;
    let mut out = *to;
    out.frame.origin.x -= (b.x - a.x) * (1.0 - k);
    out.frame.origin.y -= (b.y - a.y) * (1.0 - k);
    out.frame.origin.z -= (b.z - a.z) * (1.0 - k);
    out
}

impl ScriptedTravel {
    /// The case's portals and recalls.
    pub fn set_world(&mut self, portals: &[ScriptedPortal], recalls: Vec<ScriptedRecall>) {
        self.store = PortalStore::new(WORLD_NAME);
        self.store.merge(portals.iter().map(|p| PortalEdge {
            source: p.source,
            wcid: Some(p.class),
            name: p.name.clone(),
            from: p.at,
            to: Some(p.to),
            verified: 0,
            uses: 0,
            failures: 0,
            levels: (None, None),
            retired: None,
            requires: Vec::new(),
            shape: None,
        }));
        self.refusing = portals
            .iter()
            .filter(|p| p.refuses)
            .map(|p| p.class)
            .collect();
        self.recalls = recalls;
    }

    /// What the last journey asked for was allowed, as the travel was given it.
    #[must_use]
    pub fn last_allow(&self) -> Option<TravelAllow> {
        self.last_allow
    }

    /// Where the last journey asked for went, as the travel was given it.
    #[must_use]
    pub fn last_target(&self) -> Option<TravelTarget> {
        self.last_target
    }

    /// Ask something of the travel, taken up at the next step.
    pub fn request(&mut self, r: TravelRequest) {
        self.requests.push_back(r);
    }

    fn teleports(&self, allow: TravelAllow, character: &str) -> Vec<Teleport> {
        let _ = character;
        if !allow.commands {
            return Vec::new();
        }
        self.recalls
            .iter()
            .map(|r| Teleport {
                recall: r.recall,
                name: r.recall.word(),
                item: None,
                to: r.to,
                mana: 0,
            })
            .collect()
    }

    fn plan(&self, from: &Position, goal: &Position, allow: TravelAllow) -> Option<Journey> {
        let portals = if allow.portals {
            self.store.routable(None)
        } else {
            Vec::new()
        };
        plan_journey(
            from,
            goal,
            &portals,
            &self.teleports(allow, ""),
            &realm,
            &JourneyConfig::default(),
        )
    }

    fn view(j: &Journey) -> TravelPlan {
        TravelPlan {
            legs: j
                .legs
                .iter()
                .map(|l| match l {
                    Leg::Walk { to } => TravelLeg::Walk {
                        to: *to,
                        path: Vec::new(),
                    },
                    Leg::Portal { edge } => TravelLeg::Portal {
                        name: edge.name.clone(),
                        wcid: edge.wcid,
                        from: edge.from,
                        to: edge.to,
                        source: edge.source,
                    },
                    Leg::Teleport { teleport } => TravelLeg::Recall {
                        name: teleport.name.clone(),
                        recall: teleport.recall,
                        item: teleport.item,
                        to: teleport.to,
                    },
                    Leg::HandBack { hand_back } => TravelLeg::HandBack {
                        name: hand_back.name.clone(),
                        token: hand_back.token.clone(),
                        at: hand_back.at,
                        to: hand_back.to,
                    },
                    Leg::Drop { drop } => TravelLeg::Drop {
                        from: drop.stand,
                        to: drop.land,
                        height: drop.height,
                    },
                })
                .collect(),
            seconds: j.seconds,
        }
    }

    fn end(
        &mut self,
        events: &mut Vec<TravelEvent>,
        now: f64,
        at: Option<&Position>,
        failed: Option<&str>,
    ) {
        let Some(mut t) = self.trip.take() else {
            return;
        };
        t.stats.game_seconds = now - t.started;
        t.stats.wall_seconds = t.stats.game_seconds;
        match failed {
            None => {
                let d = at.map_or(0.0, |p| distance(p, &t.goal));
                #[allow(clippy::cast_possible_truncation)]
                events.push(TravelEvent::Arrived {
                    id: t.id,
                    distance: d as f32,
                    stats: t.stats,
                });
                self.moves.push(String::from("travel arrived"));
            }
            Some(reason) => {
                events.push(TravelEvent::Failed {
                    id: t.id,
                    reason: reason.to_owned(),
                    stats: t.stats,
                    door: self.shut_door.take(),
                    creature: self.blocker.take(),
                });
                self.moves.push(format!("travel failed {reason}"));
            }
        }
    }

    /// Plan the trip again from `from` and start its first leg.
    fn replan(
        &mut self,
        events: &mut Vec<TravelEvent>,
        now: f64,
        from: &Position,
        reason: Option<String>,
    ) {
        let Some(t) = self.trip.as_ref() else { return };
        let (id, goal, allow) = (t.id, t.goal, t.allow);
        let Some(j) = self.plan(from, &goal, allow) else {
            self.end(events, now, Some(from), Some("no_path"));
            return;
        };
        events.push(TravelEvent::Planned {
            id,
            plan: Self::view(&j),
            reason,
        });
        if let Some(t) = self.trip.as_mut() {
            t.stats.journeys += 1;
            t.journey = j;
            t.leg = 0;
            t.phase = None;
        }
        self.start_leg(events, now, from);
    }

    fn start_leg(&mut self, events: &mut Vec<TravelEvent>, now: f64, here: &Position) {
        let Some(t) = self.trip.as_mut() else { return };
        let Some(leg) = t.journey.legs.get(t.leg).cloned() else {
            self.end(events, now, Some(here), None);
            return;
        };
        events.push(TravelEvent::Leg {
            id: t.id,
            index: t.leg,
            leg: Self::view(&Journey {
                legs: vec![leg.clone()],
                seconds: 0.0,
            })
            .legs
            .remove(0),
        });
        t.phase = Some(match leg {
            Leg::Walk { to } => Phase::Walk { to },
            Leg::Portal { edge } => Phase::Walk { to: edge.from },
            // A scripted case offers no hand-backs or drops: its journeys never plan one.
            Leg::HandBack { hand_back } => Phase::Walk { to: hand_back.at },
            Leg::Drop { drop } => Phase::Walk { to: drop.land },
            Leg::Teleport { teleport } => {
                self.moves
                    .push(format!("travel recall {}", teleport.recall.word()));
                Phase::Teleport {
                    at: now + RECALL_SECS,
                    to: Some(teleport.to),
                    from: None,
                    recall: Some(teleport.recall),
                }
            }
        });
    }

    /// One frame of `dt` seconds at `now`: take up requests, carry the journey on, and keep what
    /// it told for the next frame's hook.
    pub fn step(&mut self, now: f64, dt: f64, places: &mut ScriptedPlaces, player_moved: bool) {
        let mut events = Vec::new();
        while let Some(r) = self.requests.pop_front() {
            let here = places.player;
            match r {
                TravelRequest::Cancel { id, reason } => {
                    if self.trip.as_ref().is_some_and(|t| t.id == id) {
                        self.end(&mut events, now, here.as_ref(), Some(&reason));
                    }
                }
                TravelRequest::Plan { id, target, allow } => {
                    let plan = match (here, self.target(target, places)) {
                        (Some(from), Some(goal)) => self
                            .plan(&from, &goal, allow)
                            .map(|j| Self::view(&j))
                            .ok_or_else(|| String::from("no_path")),
                        (None, _) => Err(String::from("no_position")),
                        (_, None) => Err(String::from("no_target")),
                    };
                    events.push(TravelEvent::Answer { id, plan });
                }
                TravelRequest::Go { id, target, allow } => {
                    self.last_allow = Some(allow);
                    self.last_target = Some(target);
                    if self.trip.is_some() {
                        self.end(&mut events, now, here.as_ref(), Some("replaced"));
                    }
                    let (Some(from), Some(goal)) = (here, self.target(target, places)) else {
                        events.push(TravelEvent::Failed {
                            id,
                            reason: String::from("no_target"),
                            stats: TripStats::default(),
                            door: None,
                            creature: None,
                        });
                        continue;
                    };
                    self.trip = Some(Trip {
                        id,
                        goal,
                        allow,
                        journey: Journey {
                            legs: Vec::new(),
                            seconds: 0.0,
                        },
                        leg: 0,
                        phase: None,
                        stats: TripStats::default(),
                        started: now,
                    });
                    self.replan(&mut events, now, &from, None);
                }
                TravelRequest::Route {
                    id,
                    target,
                    from,
                    near,
                } => {
                    let route = match (from.or(here), self.target(target, places)) {
                        (Some(from), Some(goal)) => asked_route(&from, &goal, near, places),
                        (None, _) => Err(String::from("no_position")),
                        (_, None) => Err(String::from("no_target")),
                    };
                    events.push(TravelEvent::Route { id, route });
                }
                TravelRequest::Where { id, at } => events.push(TravelEvent::Where {
                    id,
                    place: scripted_where(&at, places),
                }),
                TravelRequest::Rooms { id, at } => events.push(TravelEvent::Rooms {
                    id,
                    rooms: places.is_loaded(&at).then(|| scripted_rooms(&at, places)),
                }),
                TravelRequest::LearnRecalls { id } => events.push(TravelEvent::Failed {
                    id,
                    reason: String::from("no_recalls"),
                    stats: TripStats::default(),
                    door: None,
                    creature: None,
                }),
            }
        }
        if player_moved && self.trip.is_some() {
            self.end(
                &mut events,
                now,
                places.player.as_ref(),
                Some("interrupted"),
            );
        }
        if let (Some(p), Some(phase)) = (
            places.player,
            self.trip.as_ref().and_then(|t| t.phase.clone()),
        ) {
            self.carry_on(&mut events, now, dt, places, p, phase);
        }
        self.status = TravelStatus {
            events,
            trip: self.trip.as_ref().map(|t| TripView {
                id: t.id,
                legs: Self::view(&t.journey).legs,
                leg: t.leg,
                target: match &t.phase {
                    Some(Phase::Walk { to }) => Some(*to),
                    Some(Phase::Teleport { to, .. }) => *to,
                    None => None,
                },
                route: t
                    .journey
                    .legs
                    .iter()
                    .skip(t.leg)
                    .filter_map(|l| match l {
                        Leg::Walk { to } => Some(*to),
                        Leg::Portal { edge } => edge.to,
                        Leg::Teleport { teleport } => Some(teleport.to),
                        Leg::HandBack { hand_back } => Some(hand_back.to),
                        Leg::Drop { drop } => Some(drop.land),
                    })
                    .collect(),
                way: {
                    // The walks still to go, to where the route next leaves the ground.
                    let mut way = Vec::new();
                    for l in t.journey.legs.iter().skip(t.leg) {
                        match l {
                            Leg::Walk { to } => way.push(*to),
                            Leg::Portal { edge } => {
                                way.push(edge.from);
                                break;
                            }
                            _ => break,
                        }
                    }
                    way
                },
                goal: t.goal,
            }),
        };
    }

    fn target(&self, target: TravelTarget, places: &ScriptedPlaces) -> Option<Position> {
        match target {
            TravelTarget::Place(p) | TravelTarget::Near(p, _) => Some(p),
            TravelTarget::Object(o) => places.objects.get(&o.0).copied(),
            TravelTarget::Cell(_) => None,
        }
    }

    fn carry_on(
        &mut self,
        events: &mut Vec<TravelEvent>,
        now: f64,
        dt: f64,
        places: &mut ScriptedPlaces,
        p: Position,
        phase: Phase,
    ) {
        match phase {
            Phase::Walk { to } => {
                // Round the case's walls, as the client's own route goes: on to its next corner.
                let route = walking_route(&p, &to, places);
                // A locked door on the way stops the journey, as the client's own does once the
                // server answers its use as locked.
                if let Some(door) = route.as_ref().and_then(|r| {
                    r.doors
                        .iter()
                        .map(|(d, _)| *d)
                        .find(|d| places.locked_doors.contains(&d.0))
                }) {
                    self.shut_door = Some(ShutDoor {
                        object: door,
                        why: DoorWhy::Locked,
                    });
                    let why = format!("door_shut: door {:08X} is locked, the server says", door.0);
                    self.end(events, now, Some(&p), Some(&why));
                    return;
                }
                if route.is_none() {
                    if let Some(why) = drop_on_the_way(&p, &to, places) {
                        self.end(events, now, Some(&p), Some(&why));
                        return;
                    }
                }
                let corner = route.and_then(|r| r.points.get(1).copied()).unwrap_or(to);
                // So does a creature that lets nobody by, once the character is up to it.
                let blocker = places.blockers.iter().find(|(id, _)| {
                    places.objects.get(id).is_some_and(|c| {
                        distance(&p, c) < BLOCKER_REACH
                            && distance(c, &corner) < distance(&p, &corner)
                    })
                });
                if let Some((id, name)) = blocker {
                    let why = format!("blocked: {name}");
                    self.blocker = Some((dereth_primitives::ObjectId(*id), name.clone()));
                    self.end(events, now, Some(&p), Some(&why));
                    return;
                }
                let next = toward(&p, &corner, RUN_SPEED * dt);
                if let Some(t) = self.trip.as_mut() {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        t.stats.walked += distance(&p, &next) as f32;
                    }
                }
                places.player = Some(next);
                if distance(&next, &to) > REACH {
                    return;
                }
                let leg = self
                    .trip
                    .as_ref()
                    .and_then(|t| t.journey.legs.get(t.leg).cloned());
                match leg {
                    Some(Leg::Portal { edge }) => {
                        let refused = edge.wcid.is_some_and(|w| self.refusing.contains(&w));
                        self.moves.push(format!("travel portal {}", edge.name));
                        if let Some(t) = self.trip.as_mut() {
                            t.phase = Some(Phase::Teleport {
                                at: now + PORTAL_SECS,
                                to: (!refused).then_some(edge.to).flatten(),
                                from: Some(PortalSighting {
                                    wcid: edge.wcid,
                                    name: edge.name.clone(),
                                    position: edge.from,
                                    shape: None,
                                }),
                                recall: None,
                            });
                        }
                    }
                    _ => {
                        if let Some(t) = self.trip.as_mut() {
                            t.leg += 1;
                        }
                        self.start_leg(events, now, &next);
                    }
                }
            }
            Phase::Teleport {
                at,
                to,
                from,
                recall,
            } => {
                if now < at {
                    return;
                }
                let id = self.trip.as_ref().map_or(0, |t| t.id);
                match (to, from) {
                    (Some(to), from) => {
                        places.player = Some(to);
                        match (from, recall) {
                            (Some(s), _) => {
                                self.store.learn_use(&s, &to, 1);
                                events.push(TravelEvent::Learned {
                                    id,
                                    what: Learned::Portal { name: s.name, to },
                                });
                                if let Some(t) = self.trip.as_mut() {
                                    t.stats.portal_uses += 1;
                                }
                            }
                            (None, Some(r)) => {
                                self.store.learn_recall("", r, &to, 1);
                                events.push(TravelEvent::Learned {
                                    id,
                                    what: Learned::Recall { recall: r, to },
                                });
                                if let Some(t) = self.trip.as_mut() {
                                    t.stats.recalls += 1;
                                }
                            }
                            (None, None) => {}
                        }
                        if let Some(t) = self.trip.as_mut() {
                            t.leg += 1;
                            t.phase = None;
                        }
                        self.start_leg(events, now, &to);
                    }
                    (None, Some(s)) => {
                        let reason = String::from("no teleport after the use");
                        self.store.learn_refusal(&s, &reason, 1);
                        events.push(TravelEvent::Learned {
                            id,
                            what: Learned::Refusal {
                                name: s.name.clone(),
                                reason,
                            },
                        });
                        if let Some(t) = self.trip.as_mut() {
                            t.stats.refusals += 1;
                            t.stats.replans += 1;
                        }
                        self.replan(events, now, &p, Some(format!("portal {} refused", s.name)));
                    }
                    (None, None) => {}
                }
            }
        }
    }
}
