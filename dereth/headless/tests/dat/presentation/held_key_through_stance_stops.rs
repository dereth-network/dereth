//! A movement key held while the server changes the character's stance, measured as the server
//! sees it: the movement events (`Movement_MoveToState`) the client sends, and whether the body
//! runs again once the server's stop has played out.
//! Fixture: the shipped retail DAT records and the `combat-mode-while-moving` recording, whose
//! player holds the forward key from 27.64 s to 35.02 s while the server stops him for a stance
//! change twice (Magic at 29.73 s, back to peace at 33.08 s). Its client sends a movement event
//! for the press and one for the release, and none between. The recording is replayed and the
//! key is pressed and let go at its own moments; a plugin written for the test counts.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The plugin: `/watch` starts counting the movement events sent and keeping the body's place
/// every 50 ms of the client's clock (two frames in three); `/tally` says each event's forward
/// motion and stance, and how many times the body set off running.
const MAIN: &str = r#"
local watching, sent, samples = false, {}, {}
local FORWARD = { [0x45000005] = "WalkForward", [0x45000006] = "WalkBackward" }
local STYLE = { [0x80000049] = "Magic" }
task.every(50, function()
	local p = game.player.position
	if watching and p ~= nil and p.cell ~= nil then
		local bx = bit32.rshift(p.cell, 24)
		local by = bit32.band(bit32.rshift(p.cell, 16), 0xFF)
		samples[#samples + 1] = { os.clock(), bx * 192 + p.x, by * 192 + p.y }
	end
end)
messages.on("Movement_MoveToState", function(m)
	if m.dir ~= "sent" or not watching then
		return
	end
	local f = m.fields or {}
	local r = f.raw_motion_state or (f.pack and f.pack.raw_motion_state) or f
	local forward = r.forward_command == nil and "Ready" or (FORWARD[r.forward_command] or tostring(r.forward_command))
	local style = r.current_style == nil and "NonCombat" or (STYLE[r.current_style] or tostring(r.current_style))
	sent[#sent + 1] = forward .. "/" .. style
end)
commands.add("watch", "count the movement events", function()
	watching = true
end)
-- A run starts when the body goes faster than 2 m/s after going slower than 0.5 m/s. The body
-- moves every other frame offline and the samples come one or two frames apart, so speed is taken
-- from the latest sample at least 0.19 s (six frames) before.
commands.add("tally", "say what was counted", function()
	watching = false
	local runs, moving, j = 0, false, 1
	for i = 2, #samples do
		while samples[i][1] - samples[j + 1][1] >= 0.19 do
			j = j + 1
		end
		local a, b = samples[j], samples[i]
		if b[1] - a[1] >= 0.19 then
			local v = math.sqrt((b[2] - a[2]) ^ 2 + (b[3] - a[3]) ^ 2) / (b[1] - a[1])
			if not moving and v > 2 then
				moving = true
				runs = runs + 1
			elseif moving and v < 0.5 then
				moving = false
			end
		end
	end
	print("sent", table.concat(sent, " "))
	print("runs", runs)
end)
"#;

/// Replay the recording's login and run `keys`, the script lines that press and let go of the
/// key, between `/watch` and `/tally`; answer the plugin's console lines, each split at its tabs.
fn console(name: &str, keys: &str) -> Vec<Vec<String>> {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!(
        "dere-held-key-stance-stops-{name}-{}",
        std::process::id()
    ));
    let package = dir.join("stance");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.stance\"\nname = \"Stance\"\nversion = \"0.1.0\"\napi = \"0.7\"\n\n\
         [permissions]\nmessages = \"Counts the movement messages the client sends.\"\n\n\
         [capabilities]\nrequired = [\"messages\"]\n",
    )
    .expect("the manifest");
    std::fs::write(package.join("main.lua"), MAIN).expect("the plugin");
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        world: true,
        plugins: vec![package],
        // What the plugin counts decides the outcome, not how busy the machine is.
        plugin_call_budget_ms: Some(10_000.0),
        ..Options::default()
    };
    // `replay` runs on from the last record it fed: the login ends at 5.43 s, and 22.12 s more
    // feeds up to the server's report at 27.544 s, just before the player's press at 27.64 s.
    let commands = parse(&format!(
        "login combat-mode-while-moving +Dorsvane\n\
         replay 22.12\n\
         say /watch\n\
         {keys}\
         tick 15\n\
         say /tally\n\
         tick 2\n\
         plugin console test.stance\n\
         quit\n"
    ))
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let result = run(&commands, &opts, &mut out);
    let _ = std::fs::remove_dir_all(&dir);
    result.expect("the run finishes");
    let text = String::from_utf8(out).expect("text");
    text.lines()
        .filter_map(|l| l.strip_prefix("console test.stance: "))
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

/// The line of `lines` that starts with `word`.
fn line<'a>(lines: &'a [Vec<String>], word: &str) -> &'a [String] {
    lines
        .iter()
        .find(|l| l.first().is_some_and(|w| w == word))
        .unwrap_or_else(|| panic!("no {word} line in {lines:?}"))
}

/// Behaviour: movement.server-control.a-key-held-through-the-servers-stance-stops-sends-only-its-press-and-release
/// The player presses the forward key at the recorded moment and holds it while the recording's
/// server stops him twice for a stance change; he lets it go at 35.02 s, as the recording's
/// player did. After each stop the body runs on by itself on the held key, three runs in all,
/// and the client sends what the recorded client sent: the press and the release, nothing else.
///
/// Falsified by sending the server's stop (a Ready in the new stance) and the held key's
/// re-assertion when control comes back (a WalkForward): six events, not two.
#[test]
fn a_key_held_through_the_servers_stance_stops_sends_its_press_and_release_alone() {
    // From 27.544 s: 7 s more feeds up to the report at 34.538 s, both stance answers among them;
    // thirteen frames more is 35.0 s.
    let lines = console(
        "held",
        "begin MovementForward\nreplay 7.0\ntick 13\nend MovementForward\n",
    );
    assert_eq!(
        line(&lines, "sent"),
        ["sent", "WalkForward/NonCombat Ready/NonCombat"],
        "{lines:?}"
    );
    assert_eq!(line(&lines, "runs"), ["runs", "3"], "{lines:?}");
}

/// Behaviour: movement.server-control.a-press-during-the-servers-hold-is-sent-and-a-release-is-not
/// The player holds the forward key into the recording's first stance stop, lets it go while the
/// server's stop still plays out and presses it again before it ends. The release leaves the key's
/// list and tells the server nothing; the press takes control back and is sent, in the new stance.
/// The second stop is held through as before, and the final release is sent.
///
/// Falsified by a gate that keeps every movement event in while the server holds the movement:
/// the press during the hold is not sent.
#[test]
fn a_press_during_the_servers_hold_is_sent_and_a_release_is_not() {
    // From 27.544 s: 2.2 s more feeds the first stance answer at 29.735 s. The key is let go two
    // tenths of a second into the stop and pressed again three tenths later, both before the stop
    // has played out; 4.8 s more feeds the second answer, and the key is let go once that stop has
    // played out too.
    let lines = console(
        "repress",
        "begin MovementForward\nreplay 2.2\ntick 6\nend MovementForward\ntick 9\n\
         begin MovementForward\nreplay 4.8\ntick 20\nend MovementForward\n",
    );
    assert_eq!(
        line(&lines, "sent"),
        [
            "sent",
            "WalkForward/NonCombat WalkForward/Magic Ready/NonCombat"
        ],
        "{lines:?}"
    );
}
