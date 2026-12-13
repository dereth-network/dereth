//! The travel's land and tables in the retail client, made off the client's thread: a plan asked
//! before they are in waits for them, the ground under what is drawn is read from landblocks the
//! reader has read, and the land keeps its landblocks within its bound.

use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;

use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_client_sdk::runtime::objects::ObjectStream;
use dereth_client_sdk::runtime::travel::{TravelEvent, TravelRequest, TravelTarget};
use dereth_plugin_host_retail::game_data::{GameData, Records, Usage};
use dereth_plugin_host_retail::travel::{Drive, RetailTravel};

/// What the reads record for the reader taking the installed client's files to make the land.
const INSTALL: u32 = u32::MAX;

/// The installed client's files with every read recorded, and the thread it was made on. The
/// reader's takings of the files themselves (the land's making first, then the tables', then each
/// body's shape) are let through only as many as the test says.
struct Recorded {
    store: Arc<RetailDatStore>,
    reads: Mutex<Vec<(u32, ThreadId)>>,
    /// The takings so far, and how many may pass.
    taken: Mutex<(usize, usize)>,
    let_go: Condvar,
}

impl Recorded {
    fn new(store: &Arc<RetailDatStore>, through: usize) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::clone(store),
            reads: Mutex::new(Vec::new()),
            taken: Mutex::new((0, through)),
            let_go: Condvar::new(),
        })
    }

    fn read(&self, id: u32) {
        self.reads
            .lock()
            .unwrap()
            .push((id, std::thread::current().id()));
        if id == INSTALL {
            let mut taken = self.taken.lock().unwrap();
            let mine = taken.0;
            taken.0 += 1;
            while mine >= taken.1 {
                taken = self.let_go.wait(taken).unwrap();
            }
        }
    }

    /// Let `n` takings through in all.
    fn let_through(&self, n: usize) {
        self.taken.lock().unwrap().1 = n;
        self.let_go.notify_all();
    }

    fn read_on(&self, thread: ThreadId) -> usize {
        self.reads
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, t)| *t == thread)
            .count()
    }
}

impl Records for Recorded {
    fn cell(&self, id: u32) -> Option<Vec<u8>> {
        self.read(id);
        Records::cell(self.store.as_ref(), id)
    }

    fn portal(&self, id: u32) -> Option<Vec<u8>> {
        self.read(id);
        Records::portal(self.store.as_ref(), id)
    }

    fn install(self: Arc<Self>) -> Option<Arc<RetailDatStore>> {
        self.read(INSTALL);
        Some(Arc::clone(&self.store))
    }
}

fn store() -> Arc<RetailDatStore> {
    let dir = dereth_dat::testing::dat_dir();
    Arc::new(
        RetailDatStore::open_dir(&dir)
            .unwrap_or_else(|e| panic!("the data files in {}: {e}", dir.display())),
    )
}

/// A place in Holtburg, outdoors.
fn holtburg(x: f32) -> Position {
    Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(x, 30.0, 94.0), Quat::from_heading(0.0)),
    )
}

/// The read calls this thread has made, where the system counts them per thread (Linux): every
/// file read, from the data files or any other.
pub(crate) fn reads_here() -> Option<u64> {
    let io = std::fs::read_to_string("/proc/thread-self/io").ok()?;
    io.lines()
        .find_map(|l| l.strip_prefix("syscr: "))
        .and_then(|n| n.trim().parse().ok())
}

/// No read on this thread since `before` ([`reads_here`]) but those of counting them.
pub(crate) fn assert_none_read_here_since(before: Option<u64>) {
    let Some(before) = before else {
        return;
    };
    // What one count costs: the reads of the count itself.
    let a = reads_here().expect("counted");
    let b = reads_here().expect("counted");
    let counting = b - a;
    assert_eq!(a - before, counting, "files read on this thread");
}

/// Until the reader has done every ask: counted work, never time.
pub(crate) fn settled(data: &GameData) -> Usage {
    loop {
        let u = data.usage();
        if u.pending == 0 {
            return u;
        }
        std::thread::yield_now();
    }
}

