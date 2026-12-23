//! Plugins over the retail data files: what a plugin reads of the game's own data for its maps.
//!
//! `ALL` is this file's own list, concatenated with the other subjects' in `census.rs`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dereth_dat::RetailDatStore;
use dereth_plugin_host::Package;
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::PluginRun;

dereth_testkit::scenarios! {
    scenario_the_tank_maps_a_patrol_of_connected_dungeon_rooms => the_tank_maps_a_patrol_of_connected_dungeon_rooms ["plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms"],
    scenario_a_plugin_reads_a_landblock_and_a_dungeon_cell_of_the_game_data => a_plugin_reads_a_landblock_and_a_dungeon_cell_of_the_game_data ["plugins.data.a-plugin-reads-a-landblock-and-a-dungeon-cell-of-the-game-data"],
    scenario_the_navigator_maps_the_dungeon_floor_around_the_character => the_navigator_maps_the_dungeon_floor_around_the_character ["plugins.samples.the-navigator-maps-the-dungeon-floor-around-the-character"],
    scenario_the_dungeon_map_names_the_dungeon_marks_its_portals_and_zooms_and_pans => the_dungeon_map_names_the_dungeon_marks_its_portals_and_zooms_and_pans ["plugins.samples.the-navigator-names-and-marks-the-dungeon-map-which-zooms-and-pans"],
}

/// The retail data files, as the plugin host reads them.
#[derive(Debug)]
struct Store(Arc<RetailDatStore>);

impl dereth_plugin_host::gamedata::PluginGameData for Store {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.0.read_cell(dereth_primitives::DataId(id)).ok()
    }
    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.0.read_portal(dereth_primitives::DataId(id)).ok()
    }
}

/// First access to each record schedules it, as in a client with background data reads.
#[derive(Debug)]
struct ColdStore {
    store: Store,
    hold: Arc<AtomicBool>,
    asked: std::cell::RefCell<std::collections::BTreeSet<u32>>,
}

impl ColdStore {
    fn new(store: Store) -> Self {
        Self {
            store,
            hold: Arc::default(),
            asked: std::cell::RefCell::default(),
        }
    }
}

impl dereth_plugin_host::gamedata::PluginGameData for ColdStore {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.store.read_cell(id)
    }
    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.store.read_portal(id)
    }
    fn cell_now(&self, id: u32, now: f64) -> dereth_plugin_host::gamedata::Read {
        if self.hold.load(Ordering::Relaxed) || self.asked.borrow_mut().insert(id) {
            dereth_plugin_host::gamedata::Read::Pending
        } else {
            self.store.cell_now(id, now)
        }
    }
}

