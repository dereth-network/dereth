//! Two movement controls held together on the retail data, in a session the player entered at
//! Holtburg, answered by the client's own movement and physics: forward and a strafe carry the
//! character between where forward alone and the strafe alone carry it, and a jump with both held
//! leaps between them too. The desktop client runs the same runtime and the same plugin host, so
//! these are its answers too.
//! Fixture: the shipped retail DAT records, first-login-walk-jump's recorded login into the world
//! (fed on to the moment the server shows the character), and a plugin written for the test.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The plugin: on `/diagonal`, it moves the character forward, to the right, and both at once, and
/// jumps forward and to the right, each from the same heading, and prints the bearing of each.
const MAIN: &str = r#"
local function bearing(a, b)
	local dn, de = (b.ns - a.ns) * 240, (b.ew - a.ew) * 240
	return math.deg(math.atan2(de, dn)) % 360, math.sqrt(dn * dn + de * de)
end
local function moved(kind)
	await(nav.face(0, { at_once = true }))
	local from = game.player.position
	local ok = pawait(nav.motion(kind, 1500))
	task.sleep(500)
	local way, d = bearing(from, game.player.position)
	return ok, way, d
end
commands.add("diagonal", "move and jump on a diagonal", function()
	task.spawn(function()
		local ok1, ahead = moved("forward")
		local ok2, side = moved("strafe_right")
		local ok3, both, d = moved({ "forward", "strafe_right" })
		print("motion", ok1, ok2, ok3, d > 1, both > ahead + 5, both < side - 5)
		await(nav.face(0, { at_once = true }))
		local from = game.player.position
		local ok = pawait(nav.jump({ ms = 300, direction = { "forward", "strafe_right" } }))
		task.sleep(1500)
		local way, d2 = bearing(from, game.player.position)
		print("jump", ok, d2 > 1, way > 5, way < 85)
	end)
end)
"#;

/// Behaviour: plugins.nav.on-the-retail-data-two-controls-held-together-move-on-a-diagonal
/// In a replayed login at Holtburg, from one heading each time: a motion holding forward and a
/// strafe to the right carries the character on a bearing between where forward alone and the
/// strafe alone carry it, well clear of each; a jump with both held leaps between north and east.
///
/// Falsified by a pair that holds only one of its controls, or moves the character no way at all.
#[test]
fn on_the_retail_data_two_controls_held_together_move_on_a_diagonal() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!("dere-diagonal-{}", std::process::id()));
    let package = dir.join("diagonal");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.diagonal\"\nname = \"Diagonal\"\nversion = \"0.1.0\"\napi = \"0.15\"\n\n\
         [permissions]\n\"act.interactive\" = \"Moves when the test asks.\"\n\n\
         [capabilities]\nrequired = [\"nav.moveto\"]\n",
    )
    .expect("the manifest");
    std::fs::write(package.join("main.lua"), MAIN).expect("the plugin");
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        world: true,
        plugins: vec![package],
        ..Options::default()
    };
    let commands = parse(
        "login first-login-walk-jump +Aldis\n\
         replay 9\n\
         tick 30\n\
         say /diagonal\n\
         tick 900\n\
         plugin console test.diagonal\n\
         quit\n",
    )
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let result = run(&commands, &opts, &mut out);
    let _ = std::fs::remove_dir_all(&dir);
    result.expect("the run finishes");
    let text = String::from_utf8(out).expect("text");
    let console: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("console test.diagonal: "))
        .collect();
    assert_eq!(
        console,
        [
            "motion\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue",
            "jump\ttrue\ttrue\ttrue\ttrue",
        ],
        "{text}"
    );
}
