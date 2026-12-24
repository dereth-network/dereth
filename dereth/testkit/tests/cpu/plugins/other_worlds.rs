//! What a plugin is told of players of other worlds: those the player chose not to see are not
//! there for a plugin either, until they are shown again. Fixture: a scripted world the server
//! describes them into, and a test plugin that searches, marks, tags and listens.

use dereth_client_contract::options::other_worlds::{Look, PLAYERS_OF_OTHER_WORLDS};
use dereth_client_contract::options::store;
use dereth_client_contract::PrefValue;
use dereth_client_model::objects::PhysicsSetupFacts;
use dereth_plugin_host::Package;
use dereth_primitives::ObjectId;
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc::flags, PhysicsDesc, PublicWeenieDesc};
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::plugins::{PluginRun, ScriptedObject};

const VISITOR: u32 = 0x6000_0001;
const WAND: u32 = 0x6F00_0001;
/// A monster its server numbers in the block players of other worlds are shown under.
const MONSTER: u32 = 0x6000_0002;
const NEIGHBOUR: u32 = 0x5000_0007;

const BODY: u32 = 0x0200_0001;
const RIGHT_HAND: u32 = 1;

/// Prints each object it is told of and, for `/look`, each a search finds; marks the visitor and
/// the monster, and tags every player and monster near.
const MAIN: &str = r#"
local function hex(id) return string.format("0x%08X", id) end
for _, what in ipairs({ "created", "removed", "changed", "moved" }) do
	on("world.object_" .. what, function(e) print(what .. " " .. hex(e.id)) end)
end
draw.nametags({ players = true, monsters = true, within = 100 })
markers.world:add({ object = VISITOR, label = "visitor" })
markers.world:add({ object = MONSTER, label = "monster" })
commands.add("look", "", function()
	local out = {}
	for _, o in ipairs(game.world:find{ inventory = false }) do
		if o.id ~= game.player.id then
			table.insert(out, hex(o.id))
		end
	end
	print("found " .. table.concat(out, " "))
end)
"#;

fn package() -> Package {
    let main = format!("VISITOR, MONSTER = {VISITOR}, {MONSTER}\n{MAIN}");
    Package {
        origin: "watcher".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\napi = \"0.8\"\n\
                  [capabilities]\nrequired = [\"overlay.world\"]\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    }
}

/// The server's message that describes object `id`, held by `holder` if any holds it.
fn described(id: u32, name: &str, bits: u32, kind: u32, holder: Option<u32>) -> Vec<u8> {
    dereth_protocol::write_blob(&ItemCreateObject(ObjectCreatePayload {
        id: ObjectId(id),
        physicsdesc: PhysicsDesc {
            bitfield: flags::SETUP | holder.map_or(0, |_| flags::PARENT),
            setup_id: Some(BODY),
            parent: holder.map(|h| (ObjectId(h), RIGHT_HAND)),
            ..PhysicsDesc::default()
        },
        wdesc: PublicWeenieDesc {
            name: name.into(),
            bitfield: bits,
            obj_type: kind,
            ..PublicWeenieDesc::default()
        },
        ..Default::default()
    }))
    .expect("it is written")
}

fn choose(look: Look) {
    assert!(store::set_value(
        PLAYERS_OF_OTHER_WORLDS,
        PrefValue::Int(look.value())
    ));
}

/// Which objects the host draws a mark or a tag over now, each once a mark, in id order.
fn marked(run: &PluginRun) -> Vec<u32> {
    let all = run.overlays();
    let drawn = all.lines().filter(|l| !l.contains(" at=unseen"));
    let mut out: Vec<u32> = drawn
        .flat_map(|l| {
            [VISITOR, WAND, MONSTER, NEIGHBOUR]
                .into_iter()
                .filter(move |id| l.contains(&format!("object=0x{id:08X}")))
        })
        .collect();
    out.sort_unstable();
    out
}

/// While they are hidden, a plugin's search finds neither a player of another world nor what one
/// holds, no tag or mark is drawn over one, and nothing one does is told: the choice itself tells
/// them removed, and showing them again tells them created. A monster numbered in the same block
/// and a person of this world are found, marked and told of throughout.
///
/// Behaviour: presentation.other-worlds.hidden-leaves-them-out-of-the-picture-the-radar-and-selection
#[test]
fn a_plugin_is_told_nothing_of_a_player_of_another_world_while_they_are_hidden() {
    store::init();
    let mut run = PluginRun::new();
    run.load(package());
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: NEIGHBOUR,
            name: "Ann".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::PLAYER,
            place: Some((42.27, 33.8)),
            ..ScriptedObject::default()
        }],
    );
    run.world_mut().register_physics_setup(
        BODY,
        PhysicsSetupFacts::Ready {
            holding_locations: [RIGHT_HAND].into(),
        },
    );
    run.advance(0.2);
    run.receive(&[
        described(
            VISITOR,
            "Bob@coldeve",
            bitfield::PLAYER,
            item_type::CREATURE,
            None,
        ),
        described(WAND, "Wand", 0, item_type::CASTER, Some(VISITOR)),
        described(
            MONSTER,
            "Drudge Prowler",
            bitfield::ATTACKABLE,
            item_type::CREATURE,
            None,
        ),
    ]);
    run.move_object(VISITOR, 42.25, 33.8);
    run.move_object(MONSTER, 42.26, 33.8);
    let mut heard = 0;
    let mut told = |run: &mut PluginRun| {
        run.advance(0.1);
        run.type_line("/look");
        run.advance(0.1);
        let all = run.console("test.watcher");
        let new = all[heard..].to_vec();
        heard = all.len();
        new
    };
    // Each of them is worth something else, and walks a little way.
    let stir = |run: &mut PluginRun, ew: f64, value: u32| {
        for id in [VISITOR, WAND, MONSTER, NEIGHBOUR] {
            let it = run.world_mut().tables.weenies.get_mut(ObjectId(id));
            it.expect("it is known").pwd.value = Some(value);
        }
        run.move_object(VISITOR, 42.25, ew);
        run.move_object(MONSTER, 42.26, ew);
        run.move_object(NEIGHBOUR, 42.27, ew);
    };
    let everyone = "found 0x50000007 0x60000001 0x60000002 0x6F000001";
    let all_marks = [NEIGHBOUR, VISITOR, VISITOR, MONSTER, MONSTER];

    assert_eq!(
        told(&mut run),
        [
            "created 0x60000001",
            "created 0x60000002",
            "created 0x6F000001",
            everyone
        ],
        "solid"
    );
    assert_eq!(marked(&run), all_marks);

    choose(Look::Hidden);
    assert_eq!(
        told(&mut run),
        [
            "removed 0x60000001",
            "removed 0x6F000001",
            "found 0x50000007 0x60000002"
        ],
        "hidden"
    );
    assert_eq!(marked(&run), [NEIGHBOUR, MONSTER, MONSTER]);
    stir(&mut run, 33.82, 5);
    assert_eq!(
        told(&mut run),
        [
            "changed 0x50000007",
            "changed 0x60000002",
            "moved 0x60000002",
            "moved 0x50000007",
            "found 0x50000007 0x60000002"
        ],
        "while hidden"
    );

    choose(Look::Faded);
    assert_eq!(
        told(&mut run),
        ["created 0x60000001", "created 0x6F000001", everyone],
        "shown again"
    );
    assert_eq!(marked(&run), all_marks);
    stir(&mut run, 33.84, 6);
    let all = told(&mut run);
    for line in ["changed 0x60000001", "moved 0x60000001"] {
        assert!(all.iter().any(|l| l == line), "{line}: {all:?}");
    }
    store::clear();
}