/// Holtburg's landblock (`0xA9B4`): heights in metres on its 9 by 9 vertices, buildings and the
/// cells inside them; a dungeon's first cell (`0x01A40100`): its portals to the cells beside it,
/// the cells seen from it, its floor's outline and its box.
fn a_plugin_reads_a_landblock_and_a_dungeon_cell_of_the_game_data() {
    let dir = dereth_dat::testing::dat_dir();
    let store = Arc::new(RetailDatStore::open_dir(&dir).unwrap_or_else(|e| {
        panic!(
            "this scenario needs the retail dats under $DERETH_TEST_DAT_DIR ({}): {e}",
            dir.display()
        )
    }));
    let main = r#"
local lb = game.data.landblock(0xA9B4)
local hmin, hmax = math.huge, -math.huge
for _, h in ipairs(lb.heights) do
	hmin, hmax = math.min(hmin, h), math.max(hmax, h)
end
print("landblock", #lb.heights, #lb.terrain, lb.buildings > 0, #lb.cells > 0, hmax > hmin)
local d = game.data.landblock(0x01A4)
local c = game.data.cell(d.cells[1])
local floor = 0
for _, p in ipairs(c.floor) do
	floor = floor + #p
end
print("cell", string.format("0x%08X", c.id), #c.portals > 0, #c.visible > 0, floor > 0,
	c.bounds.max.x > c.bounds.min.x)
print("none", game.data.landblock(0xFFFF) == nil, game.data.cell(0x01A4FFF0) == nil)
"#;
    let package = Package {
        origin: "maps".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.maps\"\nname = \"Maps\"\nversion = \"1.0.0\"\napi = \"0.6\"\ncontexts = [\"pregame\", \"world\"]\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let mut run = PluginRun::new().with_game_data(Box::new(Store(store)));
    run.load(package);
    run.frame();
    assert_eq!(
        run.console("test.maps"),
        [
            "landblock\t81\t81\ttrue\ttrue\ttrue",
            "cell\t0x01A40100\ttrue\ttrue\ttrue\ttrue",
            "none\ttrue\ttrue",
        ]
    );
    note_asserted("plugins.data.a-plugin-reads-a-landblock-and-a-dungeon-cell-of-the-game-data");
}

fn store_again() -> Store {
    Store(retail_store())
}

/// The edges of a dungeon's floors at the height of `room`'s place (within 3 m) that no other
/// floor of that level shares, with an end within 160 pixels (3 a meter) of the place: the outline
/// a map of the level around a character standing there shows, at most 900 of them.
/// The edges the Navigator's map draws around a character standing in `room`: the outline of the
/// floors of the cells on its level (it stands within a cell's height, or the cell's floor is within
/// 2 m of its feet), and the outline of the cells within 8 m above or below that are not, each the
/// edges no other floor of its own set shares, that reach the 320-pixel view at 3 pixels a meter.
fn outline_in_view(store: &Store, landblock: u32, room: &dereth_plugin_api::Value) -> usize {
    let level = outline_of(store, landblock, room, true);
    let near = outline_of(store, landblock, room, false);
    (level + near).min(900)
}

/// The edges of one of the two sets of [`outline_in_view`]: its level's with `level`, else the
/// levels near it.
fn outline_of(
    store: &Store,
    landblock: u32,
    room: &dereth_plugin_api::Value,
    level: bool,
) -> usize {
    use std::collections::BTreeMap;
    type Edge = ((i64, i64), (i64, i64));
    let num = |v: &dereth_plugin_api::Value| v.as_f64().unwrap_or_default();
    let block = dereth_plugin_host::gamedata::landblock(store, landblock);
    let at = room.get("position");
    let (x0, y0, z0) = (num(at.get("x")), num(at.get("y")), num(at.get("z")));
    let key = |x: f64, y: f64| {
        (
            dereth_primitives::num::to_i64_f64((x * 10.0 + 0.5).floor()),
            dereth_primitives::num::to_i64_f64((y * 10.0 + 0.5).floor()),
        )
    };
    let mut edges: BTreeMap<Edge, (usize, [f64; 4])> = BTreeMap::new();
    for id in block.get("cells").as_list().unwrap_or_default() {
        let id = id
            .as_i64()
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or_default();
        let cell = dereth_plugin_host::gamedata::cell(store, id);
        let (Some(floor_z), Some(top_z)) = (
            cell.get("bounds").get("min").get("z").as_f64(),
            cell.get("bounds").get("max").get("z").as_f64(),
        ) else {
            continue;
        };
        let on_level = (z0 >= floor_z - 0.5 && z0 <= top_z) || (floor_z - z0).abs() <= 2.0;
        let keep = if level {
            on_level
        } else {
            !on_level && (floor_z - z0).abs() <= 8.0
        };
        if !keep {
            continue;
        }
        for poly in cell.get("floor").as_list().unwrap_or_default() {
            let pts = poly.as_list().unwrap_or_default();
            for i in 0..pts.len() {
                let (a, b) = (&pts[i], &pts[(i + 1) % pts.len()]);
                let (ax, ay, bx, by) = (
                    num(a.get("x")),
                    num(a.get("y")),
                    num(b.get("x")),
                    num(b.get("y")),
                );
                let (ka, kb) = (key(ax, ay), key(bx, by));
                let k = if ka <= kb { (ka, kb) } else { (kb, ka) };
                edges.entry(k).or_insert((0, [ax, ay, bx, by])).0 += 1;
            }
        }
    }
    let seen = |x: f64, y: f64| {
        let (px, py) = (160.0 + (x - x0) * 3.0, 160.0 - (y - y0) * 3.0);
        (0.0..=320.0).contains(&px) && (0.0..=320.0).contains(&py)
    };
    edges
        .values()
        .filter(|(n, [ax, ay, bx, by])| *n == 1 && (seen(*ax, *ay) || seen(*bx, *by)))
        .count()
}

fn retail_store() -> Arc<RetailDatStore> {
    let dir = dereth_dat::testing::dat_dir();
    Arc::new(RetailDatStore::open_dir(&dir).unwrap_or_else(|e| {
        panic!(
            "this scenario needs the retail dats under $DERETH_TEST_DAT_DIR ({}): {e}",
            dir.display()
        )
    }))
}

/// The Navigator sample's map: carried into a dungeon (`0x01A4`, its first room) by a portal, the
/// window's Map page reads the dungeon's rooms a few at a time and draws the outline of the floors
/// at the character's level around it, and dim the levels just above and below, with the
/// character's dot, on a canvas within its limit that fits the map's window.
fn the_navigator_maps_the_dungeon_floor_around_the_character() {
    use dereth_plugin_api::Value;
    const ID: &str = "network.dereth.navigator";
    let store = retail_store();
    let room = dereth_plugin_host::gamedata::cell(&Store(store.clone()), 0x01A4_0100);
    let at = room.get("position");
    let inside = dereth_plugin_host::places::from_value(
        &Value::map()
            .with("cell", 0x01A4_0100_u32)
            .with("x", at.get("x").as_f64().expect("the room's place"))
            .with("y", at.get("y").as_f64().expect("the room's place"))
            .with("z", at.get("z").as_f64().expect("the room's place")),
    )
    .expect("a cell place");
    let mut run =
        PluginRun::on_a_work_clock(3.0).with_game_data(Box::new(ColdStore::new(Store(store))));
    run.load(dereth_testkit::plugins::read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/navigator"),
    ));
    run.scripted_world("Tester", Vec::new());
    run.scripted_portals(
        &[dereth_testkit::scripted_travel::ScriptedPortal {
            name: "Mite Hole".into(),
            class: 2070,
            at: dereth_plugin_host::places::from_coords(42.2, 33.85, 0.0).expect("on the map"),
            to: inside,
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }],
        Vec::new(),
    );
    run.advance(0.5);
    run.type_line("/nav travel portal Mite Hole");
    run.advance(8.0);
    assert!(
        run.player_place().is_none(),
        "in the dungeon: {:?}",
        run.moves()
    );
    run.type_line("/nav");
    run.advance(0.5);
    // Indoors, the Dungeon Map button is up, and opens the map in a window of its own.
    run.click(ID, "main.dungeon");
    assert!(
        run.host().window(ID, "dungeon").is_some_and(|w| w.open),
        "the dungeon map's window"
    );
    run.advance(20.0);
    // Its map fits its window: drawn as large as the room the window gives it.
    let layout = run.layout_dump();
    assert!(
        layout
            .lines()
            .any(|l| l.trim_start().starts_with("canvas #map") && l.contains(" drawn=")),
        "{layout}"
    );
    let dump = run.ui_dump();
    let canvas = dump
        .lines()
        .find(|l| l.trim_start().starts_with("canvas #map"))
        .expect("the map's canvas");
    let lines = canvas.matches("\"line\"").count();
    // One of the lines is the character's heading; the rest are the outlines.
    let expected = outline_in_view(&store_again(), 0x01A4, &room);
    assert!(
        expected > 10 && lines == expected + 1,
        "the floors' outlines at and near the character's level around it: {lines} lines drawn, \
         {expected} edges of the floors that no other floor of their level shares reach the \
         view:\n{canvas}"
    );
    assert!(
        canvas.contains("\"circle\""),
        "the character's dot:\n{canvas}"
    );
    // A monster a few meters off in the room, and the Navigator pointed at it: its dot, the
    // target's ring and the way there are drawn too, and the floors are still all there.
    let mut mite = inside;
    mite.frame.origin.x += 4.0;
    run.spawn(vec![dereth_testkit::plugins::ScriptedObject {
        id: 0x8000_0F01,
        name: "Mite".into(),
        obj_type: dereth_rules::weenie::item_type::CREATURE,
        bitfield: dereth_rules::weenie::bitfield::ATTACKABLE,
        ..Default::default()
    }]);
    run.place_object_at(0x8000_0F01, mite);
    run.type_line("/nav obj Mite");
    run.advance(5.0);
    let dump_after = run.ui_dump();
    let pointed = dump_after
        .lines()
        .find(|l| l.trim_start().starts_with("canvas #map"))
        .expect("the map's canvas");
    assert!(
        pointed.matches("\"circle\"").count() >= 3,
        "the character, the monster and the target, each a circle:\n{pointed}"
    );
    assert!(
        pointed.matches("\"line\"").count() >= expected + 2,
        "the outlines, the heading and the way to the monster:\n{pointed}"
    );
    // Every room read: no bar of how much is built, and the dungeon named by the portal into it.
    assert!(
        !canvas.contains("Building...") && canvas.contains("\"text\":\"Mite Hole\""),
        "built, and named:\n{canvas}"
    );
    // Leave room for the floor plan even when a crowd would fill the canvas.
    let ids = 0x8000_1000..0x8000_1000 + 650_u32;
    run.spawn(
        ids.clone()
            .map(|id| dereth_testkit::plugins::ScriptedObject {
                id,
                name: "Mite".into(),
                obj_type: dereth_rules::weenie::item_type::CREATURE,
                bitfield: dereth_rules::weenie::bitfield::ATTACKABLE,
                ..Default::default()
            })
            .collect(),
    );
    for id in ids {
        run.place_object_at(id, mite);
    }
    run.advance(1.0);
    assert_eq!(run.status(ID), "running", "{:?}", run.console(ID));
    let crowded = map_canvas(&run.ui_dump());
    assert_eq!(crowded.matches("#FF4040").count(), 256);
    assert!(crowded.matches("\"line\"").count() >= expected + 2);
    assert!(!run.console(ID).iter().any(|l| l.contains("time budget")));
    note_asserted("plugins.samples.the-navigator-maps-the-dungeon-floor-around-the-character");
}

/// The map's canvas line in a dump of the plugin windows.
fn map_canvas(dump: &str) -> String {
    dump.lines()
        .find(|l| l.trim_start().starts_with("canvas #map"))
        .expect("the map's canvas")
        .to_owned()
}

/// The Navigator's dungeon map in Tusker Abode (`0x5C45`), gone into by the portal the world's
/// places name "Tusker Abode" (the Facility Hub's portal of the same name sends outdoors, and names
/// nothing): while the dungeon is read a bar says how much is built; once built the map is named
/// "Tusker Abode", the drop point is marked where the character stands, and the dungeon's way out
/// ("Surface", some 280 meters west) is out of view until the wheel zooms the map out and a drag
/// moves it there; Reset brings the view back to the character.
fn the_dungeon_map_names_the_dungeon_marks_its_portals_and_zooms_and_pans() {
    const ID: &str = "network.dereth.navigator";
    let at = |cell: u32, x: f64, y: f64, z: f64| {
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", cell)
                .with("x", x)
                .with("y", y)
                .with("z", z),
        )
        .expect("a place")
    };
    let portal =
        |name: &str, class: u32, from, to| dereth_testkit::scripted_travel::ScriptedPortal {
            name: name.into(),
            class,
            at: from,
            to,
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        };
    let mut run = PluginRun::new().with_game_data(Box::new(Store(retail_store())));
    run.load(dereth_testkit::plugins::read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/navigator"),
    ));
    run.scripted_world("Tester", Vec::new());
    run.scripted_portals(
        &[
            portal(
                "Tusker Abode",
                22654,
                dereth_plugin_host::places::from_coords(42.2, 33.85, 0.0).expect("on the map"),
                at(0x5C45_0384, 325.98, -99.593, 0.005),
            ),
            portal(
                "Surface",
                22655,
                at(0x5C45_0150, 46.951, -76.496, -11.995),
                at(0xF67B_000C, 37.096, 94.624, -0.095),
            ),
            portal(
                "Tusker Abode",
                42175,
                at(0x8A02_0123, 88.309, -48.327, -12.05),
                at(0xF67B_000C, 26.259, 84.692, -0.095),
            ),
        ],
        Vec::new(),
    );
    run.advance(0.5);
    // Into it by the dungeon found by its name.
    run.type_line("/nav nearest dungeon");
    run.type_line("/nav go");
    run.advance(8.0);
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Nav] Arrived at Tusker Abode."),
        "{:?}",
        run.printed()
    );
    run.type_line("/nav");
    run.advance(0.5);
    run.click(ID, "main.dungeon");
    run.advance(1.0);
    let building = map_canvas(&run.ui_dump());
    assert!(
        building.contains("\"text\":\"Building...\"") && building.contains("\"op\":\"rect\""),
        "the bar while the dungeon is read:\n{building}"
    );
    run.advance(60.0);
    let built = map_canvas(&run.ui_dump());
    assert!(!built.contains("Building..."), "built:\n{built}");
    assert!(
        built.contains("\"text\":\"Tusker Abode\"") && !built.contains("0x5C45"),
        "named by the portal into it:\n{built}"
    );
    assert!(
        built.contains("\"text\":\"Drop point\"") && !built.contains("Surface"),
        "the drop point in view, the way out not:\n{built}"
    );
    let dump = run.ui_dump();
    assert!(
        dump.lines()
            .any(|l| l.contains("button #map_reset") && l.contains("text=\"Reset\"")),
        "{dump}"
    );
    // Zoomed out as far as it goes, then dragged right: the way out comes into view.
    run.canvas(ID, "dungeon.map", [160.0, 160.0, -12.0, 0.0, 0.0]);
    run.advance(0.5);
    run.canvas(ID, "dungeon.map", [160.0, 160.0, 0.0, 150.0, 0.0]);
    run.advance(0.5);
    let moved = map_canvas(&run.ui_dump());
    assert!(
        moved.contains("\"text\":\"Surface\""),
        "the way out, zoomed out and moved to:\n{moved}"
    );
    run.click(ID, "dungeon.map_reset");
    run.advance(0.5);
    let reset = map_canvas(&run.ui_dump());
    assert_eq!(reset, built, "Reset brings the view back");
    note_asserted(
        "plugins.samples.the-navigator-names-and-marks-the-dungeon-map-which-zooms-and-pans",
    );
}

