//! Behaviour: none (the client's own record of a world's places, learned from recorded sessions).

use super::*;
use crate::travel::StoreFiles;
use dereth_client_net::client_session::testing::{Corpus, Direction};
use dereth_primitives::{CellId, Frame, Quat, Vec3};
use dereth_protocol::Reader;
use std::collections::HashMap;
use std::path::PathBuf;

/// A folder of this test's own, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dereth-places-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary folder");
    dir
}

fn travel_in(dir: &std::path::Path) -> Travel {
    Travel::new(StoreFiles {
        dir: Some(dir.to_path_buf()),
        tiles: None,
        hints: None,
        prefix: String::from("navigation-"),
    })
}

fn position(cell: u32, o: Vec3) -> Position {
    Position::new(CellId(cell), Frame::new(o, Quat::IDENTITY))
}

fn dword(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
}

/// Play recording `slug` into `t` as the client would see it, in the order it arrived: each
/// object the server creates, each use the player sends, the player's own position reports and
/// the server's moves of the player, the teleports, and the house profiles. The clock is the
/// recording's own.
fn play(slug: &str, t: &mut Travel) {
    let corpus = Corpus::shared(slug);
    let mut objects: HashMap<ObjectId, PlaceSeen> = HashMap::new();
    let mut player = None;
    let mut at: Option<Position> = None;
    let mut portal_space = false;
    for b in &corpus.blobs {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: an hour of microseconds.
        let now = b.t_rel_micros as f64 / 1e6;
        let p = &b.payload;
        match (b.dir, dword(p, 0)) {
            (Direction::ServerToClient, Some(0xF746)) => player = dword(p, 4).map(ObjectId),
            (Direction::ServerToClient, Some(0xF745)) => {
                let Ok(m) = dereth_protocol::read_body::<dereth_protocol::objects::ItemCreateObject>(
                    &p[4..],
                ) else {
                    continue;
                };
                let w = &m.0.wdesc;
                let o = PlaceSeen {
                    id: m.0.id,
                    bitfield: w.bitfield,
                    item_type: w.obj_type,
                    wcid: w.wcid,
                    name: w.name.clone(),
                    at: m
                        .0
                        .physicsdesc
                        .position
                        .map(|q| position(q.objcell_id, q.frame.origin.into())),
                    useability: w.useability,
                    physics_state: m.0.physicsdesc.state,
                };
                if Some(o.id) != player {
                    t.see_object(&o);
                }
                objects.insert(o.id, o);
            }
            (Direction::ClientToServer, Some(0xF7B1)) => match dword(p, 8) {
                Some(0x0036) => {
                    let Some(o) = dword(p, 12).and_then(|id| objects.get(&ObjectId(id))) else {
                        continue;
                    };
                    if let (Some(PlaceKind::Portal), Some(position)) = (o.kind(), o.at) {
                        let sighting = PortalSighting {
                            wcid: Some(o.wcid),
                            name: o.name.clone(),
                            position,
                            shape: None,
                        };
                        t.portal_used(sighting, now);
                    }
                }
                Some(0xF753) => {
                    let mut r = Reader::body(&p[12..]);
                    if let Ok(a) = dereth_protocol::movement::AutonomousPosition::read(&mut r) {
                        at = Some(position(
                            a.position.objcell_id,
                            a.position.frame.origin.into(),
                        ));
                    }
                }
                _ => {}
            },
            (Direction::ServerToClient, Some(0xF751)) => portal_space = true,
            (Direction::ServerToClient, Some(0xF748)) => {
                let Ok(m) = dereth_protocol::read_body::<
                    dereth_protocol::movement::MovementPositionEvent,
                >(&p[4..]) else {
                    continue;
                };
                if Some(m.id) == player {
                    let o = m.position.origin;
                    at = Some(position(o.objcell_id, o.origin.into()));
                    portal_space = false;
                }
            }
            (Direction::ServerToClient, Some(0xF7B0)) if dword(p, 12) == Some(0x021D) => {
                let mut r = Reader::body(&p[16..]);
                let read =
                    <dereth_protocol::trade::HouseProfileMessage as dereth_protocol::Message>::read(
                        &mut r,
                    );
                if let Ok(m) = read {
                    if let Some(o) = objects.get(&m.covenant_crystal) {
                        let owner = (m.profile.owner.0 != 0).then_some(m.profile.name.as_str());
                        t.see_house(o, m.profile.house_type, owner);
                    }
                }
            }
            _ => continue,
        }
        if let Some(a) = &at {
            t.body_at(a, portal_space, now, "Recorded");
        }
    }
    t.save_places();
}

