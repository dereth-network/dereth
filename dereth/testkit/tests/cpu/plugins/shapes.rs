//! The events a plugin hears and the results it reads, held to the shapes the plugin API's schema
//! declares: a plugin that listens for every event, in a scripted world where the player and the
//! server do a little of everything, and one that reads every result the schema declares. Every
//! run's engine checks each event it delivers and each declared result it answers
//! (`dereth_testkit::plugins::Checked`); these make sure most of them are delivered at all.

use std::collections::BTreeSet;

use dereth_client_contract::panels::map::{MapButton, MapClick};
use dereth_plugin_api::schema::events::EVENTS;
use dereth_plugin_api::schema::results::RESULTS;
use dereth_plugin_api::Value;
use dereth_plugin_host::Package;
use dereth_primitives::ObjectId;
use dereth_protocol::qualities::{PrivateUpdate, QualitiesPrivateUpdateInstanceId};
use dereth_protocol::trade::{trade_side, TradeAddToTradeRecv, TradeRegisterTrade};
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    ui_event, PluginRun, ScriptedObject, ScriptedVendor, SCRIPTED_PLAYER, START_EW, START_NS,
};

dereth_testkit::scenarios! {
    scenario_every_event_a_plugin_hears_is_the_shape_the_schema_declares => every_event_a_plugin_hears_is_the_shape_the_schema_declares ["plugins.events.every-event-a-plugin-hears-is-the-shape-the-schema-declares"],
    scenario_every_result_a_plugin_reads_is_the_shape_the_schema_declares => every_result_a_plugin_reads_is_the_shape_the_schema_declares ["plugins.results.every-result-a-plugin-reads-is-the-shape-the-schema-declares"],
}

const ID: &str = "test.shapes";
const NPC: u32 = 0x8000_0F01;
const TOKEN: u32 = 0x8000_0F02;

/// Listens for every event it is given the names of (`NAMES`), keeps which it heard, and answers
/// `/heard` with them; `/give` gives the token to the NPC and answers the question after it Yes.
const LISTENER: &str = r#"
local heard = {}
for _, name in ipairs(NAMES) do
	local ok, err = pcall(on, name, function(e) heard[name] = true end)
	if not ok then
		print("refused " .. name .. ": " .. tostring(err))
	end
end
ui.window{ id = "w", title = "Shapes", resizable = true, minimize = true,
	ui.button{ id = "b", text = "Press" },
	ui.input{ id = "i" },
	ui.list{ id = "l", columns = { "A", "B" }, rows = { { "1", "2" } } },
	ui.canvas{ id = "c", width = 40, height = 40, pointer = true },
}
task.after(100, function() end)
commands.add("heard", "", function()
	local names = {}
	for name in pairs(heard) do
		table.insert(names, name)
	end
	table.sort(names)
	print(table.concat(names, " "))
end)
commands.add("give", "", function()
	items.give(TOKEN, NPC)
end)
commands.add("select", "", function()
	act.select(NPC)
end)
on("game.confirm", function(e)
	act.confirm(e.question, true)
end)
"#;