/// A plugin's walking route asked of the travel before its land is made waits, unanswered, while
/// the reader makes the land (held here); once made, the route is answered over the installed
/// land. The first plan reads no file on the client's thread at all: not the land, the spell
/// table, the Training Academy's landblocks or a body's shape.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn a_route_asked_before_the_land_and_tables_are_in_waits_and_no_file_is_read_on_the_clients_thread()
{
    let store = store();
    let recorded = Recorded::new(&store, 0);
    let data = GameData::start(recorded.clone()).expect("the reader");
    settled(&data);
    let mut travel = RetailTravel::default();
    travel.use_game_data(data.clone());
    travel.read_map_places(Arc::clone(&store));
    travel.request(TravelRequest::Route {
        id: 1,
        target: TravelTarget::Place(holtburg(82.0)),
        from: Some(holtburg(70.0)),
        near: None,
    });
    let objects = ObjectStream::new();
    let world = dereth_client_sdk::model::World::default();
    let mut now = 0.0;
    let mut frame = |travel: &mut RetailTravel| -> Vec<TravelEvent> {
        now += 0.05;
        travel.step(None, &world, &Nowhere, false, now);
        travel.drive(&Drive {
            world: None,
            objects: &objects,
            at: Some(holtburg(70.0)),
            portal_space: false,
            locked: Vec::new(),
            jump_speed: None,
            features: dereth_client_sdk::primitives::EraFeatures::default(),
            player_input: false,
            dead: false,
            now,
        });
        travel.status().events.clone()
    };
    let me = std::thread::current().id();
    let reads = reads_here();
    // The land's making held: frames go by and the route waits.
    for _ in 0..50 {
        let events = frame(&mut travel);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, TravelEvent::Route { .. })),
            "{events:?}"
        );
    }
    assert!(data.land().is_none(), "the land is still being made");
    assert_eq!(
        recorded.read_on(me),
        0,
        "nothing read on the client's thread"
    );
    // The land made, the tables held: the route waits for them as it did for the land.
    recorded.let_through(1);
    while data.land().is_none() {
        std::thread::yield_now();
    }
    for _ in 0..50 {
        let events = frame(&mut travel);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, TravelEvent::Route { .. })),
            "{events:?}"
        );
    }
    assert!(data.spells().is_none(), "the tables are still being read");
    assert!(!travel.ready(), "the requests wait");
    recorded.let_through(usize::MAX);
    // Made, the route is answered: the planner works on a thread of its own, so frames go by
    // until it is; the bound guards against a hang only.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let route = loop {
        if let Some(r) = frame(&mut travel).into_iter().find_map(|e| match e {
            TravelEvent::Route { route, .. } => Some(route),
            _ => None,
        }) {
            break r;
        }
        assert!(std::time::Instant::now() < until, "never answered");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let route = route.expect("a route over the installed land");
    assert!(travel.ready());
    assert!(!route.points.is_empty(), "{route:?}");
    assert_eq!(
        recorded.read_on(me),
        0,
        "nothing read on the client's thread"
    );
    assert!(recorded
        .reads
        .lock()
        .unwrap()
        .iter()
        .any(|(id, _)| *id == INSTALL));
    assert_none_read_here_since(reads);
    assert!(
        data.spells().is_some() && data.academies().is_some(),
        "the tables read"
    );
}

/// The ground under a place outdoors is none until the reader has read its landblock into the
/// land (the client's thread reads none), then the land's own height there.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn the_ground_is_read_from_landblocks_the_reader_has_read() {
    let data = GameData::start(store()).expect("the reader");
    settled(&data);
    let at = holtburg(70.0);
    assert_eq!(data.ground(&at), None, "the land is not made yet");
    settled(&data);
    let land = data.land().expect("made").expect("the installed land");
    assert_eq!(data.ground(&at), None, "its landblock is not read yet");
    assert_eq!(land.cached_block_count(), 0, "nor read on this thread");
    settled(&data);
    assert_eq!(land.cached_block_count(), 1);
    let ground = data.ground(&at).expect("the ground");
    assert_eq!(
        Some(ground),
        dereth_plugin_host_retail::travel::ground(&land, &at)
    );
    assert!(ground > 0.0, "{ground}");
    assert_eq!(land.cached_block_count(), 1, "read once");
}