fn named<'a>(t: &'a Travel, kind: PlaceKind, name: &str) -> Vec<&'a KnownPlace> {
    t.places()
        .places()
        .iter()
        .filter(|p| p.kind == kind && p.name == name)
        .map(|p| &**p)
        .collect()
}

#[test]
fn a_recorded_session_teaches_its_lifestones_portals_vendors_people_and_where_its_exit_leads() {
    let dir = folder("solo");
    let mut t = travel_in(&dir);
    t.note_world("Recorded@127.0.0.1:9000");
    play("long-solo-play", &mut t);
    // The lifestones of the Academy and of Shoushi, where it sends the character.
    let stones: Vec<u32> = named(&t, PlaceKind::Lifestone, "Life Stone")
        .iter()
        .map(|p| p.at.cell.0)
        .collect();
    assert_eq!(stones, [0x7F03_0134, 0xDA55_001D], "{stones:08X?}");
    // The portals that stand where it went, and the vendors and people of the town.
    for (kind, name) in [
        (PlaceKind::Portal, "Exit to Shoushi"),
        (PlaceKind::Portal, "Mannikin Foundry Portal"),
        (PlaceKind::Portal, "Portal to Town Network"),
        (PlaceKind::Vendor, "Hau Ji Tan the Grocer"),
        (PlaceKind::Vendor, "Academy Shopkeep"),
        (PlaceKind::Npc, "Jonathan"),
        (PlaceKind::Npc, "San Ming"),
    ] {
        assert_eq!(named(&t, kind, name).len(), 1, "{name}");
    }
    let creature = t
        .places()
        .places()
        .iter()
        .filter(|p| p.name.contains("Drudge") || p.name == "Recorded")
        .count();
    assert_eq!(creature, 0, "monsters and the player are not places");
    // The exit the player walked through: learned where it leads, in Shoushi's landblock.
    let exit = t
        .store()
        .portals()
        .iter()
        .find(|e| e.name == "Exit to Shoushi")
        .expect("the exit's use learned");
    assert_eq!(exit.source, EdgeSource::Learned);
    assert_eq!(exit.from.cell.0, 0x7F03_0169);
    let to = exit.to.expect("where it leads");
    assert_eq!(to.cell.0 >> 16, 0xDA55, "Shoushi: {:08X}", to.cell.0);
    assert_eq!(
        named(&t, PlaceKind::Portal, "Exit to Shoushi")[0].to,
        Some(to),
        "the map's place knows where it leads too"
    );
    assert!(
        t.store()
            .recall_destination("Recorded", Recall::Spell(PORTAL_RECALL))
            .is_some(),
        "portal recall goes where the last portal sent the character"
    );
    // And it is kept for the world, in its own file.
    let text = std::fs::read_to_string(dir.join("navigation-places-Recorded_127_0_0_1_9000.tsv"))
        .expect("the world's places are written");
    let back = PlaceStore::from_text(&text).expect("they read back");
    let key = |p: &std::sync::Arc<KnownPlace>| (p.kind, p.name.clone(), p.at.cell, p.wcid);
    assert_eq!(
        back.places().iter().map(key).collect::<Vec<_>>(),
        t.places().places().iter().map(key).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_house_is_learned_with_its_owner_from_what_the_server_says_of_it() {
    let dir = folder("house");
    let mut t = travel_in(&dir);
    t.note_world("Recorded@127.0.0.1:9000");
    play("house-purchase-and-trade", &mut t);
    let houses = named(&t, PlaceKind::House, "Villa");
    assert_eq!(houses.len(), 1, "one villa, told of three times");
    assert_eq!(houses[0].at.cell.0, 0x9DAF_002A, "where its crystal stands");
    assert!(houses[0].owner.is_some(), "bought in the recording");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_place_learned_in_one_world_never_shows_in_another() {
    let dir = folder("worlds");
    let mut t = travel_in(&dir);
    t.note_world("First@10.0.0.1:9000");
    play("long-solo-play", &mut t);
    let first = t.places().places().len();
    assert!(first > 30, "{first} places learned in the first world");
    // Another world, even one of the same name on another server, starts with nothing.
    t.note_world("First@10.0.0.2:9000");
    assert_eq!(t.places().places().len(), 0);
    assert_eq!(t.places().world, "First@10.0.0.2:9000");
    t.see_object(&PlaceSeen {
        id: ObjectId(1),
        bitfield: 0x4014,
        item_type: 0x1000_0000,
        wcid: 509,
        name: String::from("Life Stone"),
        at: Some(position(0xA9B4_0011, Vec3::new(10.0, 10.0, 0.0))),
        useability: None,
        physics_state: 0,
    });
    t.save_places();
    // A new client, as after a restart: each world reads back only its own.
    let mut again = travel_in(&dir);
    again.note_world("First@10.0.0.1:9000");
    assert_eq!(again.places().places().len(), first);
    assert!(again
        .places()
        .places()
        .iter()
        .all(|p| p.at.cell.0 != 0xA9B4_0011));
    again.note_world("First@10.0.0.2:9000");
    assert_eq!(again.places().places().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_destroyed_portal_seen_is_no_place() {
    let dir = folder("destroyed");
    let mut t = travel_in(&dir);
    t.note_world("Server@10.0.0.1:9000");
    // Portals, as the server describes them: one that may not be used and that nothing collides
    // with, one used from a distance, and a floor that sends whoever walks onto it.
    let portal = |id: u32, name: &str, useability: u32, physics_state: u32, x: f32| PlaceSeen {
        id: ObjectId(id),
        bitfield: 0x0004_0000,
        item_type: 0x0001_0000,
        wcid: 1000 + id,
        name: name.to_owned(),
        at: Some(position(0xA9B4_0011, Vec3::new(x, 10.0, 0.0))),
        useability: Some(useability),
        physics_state,
    };
    let destroyed = portal(1, "Destroyed Portal to Zaikhal", 1, 0xC14, 10.0);
    assert_eq!(destroyed.kind(), None);
    t.see_object(&destroyed);
    t.see_object(&portal(2, "Zaikhal Portal", 0x20, 0xC0C, 20.0));
    t.see_object(&portal(3, "Portal Floor Walk", 1, 0xC0C, 30.0));
    let mut names: Vec<_> = t
        .places()
        .places()
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["Portal Floor Walk", "Zaikhal Portal"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a server publishes of its places, as Empyrean writes them: a lifestone, a person and a
/// portal with where it leads.
const PUBLISHED: &str = "dereth-places-store\t1\nworld\tServer\n\
place\tlifestone\tpublished\t509\tLife Stone\t0xA9B40011 10.000 10.000 0.000\t0\t0\t-\t-\n\
place\tnpc\tpublished\t1101\tSun Ming\t0xA9B40011 20.000 10.000 0.000\t0\t0\t-\t-\n\
place\tportal\tpublished\t1000\tPortal\t0xA9B40011 30.000 10.000 0.000\t0\t0\t-\t0x01AC0118 60.000 -50.000 0.500\n";

#[test]
fn the_places_a_server_publishes_load_under_those_seen_and_are_never_written() {
    let dir = folder("published");
    let mut t = travel_in(&dir);
    // Published before the world is known, as a host fetches it at start.
    assert_eq!(t.take_published(PUBLISHED), Ok(3));
    t.note_world("Server@10.0.0.1:9000");
    assert_eq!(t.places().places().len(), 3);
    assert!(t
        .places()
        .places()
        .iter()
        .all(|p| p.source == EdgeSource::Published));
    // The character sees the lifestone and the person, by another name, and uses the portal.
    let seen = |id: u32, bitfield: u32, item_type: u32, wcid: u32, name: &str, x: f32| PlaceSeen {
        id: ObjectId(id),
        bitfield,
        item_type,
        wcid,
        name: name.to_owned(),
        at: Some(position(0xA9B4_0011, Vec3::new(x, 10.0, 0.0))),
        useability: None,
        physics_state: 0,
    };
    t.see_object(&seen(1, 0x4014, 0x1000_0000, 509, "Life Stone", 10.5));
    t.see_object(&seen(2, 0x0004, 0x10, 1101, "San Ming", 20.5));
    let stone = &named(&t, PlaceKind::Lifestone, "Life Stone")[0];
    assert_eq!(
        stone.source,
        EdgeSource::Learned,
        "seen, it is the character's"
    );
    assert!(
        stone.first_seen > 0,
        "first seen now, not when it was told of"
    );
    assert_eq!(
        named(&t, PlaceKind::Npc, "San Ming").len(),
        1,
        "the name seen wins"
    );
    assert!(named(&t, PlaceKind::Npc, "Sun Ming").is_empty());
    // Told again, the server's names never replace what the character saw.
    assert_eq!(t.take_published(PUBLISHED), Ok(3));
    assert_eq!(named(&t, PlaceKind::Npc, "San Ming").len(), 1);
    assert_eq!(t.places().places().len(), 3);
    t.save_places();
    // Only what the character saw is written: the portal it never saw is the server's alone.
    let text = std::fs::read_to_string(dir.join("navigation-places-Server_10_0_0_1_9000.tsv"))
        .expect("the world's places are written");
    let back = PlaceStore::from_text(&text).expect("they read back");
    assert_eq!(back.places().len(), 2);
    assert!(back
        .places()
        .iter()
        .all(|p| p.source == EdgeSource::Learned));
    // A new client reads them back, and the server's again under them.
    let mut again = travel_in(&dir);
    again.note_world("Server@10.0.0.1:9000");
    assert_eq!(again.places().places().len(), 2);
    assert_eq!(again.take_published(PUBLISHED), Ok(3));
    assert_eq!(again.places().places().len(), 3);
    let portal = &named(&again, PlaceKind::Portal, "Portal")[0];
    assert_eq!(portal.source, EdgeSource::Published);
    assert_eq!(portal.to.map(|p| p.cell.0), Some(0x01AC_0118));
    assert!(again.take_published("not a store").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The era's package gives way to what the server publishes, whichever comes first, and is what
/// there is until then: a server's list with nothing in it changes nothing.
#[test]
fn the_eras_hints_give_way_to_what_the_server_publishes() {
    const PORTALS: &str = "dereth-navigation-store\t3\nworld\tServer\n\
portal\tpublished\t999\tThe Month's\t0xA9B40021 86.000 8.000 94.000\t0xC6A9000D 30.000 100.000 12.500\t0\t0\t0\t-\t-\t-\t-\t-\n";
    const ERA_PORTALS: &str = "dereth-navigation-store\t3\nworld\tEra\n\
portal\tpublished\t998\tAnother Month's\t0x12340039 191.900 0.500 10.000\t0xC6A9000D 30.000 100.000 12.500\t0\t0\t0\t-\t-\t-\t-\t-\n";
    const ERA_PLACES: &str = "dereth-places-store\t1\nworld\tEra\n\
place\tnpc\tpublished\t1102\tGone By Then\t0xA9B40011 90.000 10.000 0.000\t0\t0\t-\t-\n";
    let held = |t: &Travel| -> Vec<(String, EdgeSource)> {
        let portals = t.portals.portals().iter();
        let places = t.places().places().iter();
        portals
            .map(|e| (e.name.clone(), e.source))
            .chain(places.map(|p| (p.name.clone(), p.source)))
            .collect()
    };
    let hints = [
        ("Another Month's".to_owned(), EdgeSource::Hint),
        ("Gone By Then".to_owned(), EdgeSource::Hint),
    ];
    for published_first in [false, true] {
        let mut t = Travel::new(StoreFiles::default());
        t.note_world("Server@10.0.0.1:9000");
        if !published_first {
            t.take_hints(ERA_PORTALS).unwrap();
            t.take_hints(ERA_PLACES).unwrap();
            assert_eq!(held(&t), hints);
            t.take_published("dereth-navigation-store\t3\nworld\tServer\n")
                .unwrap();
            t.take_published("dereth-places-store\t1\nworld\tServer\n")
                .unwrap();
            assert_eq!(held(&t), hints, "nothing published, nothing let go of");
        }
        let before = (t.portals.revision(), t.places_revision());
        t.take_published(PORTALS).unwrap();
        t.take_published(PUBLISHED).unwrap();
        assert!(before.0 < t.portals.revision() && before.1 < t.places_revision());
        if published_first {
            t.take_hints(ERA_PORTALS).unwrap();
            t.take_hints(ERA_PLACES).unwrap();
        }
        let now = held(&t);
        assert_eq!(now.len(), 4, "{now:?}");
        assert!(now.iter().all(|(_, s)| *s == EdgeSource::Published));
        // Another world publishes its own or none, and the era's hints serve it again.
        t.note_world("Elsewhere@10.0.0.2:9000");
        assert_eq!(held(&t), hints);
    }
}

/// A town the content of a retail world was read to name, as a server publishes it.
const RETAIL_TOWN: &str =
    "place\ttown\tpublished\t-\tHoltburg\t0xA9B40011 40.000 10.000 0.000\t0\t0\t-\t-\n";

/// What a server publishes of a world that names its own places: they are its own names.
const OWN_NAMES: &str = "dereth-places-store\t1\nworld\tServer\nnaming\town\n\
place\ttown\tpublished\t-\tKehan\t0x76970012 54.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlifestone\tpublished\t-\tLife Stone\t0x76970012 60.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlandmark\tpublished\t-\tDrudge Windmill\t0x769C001A 94.000 38.000 74.925\t0\t0\t-\t-\n";

#[test]
fn a_server_saying_its_places_are_the_worlds_own_names_gives_the_maps_its_towns_and_landmarks() {
    use dereth_client_contract::panels::map::MapPlaceKind;
    let dir = folder("own-names");
    let mut t = travel_in(&dir);
    assert_eq!(t.published_own_places(), None, "until the server publishes");
    let retail = format!("{PUBLISHED}{RETAIL_TOWN}");
    assert_eq!(t.take_published(&retail), Ok(4));
    assert_eq!(
        t.published_own_places(),
        None,
        "a retail world's towns are no names for its maps"
    );
    assert_eq!(t.take_published(OWN_NAMES), Ok(3));
    let own = t.published_own_places().expect("the world's own names");
    let names: Vec<(MapPlaceKind, &str)> =
        own.0.iter().map(|p| (p.kind, p.name.as_str())).collect();
    assert_eq!(
        names,
        [
            (MapPlaceKind::Town, "Kehan"),
            (MapPlaceKind::Landmark, "Drudge Windmill")
        ]
    );
    t.note_world("Server@10.0.0.1:9000");
    assert_eq!(t.places().places().len(), 3, "taken in as places too");
    t.save_places();
    assert!(
        !std::fs::read_to_string(dir.join("navigation-places-Server_10_0_0_1_9000.tsv"))
            .unwrap_or_default()
            .contains("naming"),
        "what the character learned is not the server's naming"
    );
    assert_eq!(t.take_published(&retail), Ok(4));
    assert_eq!(t.published_own_places(), None, "published again without");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The world's own places document, as the server that patched the client sends it, gives the
/// maps its towns and landmarks though it says nothing of naming; text that is not a places
/// document changes nothing, and the places the server publishes are not touched.
#[test]
fn the_worlds_own_places_document_from_its_server_gives_the_maps_its_towns_and_landmarks() {
    let mut t = Travel::new(StoreFiles::default());
    let document = "dereth-places-store\t1\nworld\tNew Dereth\n\
place\ttown\tpublished\t-\tKehan\t0x76970012 54.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlifestone\tpublished\t-\tLife Stone\t0x76970012 60.000 38.000 58.350\t0\t0\t-\t-\n\
place\tlandmark\tpublished\t-\tDrudge Windmill\t0x769C001A 94.000 38.000 74.925\t0\t0\t-\t-\n";
    assert_eq!(t.take_world_places("not a places document"), None);
    assert_eq!(t.published_own_places(), None);
    assert_eq!(t.take_world_places(document), Some(2));
    let names: Vec<&str> = t
        .published_own_places()
        .expect("the world's own names")
        .0
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["Kehan", "Drudge Windmill"]);
    assert_eq!(t.take_world_places("not a places document"), None);
    assert!(t.published_own_places().is_some(), "kept");
    assert!(t.published_places.is_empty(), "nothing published");
}

/// What a server publishes is its own world's: taken before any world is noted, it is the first
/// world's; the same world noted again keeps it; another world after it has none of it, neither
/// the names for the maps nor the places.
#[test]
fn what_a_server_published_is_forgotten_when_another_world_is_noted() {
    let mut t = Travel::new(StoreFiles::default());
    assert_eq!(t.take_published(OWN_NAMES), Ok(3));
    t.note_world("New Dereth@10.0.0.1:9000");
    assert!(t.published_own_places().is_some(), "the first world's");
    assert_eq!(t.places().places().len(), 3);
    t.note_world("New Dereth@10.0.0.1:9000");
    assert!(t.published_own_places().is_some(), "kept");
    t.note_world("Retail@10.0.0.2:9000");
    assert_eq!(t.published_own_places(), None, "another world's maps");
    assert!(t.places().places().is_empty(), "and its places");
    assert_eq!(t.take_world_places(OWN_NAMES), Some(2));
    t.note_world("New Dereth@10.0.0.1:9000");
    assert_eq!(
        t.published_own_places(),
        None,
        "a world sent after is that world's"
    );
}

/// The place package of a world's era: its portals and places are taken in as hints, under what
/// the character learned there, and never written into the world's own files.
#[test]
fn an_eras_place_package_is_taken_in_under_what_play_taught_and_never_written() {
    let dir = folder("package");
    let package = dir.join("places-eor");
    std::fs::create_dir_all(&package).expect("the package's folder");
    // As `dereth-places` writes it, its knowledge said to be the server's: taken in as hints all
    // the same.
    std::fs::write(
        package.join("portals.tsv"),
        "dereth-navigation-store\t2\nworld\tDereth\n\
         portal\tpublished\t2068\tDrudge Hideout\t0xA9B30002 5.4 29.5 94.0\t0x019E0114 10.0 -40.0 0.0\t0\t0\t0\t-\t-\t-\t\n",
    )
    .expect("written");
    std::fs::write(
        package.join("places.tsv"),
        "dereth-places-store\t1\nworld\tDereth\n\
         place\ttown\thint\t-\tHoltburg\t0xA9B40019 84.0 7.1 94.0\t0\t0\t-\t-\n\
         place\tlifestone\thint\t509\tPackage's name\t0xA9B40021 30.0 30.0 94.0\t0\t0\t-\t-\n",
    )
    .expect("written");
    // What the character saw of the same lifestone, kept for the world before.
    let world = "Coldeve@127.0.0.1:9000";
    std::fs::write(
        dir.join(format!("navigation-places-{}.tsv", file_name(world))),
        "dereth-places-store\t1\nworld\tColdeve\n\
         place\tlifestone\tlearned\t509\tLife Stone\t0xA9B40021 30.0 30.0 94.0\t10\t20\t-\t-\n",
    )
    .expect("written");
    let mut t = Travel::new(StoreFiles {
        dir: Some(dir.clone()),
        tiles: None,
        hints: Some(package),
        prefix: String::from("navigation-"),
    });
    t.note_world(world);
    let portals = t.store().portals();
    assert_eq!(portals.len(), 1, "{portals:?}");
    assert_eq!(portals[0].source, EdgeSource::Hint);
    let town = named(&t, PlaceKind::Town, "Holtburg");
    assert_eq!(town.len(), 1, "the package's town");
    assert_eq!(town[0].source, EdgeSource::Hint);
    let stone = named(&t, PlaceKind::Lifestone, "Life Stone");
    assert_eq!(stone.len(), 1, "the lifestone as the character saw it");
    assert_eq!(stone[0].source, EdgeSource::Learned);
    assert!(named(&t, PlaceKind::Lifestone, "Package's name").is_empty());
    // Written back: what was learned, and nothing of the package's.
    t.places.changed = true;
    t.save_places();
    t.save_store();
    let kept =
        std::fs::read_to_string(dir.join(format!("navigation-places-{}.tsv", file_name(world))))
            .expect("the world's places");
    assert!(!kept.contains("Holtburg"), "{kept}");
    let portals_kept =
        std::fs::read_to_string(dir.join(format!("navigation-{}.tsv", file_name(world))))
            .unwrap_or_default();
    assert!(!portals_kept.contains("Drudge Hideout"), "{portals_kept}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A portal walked into, not used: the one the body stood touching as portal space began is
/// learned where it lands the character, and Portal Recall with it; one Portal Recall does not
/// return to is learned without moving Portal Recall's landing; and a teleport with a recall
/// under way, or with no portal at hand, teaches nothing.
///
/// Behaviour: plugins.nav.a-characters-recalls-are-learned-where-they-land
#[test]
fn a_portal_walked_into_is_learned_where_it_lands_and_a_no_recall_one_leaves_portal_recall() {
    let dir = folder("walked-into");
    let mut t = travel_in(&dir);
    t.note_world("Server@10.0.0.1:9000");
    let recall = Recall::Spell(super::PORTAL_RECALL);
    let portal = |name: &str, x: f32| PortalSighting {
        wcid: Some(1000),
        name: name.to_owned(),
        position: position(0xA9B4_0011, Vec3::new(x, 10.0, 0.0)),
        shape: None,
    };
    let landed = |t: &Travel, name: &str| {
        t.store()
            .portals()
            .iter()
            .find(|e| e.name == name)
            .and_then(|e| e.to)
    };
    // Walks into one, two metres from where it stood.
    let stood = position(0xA9B4_0011, Vec3::new(18.0, 10.0, 0.0));
    let there = position(0x01AC_0118, Vec3::new(60.0, -50.0, 0.5));
    let walk_in = |t: &mut Travel, p: Option<(PortalSighting, bool)>, at: f64, to: &Position| {
        t.body_moved(&stood, false, &|_| None, at);
        t.body_at(&stood, false, at, "Tester");
        t.body_moved(&stood, true, &|_| p.clone(), at + 1.0);
        t.body_at(&stood, true, at + 1.0, "Tester");
        t.body_moved(to, false, &|_| None, at + 3.0);
        t.body_at(to, false, at + 3.0, "Tester");
    };
    walk_in(
        &mut t,
        Some((portal("Zaikhal Portal", 20.0), false)),
        10.0,
        &there,
    );
    assert_eq!(landed(&t, "Zaikhal Portal"), Some(there));
    assert_eq!(t.store().recall_destination("Tester", recall), Some(there));
    // One Portal Recall does not return to: learned, Portal Recall left where it was.
    let beyond = position(0x01AD_0110, Vec3::new(10.0, -10.0, 0.0));
    walk_in(
        &mut t,
        Some((portal("Arena Portal", 20.5), true)),
        20.0,
        &beyond,
    );
    assert_eq!(landed(&t, "Arena Portal"), Some(beyond));
    assert_eq!(t.store().recall_destination("Tester", recall), Some(there));
    // A recall under way as portal space begins is the recall's, not a portal's.
    let elsewhere = position(0x01AE_0110, Vec3::new(10.0, -10.0, 0.0));
    t.recall_used(Recall::Lifestone, 30.0);
    walk_in(
        &mut t,
        Some((portal("Holtburg Portal", 19.0), false)),
        30.0,
        &elsewhere,
    );
    assert_eq!(landed(&t, "Holtburg Portal"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two clients in one process that are sent the same list hold its places once, and what one of
/// them learns of a place is its own.
///
/// Behaviour: none (tooling: what several sessions in one program hold in common)
#[test]
fn two_clients_hold_a_published_place_once_and_learn_of_it_apart() {
    let text = "dereth-places-store\t1\nworld\tShared\n\
place\tlifestone\tpublished\t509\tLife Stone\t0xA9B40011 10.000 10.000 0.000\t0\t0\t-\t-\n\
place\tportal\tpublished\t2068\tDrudge Hideout\t0xA9B30002 5.400 29.500 94.000\t0\t0\t-\t-\n";
    let client = || {
        let mut t = Travel::new(StoreFiles::default());
        t.note_world("Shared@10.0.0.1:9000");
        assert_eq!(t.take_published(text), Ok(2));
        t
    };
    let (mut one, other) = (client(), client());
    let same = |a: &Travel, b: &Travel, i: usize| {
        std::sync::Arc::ptr_eq(&a.places().places()[i], &b.places().places()[i])
    };
    assert!(same(&one, &other, 0) && same(&one, &other, 1));

    let mut seen = KnownPlace::clone(&one.places().places()[0]);
    seen.source = EdgeSource::Learned;
    seen.name = "Holtburg's stone".into();
    assert!(std::sync::Arc::make_mut(&mut one.places.store).see(seen));
    assert_eq!(one.places().places()[0].name, "Holtburg's stone");
    assert_eq!(other.places().places()[0].name, "Life Stone");
    assert!(same(&one, &other, 1), "the rest is still held once");
}
