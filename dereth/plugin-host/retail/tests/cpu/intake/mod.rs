//! Behaviour: none (the host's intake of the client's messages: Dereth's own session reads them, and its rules are pinned where it is tested)
//!
//! Recorded sessions' messages, handed over whole and in order as the client queues them, reach
//! the host's session: the account's characters are the ones the server listed, names as listed.

use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::runtime::frame_hook::SessionPhase;
use std::sync::Mutex;

use dereth_plugin_host_retail::game::Game;
use dereth_plugin_host_retail::hooks::{
    message_line, on_frame, on_message, take_log, Hooks, LOG_MESSAGES_FOR,
};
use dereth_plugin_host_retail::table::Table;

use crate::common::{character_set, Fake};

/// Recorded sessions, each with the characters its server listed, as listed (an administrator's
/// with its leading `+`).
const SESSIONS: &[(&str, &[&str])] = &[
    (
        "long-solo-play",
        &[
            "+Brann",
            "+Aldis",
            "+Aren",
            "+Aldemere",
            "+Aldwyne",
            "+Aldric",
        ],
    ),
    ("melee-attack-run", &["+Dorsvane"]),
];

#[test]
fn a_recorded_sessions_character_list_reaches_the_host_as_the_server_listed_it() {
    for &(name, listed) in SESSIONS {
        let mut game = Game::new();
        for b in &Corpus::shared(name).blobs {
            if b.dir != Direction::ServerToClient {
                continue;
            }
            game.received(&b.payload);
            #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
            let now = b.t_rel_micros as f64 / 1e6;
            game.apply(now);
            if game.facts().phase == SessionPhase::CharacterSelect {
                break;
            }
        }
        let names: Vec<&str> = game
            .facts()
            .characters
            .iter()
            .map(|(_, n)| n.as_str())
            .collect();
        assert_eq!(names, listed, "{name}");
        assert_eq!(game.facts().phase, SessionPhase::CharacterSelect, "{name}");
    }
}

/// The host's log tells the session's phase and the account's character list, names only; where
/// a live run asks for the messages, it tells the first seconds' messages too, by type and length
/// and never their bytes, and without that it tells none.
#[test]
fn the_hosts_log_tells_the_phase_and_the_list_and_the_messages_only_when_asked_never_their_bytes() {
    let table = Table::built_in().expect("the table");
    let list = character_set(&[(0x5000_0001, "+Kestrel")]);
    // A player's start: the phase and the list, and no message.
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut client = Fake::new(&hooks);
    on_frame(&hooks, &mut client, 0.0);
    on_message(&hooks, &list);
    on_frame(&hooks, &mut client, 1.0);
    let log = take_log(&hooks);
    assert!(log.contains(&"characters: +Kestrel".to_owned()), "{log:?}");
    assert!(log.iter().all(|l| !l.starts_with("message")), "{log:?}");
    // A live run's, with the messages asked for.
    let mut state = crate::common::hooks(&table, None).expect("hooks");
    state.log_messages(true);
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    on_frame(&hooks, &mut client, 0.0);
    on_message(&hooks, &list);
    on_frame(&hooks, &mut client, 1.0);
    let log = take_log(&hooks);
    assert!(
        log.contains(&format!("message F658, {} bytes", list.len())),
        "{log:?}"
    );
    assert!(
        log.contains(&"session: character_select".to_owned()),
        "{log:?}"
    );
    assert!(log.contains(&"characters: +Kestrel".to_owned()), "{log:?}");
    assert!(
        !log.iter().any(|l| l.contains("5000")),
        "no bytes in the log: {log:?}"
    );
    // A game event is told by its own type too.
    let mut event = vec![0xB0, 0xF7, 0, 0];
    event.extend([0; 8]);
    event.extend(0x02CD_u32.to_le_bytes());
    assert_eq!(message_line(&event), "message F7B0 event 02CD, 16 bytes");
    // After the first seconds, no message is logged; the phase and the list still are.
    on_frame(&hooks, &mut client, LOG_MESSAGES_FOR + 1.0);
    let _ = take_log(&hooks);
    on_message(&hooks, &list);
    on_frame(&hooks, &mut client, LOG_MESSAGES_FOR + 2.0);
    assert!(take_log(&hooks).iter().all(|l| !l.starts_with("message ")));
}

/// A folder of this test's own under the system's temporary folder, empty, and removed with
/// everything in it when the test ends, passed or failed.
fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-places-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    Scratch(dir)
}

/// A test's scratch folder, removed when dropped.
struct Scratch(std::path::PathBuf);