/// In a world the server filled (a minute into a recorded session), the first plan waits for
/// the shapes of the bodies already there as it waits for the land and the tables: with the land
/// and the tables in and the shapes' reads held, the route waits and the requests are not taken
/// up; let go, it is answered, going round them, and no file is read on the client's thread.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn the_first_plan_waits_for_the_shapes_of_the_bodies_already_in_the_world() {
    use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
    use dereth_client_sdk::runtime::frame_hook::Places as _;
    use dereth_plugin_host_retail::game::Game;
    let store = store();
    let mut game = Game::new();
    for b in &Corpus::shared("early-inventory-and-casting").blobs {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => game.received(&b.payload),
            Direction::ClientToServer => game.sent(&b.payload, t),
        }
        game.apply(t);
        let body = game.world().player.and_then(|p| {
            game.places()
                .object(dereth_client_sdk::primitives::ObjectId(p.0))
        });
        game.body(body, false);
        if t > 60.0 && body.is_some() {
            break;
        }
    }
    let at = game
        .places_player()
        .expect("the character stands in the world");
    // The land and the tables let through; every body's shape held.
    let recorded = Recorded::new(&store, 2);
    let data = GameData::start(recorded.clone()).expect("the reader");
    settled(&data);
    game.travel_mut().use_game_data(data.clone());
    game.travel_mut().read_map_places(Arc::clone(&store));
    let mut there = at;
    there.frame.origin.x += if at.frame.origin.x < 150.0 {
        12.0
    } else {
        -12.0
    };
    game.travel_requests(vec![TravelRequest::Route {
        id: 1,
        target: TravelTarget::Place(there),
        from: None,
        near: None,
    }]);
    let mut now = 61.0;
    let mut frame = |game: &mut Game| -> Vec<TravelEvent> {
        now += 0.05;
        game.travel_step(now, false);
        game.travel().status().events.clone()
    };
    let routed = |events: &[TravelEvent]| {
        events
            .iter()
            .any(|e| matches!(e, TravelEvent::Route { .. }))
    };
    let reads = reads_here();
    // Frames until the land and the tables are in and a shape's read is held.
    loop {
        assert!(!routed(&frame(&mut game)));
        if data.land().is_some() && data.spells().is_some() && recorded.taken.lock().unwrap().0 > 2
        {
            break;
        }
        std::thread::yield_now();
    }
    for _ in 0..50 {
        assert!(!routed(&frame(&mut game)), "the route waits for the shapes");
    }
    assert!(!game.travel().ready(), "the requests wait");
    assert_eq!(data.shapes(), 0);
    recorded.let_through(usize::MAX);
    // The bound guards against a hang only.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let route = loop {
        if let Some(r) = frame(&mut game).into_iter().find_map(|e| match e {
            TravelEvent::Route { route, .. } => Some(route),
            _ => None,
        }) {
            break r;
        }
        assert!(std::time::Instant::now() < until, "never answered");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(route.is_ok(), "{route:?}");
    assert!(game.travel().ready());
    assert!(data.shapes() > 0);
    assert!(!game.travel_obstacles().is_empty(), "the bodies gone round");
    assert_none_read_here_since(reads);
}