// The scripted character walks on a flat floor. Check sustained progress before
// explicitly moving it outdoors to test the patrol boundary.
fn assert_patrolling(run: &mut PluginRun) {
    run.type_line("/tank status");
    let status = run.printed().last().expect("patrol status").to_owned();
    let reached = status
        .split(", ")
        .find_map(|part| part.strip_suffix(" waypoints"))
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    assert!(
        reached >= 3 && status.contains("0 waypoints skipped") && !status.contains("Stopped"),
        "{status} {:?}",
        run.console("network.dereth.tank")
    );
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn dungeon_landings_give_closed_patrols_through_adjoining_rooms_on_a_work_budget() {
    use dereth_plugin_api::Value;
    use dereth_plugin_host::{gamedata::cell, PluginFiles};
    use std::collections::{BTreeMap, BTreeSet};
    let store = store_again();
    const ID: &str = "network.dereth.tank";
    for (landing, x, y, z) in [
        (0x01F8_01D4_u32, 6.1, -101.6, 0.0), // Mite Maze
        (0x01EF_03DD, 67.5, -69.8, 0.0),     // Arwic Mines
        (0x018D_01C5, 60.0, -20.0, -17.995), // Olthoi Tunnels
        (0x02F3_0297, 100.0, -330.0, 0.0),   // Halls of Metos
        (0x02F4_0297, 100.0, -330.0, 0.0),
        (0x02F5_0297, 100.0, -330.0, 0.0),
    ] {
        let here = dereth_plugin_host::places::from_value(
            &Value::map()
                .with("cell", landing)
                .with("x", x)
                .with("y", y)
                .with("z", z),
        )
        .expect("landing");
        let mut files = dereth_testkit::plugins::SharedFiles::default();
        let mut run = PluginRun::on_a_work_clock(3.0)
            .with_game_data(Box::new(ColdStore::new(Store(Arc::clone(&store.0)))))
            .with_files(Box::new(files.clone()));
        if landing == 0x01EF_03DD {
            // The Surface portal shares the landing room in Arwic Mines.
            let mut exit = here;
            exit.frame.origin = dereth_primitives::Vec3::new(71.806, -70.268, 0.299);
            run.scripted_portals(
                &[dereth_testkit::scripted_travel::ScriptedPortal {
                    name: "Surface".into(),
                    class: 1089,
                    at: exit,
                    to: dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap(),
                    source: dereth_navigation::EdgeSource::Published,
                    refuses: false,
                }],
                Vec::new(),
            );
        }
        run.load(dereth_testkit::plugins::read_package(
            &dereth_testkit::conformance::workspace_root().join("dereth/plugins/tank"),
        ));
        run.scripted_world("Tester", Vec::new());
        run.place_player_at(here);
        run.advance(0.5);
        run.type_line("/tank patrol");
        run.advance(40.0);
        run.type_line("/tank route save tour");
        run.advance(2.0);
        let route = files
            .read(ID, "routes/tour.nav")
            .unwrap_or_else(|| panic!("{landing:08X} {:?} {:?}", run.printed(), run.console(ID)));
        let text = String::from_utf8(route).unwrap();
        let marker = format!("# Dereth cells {:04X} ", landing >> 16);
        let cells = text
            .lines()
            .find_map(|s| s.strip_prefix(&marker))
            .expect("matching block");
        let (words, rest) = cells.as_bytes().as_chunks::<4>();
        assert!(rest.is_empty());
        let ids = words
            .iter()
            .map(|word| {
                (landing & 0xffff_0000)
                    | u32::from_str_radix(std::str::from_utf8(word).unwrap(), 16).unwrap()
            })
            .collect::<Vec<_>>();
        let rooms = ids.iter().copied().collect::<BTreeSet<_>>();
        assert!(rooms.len() > 20, "{landing:08X} {:?}", run.console(ID));
        // Ramps without a flat floor may connect waypoints. A leg must not
        // pass through another waypoint room, even at the end of the loop.
        let mut links = BTreeMap::<u32, Vec<u32>>::new();
        for (&a, &b) in ids.iter().zip(ids.iter().cycle().skip(1)) {
            let mut seen = BTreeSet::from([a]);
            let mut todo = vec![a];
            while let Some(id) = todo.pop() {
                for &other in links
                    .entry(id)
                    .or_insert_with(|| {
                        cell(&store, id)
                            .get("portals")
                            .as_list()
                            .unwrap_or_default()
                            .iter()
                            .filter_map(|p| u32::try_from(p.get("to").as_i64()?).ok())
                            .collect()
                    })
                    .iter()
                {
                    if seen.insert(other) && !rooms.contains(&other) {
                        todo.push(other);
                    }
                }
            }
            assert!(
                seen.contains(&b),
                "{landing:08X} missing passage {a:08X} to {b:08X}"
            );
        }
        assert_eq!(run.status(ID), "running");
        assert!(!run.console(ID).iter().any(|s| s.contains("time budget")));
    }
}

fn the_tank_maps_a_patrol_of_connected_dungeon_rooms() {
    use dereth_plugin_api::Value;
    use dereth_plugin_host::PluginFiles;
    const ID: &str = "network.dereth.tank";
    const NAV: &str = "network.dereth.navigator";
    let store = store_again();
    let room = dereth_plugin_host::gamedata::cell(&store, 0x01A4_0100);
    let at = room.get("position");
    let inside = dereth_plugin_host::places::from_value(
        &Value::map()
            .with("cell", 0x01A4_0100_u32)
            .with("x", at.get("x").as_f64().expect("east"))
            .with("y", at.get("y").as_f64().expect("north"))
            .with("z", at.get("z").as_f64().expect("height")),
    )
    .expect("inside");
    let mut files = dereth_testkit::plugins::SharedFiles::default();
    let mut run = PluginRun::on_a_work_clock(3.0)
        .with_game_data(Box::new(ColdStore::new(store)))
        .with_files(Box::new(files.clone()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(dereth_testkit::plugins::read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/tank"),
    ));
    run.load(dereth_testkit::plugins::read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/navigator"),
    ));
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.type_line("/tank patrol");
    assert!(run.printed().iter().any(|l| l.contains("Enter a dungeon")));
    run.place_player_at(inside);
    run.advance(0.5);
    run.type_line("/nav");
    run.click(NAV, "main.dungeon");
    run.type_line("/tank monitor on");
    run.type_line("/tank patrol start");
    run.click(ID, "main.pause");
    run.advance(20.0);
    assert!(!run.console(ID).iter().any(|l| l.contains("Patrol 01A4")));
    assert!(run.moves().is_empty());
    run.type_line("/tank patrol");
    run.type_line("/tank stop");
    run.advance(0.5);
    assert!(!run.console(ID).iter().any(|l| l.contains("Patrol 01A4")));
    run.click(ID, "main.map_dungeon");
    run.advance(20.0);
    let lines = run.console(ID);
    assert!(
        lines.iter().any(|l| l.contains("Patrol 01A4: circular")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("time budget")),
        "{lines:?}"
    );
    assert!(run.moves().is_empty());
    let report = files
        .list(ID)
        .into_iter()
        .find(|p| p.starts_with("monitor/"))
        .expect("export");
    let row = |files: &mut dyn PluginFiles| -> serde_json::Value {
        serde_json::from_slice(&files.read(ID, &report).expect("report")).expect("JSON")
    };
    let status = row(&mut files);
    let points = status["preview"].as_array().expect("upcoming points");
    assert_eq!(points.len(), 13);
    let passages = status["passages"].as_array().expect("connections");
    assert!((1..=24).contains(&passages.len()));
    assert!(passages.iter().all(|p| p
        .as_array()
        .is_some_and(|v| v.len() == 6 && v.iter().all(serde_json::Value::is_i64))));
    assert!(points.iter().all(|p| p
        .as_array()
        .is_some_and(|v| v.len() == 3 && v.iter().all(serde_json::Value::is_i64))));
    let size = status["points"].as_u64().expect("patrol size");
    assert!(size > 100);
    assert_eq!(status["visited"], 0);
    let rooms = status["rooms"].as_u64().expect("distinct rooms");
    assert!((2..size).contains(&rooms));
    assert!(run
        .ui_dump()
        .contains(&format!("Patrol ready • {rooms} rooms")));
    let preview = map_canvas(&run.ui_dump());
    assert!(
        preview.matches("#FFAA40").count() >= 2 && run.ui_dump().contains("Tank patrol"),
        "Navigator draws the upcoming legs before the run starts: {:?} {:?}",
        run.console(NAV),
        run.console(ID)
    );
    run.click(ID, "main.editor");
    run.choose(ID, "editor.editor_pages", vec![2]);
    run.advance(0.5);
    run.type_line("/tank route save cave loop");
    run.advance(1.0);
    assert!(
        run.printed()
            .iter()
            .any(|l| l.contains("saved routes/cave loop.nav")),
        "{:?} {:?}",
        run.console(ID),
        run.printed()
    );
    // A handmade extension and save keep the points, but invalidate the
    // generated coverage and connections until the player maps again.
    run.type_line("/tank route add");
    run.type_line("/tank route save extended");
    run.advance(2.0);
    let extended = row(&mut files);
    assert_eq!(extended["points"], size + 1);
    assert!(extended.get("rooms").is_none() && extended.get("passages").is_none());
    // Loading the saved file restores actual room IDs, including the exit guard.
    run.type_line("/tank route none");
    run.advance(0.5);
    assert!(!map_canvas(&run.ui_dump()).contains("#FFAA40"));
    run.type_line("/tank route cave loop.nav");
    run.advance(2.0);
    assert!(
        map_canvas(&run.ui_dump()).contains("#FFAA40"),
        "{:?}",
        run.console(ID)
    );
    // The editor's save and load buttons also have to fit while the long list is visible.
    run.set(ID, "editor.r_save_name", "circuit".into());
    run.click(ID, "editor.r_save");
    run.advance(0.5);
    run.type_line("/tank route none");
    run.advance(0.5);
    run.set(ID, "editor.r_load", "circuit.nav".into());
    run.click(ID, "editor.r_load_go");
    run.advance(0.5);
    assert!(
        map_canvas(&run.ui_dump()).contains("#FFAA40"),
        "{:?}",
        run.console(ID)
    );
    run.type_line("/tank start");
    run.advance(10.0);
    assert_patrolling(&mut run);
    run.place_player(42.2, 33.8);
    run.advance(2.0);
    assert!(row(&mut files).get("preview").is_none());
    assert!(run
        .console(ID)
        .iter()
        .any(|l| l.contains("left the mapped dungeon")));
    run.type_line("/tank start");
    run.advance(0.5);
    assert!(run
        .console(ID)
        .iter()
        .any(|l| l.contains("choose another route")));
    run.type_line("/tank route none");
    run.place_player_at(inside);
    run.advance(0.5);
    run.choose(ID, "editor.editor_pages", vec![1]);
    run.click(ID, "main.map_dungeon");
    run.type_line("/tank start");
    run.advance(0.5);
    assert!(
        run.printed()
            .iter()
            .any(|l| l.contains("when the patrol is ready")),
        "{:?} {:?}",
        run.console(ID),
        run.printed()
    );
    run.advance(20.0);
    assert!(!run.moves().is_empty(), "{:?}", run.console(ID));
    assert_patrolling(&mut run);
    let progress = row(&mut files);
    let visited = progress["visited"].as_u64().expect("rooms visited");
    assert!(visited > 0 && visited <= progress["reached"].as_u64().unwrap());
    assert!(run.ui_dump().contains(&format!(" / {rooms} rooms")));
    run.place_player(42.2, 33.8);
    run.advance(5.0);
    assert!(!map_canvas(&run.ui_dump()).contains("#FFAA40"));
    assert!(
        run.console(ID)
            .iter()
            .any(|l| l.contains("left the mapped dungeon")),
        "{:?}",
        run.console(ID)
    );
    assert_eq!(run.status(ID), "running");
    // A second dungeon, this time starting immediately after the scan.
    let abode = dereth_plugin_host::places::from_value(
        &Value::map()
            .with("cell", 0x5C45_0384_u32)
            .with("x", 325.98)
            .with("y", -99.593)
            .with("z", 0.005),
    )
    .expect("inside Tusker Abode");
    run.place_player_at(abode);
    run.advance(0.5);
    let before = run.moves().len();
    run.type_line("/tank patrol start");
    run.advance(45.0);
    let lines = run.console(ID);
    assert!(
        lines.iter().any(|l| l.contains("Patrol 5C45: circular")),
        "{lines:?}"
    );
    assert!(run.moves().len() > before, "{lines:?}");
    assert_patrolling(&mut run);
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("time budget") || l.contains("error:")),
        "{lines:?}"
    );
    assert_eq!(run.status(ID), "running");
    assert_eq!(run.status(NAV), "running");
    assert!(map_canvas(&run.ui_dump()).contains("\"line\""));
    assert!(
        !run.console(NAV).iter().any(|l| l.contains("time budget")),
        "{:?}",
        run.console(NAV)
    );
    note_asserted("plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms");
}