impl std::ops::Deref for Scratch {
    type Target = std::path::PathBuf;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A plugin that tells the places the client knows on a command, each with its kind and where
/// the knowledge came from.
fn placer() -> dereth_client_sdk::plugins::Package {
    let manifest = "id = \"test.placer\"\nname = \"Placer\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    contexts = [\"pregame\", \"world\"]\n";
    let main = "commands.add(\"places\", \"\", function()\n\
                  local all = nav.known_places()\n\
                  chat.print(\"places \" .. #all)\n\
                  for _, p in ipairs(all) do chat.print(\"place \" .. p.kind .. \" \" .. p.source .. \" \" .. p.name) end\n\
                end)\n";
    dereth_client_sdk::plugins::Package {
        origin: "placer".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// In the retail client the plugins know the world's places as Dereth's own client learns them:
/// replayed, a recorded session's lifestones, vendors and people the server put in the world reach
/// a plugin's `nav.known_places` as learned, and they are kept in the host's settings folder under
/// the world's name and the server, read back by the next start.
/// Behaviour: plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client
#[test]
fn the_places_the_server_shows_are_learned_kept_for_the_world_and_read_back() {
    use dereth_client_sdk::primitives::ObjectId;
    use dereth_plugin_host_retail::hooks::{on_line_typed, on_sent};
    use dereth_plugin_host_retail::travel::RetailTravel;
    let dir = scratch("learned");
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![placer()]).expect("hooks");
    state.keep_travel(
        Some(dir.clone()),
        None,
        Some("127.0.0.1:9000".to_owned()),
        None,
    );
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(crate::common::screen(&table, "in_world"));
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
    }
    let log = take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("travel: the world ") && l.contains("@127.0.0.1:9000")),
        "{log:?}"
    );
    client.chat.clear();
    assert!(on_line_typed(&hooks, "/places"));
    on_frame(&hooks, &mut client, time + 0.1);
    let count = client
        .chat
        .iter()
        .find_map(|l| l.strip_prefix("places "))
        .and_then(|n| n.parse::<usize>().ok())
        .expect("the plugin told the places");
    assert!(count > 0, "{:?}", client.chat);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l.starts_with("place ") && l.contains(" learned ")),
        "{:?}",
        client.chat
    );
    // Kept under the world's name and the server, and read back by the next start.
    let world = hooks
        .lock()
        .expect("the hooks")
        .as_ref()
        .and_then(|h| h.game().world_name().map(str::to_owned))
        .expect("the world's name");
    drop(hooks);
    let file = dir.join(format!(
        "navigation-places-{}.tsv",
        dereth_client_sdk::runtime::travel::file_name(&format!("{world}@127.0.0.1:9000"))
    ));
    assert!(file.is_file(), "{}", file.display());
    let mut next = RetailTravel::new(
        RetailTravel::files(Some(dir.clone()), None),
        Some("127.0.0.1:9000".to_owned()),
    );
    next.step(
        Some(&world),
        &dereth_client_sdk::model::World::default(),
        &Nowhere,
        false,
        0.0,
    );
    assert_eq!(next.places().map(|p| p.places().len()), Some(count));
}

/// Where nothing stands: a world read before the character is in it.
struct Nowhere;

impl dereth_client_sdk::runtime::frame_hook::Places for Nowhere {
    fn player(&self) -> Option<dereth_client_sdk::primitives::Position> {
        None
    }
    fn object(
        &self,
        _id: dereth_client_sdk::primitives::ObjectId,
    ) -> Option<dereth_client_sdk::primitives::Position> {
        None
    }
    fn autorun(&self) -> bool {
        false
    }
}