/// What the travel's land keeps: a long walk planned east from Holtburg holds the landblocks it
/// crossed, and a sweep of the ground across the whole map holds no more than the land's bound,
/// the longest unused let go; the ground's own landblocks stay within theirs.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn the_travels_land_keeps_its_landblocks_within_its_bound() {
    use dereth_client_sdk::physics::source::LandSource as _;
    use dereth_plugin_host_retail::game_data::{GROUND_BLOCKS, LAND_BYTES};
    let store = store();
    let data = GameData::start(Arc::clone(&store) as Arc<dyn Records>).expect("the reader");
    assert!(data.land().is_none());
    settled(&data);
    let land = data.land().expect("made").expect("the installed land");
    let one = dereth_client_sdk::world_data::land_source::block_bytes(
        &land
            .landblock(dereth_client_sdk::primitives::LandblockId(0xA9B4))
            .expect("Holtburg"),
    );

    // A long walk: the route east from Holtburg, planned over the land.
    let mut travel = RetailTravel::default();
    travel.use_game_data(data.clone());
    travel.read_map_places(Arc::clone(&store));
    let far = Position::new(
        CellId(0xB0B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 0.0), Quat::from_heading(0.0)),
    );
    travel.request(TravelRequest::Route {
        id: 1,
        target: TravelTarget::Place(far),
        from: Some(holtburg(70.0)),
        near: None,
    });
    let objects = ObjectStream::new();
    let world = dereth_client_sdk::model::World::default();
    let mut now = 0.0;
    // The planner works on a thread of its own; the bound guards against a hang only.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(600);
    let route = loop {
        now += 0.05;
        travel.step(None, &world, &Nowhere, false, now);
        travel.drive(&Drive {
            world: None,
            objects: &objects,
            at: Some(holtburg(70.0)),
            portal_space: false,
            locked: Vec::new(),
            jump_speed: None,
            features: dereth_client_sdk::primitives::EraFeatures::default(),
            player_input: false,
            dead: false,
            now,
        });
        if let Some(r) = travel.status().events.iter().find_map(|e| match e {
            TravelEvent::Route { route, .. } => Some(route.clone()),
            _ => None,
        }) {
            break r;
        }
        assert!(std::time::Instant::now() < until, "never answered");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let walk = (land.cached_block_count(), land.block_bytes_kept());

    // The ground across the whole map, every fourth landblock each way.
    let mut most = 0;
    for x in (0..0xFFu32).step_by(4) {
        for y in (0..0xFFu32).step_by(4) {
            let at = Position::new(
                CellId((((x << 8) | y) << 16) | 0x0001),
                Frame::new(Vec3::new(10.0, 10.0, 0.0), Quat::from_heading(0.0)),
            );
            let _ = data.ground(&at);
        }
        settled(&data);
        most = most.max(land.block_bytes_kept());
        assert!(data.ground_blocks() <= GROUND_BLOCKS);
    }
    let sweep = (land.cached_block_count(), land.block_bytes_kept());
    eprintln!(
        "the travel's land: a landblock {one} bytes; the walk ({}) {} blocks, {} bytes; the map \
         sweep {} blocks, {} bytes, the most {most}; bound {LAND_BYTES}",
        route
            .as_ref()
            .map_or_else(|e| e.clone(), |r| format!("{:.0} m", r.length)),
        walk.0,
        walk.1,
        sweep.0,
        sweep.1
    );
    assert!(
        route.is_ok() && walk.0 >= 1 && walk.1 <= LAND_BYTES,
        "{route:?} {walk:?}"
    );
    assert!(most <= LAND_BYTES, "{most}");
    assert!(
        sweep.1 <= LAND_BYTES && sweep.1 + one > LAND_BYTES,
        "{sweep:?}"
    );
    assert_eq!(data.ground_blocks(), GROUND_BLOCKS);
}