const BOT: u32 = 0x5000_0010;

fn mite_hole() -> (PluginRun, Arc<AtomicBool>) {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, START_EW, START_NS};
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let store = store_again();
    let room = dereth_plugin_host::gamedata::cell(&store, 0x01A4_0100);
    let inside = dereth_plugin_host::places::from_value(
        &room.get("position").clone().with("cell", 0x01A4_0100_u32),
    )
    .expect("Mite Hole");
    let outside = |east: f64| {
        dereth_plugin_host::places::from_coords(START_NS, START_EW + east / 240.0, 0.0)
            .expect("town")
    };
    let portal = |name: &str, class: u32, at, to| ScriptedPortal {
        name: name.into(),
        class,
        at,
        to,
        source: dereth_navigation::EdgeSource::Published,
        refuses: false,
    };
    let cold = ColdStore::new(store);
    let hold = cold.hold.clone();
    let mut run = PluginRun::on_a_work_clock(3.0)
        .with_game_data(Box::new(cold))
        .with_files(Box::new(dereth_plugin_host::MemoryFiles::default()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(dereth_testkit::plugins::read_package(
        &dereth_testkit::conformance::workspace_root().join("dereth/plugins/tank"),
    ));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: BOT,
            name: "Bud".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::PLAYER,
            place: Some((START_NS, START_EW + 2.0 / 240.0)),
            ..Default::default()
        }],
    );
    run.scripted_portals(
        &[
            portal("Mite Hole", 2070, outside(12.0), inside),
            portal("Surface", 2071, inside, outside(0.0)),
        ],
        Vec::new(),
    );
    run.advance(0.5);
    (run, hold)
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_named_dungeon_hunt_buffs_before_leaving_then_returns_to_patrol_after_a_refresh() {
    const ID: &str = "network.dereth.tank";
    let (mut run, _) = mite_hole();
    run.select(BOT);
    for line in [
        "/tank set EnableBuffing false",
        "/tank buffbot set",
        "/tank set BuffbotMinutes 10",
        "/tank hunt Mite Hole",
    ] {
        run.type_line(line);
    }
    for visit in 1..=2 {
        for _ in 0..160 {
            if run
                .sent()
                .iter()
                .filter(|s| s.as_str() == "tell Bud: buffs")
                .count()
                >= visit
            {
                break;
            }
            run.advance(0.5);
        }
        let lines = run.console(ID);
        assert_eq!(
            run.sent()
                .iter()
                .filter(|s| s.as_str() == "tell Bud: buffs")
                .count(),
            visit,
            "{lines:?}"
        );
        assert!(run.player_place().is_some(), "in town with Bud: {lines:?}");
        if visit == 1 {
            assert!(!lines.iter().any(|l| l.contains("hunting at")));
            // Resuming from the compact controls must keep the destination queued.
            run.click(ID, "main.pause");
            run.advance(1.0);
            run.click(ID, "main.start");
        }
        run.receive_buff(BOT, 1133, 1800.0);
        run.receive_tell(BOT, "Bud", "Done: 1 buff cast on you.");
        run.advance(30.0);
        let lines = run.console(ID);
        assert!(run.player_place().is_none(), "back inside: {lines:?}");
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.contains("Patrol 01A4: circular"))
                .count(),
            1,
            "{lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.contains("route: starting at waypoint"))
                .count(),
            1,
            "{lines:?}"
        );
        if visit > 1 {
            let returned = lines
                .iter()
                .rposition(|l| l.contains("buffbot trip:"))
                .expect("returned from Bud");
            assert!(
                lines[returned + 1..]
                    .iter()
                    .any(|l| l.contains("route: running through waypoints ")
                        && !l.contains("waypoints 1 to ")),
                "{lines:?}"
            );
        }
        assert_patrolling(&mut run);
        assert!(
            !lines.iter().any(|l| l.contains("time budget")
                || l.contains("error:")
                || l.contains("left the mapped dungeon")),
            "{lines:?}"
        );
        if visit == 1 {
            run.receive_buff(BOT, 1133, 200.0);
        }
    }
    // The landing is directly on the Surface portal. Walking back through
    // this first room on the next lap would end the patrol.
    run.click(ID, "main.editor");
    run.choose(ID, "editor.editor_pages", vec![2]);
    run.advance(0.5);
    let editor = run.ui_dump();
    assert!(editor.contains("Cell 01A4"));
    assert!(!editor.contains("Cell 01A40100"));
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_mapped_hunt_returns_after_a_death_only_when_recovery_is_enabled() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER, START_EW, START_NS};
    const ID: &str = "network.dereth.tank";
    const CORPSE: u32 = 0x8000_0911;
    const BOOTS: u32 = 0x8000_0912;
    for (stop, recover) in [(false, false), (false, true), (true, true)] {
        let (mut run, _) = mite_hole();
        for line in [
            "/tank set EnableBuffing false",
            &format!("/tank set StopMacroOnDeath {stop}"),
            &format!("/tank set RecoverCorpse {recover}"),
            "/tank hunt Mite Hole",
        ] {
            run.type_line(line);
        }
        run.advance(30.0);
        assert_patrolling(&mut run);
        let fell = run.player_position().expect("in the dungeon");
        run.die();
        run.teleport(START_NS, START_EW);
        run.spawn(vec![
            ScriptedObject {
                id: CORPSE,
                name: "Corpse of Tester".into(),
                obj_type: item_type::CONTAINER,
                bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
                ..Default::default()
            },
            ScriptedObject {
                id: BOOTS,
                name: "Boots".into(),
                obj_type: item_type::ARMOR,
                container: Some(CORPSE),
                ..Default::default()
            },
        ]);
        run.place_object_at(CORPSE, fell);
        run.advance(60.0);
        assert_eq!(
            run.container_of(BOOTS) == Some(SCRIPTED_PLAYER),
            recover && !stop,
            "{:?}",
            run.console(ID)
        );
        let lines = run.console(ID);
        if stop {
            assert!(run.player_place().is_some(), "{lines:?}");
            assert!(
                lines.iter().any(|l| l.contains("stopped: died")),
                "{lines:?}"
            );
        } else {
            assert!(run.player_place().is_none(), "{lines:?}");
            assert!(
                lines
                    .iter()
                    .any(|l| l.contains("back for the corpse first"))
                    == recover,
                "{lines:?}"
            );
            assert_eq!(
                lines
                    .iter()
                    .filter(|l| l.contains("Patrol 01A4: circular"))
                    .count(),
                1,
                "{lines:?}"
            );
            assert_patrolling(&mut run);
            // The return does not give later exits permission to take another trip.
            run.teleport(START_NS, START_EW);
            run.advance(10.0);
            assert!(
                run.console(ID)
                    .iter()
                    .any(|l| l.contains("left the mapped dungeon")),
                "{:?}",
                run.console(ID)
            );
            assert!(run.player_place().is_some());
        }
    }
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_hunter_can_heal_while_waiting_for_map_data_and_stop_discards_the_late_map() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const ID: &str = "network.dereth.tank";
    let (mut run, hold) = mite_hole();
    run.spawn(vec![ScriptedObject {
        id: 0x8000_0901,
        name: "Healing Kit".into(),
        obj_type: item_type::MISC,
        bitfield: bitfield::HEALER,
        container: Some(SCRIPTED_PLAYER),
        ..Default::default()
    }]);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    hold.store(true, Ordering::Relaxed);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt Mite Hole");
    for _ in 0..80 {
        if run
            .console(ID)
            .iter()
            .any(|l| l.contains("hunting at Mite Hole"))
        {
            break;
        }
        run.advance(0.25);
    }
    assert!(run.player_place().is_none(), "{:?}", run.console(ID));
    run.set_vitals((20, 100), (100, 100), (100, 100));
    run.advance(3.0);
    assert!(
        run.sent().iter().any(|s| s == "use 0x80000901"),
        "{:?}",
        run.console(ID)
    );
    run.type_line("/tank stop");
    hold.store(false, Ordering::Relaxed);
    run.advance(20.0);
    assert!(
        !run.console(ID).iter().any(|l| l.contains("Patrol 01A4")),
        "{:?}",
        run.console(ID)
    );
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_hunter_can_require_buffs_from_the_spell_table_outside_the_characters_book() {
    let (mut run, _) = mite_hole();
    let table = dereth_client_runtime::travel::feed::spell_table(&retail_store())
        .expect("retail spell table");
    run.set_spell_table(table);
    run.select(BOT);
    for line in [
        "/tank buffbot set",
        "/tank buffbot require Imperil Other I",
        "/tank buffbot require Heal Self I",
        "/tank buffbot require armor other vi",
        "/tank buffbot require Magic Resistance Other VI",
        "/tank buffbot status",
    ] {
        run.type_line(line);
    }
    let missing = run.printed().join("\n");
    assert!(
        missing.contains("0/2 ready")
            && missing.contains("Armor Other VI (6+)")
            && missing.contains("Magic Resistance Other VI (6+)"),
        "{missing}"
    );
    run.receive_buff(BOT, 273, 2700.);
    run.type_line("/tank buffbot status");
    let checked = run.printed().join("\n");
    assert!(checked.contains("1/2 ready"), "{checked}");
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_hunt_at_the_tusker_barracks_drop_waits_for_rooms_with_or_without_a_portal_catalog() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    const ID: &str = "network.dereth.tank";
    let here = dereth_plugin_host::places::from_value(
        &dereth_plugin_api::Value::map()
            .with("cell", 0x5A48_01B5_u32)
            .with("x", 40.)
            .with("y", -170.)
            .with("z", 0.005),
    )
    .unwrap();
    for known in [true, false] {
        let cold = ColdStore::new(store_again());
        let hold = cold.hold.clone();
        hold.store(true, Ordering::Relaxed);
        let mut run = PluginRun::on_a_work_clock(3.)
            .with_game_data(Box::new(cold))
            .with_files(Box::new(dereth_plugin_host::MemoryFiles::default()));
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
            )
            .unwrap(),
        );
        run.load(dereth_testkit::plugins::read_package(
            &dereth_testkit::conformance::workspace_root().join("dereth/plugins/tank"),
        ));
        run.scripted_world("Tester", Vec::new());
        let portals = [ScriptedPortal {
            name: "Tusker Barracks".into(),
            class: 22655,
            at: dereth_plugin_host::places::from_coords(0., 90., 0.).unwrap(),
            to: here,
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }];
        run.scripted_portals(if known { &portals } else { &[] }, Vec::new());
        run.place_player_at(here);
        run.advance(0.5);
        run.type_line("/tank");
        let hint = if known {
            "Tusker Barracks • At the drop"
        } else {
            "Dungeon 0x5A48"
        };
        assert!(
            run.ui_dump().contains(hint),
            "{hint}: {:?}",
            run.console(ID)
        );
        assert!(run.ui_dump().contains("Hunt here"));
        run.type_line("/tank set EnableBuffing false");
        let name = if known {
            run.type_line("/tank hunt Tusker Barracks");
            "Tusker Barracks"
        } else {
            run.click(ID, "main.hunt");
            "here"
        };
        run.advance(2.);
        assert!(run.last_journey_target().is_none(), "{:?}", run.console(ID));
        assert!(
            run.console(ID)
                .iter()
                .any(|s| s.contains(&format!("hunting at {name}"))),
            "{:?}",
            run.console(ID)
        );
        hold.store(false, Ordering::Relaxed);
        run.advance(35.);
        assert_patrolling(&mut run);
        assert!(
            !run.console(ID)
                .iter()
                .any(|line| line.contains("travelling to")),
            "{:?}",
            run.console(ID)
        );
    }
}

