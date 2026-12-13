//! Navigation: a walkable route from one position to another, in a dungeon or outdoors, through
//! the right corridors and streets and around the objects in them.
//!
//! **Depends on** `dereth-primitives`, `dereth-physics` (its shapes, its walkable slope and, for
//! checking a route, its world) and `dereth-world-places` (what a portal asks, as a world's portal
//! table writes it). **Used by** the client runtime (`dereth-client-runtime`: its
//! journeys, its `--nav-proof` run and the places of a world it learns, [`PlaceStore`]), the plugin
//! host and the client's world map.
//!
//! **Must never** read the data files, touch a device or keep a clock: cells, land, buildings and
//! setups arrive through [`NavSource`], and time arrives as an argument. It builds for
//! `wasm32-unknown-unknown`.
//!
//! # How a route is made
//!
//! 1. **Region.** A dungeon's cells reachable from the start through their portals are one
//!    region; outdoors, a window of landblocks round both ends (with every interior its buildings
//!    open onto) is one. A region is built the first time a route needs it and kept until
//!    [`NavWorld::forget_landblock`]. An outdoor window is put together from tiles, one a
//!    landblock, each built once on its own (with the solids of the landblocks round it) and
//!    stitched to the others across the landblocks' edges: a walk that goes on into the next
//!    window builds only the landblocks new to it, and the tiles can be kept between sessions
//!    ([`TileStore`]) and read back rather than built again. Floors are sampled into standing places a quarter meter
//!    apart, the terrain adding one per column; a place is clear when the body standing there,
//!    raised by the height it steps over, keeps its radius plus a margin from every wall,
//!    ceiling, building, tree and static object (a building's shell only from outdoors, as it
//!    stops only a body standing outside it), and terrain too steep to stand on or under water
//!    is left out. The clear places are made into a navigation mesh: convex polygons over places
//!    of one floor, each a step from the next, that a body walks straight across, built a tile of
//!    columns at a time and linked where a body steps from one into the next ([`Region`]).
//! 2. **Search.** A* over the polygons, each entered where the edge it is crossed by is nearest the
//!    way on and left from another, walked straight between. The polygons round a door, a
//!    creature or an object in the way, and round the route's ends, are searched place by place,
//!    as are the places beside a slanting wall a polygon's straight edge leaves out, stepping out
//!    to a neighboring column only where the floor rises or falls no more than a step, and never
//!    cutting a corner.
//! 3. **Pull.** The chain of places is straightened into legs a body can walk in a straight line,
//!    and each corner is tried for how far a body may cut across it.
//! 4. **Check.** [`NavWorld::plan_checked`] walks every leg with the body's own movement
//!    ([`PhysicsWalker`]); a leg that fails is walked again through its places, and where that
//!    fails too, the places there are taken out and the route planned again.
//!
//! The work can be done a slice at a time: a [`Task`] (a route, or the region round a place) is
//! worked on with [`NavWorld::advance`] for as many units of work as the caller spends, so it can
//! be spread over frames or run whole on a thread of the caller's.
//!
//! Doors, creatures and other objects the world places come and go through
//! [`NavWorld::set_obstacle`]. A closed door is a gate the route may pass at a cost, with a
//! [`WaypointAction::OpenDoor`] before it; a locked one, and any solid object, is not passed; a
//! creature is passed only where there is no way round. The cells a house's barrier keeps the
//! body out of are handed over with [`NavWorld::set_fenced_cells`]: a route keeps the body clear
//! of a fenced land cell's edges and ends in no fenced cell. The barriers are built into the
//! landblocks they stand on, so a landblock whose barriers change is built again, and one with
//! any is never kept between sessions.
//!
//! Routes through portals between places are not made yet: a dungeon and the outdoors are
//! [`NoPath::Disconnected`] from each other, and two ends farther apart than one window are
//! [`NoPath::TooFar`].

#![doc(html_no_source)]

mod export;
mod follow;
mod journey;
pub mod lands;
mod mesh;
mod path;
mod places;
mod poly;
mod portals;
pub mod reach;
mod region;
pub mod rooms;
mod search;
mod solids;
mod source;
mod store;
mod task;
mod tile;
mod vmath;
mod walk;
mod world;

pub use export::{path_json, region_json, svg};
pub use follow::{FollowConfig, Follower, Steer};
pub use journey::{
    affordable_drop, fall_damage, land_realm, plan_journey, plan_journey_or_drop,
    plan_journey_with, plan_journey_with_drops, reach_for, survivable_drop, CharacterState,
    DropLink, FallCost, HandBack, Journey, JourneyConfig, Leg, Reach, Realm, Teleport,
    FALL_POINT_SECONDS, HARMLESS_LANDING, LEAST_FALL_DAMAGE, LEAST_JUMP_RISE,
};
pub use mesh::SearchWork;
pub use path::{global, global_distance};
pub use path::{End, NavPath, NoPath, Waypoint, WaypointAction};
pub use places::{KnownPlace, PlaceKind, PlaceStore, PortalUseWatch, Sending, PLACES_VERSION};
pub use portals::{
    EdgeSource, PkStatus, PortalEdge, PortalShape, PortalSighting, PortalStore, Recall, RecallEdge,
    Refusal, Requirement, StoreError, TeleportOutcome, TeleportWatch, Traveller, STORE_VERSION,
};
pub use region::{BuildReport, Place, Region};
pub use source::{
    Agent, LandNavSource, LandStatics, NavConfig, NavSource, NoLandStatics, StaticPlacement,
};
pub use task::{Done, Task, Want};
pub use tile::TileStore;
pub use walk::{stand, CheckReport, PhysicsWalker, SegmentCheck, WalkOutcome, WalkerConfig};
pub use world::{fence_near_way, DoorState, NavWorld, Obstacle, ObstacleKind};
