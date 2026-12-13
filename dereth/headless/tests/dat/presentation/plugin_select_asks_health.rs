//! A plugin's selection on the headless client asks what the game's own selection asks: a
//! creature selected is asked for its health, as the player's selection in the game's interface
//! asks it, though this client has no interface to show the health in.
//! Fixture: the shipped retail DAT records, melee-attack-run's recorded login into the world and
//! the twenty seconds after it, and a plugin package written to a scratch folder.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

const MANIFEST: &str = "id = \"test.health\"\nname = \"Health\"\nversion = \"1.0.0\"\napi = \"0.8\"\n\
contexts = [\"pregame\", \"world\"]\n[permissions]\n\"messages\" = \"Hears what the client sends.\"\n\
\"act.interactive\" = \"Selects when asked.\"\n";

const MAIN: &str = r#"
on("messages.Combat_QueryHealth", function(e)
	if e.dir == "sent" then
		print("asked", e.fields.target)
	end
end)
commands.add("pick", "select the nearest creature", function()
	local m = game.world:first({ monster = true, sort = "distance" })
	print("selecting", m and m.id)
	if m then
		act.select(m.id)
	end
end)
"#;

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
/// The plugin selects the nearest creature with `act.select`; the client asks the server for that
/// creature's health, and for nothing else's.
///
/// Falsified by a client with no interface that asks nothing on a selection: the plugin selects
/// the creature and never hears a health query go out.
#[test]
fn a_creature_a_plugin_selects_on_the_headless_client_is_asked_for_its_health() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!("dereth-headless-health-{}", std::process::id()));
    let package = dir.join("health");
    std::fs::create_dir_all(&package).expect("a scratch folder");
    std::fs::write(package.join("plugin.toml"), MANIFEST).expect("the manifest");
    std::fs::write(package.join("main.lua"), MAIN).expect("the script");
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        world: true,
        plugins: vec![package],
        ..Options::default()
    };
    let commands = parse(
        "login melee-attack-run +Dorsvane\n\
         replay 20\n\
         say /pick\n\
         tick 10\n\
         plugin console test.health\n\
         quit\n",
    )
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    run(&commands, &opts, &mut out).expect("the run finishes");
    let text = String::from_utf8(out).expect("text");
    let _ = std::fs::remove_dir_all(&dir);
    let console: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("console test.health: "))
        .collect();
    let selected = console
        .iter()
        .find_map(|l| l.strip_prefix("selecting\t"))
        .filter(|id| *id != "nil")
        .unwrap_or_else(|| panic!("no creature to select: {text}"));
    let asked: Vec<&str> = console
        .iter()
        .filter_map(|l| l.strip_prefix("asked\t"))
        .collect();
    assert_eq!(asked, [selected], "{text}");
}