fn dungeon_walk(
    block: u16,
) -> impl FnMut(
    dereth_primitives::Position,
    dereth_primitives::Position,
) -> dereth_client_runtime::frame_hook::WalkSeen {
    use dereth_assets::{Decode, Setup};
    use dereth_client_runtime::character::{ALUVIAN_MALE_SETUP, PLAYER_OBJECT_ID};
    use dereth_primitives::LandblockId;
    let store = retail_store();
    let region = dereth_world_data::landblock::load_region(&store).unwrap();
    let src = Arc::new(
        dereth_world_data::land_source::DatLandSource::new(store.clone(), &region).unwrap(),
    );
    src.load_block_cells(LandblockId(block));
    let raw = store
        .read_typed(dereth_dat::DbType::Setup, ALUVIAN_MALE_SETUP)
        .unwrap();
    let setup =
        Setup::decode_payload_in(store.era_of(ALUVIAN_MALE_SETUP), ALUVIAN_MALE_SETUP, &raw)
            .unwrap();
    let body = Arc::new(dereth_world_data::setup::setup_geometry(&setup));
    let mut world = dereth_physics::PhysicsWorld::new(src);
    let handle = world.create(PLAYER_OBJECT_ID, Arc::clone(&body), true);
    world.set_player(handle);
    move |at, target| {
        assert!(
            dereth_navigation::stand(&mut world, handle, &body, &at),
            "stand at {at:?}"
        );
        let from = world.get(handle).unwrap().position;
        dereth_client_runtime::sight::Sight::new(&mut world, handle)
            .walk(&from, &target)
            .expect("both rooms loaded")
    }
}