/// The era's place package (`--nav-hints`) comes in under the places the character saw, a town of
/// it as a hint, for the world the client is in; what the world publishes takes its place, for the
/// era's may name what the world does not have. The travel's portal knowledge is there for the
/// world too. With neither, nothing is known before the character sees it.
/// Behaviour: plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client
#[test]
fn the_eras_places_are_known_from_the_start_until_the_world_publishes_its_own() {
    use dereth_navigation::{EdgeSource, KnownPlace, PlaceKind, PlaceStore};
    use dereth_plugin_host_retail::travel::RetailTravel;
    let town = |name: &str, source: EdgeSource, cell: u32| KnownPlace {
        kind: PlaceKind::Town,
        source,
        wcid: None,
        name: name.to_owned(),
        at: dereth_client_sdk::primitives::Position::new(
            dereth_client_sdk::primitives::CellId(cell),
            dereth_client_sdk::primitives::Frame::default(),
        ),
        first_seen: 0,
        last_seen: 0,
        owner: None,
        to: None,
    };
    let hints = scratch("hints");
    let mut package = PlaceStore::new("the era");
    package.merge([town("Holtburg", EdgeSource::Learned, 0xA9B4_0021)]);
    std::fs::write(hints.join("places.tsv"), package.to_text()).expect("the package's places");
    let mut published = PlaceStore::new("Server");
    published.merge([town("Arwic", EdgeSource::Published, 0xC6A9_0001)]);
    let known = |t: &RetailTravel| -> Vec<(String, EdgeSource)> {
        let places = t.places().expect("the world's places");
        assert_eq!(places.world, "Server@127.0.0.1:9000");
        let all = places.places().iter();
        all.map(|p| (p.name.clone(), p.source)).collect()
    };
    let step = |t: &mut RetailTravel| {
        t.step(
            Some("Server"),
            &dereth_client_sdk::model::World::default(),
            &Nowhere,
            false,
            0.0,
        );
    };
    let mut t = RetailTravel::new(
        RetailTravel::files(None, Some(hints.clone())),
        Some("127.0.0.1:9000".to_owned()),
    );
    step(&mut t);
    assert_eq!(known(&t), [("Holtburg".to_owned(), EdgeSource::Hint)]);
    t.published(&published.to_text());
    t.published("not a document");
    step(&mut t);
    assert_eq!(known(&t), [("Arwic".to_owned(), EdgeSource::Published)]);
    assert!(t
        .store()
        .is_some_and(|s| s.world == "Server@127.0.0.1:9000"));
    let told = t.take_told();
    assert!(
        told.iter()
            .any(|l| l == "travel: the world publishes 1 of its portals or places"),
        "{told:?}"
    );
    assert!(
        told.iter()
            .any(|l| l.starts_with("travel: a published document does not read")),
        "{told:?}"
    );
    // With neither, nothing.
    let mut bare = RetailTravel::new(RetailTravel::files(None, None), None);
    bare.step(
        Some("Server"),
        &dereth_client_sdk::model::World::default(),
        &Nowhere,
        false,
        0.0,
    );
    assert_eq!(bare.places().map(|p| p.places().len()), Some(0));
    assert_eq!(bare.places().map(|p| p.world.as_str()), Some("Server"));
}

/// Without `--nav-hints`, the era's places are the newest end-of-retail package the launcher
/// built in its data folder: the one whose places were written last; another era's is not taken.
/// Behaviour: plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client
#[test]
fn without_a_package_named_the_launchers_newest_end_of_retail_package_is_taken() {
    use dereth_plugin_host_retail::travel::launcher_hints;
    let data = scratch("launcher");
    assert_eq!(launcher_hints(&data), None);
    let root = data.join("Dereth").join("launcher").join("places");
    // Each written at its own time, an hour apart, the other era's last.
    for (k, name) in (1u64..).zip(["eor-older", "eor-newer", "launch-newest"]) {
        std::fs::create_dir_all(root.join(name)).expect("a package");
        let places = root.join(name).join("places.tsv");
        std::fs::write(&places, "").expect("its places");
        std::fs::File::options()
            .write(true)
            .open(&places)
            .and_then(|f| {
                f.set_modified(
                    std::time::SystemTime::UNIX_EPOCH
                        + std::time::Duration::from_secs(1_700_000_000 + k * 3600),
                )
            })
            .expect("its time set");
    }
    assert_eq!(launcher_hints(&data), Some(root.join("eor-newer")));
}

/// The uses, casts and recalls the client sends are what the travel learns portals, lifestones
/// and recalls from: each decoded as the request it is; anything else is not kept.
/// Behaviour: plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client
#[test]
fn the_clients_uses_and_casts_are_read_for_the_travel() {
    use dereth_client_sdk::model::Request;
    use dereth_client_sdk::primitives::ObjectId;
    use dereth_client_sdk::protocol::actions::pack_action;
    use dereth_client_sdk::protocol::items::InventoryUseEvent;
    use dereth_plugin_host_retail::travel::learned_from;
    let used = pack_action(
        7,
        &InventoryUseEvent {
            object: ObjectId(0x7000_0001),
        },
    )
    .expect("a use encodes");
    assert_eq!(
        learned_from(&used),
        Some(Request::UseEvent(InventoryUseEvent {
            object: ObjectId(0x7000_0001)
        }))
    );
    let talked = pack_action(
        8,
        &dereth_client_sdk::protocol::social::FellowshipQuitRequest { disband: 0 },
    )
    .expect("a quit encodes");
    assert_eq!(learned_from(&talked), None);
}
