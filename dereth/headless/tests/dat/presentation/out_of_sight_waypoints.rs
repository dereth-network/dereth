//! The Tank's walk through a route whose waypoints are each out of a straight line of sight, as
//! the server sees it: the character runs on from one waypoint to the next along the client's own
//! walking route, never standing and never letting the forward key go between them, and stops at
//! the route's end. The desktop client runs the same runtime and the same plugin host, so this is
//! its walk too.
//! Fixture: the shipped retail DAT records, first-login-walk-jump's recorded login into the world
//! at Holtburg, the Tank package as it ships, and a plugin written for the test that watches the
//! character's place every 50 ms and the movement events the client sends.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The watching plugin: `/watchwalk` starts keeping the character's place every 50 ms of the
/// client's clock (two frames in three) and the movement events sent; `/walked` says, from the
/// first sample the character moved in to the last movement event, how many samples it stood
/// still in; from the first event that pressed the forward key, how many events were sent and how
/// many of those before the last let the key go; and what the last event held and how many
/// samples the character moved in after it.
const WATCH: &str = r#"
local watching, places, sent = false, {}, {}
task.every(50, function()
	local p = game.player.position
	if watching and p ~= nil and p.cell ~= nil then
		local bx = bit32.rshift(p.cell, 24)
		local by = bit32.band(bit32.rshift(p.cell, 16), 0xFF)
		places[#places + 1] = { os.clock(), bx * 192 + p.x, by * 192 + p.y }
	end
end)
messages.on("Movement_MoveToState", function(m)
	if m.dir ~= "sent" or not watching then
		return
	end
	local f = m.fields or {}
	local r = f.raw_motion_state or (f.pack and f.pack.raw_motion_state) or f
	sent[#sent + 1] = { os.clock(), r.forward_command ~= nil }
end)
commands.add("watchwalk", "watch the character", function()
	watching = true
end)
commands.add("walked", "say how the character walked", function()
	local function moved(i)
		local a, b = places[i - 1], places[i]
		return math.abs(b[2] - a[2]) + math.abs(b[3] - a[3]) > 0.001
	end
	local first = nil
	for i = 2, #places do
		if moved(i) then
			first = places[i][1]
			break
		end
	end
	local last = sent[#sent]
	if first == nil or last == nil then
		print("walked", "never")
		return
	end
	local standing, after = 0, 0
	for i = 2, #places do
		local t = places[i][1]
		if t > first and t < last[1] and not moved(i) then
			standing = standing + 1
		elseif t > last[1] + 0.5 and moved(i) then
			after = after + 1
		end
	end
	local pressed, let_go, events = false, 0, 0
	for i = 1, #sent do
		pressed = pressed or sent[i][2]
		if pressed then
			events = events + 1
			if i < #sent and not sent[i][2] then
				let_go = let_go + 1
			end
		end
	end
	print("walked", "standing", standing, "let go", let_go, "events", events)
	print("ended", last[2] and "running" or "stopped", "moved after", after)
end)
"#;

/// Behaviour: plugins.samples.the-tank-runs-through-its-routes-plain-waypoints
/// A route of four waypoints north of where the character enters Holtburg, 15 m apart and bending
/// a few degrees at each, given by map coordinates without a height: none is in a straight line of
/// sight, so the Tank walks each along the client's walking route there. The character runs on
/// through all four without standing still or letting the forward key go: from the forward key's
/// press when the walk starts, every movement event the client sends keeps it held (turns on the
/// way may send their own) until its release at the route's end, and the character stands there.
///
/// Falsified by a stop at each waypoint before the walk to the next is started: the forward key
/// let go three times, and the character standing still at each.
#[test]
fn the_tank_runs_on_through_out_of_sight_waypoints_and_stops_at_the_routes_end() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!(
        "dere-out-of-sight-waypoints-{}",
        std::process::id()
    ));
    let watch = dir.join("watch");
    std::fs::create_dir_all(&watch).expect("a temporary folder");
    std::fs::write(
        watch.join("plugin.toml"),
        "id = \"test.watch\"\nname = \"Watch\"\nversion = \"0.1.0\"\napi = \"0.7\"\n\
         contexts = [\"world\"]\n\n\
         [permissions]\nmessages = \"Watches the movement messages the client sends.\"\n\n\
         [capabilities]\nrequired = [\"messages\"]\n",
    )
    .expect("the manifest");
    std::fs::write(watch.join("main.lua"), WATCH).expect("the plugin");
    let tank = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/tank");
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        world: true,
        plugins: vec![tank, watch],
        plugin_policy: Some(String::from(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )),
        // The Tank's own work decides what happens, not how busy the machine is.
        plugin_call_budget_ms: Some(10_000.0),
        ..Options::default()
    };
    let commands = parse(
        "login first-login-walk-jump +Aldis\n\
         replay 9\n\
         tick 30\n\
         say /tank set EnableCombat false\n\
         say /tank set EnableBuffing false\n\
         say /tank set EnableLooting false\n\
         say /tank route new once\n\
         say /tank route add 42.3380N 33.8277E\n\
         say /tank route add 42.4005N 33.8340E\n\
         say /tank route add 42.4630N 33.8277E\n\
         say /tank route add 42.5255N 33.8340E\n\
         say /watchwalk\n\
         say /tank start\n\
         tick 2700\n\
         say /walked\n\
         tick 1\n\
         plugin console network.dereth.tank\n\
         plugin console test.watch\n\
         quit\n",
    )
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let result = run(&commands, &opts, &mut out);
    let _ = std::fs::remove_dir_all(&dir);
    result.expect("the run finishes");
    let text = String::from_utf8(out).expect("text");
    let tank: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("console network.dereth.tank: "))
        .collect();
    let said = |s: &str| tank.iter().any(|l| l.contains(s));
    for waypoint in 1..=4 {
        assert!(
            said(&format!(
                "waypoint {waypoint} is out of sight; walking the client's route to it"
            )),
            "{text}"
        );
    }
    assert!(said("route: finished"), "{text}");
    let watched: Vec<Vec<&str>> = text
        .lines()
        .filter_map(|l| l.strip_prefix("console test.watch: "))
        .map(|l| l.split('\t').collect())
        .collect();
    let line = |word: &str| {
        watched
            .iter()
            .find(|l| l.first() == Some(&word))
            .unwrap_or_else(|| panic!("no {word} line: {text}"))
            .clone()
    };
    let walked = line("walked");
    assert_eq!(
        walked[..5],
        ["walked", "standing", "0", "let go", "0"],
        "{text}"
    );
    let events: u32 = walked[6].parse().expect("a count of events");
    assert!(
        walked[5] == "events" && events >= 2,
        "the press and the release at least: {text}"
    );
    assert_eq!(
        line("ended"),
        ["ended", "stopped", "moved after", "0"],
        "{text}"
    );
}