fn floor_at(cell: u32, x: f32, y: f32, z: f32) -> dereth_primitives::Position {
    use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};
    Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
}

/// Behaviour: plugins.nav.rays-straight-walks-and-places-to-stand-meet-walls-doors-ledges-and-the-ground
#[test]
fn walking_up_the_tusker_armory_ramp_and_back_reaches_both_landings() {
    let mut walk = dungeon_walk(0x5948);
    let upper = floor_at(0x5948_01BE, 70., -130., 0.);
    let lower = floor_at(0x5948_017A, 70., -110., -6.);
    // The corner still blocks a diagonal shortcut to the east.
    let ramp = floor_at(0x5948_01BD, 69.439, -119., -3.6);
    let side = floor_at(0x5948_01CF, 77.287, -128.531, 0.);
    assert_eq!(
        walk(ramp, side).why,
        Some(dereth_client_runtime::frame_hook::WalkWhy::Wall)
    );
    // A fight can leave the hunter partway up or across the ramp. Vary
    // where the walk begins so the ground samples straddle its lip.
    for x in [69.439, 70., 70.546] {
        for i in 0_i16..=90 {
            let y = -119. - f32::from(i) / 10.;
            let z = ((-125. - y) * 0.6).min(0.);
            let cell = if y > -125. { 0x5948_01BD } else { 0x5948_01BE };
            let from = floor_at(cell, x, y, z);
            for to in [upper, lower] {
                let seen = walk(from, to);
                assert!(seen.clear, "{from:?} to {to:?} stopped at {seen:?}");
            }
        }
    }
}

