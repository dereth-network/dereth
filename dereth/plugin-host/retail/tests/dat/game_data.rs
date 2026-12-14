//! The game's data for the plugins in the retail client, from the installed client's files: a
//! plugin reads the same landblocks and dungeon cells as in Dereth's own client, once the reader
//! has them, and what the feed keeps in the client's memory stays within its bound.

use std::sync::{Arc, Mutex};

use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::plugins::gamedata::PluginGameData;
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::game_data::{GameData, Usage, KEPT_BYTES};
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, take_log, Hooks};
use dereth_plugin_host_retail::table::Table;
use dereth_testkit::plugins::PluginRun;

use crate::common::{screen, Fake};

/// What the plugin reads: Holtburg's landblock, a dungeon's landblock and its first cell, each
/// written out whole (every field, the lists in order), or nil while any is not yet answered.
const READ: &str = r#"
local function whole(v)
	if type(v) ~= "table" then
		return tostring(v)
	end
	local keys = {}
	for k in pairs(v) do
		keys[#keys + 1] = k
	end
	table.sort(keys, function(a, b)
		return tostring(a) < tostring(b)
	end)
	local out = {}
	for _, k in ipairs(keys) do
		out[#out + 1] = tostring(k) .. "=" .. whole(v[k])
	end
	return "{" .. table.concat(out, ",") .. "}"
end
local function read()
	local lb, why = game.data.landblock(0xA9B4)
	if not lb then
		return nil, why
	end
	local d
	d, why = game.data.landblock(0x01A4)
	if not d then
		return nil, why
	end
	local c
	c, why = game.data.cell(d.cells[1])
	if not c then
		return nil, why
	end
	return whole(lb) .. " " .. whole(d) .. " " .. whole(c)
end
-- The answer's length and a sum of its bytes: a chat line holds no more than a few hundred.
local function sum(text)
	local h = 0
	for i = 1, #text do
		h = (h * 31 + string.byte(text, i)) % 2147483647
	end
	return #text .. " " .. h
end
"#;

fn package(main: &str) -> Package {
    Package {
        origin: "maps".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.maps\"\nname = \"Maps\"\nversion = \"1.0.0\"\napi = \"0.16\"\n\
                  contexts = [\"pregame\", \"world\"]\n[capabilities]\nrequired = [\"game.data\"]\noptional = [\"ui.icons\"]\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), format!("{READ}{main}").into_bytes()),
        ]
        .into(),
    }
}

/// The retail data files as Dereth's own client hands them to the plugin host.
#[derive(Debug)]
struct Desktop(Arc<RetailDatStore>);

impl PluginGameData for Desktop {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.0
            .read_cell(dereth_client_sdk::primitives::DataId(id))
            .ok()
    }
    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.0
            .read_portal(dereth_client_sdk::primitives::DataId(id))
            .ok()
    }
}

fn store() -> Arc<RetailDatStore> {
    let dir = dereth_dat::testing::dat_dir();
    Arc::new(
        RetailDatStore::open_dir(&dir)
            .unwrap_or_else(|e| panic!("the data files in {}: {e}", dir.display())),
    )
}