fn package() -> Package {
    let names: Vec<String> = EVENTS.iter().map(|e| format!("{:?}", e.name)).collect();
    let main = format!(
        "NAMES = {{ {}, \"messages.any\", \"messages.raw.received\", \"messages.raw.sent\" }}\n\
         TOKEN = {TOKEN}\nNPC = {NPC}\n{LISTENER}",
        names.join(", ")
    );
    let manifest = format!(
        "id = \"{ID}\"\nname = \"Shapes\"\nversion = \"1.0.0\"\napi = \"0.8\"\n\
         [permissions]\nmessages = \"Reads the messages.\"\n\"auto.trade\" = \"Gives.\"\n\
         \"auto.nav\" = \"Selects.\"\n"
    );
    Package {
        origin: "shapes".into(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    }
}

/// The events the scripted world below makes a plugin hear. The rest need what it doesn't
/// script: a recording's login, entry and character list, objects coming and going, a trade, a vendor, an appraisal, a craft,
/// enchantments, a fellowship, peers, services and journeys; the conformance cases deliver those,
/// each held to its shape by the same check.
const HEARD: &[&str] = &[
    "action.completed",
    "character.death",
    "character.vital",
    "chat.line",
    "context.begin",
    "frame.facts",
    "game.confirm",
    "inventory.item_removed",
    "map.clicked",
    "messages.any",
    "messages.raw.received",
    "messages.raw.sent",
    "plugin.loaded",
    "session.login",
    "session.portal_enter",
    "session.portal_exit",
    "ui.canvas",
    "ui.changed",
    "ui.clicked",
    "ui.closed",
    "ui.immediate.screen",
    "ui.minimized",
    "ui.opened",
    "ui.resized",
    "ui.restored",
    "ui.selected",
    "world.object_changed",
    "world.object_moved",
    "world.selection_changed",
];

fn every_event_a_plugin_hears_is_the_shape_the_schema_declares() {
    let mut run = PluginRun::new();
    run.load(package());
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: NPC,
                name: "Tester the Guard".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.8)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: TOKEN,
                name: "Token".into(),
                obj_type: item_type::MISC,
                container: Some(SCRIPTED_PLAYER),
                ..ScriptedObject::default()
            },
        ],
    );
    run.advance(0.5);
    run.select(NPC);
    run.type_line("/select");
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.set_vitals((50, 100), (90, 100), (80, 100));
    run.hear("tell", "Alba", 0x5000_0002, "a word");
    run.hear("say", "Alba", 0x5000_0002, "hello");
    run.move_object(NPC, 42.3, 33.9);
    run.advance(0.5);
    run.click(ID, "w.b");
    run.set(ID, "w.i", Value::from("typed"));
    run.choose(ID, "w.l", vec![1]);
    run.canvas(ID, "w.c", [10.0, 12.0, 1.0, 0.0, 0.0]);
    run.resize(ID, "w", 30, 12);
    run.minimize(ID, "w");
    run.minimize(ID, "w");
    run.bar_click(ID);
    run.bar_click(ID);
    run.map_click(&MapClick {
        ns: 42.0,
        ew: 33.5,
        button: MapButton::Left,
        ctrl: true,
        shift: false,
        alt: false,
    });
    run.type_line("/give");
    run.advance(0.5);
    run.ask(7, 0x91, "Give the token?");
    run.advance(0.5);
    run.teleport(40.0, 30.0);
    run.advance(2.0);
    run.die();
    run.advance(0.5);
    run.type_line("/heard");
    run.advance(0.2);
    let console = run.console(ID);
    let refused: Vec<&String> = console
        .iter()
        .filter(|l| l.starts_with("refused"))
        .collect();
    assert!(refused.is_empty(), "{refused:#?}");
    let heard: BTreeSet<&str> = console
        .last()
        .map(|l| l.split(' ').collect())
        .unwrap_or_default();
    let missing: Vec<&&str> = HEARD.iter().filter(|e| !heard.contains(**e)).collect();
    assert!(
        missing.is_empty(),
        "not heard: {missing:?}; heard {heard:?}"
    );
    // Each delivery was checked as it went; a frame fails at once on one the schema does not
    // declare.
    dereth_testkit::plugins::assert_shapes();
    note_asserted("plugins.events.every-event-a-plugin-hears-is-the-shape-the-schema-declares");
}

const READER_ID: &str = "test.results";
const VENDOR: u32 = 0x8000_0F10;
const WARE: u32 = 0x8000_0F11;
const PACK: u32 = 0x8000_0F12;
const GEM: u32 = 0x8000_0F13;
const CHEST: u32 = 0x8000_0F14;
const LOOT: u32 = 0x8000_0F15;
const PARTNER: u32 = 0x5000_0F16;
const THEIRS: u32 = 0x8000_0F17;

/// The player's instance-id property of whoever attacked it last, which the server tells it. An
/// appraisal tells no instance-id property, and the client keeps them for its own character only,
/// so the character's is the one read.
const CURRENT_ATTACKER: u32 = 11;

/// `/read` reads every result the schema declares through the Lua API, and prints the operations
/// whose answer was not nil; `/appraise` appraises the gem, puts it on the shortcut bar and asks
/// the player for a key.
const READER: &str = r#"
local token
commands.add("appraise", "", function()
	act.appraise(GEM)
	quests.refresh_flags()
	character.set_shortcut(1, GEM)
	task.spawn(function()
		token = await(bindings.capture()).token
	end)
end)
local answered = {}
local function took(op, v)
	if v ~= nil then
		answered[op] = true
	end