/// The retail host keeps the planner's dungeons, the cells it reads and its landblocks within
/// their bounds, and that changes no route: one planned in a dungeon, then in a dozen others
/// (past both bounds, so the first's region and cells are let go), then in the first again, is
/// the same route; and one in Holtburg, then at 49 places across the map (past the landblocks'
/// bound), then in Holtburg again, is the same route.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn a_route_in_a_dungeon_let_go_under_the_bounds_is_the_same_route_again() {
    let store = store();
    // Dungeons three landblocks apart, found on a land of the test's own.
    let region = dereth_client_sdk::world_data::landblock::load_region(&store).expect("region");
    let probe =
        dereth_client_sdk::world_data::land_source::DatLandSource::new(Arc::clone(&store), &region)
            .expect("a land");
    let mut walks: Vec<(Position, Position)> = Vec::new();
    for lb in 0x0100u16..0x0200 {
        if walks.len() == 13 {
            break;
        }
        if walks
            .last()
            .is_some_and(|(a, _)| u32::from(lb) < (a.cell.0 >> 16) + 3)
        {
            continue;
        }
        probe.load_block_cells(dereth_client_sdk::primitives::LandblockId(lb));
        let base = u32::from(lb) << 16;
        if let (Some(a), Some(b)) = (
            dereth_client_sdk::runtime::travel::middle(&probe, CellId(base | 0x0100)),
            dereth_client_sdk::runtime::travel::middle(&probe, CellId(base | 0x0108)),
        ) {
            walks.push((a, b));
        }
    }
    assert_eq!(walks.len(), 13);
    let data = GameData::start(Arc::clone(&store) as Arc<dyn Records>).expect("the reader");
    settled(&data);
    let mut travel = RetailTravel::default();
    travel.use_game_data(data.clone());
    travel.read_map_places(Arc::clone(&store));
    let objects = ObjectStream::new();
    let world = dereth_client_sdk::model::World::default();
    let mut now = 0.0;
    let mut route = |travel: &mut RetailTravel, id: u64, (a, b): (Position, Position)| {
        travel.request(TravelRequest::Route {
            id,
            target: TravelTarget::Place(b),
            from: Some(a),
            near: None,
        });
        // The planner works on a thread of its own; the bound guards against a hang only.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(600);
        loop {
            now += 0.05;
            travel.step(None, &world, &Nowhere, false, now);
            travel.drive(&Drive {
                world: None,
                objects: &objects,
                at: Some(a),
                portal_space: false,
                locked: Vec::new(),
                jump_speed: None,
                features: dereth_client_sdk::primitives::EraFeatures::default(),
                player_input: false,
                dead: false,
                now,
            });
            if let Some(r) = travel.status().events.iter().find_map(|e| match e {
                TravelEvent::Route { id: i, route, .. } if *i == id => Some(route.clone()),
                _ => None,
            }) {
                return r;
            }
            assert!(std::time::Instant::now() < until, "never answered");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    let first = route(&mut travel, 1, walks[0]);
    assert!(first.is_ok(), "{first:?}");
    for (n, w) in walks.iter().enumerate().skip(1) {
        let _ = route(&mut travel, 1 + n as u64, *w);
    }
    let again = route(&mut travel, 100, walks[0]);
    assert_eq!(again, first);
    // Out on the land: a walk in Holtburg, short walks at 49 places across the map (past the
    // landblocks' bound), and the walk in Holtburg again, the same.
    let middle = |cell: u32| {
        dereth_client_sdk::runtime::travel::middle(&probe, CellId(cell)).expect("a land cell")
    };
    let holtburg = (middle(0xA9B4_0019), middle(0xA9B4_001A));
    let first = route(&mut travel, 200, holtburg);
    assert!(first.is_ok(), "{first:?}");
    let mut id = 300;
    for x in (0x10..0xF0u32).step_by(32) {
        for y in (0x10..0xF0u32).step_by(32) {
            let base = ((x << 8) | y) << 16;
            id += 1;
            let _ = route(
                &mut travel,
                id,
                (middle(base | 0x0024), middle(base | 0x0025)),
            );
        }
    }
    assert_eq!(route(&mut travel, 400, holtburg), first);
}

/// Where nothing stands.
struct Nowhere;

impl dereth_client_sdk::runtime::frame_hook::Places for Nowhere {
    fn player(&self) -> Option<Position> {
        None
    }
    fn object(&self, _id: dereth_client_sdk::primitives::ObjectId) -> Option<Position> {
        None
    }
    fn autorun(&self) -> bool {
        false
    }
}