/// In the retail client a plugin reads Holtburg's landblock and a dungeon's first cell from the
/// installed client's files: `nil, "pending"` at its first ask while the reader reads them, and at
/// each ask until they are in, then exactly what Dereth's own client answers from the same files.
/// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
#[test]
fn a_plugin_reads_the_same_landblock_and_dungeon_cell_as_in_dereths_own_client() {
    // Dereth's own client's answer.
    let mut run = PluginRun::new().with_game_data(Box::new(Desktop(store())));
    run.load(package("print(\"maps \" .. sum(read()))\n"));
    run.frame();
    let own = run.console("test.maps");
    assert_eq!(own.len(), 1, "{own:?}");
    let own = own[0].clone();
    // Whole answers, some thousands of characters.
    let length: usize = own
        .strip_prefix("maps ")
        .and_then(|s| s.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_default();
    assert!(length > 1000, "{own}");

    // The retail host's, asked by command until it answers.
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(
        &table,
        None,
        vec![package(
            "print(\"icons \" .. tostring(host.has(\"ui.icons\")))\n\
             commands.add(\"maps\", \"\", function() local r, why = read(); print(\"maps \" .. (r and sum(r) or (tostring(r) .. \" \" .. tostring(why)))) end)\n",
        )],
    )
    .expect("hooks");
    // Unhurried, as the testkit's run above is: a loaded machine never cuts the answer short.
    state.unhurried();
    state.read_tables(dereth_dat::testing::dat_dir());
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut time = 0.0;
    let mut log = Vec::new();
    let mut asked = 0;
    // The bound guards against a hang only.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let answer = loop {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if let Some(l) = client
            .chat
            .iter()
            .find(|l| l.contains("] maps ") && !l.ends_with("maps nil pending"))
        {
            break l.clone();
        }
        if log.iter().any(|l| l == "tables: read from the data files")
            && on_line_typed(&hooks, "/maps")
        {
            asked += 1;
        }
        assert!(std::time::Instant::now() < until, "never answered: {log:?}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let told: Vec<&String> = client
        .chat
        .iter()
        .filter(|l| l.contains("] maps "))
        .collect();
    assert!(
        told[0].ends_with("maps nil pending"),
        "the first ask is the reader's to read: {told:?}"
    );
    assert!(
        told[..told.len() - 1]
            .iter()
            .all(|l| l.ends_with("maps nil pending")),
        "pending until in: {told:?}"
    );
    assert!(asked >= 2, "{asked}");
    // Where it reads the data files, it offers the game's icons in the plugins' windows too.
    assert!(
        client.chat.iter().any(|l| l.ends_with("icons true")),
        "{:?}",
        client.chat
    );
    assert!(answer.ends_with(&own), "{answer}\n{own}");
    assert!(
        !log.iter().any(|l| l.starts_with("the game's data: ")),
        "{log:?}"
    );
}

/// Until the reader has done every ask: counted work, never time.
fn settled(data: &GameData) -> Usage {
    loop {
        let u = data.usage();
        if u.pending == 0 {
            return u;
        }
        std::thread::yield_now();
    }
}

/// What the feed keeps in the client's memory: the region's record once read; a landblock's
/// answer, a dungeon's with all its cells read ahead; and, after landblocks across the whole map
/// are asked, no more than its bound, the longest unused let go.
/// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
#[test]
fn what_the_game_data_keeps_in_the_clients_memory_stays_within_its_bound() {
    let data = GameData::start(store()).expect("the reader");
    let started = settled(&data);
    assert_eq!(started.answers, 0);
    // The region's record alone: kept for every landblock's heights.
    assert!(started.bytes > 0 && started.bytes < 64 << 10, "{started:?}");

    // Holtburg: its land and its objects.
    assert_eq!(data.read_cell(0xA9B4_FFFF), None);
    let holtburg = settled(&data);
    assert!(data.read_cell(0xA9B4_FFFF).is_some());
    assert_eq!(holtburg.answers, 1);
    assert_eq!(holtburg.records, 2);
    let one = holtburg.bytes - started.bytes;

    // A dungeon the character stands in: its landblock, every cell and their environments, and
    // the eight landblocks round it.
    data.near(0x01A4_0100);
    let dungeon = settled(&data);
    assert!(data.read_cell(0x01A4_0100).is_some());

    // Landblocks across the whole map, every fourth way, each with the cells read ahead where
    // the character would stand.
    let mut most = 0;
    for x in (0..=0xFFu32).step_by(4) {
        for y in (0..=0xFFu32).step_by(4) {
            data.near((((x << 8) | y) << 16) | 0x0001);
        }
        most = most.max(settled(&data).bytes);
    }
    let many = settled(&data);
    eprintln!(
        "game data kept: region {} bytes; Holtburg's answer {one} bytes; after a dungeon read \
         ahead {dungeon:?}; after the map {many:?}; the most {most} bytes, bound {KEPT_BYTES}",
        started.bytes
    );
    assert!(many.answers > dungeon.answers, "{many:?}");
    assert!(
        most <= KEPT_BYTES + started.bytes,
        "{most} over {KEPT_BYTES}"
    );
    assert!(many.bytes <= KEPT_BYTES + started.bytes, "{many:?}");
}
