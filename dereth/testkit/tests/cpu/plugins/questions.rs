//! The game's Yes/No questions that follow a plugin's own give or use: that plugin's alone to
//! answer, and every other question the player's.

use dereth_plugin_host::Package;
use dereth_primitives::ObjectId;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{PluginRun, ScriptedObject, SCRIPTED_PLAYER};

dereth_testkit::scenarios! {
    scenario_a_question_after_a_plugins_own_give_or_use_is_its_alone_to_answer => a_question_after_a_plugins_own_give_or_use_is_its_alone_to_answer ["plugins.actions.a-question-after-a-plugins-own-give-or-use-is-its-alone-to-answer"],
}

const NPC: u32 = 0x8000_0E01;
const TOKEN: u32 = 0x8000_0E02;
const GEM: u32 = 0x8000_0E03;

/// A plugin that gives (`/give <item> <to>`) and uses (`/use <item>`) and answers the questions
/// that follow as told (`/answer yes|no|wait`), printing what it hears.
const GIVER: &str = r#"
local answer = nil
commands.add("answer", "", function(args)
	answer = args
end)
commands.add("give", "", function(args)
	local item, to = string.match(args, "(%d+) (%d+)")
	items.give(tonumber(item), tonumber(to))
end)
commands.add("use", "", function(args)
	act.use(tonumber(args))
end)
on("game.confirm", function(e)
	print("asked " .. e.question .. " " .. e.type .. " after " .. e.after .. " " .. e.object .. ": " .. e.text)
	if answer == "wait" then
		return
	end
	task.spawn(function()
		local ok, why = pawait(act.confirm(e.question, answer == "yes"))
		print("confirmed " .. tostring(ok) .. " " .. tostring(why))
	end)
end)
"#;

/// Another plugin, which tries to answer a question it was not told.
const OTHER_PLUGIN: &str = r#"
commands.add("guess", "", function(args)
	task.spawn(function()
		local ok, why = pawait(act.confirm(tonumber(args), true))
		print("guessed " .. tostring(ok) .. " " .. tostring(why))
	end)
end)
on("game.confirm", function(e)
	print("asked " .. e.question)
end)
"#;

fn package(id: &str, main: &str) -> Package {
    let manifest = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\
         [permissions]\n\"auto.trade\" = \"Gives.\"\n\"auto.nav\" = \"Uses.\"\n\
         \"act.interactive\" = \"Commands.\"\n"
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

/// Something in the pack.
fn held(id: u32, name: &str) -> ScriptedObject {
    ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::MISC,
        container: Some(SCRIPTED_PLAYER),
        stack: Some(1),
        useability: Some(0x08),
        ..ScriptedObject::default()
    }
}

/// A scripted world that allows automation, with a person to give to, a token for them and an
/// augmentation gem in the pack, and `plugins` loaded.
fn world(plugins: &[(&str, &str)]) -> PluginRun {
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    for (id, main) in plugins {
        run.load(package(id, main));
    }
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: NPC,
                name: "Nalicana".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::STUCK,
                place: Some((42.2, 33.8001)),
                ..ScriptedObject::default()
            },
            held(TOKEN, "Gauntlet Token"),
            held(GEM, "Clutch of the Miser"),
        ],
    );
    run.advance(0.5);
    run
}

fn said(run: &PluginRun, plugin: &str, line: &str) -> bool {
    run.console(plugin).iter().any(|l| l.contains(line))
}

fn sent(run: &PluginRun, what: &str) -> bool {
    run.sent().iter().any(|s| s == what)
}

/// Behaviour: plugins.actions.a-question-after-a-plugins-own-give-or-use-is-its-alone-to-answer
fn a_question_after_a_plugins_own_give_or_use_is_its_alone_to_answer() {
    const P: &str = "test.giver";
    const OTHER: &str = "test.other";
    let mut run = world(&[(P, GIVER), (OTHER, OTHER_PLUGIN)]);
    // The plugin's own give: the Yes/No that follows it is the plugin's alone, and its answer
    // goes to the server.
    run.type_line("/answer yes");
    run.type_line(&format!("/give {TOKEN} {NPC}"));
    run.advance(0.5);
    assert!(
        sent(&run, &format!("give {TOKEN:#x} {NPC:#x} 1")),
        "{:?}",
        run.sent()
    );
    run.ask(7, 0x91, "Give the token?");
    run.advance(0.5);
    assert!(
        said(
            &run,
            P,
            &format!("asked 145 yes_no after give {NPC}: Give the token?")
        ),
        "{:#?}",
        run.console(P)
    );
    assert!(!said(&run, OTHER, "asked"), "{:#?}", run.console(OTHER));
    assert!(sent(&run, "confirm 7 0x91 yes"), "{:?}", run.sent());
    assert!(said(&run, P, "confirmed true"), "{:#?}", run.console(P));
    // Its own use of an augmentation gem: the question is the plugin's too. Another plugin may
    // not answer it, and left unanswered it is answered No.
    run.type_line("/answer wait");
    run.type_line(&format!("/use {GEM}"));
    run.advance(0.5);
    assert!(sent(&run, &format!("use {GEM:#x}")), "{:?}", run.sent());
    run.ask(6, 0x92, "Use the gem?");
    run.advance(0.5);
    assert!(
        said(&run, P, &format!("asked 146 augmentation after use {GEM}")),
        "{:#?}",
        run.console(P)
    );
    run.type_line("/guess 146");
    run.advance(0.5);
    assert!(
        said(&run, OTHER, "guessed false not_yours"),
        "{:#?}",
        run.console(OTHER)
    );
    assert!(!sent(&run, "confirm 6 0x92 no"));
    run.advance(11.0);
    assert!(sent(&run, "confirm 6 0x92 no"), "{:?}", run.sent());
    // After the plugin's give the player used something of their own: the question is the
    // player's, and no plugin hears or answers it.
    run.type_line("/answer yes");
    run.type_line(&format!("/give {TOKEN} {NPC}"));
    run.advance(0.5);
    run.world_mut()
        .attempt_use(&mut dereth_client_model::NullRequests, ObjectId(GEM));
    run.ask(7, 0x93, "Give the token?");
    run.advance(11.0);
    assert!(!said(&run, P, "asked 147"), "{:#?}", run.console(P));
    assert!(!run.sent().iter().any(|s| s.starts_with("confirm 7 0x93")));
    // Long after the plugin's own give, a question is the player's too.
    run.type_line(&format!("/give {TOKEN} {NPC}"));
    run.advance(31.0);
    run.ask(7, 0x94, "Give the token?");
    run.advance(11.0);
    assert!(!said(&run, P, "asked 148"), "{:#?}", run.console(P));
    assert!(!run.sent().iter().any(|s| s.starts_with("confirm 7 0x94")));
    note_asserted(
        "plugins.actions.a-question-after-a-plugins-own-give-or-use-is-its-alone-to-answer",
    );
}
