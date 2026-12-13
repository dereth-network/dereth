//! Who changed the selection: `world.selection_changed` says it as `source` (a plugin, with its
//! id; the player's mouse or key; the client itself; or a sender that did not say), and a host that
//! cannot tell says `unknown` for every change. Fixture: a scripted world with two creatures and
//! two plugins loaded.

use dereth_client_contract::actions::mapped as action;
use dereth_client_contract::UiRequest;
use dereth_plugin_host::Package;
use dereth_primitives::ObjectId;
use dereth_rules::weenie::item_type;
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{PluginRun, ScriptedObject, SCRIPTED_PLAYER};

dereth_testkit::scenarios! {
    scenario_a_selection_change_says_who_made_it => a_selection_change_says_who_made_it ["plugins.events.a-selection-change-says-who-made-it"],
    scenario_a_host_that_cannot_tell_who_changed_the_selection_says_unknown => a_host_that_cannot_tell_who_changed_the_selection_says_unknown ["plugins.events.a-host-that-cannot-tell-who-changed-the-selection-says-unknown"],
}

const DRUDGE: u32 = 0x8000_1101;
const MITE: u32 = 0x8000_1102;

const LISTER: &str = "test.lister";
const OTHER: &str = "test.other";

/// Prints each selection change with who made it (its command, `/<verb> <id>`, selects).
fn hears_source(verb: &str) -> String {
    format!(
        r#"
commands.add("{verb}", "", function(args)
	act.select(tonumber(args))
end)
on("world.selection_changed", function(e)
	print("heard " .. tostring(e.id) .. " " .. tostring(e.source) .. " " .. tostring(e.plugin))
end)
"#
    )
}

fn package(id: &str, main: &str) -> Package {
    let manifest = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\
         [permissions]\n\"act.interactive\" = \"Selects.\"\n"
    );
    Package {
        origin: id.into(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    }
}

/// A scripted world that allows automation, with two creatures and the two plugins loaded, on a
/// host that can tell who changed the selection or not.
fn world(tells: bool) -> PluginRun {
    let mut run = PluginRun::with_config(|c| c.selection_source = tells);
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(package(LISTER, &hears_source("lsel")));
    run.load(package(OTHER, &hears_source("osel")));
    let creature = |id, name: &str, ns| ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::CREATURE,
        place: Some((ns, 33.8)),
        ..ScriptedObject::default()
    };
    run.scripted_world(
        "Tester",
        vec![
            creature(DRUDGE, "Drudge Skulker", 42.2),
            creature(MITE, "Mite Scion", 42.3),
        ],
    );
    run.advance(0.5);
    run
}

fn last_heard(run: &PluginRun, plugin: &str) -> String {
    run.console(plugin)
        .into_iter()
        .rev()
        .find(|l| l.starts_with("heard "))
        .unwrap_or_default()
}

/// Behaviour: plugins.events.a-selection-change-says-who-made-it
fn a_selection_change_says_who_made_it() {
    let mut run = world(true);

    // A plugin's own select: the plugin, by id, to it and to the other plugin alike.
    run.type_line(&format!("/lsel {DRUDGE}"));
    run.advance(0.5);
    let drudge = format!("heard {DRUDGE} plugin {LISTER}");
    assert_eq!(
        last_heard(&run, LISTER),
        drudge,
        "{:#?}",
        run.console(LISTER)
    );
    assert_eq!(last_heard(&run, OTHER), drudge, "{:#?}", run.console(OTHER));

    // Another plugin's select names that plugin, so each tells its own from the other's.
    run.type_line(&format!("/osel {MITE}"));
    run.advance(0.5);
    let mite = format!("heard {MITE} plugin {OTHER}");
    assert_eq!(last_heard(&run, LISTER), mite, "{:#?}", run.console(LISTER));
    assert_eq!(last_heard(&run, OTHER), mite, "{:#?}", run.console(OTHER));

    // The player's click on a panel: the mouse.
    run.player_asks_next_frame(UiRequest::Select(ObjectId(DRUDGE)));
    run.advance(0.2);
    assert_eq!(
        last_heard(&run, LISTER),
        format!("heard {DRUDGE} mouse nil"),
        "{:#?}",
        run.console(LISTER)
    );

    // The player's key: Select Self.
    run.player_presses(action::SELECTION_SELF);
    assert_eq!(
        last_heard(&run, LISTER),
        format!("heard {SCRIPTED_PLAYER} keyboard nil"),
        "{:#?}",
        run.console(LISTER)
    );

    // A request whose sender did not say who asked: unknown.
    run.asked_without_saying_who(UiRequest::Select(ObjectId(MITE)));
    assert_eq!(
        last_heard(&run, LISTER),
        format!("heard {MITE} unknown nil"),
        "{:#?}",
        run.console(LISTER)
    );

    // The client's own change: the selected creature is gone, and the selection with it.
    run.world_mut().delete_object(
        ObjectId(MITE),
        dereth_primitives::ServerTime(0.0),
        &mut dereth_client_model::NullSink,
    );
    run.remove(MITE);
    run.advance(0.2);
    assert_eq!(
        last_heard(&run, LISTER),
        "heard nil client nil",
        "{:#?}",
        run.console(LISTER)
    );
    note_asserted("plugins.events.a-selection-change-says-who-made-it");
}

/// Behaviour: plugins.events.a-host-that-cannot-tell-who-changed-the-selection-says-unknown
fn a_host_that_cannot_tell_who_changed_the_selection_says_unknown() {
    let mut run = world(false);
    run.type_line(&format!("/lsel {DRUDGE}"));
    run.advance(0.5);
    run.player_asks_next_frame(UiRequest::Select(ObjectId(MITE)));
    run.advance(0.2);
    run.player_presses(action::SELECTION_SELF);
    let heard: Vec<String> = run
        .console(OTHER)
        .into_iter()
        .filter(|l| l.starts_with("heard "))
        .collect();
    assert_eq!(
        heard,
        [
            format!("heard {DRUDGE} unknown nil"),
            format!("heard {MITE} unknown nil"),
            format!("heard {SCRIPTED_PLAYER} unknown nil"),
        ],
        "{:#?}",
        run.console(OTHER)
    );
    note_asserted("plugins.events.a-host-that-cannot-tell-who-changed-the-selection-says-unknown");
}
