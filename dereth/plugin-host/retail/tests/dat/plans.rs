//! Plans, routes and journeys asked by a plugin in the retail client: taken up by the travel's
//! planner over the land read from the installed client's data files, with the world round the
//! character as the server described it in a recorded session, and a journey's steps carried
//! out as the client's own movement keys and heading.

use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::primitives::ObjectId;
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, take_log, Hooks,
};
use dereth_plugin_host_retail::table::Table;

use crate::common::{screen, Fake};

/// A plugin that asks, on a command each, for the walking route, the plan and the journey to a
/// place twelve metres along the ground from the character, and tells what it is answered.
fn planner() -> dereth_client_sdk::plugins::Package {
    let manifest =
        "id = \"test.planner\"\nname = \"Planner\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"world\"]\n[capabilities]\nrequired = [\"nav.path\", \"nav.journey\"]\n";
    let main = "on(\"nav.journey_planned\", function(e) chat.print(\"planned \" .. #e.legs) end)\n\
                local function target()\n\
                  local p = game.player.position\n\
                  local dx = p.x < 150 and 12 or -12\n\
                  return { cell = p.cell, x = p.x + dx, y = p.y, z = p.z }\n\
                end\n\
                commands.add(\"route\", \"\", function() task.spawn(function()\n\
                  local ok, r = pawait(nav.path(target()))\n\
                  if ok then chat.print(\"route ok \" .. #r.points .. \" \" .. string.format(\"%.0f\", r.length))\n\
                  else chat.print(\"route failed \" .. tostring(r)) end\n\
                end) end)\n\
                commands.add(\"plan\", \"\", function() task.spawn(function()\n\
                  local ok, r = pawait(nav.plan(target()))\n\
                  if ok then chat.print(\"plan ok \" .. #r.legs) else chat.print(\"plan failed \" .. tostring(r)) end\n\
                end) end)\n\
                commands.add(\"go\", \"\", function() task.spawn(function()\n\
                  local ok, r = pawait(nav.path_to(target()))\n\
                  chat.print(\"go \" .. tostring(ok) .. \" \" .. (ok and \"arrived\" or tostring(r)))\n\
                end) end)\n";
    dereth_client_sdk::plugins::Package {
        origin: "planner".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// `a` less `b`.
fn minus(
    a: dereth_client_sdk::primitives::Vec3,
    b: dereth_client_sdk::primitives::Vec3,
) -> dereth_client_sdk::primitives::Vec3 {
    dereth_client_sdk::primitives::Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

/// Frames, a little apart, until the plugin tells a line beginning `prefix`: the planner works on
/// a thread of its own. The bound guards against a hang only.
fn told(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    time: &mut f64,
    prefix: &str,
) -> String {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        if let Some(l) = client.chat.iter().find(|l| l.starts_with(prefix)) {
            return l.clone();
        }
        assert!(
            std::time::Instant::now() < until,
            "never told {prefix}: {:?}",
            client.chat
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        *time += 0.05;
        on_frame(hooks, client, *time);
    }
}

/// In the retail client a plugin's walking route and plan are answered over the installed data,
/// round what the server put in the world a minute into a recorded session; a journey is planned,
/// turned and walked with the client's own movement keys, and ends where it goes, the key let go.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn a_plugins_route_and_plan_are_answered_and_its_journey_is_walked_there() {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![planner()]).expect("hooks");
    state.read_tables(dereth_dat::testing::dat_dir());
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut time = 0.0;
    for b in &Corpus::shared("early-inventory-and-casting").blobs {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => on_sent(&hooks, &b.payload, t),
        }
        // The body stands where the server last put the player.
        client.body = hooks.lock().expect("the hooks").as_ref().and_then(|h| {
            let player = h.game().world().player?;
            dereth_client_sdk::runtime::frame_hook::Places::object(
                &h.game().places(),
                ObjectId(player.0),
            )
        });
        time = t;
        on_frame(&hooks, &mut client, time);
        // A minute into the world: the character stands somewhere, the objects round it known.
        if t > 60.0 && client.body.is_some() {
            break;
        }
    }
    // The data files, read off the client's thread.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let mut log = Vec::new();
    while !log.iter().any(|l: &String| l.starts_with("tables: ")) {
        assert!(
            std::time::Instant::now() < until,
            "the tables were never read"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        time += 0.05;
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
    }
    assert!(
        log.iter().any(|l| l == "tables: read from the data files"),
        "{log:?}"
    );
    assert!(client.body.is_some(), "the character stands in the world");
    // What a walk goes round: the objects the server put in the world but the player, each where
    // the server says it stands, with its body's shape read from the data files off the client's
    // thread (asked, then in once the reader is done): the Academy's doors, one open, with their
    // parts' trees, and its people with their spheres.
    {
        use dereth_client_sdk::runtime::frame_hook::Places as _;
        use dereth_navigation::{DoorState, ObstacleKind};
        let guard = hooks.lock().expect("the hooks");
        let h = guard.as_ref().expect("the hooks");
        let asked = h.game().travel_obstacles();
        let data = h
            .game()
            .game_data()
            .and_then(Result::ok)
            .expect("the game's data");
        crate::land::settled(data);
        let obstacles = h.game().travel_obstacles();
        assert!(
            obstacles.len() > asked.len(),
            "{} {}",
            asked.len(),
            obstacles.len()
        );
        let player = h.game().world().player.expect("the player");
        assert!(obstacles.iter().all(|o| o.obstacle.id != player));
        let places = h.game().places();
        for o in &obstacles {
            assert_eq!(
                places.object(o.obstacle.id),
                Some(o.obstacle.position),
                "{}",
                o.name
            );
        }
        let doors: Vec<&_> = obstacles
            .iter()
            .filter(|o| matches!(o.obstacle.kind, ObstacleKind::Door(_)))
            .collect();
        assert!(
            doors.iter().all(|d| d.obstacle.setup.caches_physics_bsp()),
            "a door's parts"
        );
        assert!(doors
            .iter()
            .any(|d| d.obstacle.kind == ObstacleKind::Door(DoorState::Open)));
        assert!(doors
            .iter()
            .any(|d| d.obstacle.kind == ObstacleKind::Door(DoorState::Closed)));
        let people: Vec<&_> = obstacles
            .iter()
            .filter(|o| o.obstacle.kind == ObstacleKind::Creature)
            .collect();
        assert!(people.iter().any(|p| p.name == "Jonathan"));
        assert!(
            people.iter().all(|p| !p.obstacle.setup.spheres.is_empty()),
            "a body's spheres"
        );
    }
    client.chat.clear();

    // The first plan reads no file on the client's thread (here, this one).
    let reads = crate::land::reads_here();
    assert!(on_line_typed(&hooks, "/route"), "{:?}", client.chat);
    let route = told(&hooks, &mut client, &mut time, "route ");
    crate::land::assert_none_read_here_since(reads);
    let mut words = route.split(' ').skip(1);
    assert_eq!(words.next(), Some("ok"), "{route}");
    let points: usize = words
        .next()
        .and_then(|n| n.parse().ok())
        .expect("its corners");
    let length: f32 = words
        .next()
        .and_then(|n| n.parse().ok())
        .expect("its length");
    assert!(points >= 2, "{route}");
    assert!(
        (11.0..40.0).contains(&length),
        "about the twelve metres there: {route}"
    );

    assert!(on_line_typed(&hooks, "/plan"));
    let plan = told(&hooks, &mut client, &mut time, "plan ");
    assert!(plan.starts_with("plan ok "), "{plan}");
    assert_ne!(plan, "plan ok 0", "a walk at least");

    assert!(on_line_typed(&hooks, "/go"));
    // Set off: planned, turned toward the way (the client turning the body while the key is
    // held, here at once), then the forward key pressed.
    const FORWARD: (u32, bool) = (0x4500_0005, true);
    const TURNS: [u32; 2] = [0x6500_000D, 0x6500_000E];
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while !client.motions.contains(&FORWARD) {
        assert!(
            std::time::Instant::now() < until,
            "never set off: {:?} {:?}",
            client.chat,
            client.motions
        );
        let turning = client
            .motions
            .iter()
            .rev()
            .find(|m| TURNS.contains(&m.0))
            .is_some_and(|m| m.1);
        if let (true, Some(mut body)) = (turning, client.body) {
            let next = hooks
                .lock()
                .expect("the hooks")
                .as_ref()
                .and_then(|h| h.game().travel().status().trip.clone())
                .and_then(|t| {
                    t.route
                        .into_iter()
                        .find(|p| minus(p.frame.origin, body.frame.origin).magnitude() > 0.5)
                });
            if let Some(next) = next {
                let way = minus(next.frame.origin, body.frame.origin);
                dereth_client_sdk::primitives::frame::set_vector_heading(&mut body.frame, way);
                client.body = Some(body);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    assert!(
        client.chat.iter().any(|l| l.starts_with("planned ")),
        "planned first: {:?}",
        client.chat
    );
    // The client walks the body there.
    let target = hooks
        .lock()
        .expect("the hooks")
        .as_ref()
        .and_then(|h| h.game().travel().status().trip.clone())
        .and_then(|t| t.target)
        .expect("where the journey goes");
    client.body = Some(target);
    let go = told(&hooks, &mut client, &mut time, "go ");
    assert_eq!(go, "go true arrived", "{:?}", client.chat);
    assert_eq!(
        client.motions.last(),
        Some(&(FORWARD.0, false)),
        "the key let go: {:?}",
        client.motions
    );
}

/// A plugin that tells, on its command, whether an object by its number is open.
fn door_reader() -> dereth_client_sdk::plugins::Package {
    let manifest = "id = \"test.doors\"\nname = \"Doors\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"world\"]\n";
    let main = "commands.add(\"dopen\", \"\", function(args)\n\
                  local o = game.world:get(tonumber(args))\n\
                  chat.print(\"dopen \" .. args .. \" \" .. tostring(o and o.open))\n\
                end)\n";
    dereth_client_sdk::plugins::Package {
        origin: "doors".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A door is open or shut as the client's own body of it is: the server tells a door's opening
/// and closing by its motion alone, and the client's animation of the door makes its body ethereal
/// and solid again. In the Training Academy a minute into a recorded session, a shut door whose
/// body the client has made ethereal is open to a journey's walk and to a plugin's read, and an
/// open one whose body it has made solid is shut; once the client's body of the first is solid
/// again, it is shut again. Nothing else of the state the server described changes.
/// Behaviour: plugins.retail.a-door-is-open-or-shut-as-the-clients-own-body-of-it-is
#[test]
fn a_door_is_open_or_shut_to_a_journey_and_a_plugin_as_the_clients_own_body_of_it_is() {
    use dereth_navigation::{DoorState, ObstacleKind};
    /// The physics state's bit for a body everything passes through.
    const ETHEREAL: u32 = 0x4;
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![door_reader()]).expect("hooks");
    state.read_tables(dereth_dat::testing::dat_dir());
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut time = 0.0;
    for b in &Corpus::shared("early-inventory-and-casting").blobs {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => on_sent(&hooks, &b.payload, t),
        }
        client.body = hooks.lock().expect("the hooks").as_ref().and_then(|h| {
            let player = h.game().world().player?;
            dereth_client_sdk::runtime::frame_hook::Places::object(
                &h.game().places(),
                ObjectId(player.0),
            )
        });
        time = t;
        on_frame(&hooks, &mut client, time);
        if t > 60.0 && client.body.is_some() {
            break;
        }
    }
    // The data files, read off the client's thread; the bodies' shapes asked for, and read.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while !take_log(&hooks).iter().any(|l| l.starts_with("tables: ")) {
        assert!(
            std::time::Instant::now() < until,
            "the tables were never read"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    // Each door the walk goes round: open or shut, and the state the model holds.
    let doors = |hooks: &Mutex<Option<Hooks>>| -> Vec<(ObjectId, DoorState, u32)> {
        let guard = hooks.lock().expect("the hooks");
        let game = guard.as_ref().expect("the hooks").game();
        game.travel_obstacles()
            .iter()
            .filter_map(|o| match o.obstacle.kind {
                ObstacleKind::Door(s) => Some((
                    o.obstacle.id,
                    s,
                    game.world().physics(o.obstacle.id).map_or(0, |p| p.state),
                )),
                _ => None,
            })
            .collect()
    };
    doors(&hooks);
    {
        let guard = hooks.lock().expect("the hooks");
        let data = guard
            .as_ref()
            .and_then(|h| h.game().game_data())
            .and_then(Result::ok)
            .expect("the game's data");
        crate::land::settled(data);
    }
    let described = doors(&hooks);
    let shut = described
        .iter()
        .find(|d| d.1 == DoorState::Closed)
        .copied()
        .expect("a shut door");
    let open = described
        .iter()
        .find(|d| d.1 == DoorState::Open)
        .copied()
        .expect("an open door");
    let door = |hooks: &Mutex<Option<Hooks>>, id: ObjectId| {
        doors(hooks)
            .into_iter()
            .find(|d| d.0 == id)
            .map(|d| (d.1, d.2))
            .expect("the door")
    };
    let read = |client: &mut Fake<'_>, time: &mut f64, id: ObjectId| -> String {
        client.chat.clear();
        assert!(on_line_typed(&hooks, &format!("/dopen {}", id.0)));
        *time += 0.05;
        on_frame(&hooks, client, *time);
        client
            .chat
            .iter()
            .find(|l| l.starts_with("dopen "))
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(
        read(&mut client, &mut time, shut.0),
        format!("dopen {} false", shut.0 .0)
    );
    assert_eq!(
        read(&mut client, &mut time, open.0),
        format!("dopen {} true", open.0 .0)
    );

    // The client's animations open the shut door and shut the open one; the server says nothing.
    client.body_states.insert(shut.0 .0, shut.2 | ETHEREAL);
    client.body_states.insert(open.0 .0, open.2 & !ETHEREAL);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    assert_eq!(
        door(&hooks, shut.0),
        (DoorState::Open, shut.2 | ETHEREAL),
        "the opened door"
    );
    assert_eq!(
        door(&hooks, open.0),
        (DoorState::Closed, open.2 & !ETHEREAL),
        "the shut door"
    );
    assert_eq!(
        read(&mut client, &mut time, shut.0),
        format!("dopen {} true", shut.0 .0)
    );
    assert_eq!(
        read(&mut client, &mut time, open.0),
        format!("dopen {} false", open.0 .0)
    );

    // The client's animation shuts the first again.
    client.body_states.insert(shut.0 .0, shut.2);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    assert_eq!(
        door(&hooks, shut.0),
        (DoorState::Closed, shut.2),
        "shut again"
    );
    assert_eq!(
        read(&mut client, &mut time, shut.0),
        format!("dopen {} false", shut.0 .0)
    );
}