end
commands.add("read", "", function()
	local gem = game.world:get(GEM)
	took("object.distance", game.world:get(VENDOR):distance())
	took("object.int", gem:int(19))
	took("object.float", gem:float(5))
	took("object.string", gem:str(16))
	took("object.bool", gem:bool(22))
	took("object.int64", gem:int64(4))
	took("object.did", gem:did(50))
	took("object.iid", game.world:get(PLAYER):iid(ATTACKER))
	took("object.health", game.world:get(PLAYER):health())
	took("player.int", game.player_int(25))
	took("inventory.items", game.inventory.items()[1])
	took("inventory.packs", game.inventory.packs()[1])
	took("inventory.open_container", game.inventory.open_container)
	took("inventory.free_slots", game.inventory.free_slots)
	local shop = vendor.info()
	took("vendor.info", shop and shop.stock[1])
	took("trade.info", trade.info())
	took("magic.spell", magic.spell(1))
	took("magic.find", magic.find("Strength Other I")[1])
	took("magic.known", magic.known()[1])
	took("files.package_list", files.package_list()[1])
	took("files.data_list", files.data_list())
	took("text.match", regex.match("(a)(?<b>b)", "ab"))
	took("session.info", session.info())
	took("services.list", services.list())
	took("policy.info", policy.info())
	took("world.find", game.world:find({})[1])
	took("world.selection", game.selection())
	took("world.light", game.light())
	took("host.info", host.api)
	took("quests.list", quests.list()[2])
	took("quests.get", quests.get(7))
	took("quests.flags", quests.flags())
	local bar = toolbar.get()
	took("toolbar.get", bar and bar.slots[1] and bar)
	took("bindings.of", bindings.of("UseQuickSlot_5")[1])
	took("bindings.check", token and bindings.check("UseQuickSlot_6", token).from[1])
	local ok, marker = pcall(function()
		return markers.world:add{ object = VENDOR }
	end)
	took("overlay.add", ok and marker.id or nil)
	local names = {}
	for name in pairs(answered) do
		table.insert(names, name)
	end
	table.sort(names)
	print(table.concat(names, " "))
end)
"#;