/// Behaviour: plugins.nav.rays-straight-walks-and-places-to-stand-meet-walls-doors-ledges-and-the-ground
#[test]
fn walking_to_the_lower_floor_in_colier_mine_stops_at_the_lip_of_the_pit() {
    use dereth_client_runtime::frame_hook::WalkWhy;
    let mut walk = dungeon_walk(0x01AE);
    let ledge = floor_at(0x01AE_0369, 139., -95., 0.);
    let below = floor_at(0x01AE_024F, 139., -96., -12.);
    let seen = walk(ledge, below);
    assert_eq!(seen.why, Some(WalkWhy::Drop), "{seen:?}");
    assert!(dereth_physics::math::distance(&seen.stop.unwrap(), &ledge) < 0.1);
}

/// Behaviour: plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them
#[test]
fn a_server_applied_set_waits_for_all_twenty_rank_six_families_before_hunting() {
    use dereth_testkit::plugins::SCRIPTED_PLAYER;
    const ID: &str = "network.dereth.tank";
    // Six attributes, three regeneration spells, three defenses, armor
    // and seven protections, all applied under the recipient's ID.
    const SUIT: [u32; 20] = [
        1337, 1360, 1384, 1408, 1432, 1456, 164, 188, 211, 244, 255, 273, 1317, 514, 1029, 1041,
        1077, 1096, 1120, 1144,
    ];
    let (mut run, _) = mite_hole();
    run.set_spell_table(dereth_client_runtime::travel::feed::spell_table(&retail_store()).unwrap());
    run.select(BOT);
    run.type_line("/tank buffbot set");
    run.type_line("/tank set EnableBuffing false");
    for spell in SUIT {
        run.receive_buff(SCRIPTED_PLAYER, spell, 2700.);
    }
    run.type_line("/tank buffbot require active ranks");
    run.type_line("/tank buffbot status");
    let ready = run.printed().join("\n");
    assert!(ready.contains("20/20 ready"), "{ready}");
    assert_eq!(ready.matches("(6+)").count(), 20, "{ready}");
    for spell in SUIT {
        run.receive_buff(SCRIPTED_PLAYER, spell, 45.);
    }
    run.type_line("/tank hunt Mite Hole");
    run.advance(8.);
    assert!(
        run.sent().iter().any(|s| s == "tell Bud: buffs"),
        "{:?}",
        run.console(ID)
    );
    for &spell in &SUIT[..10] {
        run.receive_buff(SCRIPTED_PLAYER, spell, 2700.);
    }
    run.receive_tell(BOT, "Bud", "Done: 20 buffs cast on you.");
    run.advance(8.);
    let lines = run.console(ID);
    assert!(lines.iter().any(|s| s.contains("10/20 ready")), "{lines:?}");
    assert!(run.player_place().is_some(), "still in town: {lines:?}");
    for &spell in &SUIT[10..] {
        run.receive_buff(SCRIPTED_PLAYER, spell, 2700.);
    }
    run.advance(35.);
    assert!(
        run.player_place().is_none(),
        "inside the hunt: {:?}",
        run.console(ID)
    );
}