fn reader() -> Package {
    let main = format!(
        "VENDOR = {VENDOR}\nGEM = {GEM}\nPLAYER = {SCRIPTED_PLAYER}\n\
         ATTACKER = {CURRENT_ATTACKER}\n{READER}"
    );
    let manifest =
        format!("id = \"{READER_ID}\"\nname = \"Results\"\nversion = \"1.0.0\"\napi = \"0.10\"\n");
    Package {
        origin: "results".into(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    }
}

/// The declared results the scripted world below gives a plugin something other than nil for:
/// every one that answers a value.
const READ: &[&str] = &[
    "bindings.check",
    "bindings.of",
    "files.data_list",
    "files.package_list",
    "host.info",
    "inventory.free_slots",
    "inventory.items",
    "inventory.open_container",
    "inventory.packs",
    "magic.find",
    "magic.known",
    "magic.spell",
    "object.bool",
    "object.did",
    "object.distance",
    "object.float",
    "object.health",
    "object.iid",
    "object.int",
    "object.int64",
    "object.string",
    "overlay.add",
    "player.int",
    "policy.info",
    "quests.flags",
    "quests.get",
    "quests.list",
    "services.list",
    "session.info",
    "text.match",
    "toolbar.get",
    "trade.info",
    "vendor.info",
    "world.find",
    "world.light",
    "world.selection",
];

/// The scripted world reads in two stands, as one shuts the other: at the vendor, with a trade
/// open and the gem appraised, then with a chest open.
fn every_result_a_plugin_reads_is_the_shape_the_schema_declares() {
    use dereth_testkit::plugins::{ScriptedContract, ScriptedTracker};
    // A contract with every field the game's data can give, waiting with both its timers running,
    // and one the data has no record of.
    let mut run = PluginRun::new()
        .with_world_light(0x33_3333)
        .with_contracts(vec![ScriptedContract {
            id: 7,
            name: "Rat Hunt".into(),
            description: "Kill ten rats.".into(),
            progress: "Rats killed: %d".into(),
            start: "Ilsa".into(),
            finish: "Bram".into(),
            start_at: dereth_plugin_host::places::from_coords(START_NS, START_EW, 0.0),
            area_at: dereth_plugin_host::places::from_value(
                &dereth_plugin_api::Value::map().with("cell", 0x01D9_0108_i64),
            )
            .ok(),
            repeats: true,
            timed: true,
            ..ScriptedContract::default()
        }])
        // A server that lists the character's quest flags, one with every field and one bare.
        .with_quest_list(
            &[
                "pathwardentoken - 1 solves (1764200000)\"Pathwarden Token\" 1 0",
                "killtaskmites - 3 solves (1764100000)",
            ],
            0.0,
            dereth_testkit::plugins::UnknownCommands::Named,
        );
    run.set_keys(
        [
            ("UseQuickSlot_5".to_owned(), vec!["5".to_owned()]),
            ("UseQuickSlot_6".to_owned(), vec!["6".to_owned()]),
        ]
        .into(),
        std::collections::BTreeSet::new(),
    );
    run.load(reader());
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: VENDOR,
                name: "Tester the Shopkeeper".into(),
                obj_type: item_type::CREATURE,
                place: Some((START_NS, START_EW + 1.0 / 240.0)),
                vendor: Some(ScriptedVendor {
                    buys: item_type::GEM,
                    ..Default::default()
                }),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: WARE,
                name: "Prismatic Taper".into(),
                obj_type: item_type::SPELL_COMPONENTS,
                container: Some(VENDOR),
                value: 5,
                max_stack: Some(1000),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: PACK,
                name: "Backpack".into(),
                obj_type: item_type::CONTAINER,
                container: Some(SCRIPTED_PLAYER),
                ..ScriptedObject::default()
            },
            // Appraised, it tells a property of each type an appraisal carries.
            ScriptedObject {
                id: GEM,
                name: "Amethyst".into(),
                obj_type: item_type::GEM,
                container: Some(SCRIPTED_PLAYER),
                value: 40,
                floats: vec![(5, -0.05)],
                strings: vec![(16, "A cut amethyst.".into())],
                bools: vec![(22, true)],
                int64s: vec![(4, 5_000_000_000)],
                dids: vec![(50, 0x0600_1B2C)],
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: CHEST,
                name: "Chest".into(),
                obj_type: item_type::CONTAINER,
                bitfield: bitfield::OPENABLE | bitfield::STUCK,
                place: Some((START_NS + 1.0 / 240.0, START_EW)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: LOOT,
                name: "Black Garnet".into(),
                obj_type: item_type::GEM,
                container: Some(CHEST),
                value: 3000,
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: PARTNER,
                name: "Alba".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::PLAYER,
                place: Some((START_NS, START_EW - 1.0 / 240.0)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: THEIRS,
                name: "Pyreal".into(),
                obj_type: item_type::MONEY,
                value: 1,
                ..ScriptedObject::default()
            },
        ],
    );
    run.send_contract_table(&[
        ScriptedTracker {
            id: 7,
            stage: 3,
            done_in: Some(60.0),
            repeats_in: Some(3600.0),
            remove: false,
        },
        ScriptedTracker {
            id: 9,
            stage: 1,
            ..ScriptedTracker::default()
        },
    ]);
    run.advance(0.5);
    run.set_vitals((50, 100), (90, 100), (80, 100));
    run.select(VENDOR);
    run.player_uses(VENDOR);
    run.advance(1.0);
    run.type_line("/appraise");
    run.advance(1.0);
    run.key_for("5");
    // The server tells the character who attacked it, and opens a trade with another player, an
    // item on each side.
    run.server_says(&[
        ui_event(&QualitiesPrivateUpdateInstanceId(PrivateUpdate {
            sequence: 1,
            property_id: CURRENT_ATTACKER,
            value: ObjectId(PARTNER),
        })),
        ui_event(&TradeRegisterTrade {
            initiator: ObjectId(PARTNER),
            partner: ObjectId(SCRIPTED_PLAYER),
            stamp: 1.0,
        }),
        ui_event(&TradeAddToTradeRecv {
            item: ObjectId(GEM),
            side: trade_side::SELF,
            container_properties: 0,
        }),
        ui_event(&TradeAddToTradeRecv {
            item: ObjectId(THEIRS),
            side: trade_side::PARTNER,
            container_properties: 0,
        }),
    ]);
    run.type_line("/read");
    run.advance(0.2);
    run.player_uses(CHEST);
    run.advance(1.0);
    run.type_line("/read");
    run.advance(0.2);
    let console = run.console(READER_ID);
    let read: BTreeSet<&str> = console.iter().flat_map(|l| l.split(' ')).collect();
    let missing: Vec<&&str> = READ.iter().filter(|op| !read.contains(**op)).collect();
    assert!(missing.is_empty(), "not read: {missing:?}; {console:#?}");
    // Every declared result but one that answers nothing.
    let declared: BTreeSet<&str> = RESULTS
        .iter()
        .filter(|r| r.shape != dereth_plugin_api::schema::events::Shape::Nil)
        .map(|r| r.op)
        .collect();
    assert_eq!(declared, READ.iter().copied().collect::<BTreeSet<_>>());
    // Each answer was checked as it went; a frame fails at once on one the schema does not
    // declare.
    dereth_testkit::plugins::assert_shapes();
    note_asserted("plugins.results.every-result-a-plugin-reads-is-the-shape-the-schema-declares");
}
