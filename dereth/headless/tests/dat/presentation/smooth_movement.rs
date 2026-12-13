//! A plugin's movement of the character, measured as the server sees it: the movement events
//! (`Movement_MoveToState`) the client sends while the plugin runs and steers the character, and
//! how fast the body goes each frame. In a session the player entered at Holtburg, the character
//! runs north up the open street, steered by the plugin; the desktop client runs the same runtime
//! and the same plugin host, so these are its numbers too.
//! Fixture: the shipped retail DAT records, first-login-walk-jump's recorded login into the world
//! (fed on to the moment the server shows the character), and a plugin written for the test.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The plugin: each command runs one pattern, counting the movement events sent while it runs
/// and keeping the body's place each frame, then says what it counted and how slow the body went.
const MAIN: &str = r#"
local now, recording, samples, facing = 0, false, {}, nil
local events, stops = 0, 0
on("frame.facts", function(e)
	now = e.time["local"]
	local p = e.player_place
	if p ~= nil then
		facing = p.heading
	end
	if recording and p ~= nil then
		local bx = bit32.rshift(p.cell, 24)
		local by = bit32.band(bit32.rshift(p.cell, 16), 0xFF)
		samples[#samples + 1] = { now, bx * 192 + p.x, by * 192 + p.y }
	end
end)
messages.on("Movement_MoveToState", function(m)
	if m.dir ~= "sent" or not recording then
		return
	end
	events = events + 1
	local f = m.fields or {}
	local r = f.raw_motion_state or (f.pack and f.pack.raw_motion_state) or f
	if r.forward_command == nil then
		stops = stops + 1
	end
end)

local function begin()
	samples, events, stops = {}, 0, 0
	recording = true
	return now
end

-- From the first frame the body goes faster than 2 m/s until `to`: the slowest it goes, and the
-- longest and the whole of the time it goes slower than 1 m/s. The body moves every other frame
-- offline, so speed is taken over two frames.
local function speeds(to)
	local slowest, longest, slow, since, moving = math.huge, 0, 0, nil, false
	for i = 3, #samples do
		local a, b = samples[i - 2], samples[i]
		local v = math.sqrt((b[2] - a[2]) ^ 2 + (b[3] - a[3]) ^ 2) / (b[1] - a[1])
		moving = moving or v > 2
		if moving and b[1] <= to then
			slowest = math.min(slowest, v)
			if v < 1 then
				since = since or a[1]
				longest = math.max(longest, b[1] - since)
				slow = slow + (b[1] - samples[i - 1][1])
			else
				since = nil
			end
		end
	end
	return slowest, longest, slow
end

local function report(to)
	recording = false
	local slowest, longest, slow = speeds(to)
	print("events", events, "stops", stops)
	print("slowest", string.format("%.1f", slowest), "longest", string.format("%.2f", longest),
		"slow", string.format("%.2f", slow))
end

-- Run by the run lock, a heading correction every second, `swing` degrees either side of north.
local function corrected(swing, held)
	task.spawn(function()
		pawait(nav.face(0))
		task.sleep(500)
		begin()
		local p
		if held then
			p = nav.motion("forward")
		else
			await(nav.autorun(true))
		end
		local sign = 1
		for _ = 1, 10 do
			task.sleep(1000)
			sign = -sign
			pawait(nav.face((sign * swing) % 360))
		end
		local to = now
		if held then
			nav.release("forward")
			print("held", p.state)
		else
			nav.autorun(false)
		end
		task.sleep(1500)
		report(to)
	end)
end

commands.add("run", "run up the street", function()
	task.spawn(function()
		pawait(nav.face(0))
		task.sleep(500)
		begin()
		await(nav.autorun(true))
		task.sleep(8000)
		local to = now
		nav.autorun(false)
		task.sleep(1500)
		report(to)
	end)
end)
commands.add("narrow", "run, steering a little", function()
	corrected(8, false)
end)
commands.add("wide", "run, steering a lot", function()
	corrected(30, false)
end)
commands.add("held", "hold forward, steering a little", function()
	corrected(8, true)
end)
commands.add("stand", "turn where it stands", function()
	task.spawn(function()
		begin()
		local sign = 1
		for _ = 1, 6 do
			sign = -sign
			pawait(nav.face((sign * 30) % 360))
		end
		report(now)
	end)
end)
commands.add("snap", "turn at once where it stands", function()
	task.spawn(function()
		begin()
		local sign, longest = 1, 0
		for _ = 1, 6 do
			sign = -sign
			local t = now
			pawait(nav.face((sign * 75) % 360, { at_once = true }))
			longest = math.max(longest, now - t)
			task.sleep(300)
		end
		report(now)
		print("longest", string.format("%.2f", longest))
		-- A turn of the client's under way, then one at once: the body stays where the second
		-- set it.
		nav.face(180)
		task.sleep(200)
		pawait(nav.face(90, { at_once = true }))
		task.sleep(3000)
		print("after", string.format("%.0f", facing or -1))
	end)
end)
-- Twenty-five metres south-west, behind a building, walked along the client's route a corner at
-- a time.
commands.add("route", "walk round a building", function()
	task.spawn(function()
		local r = await(nav.path({ ns = 42.2029, ew = 33.7378, z = 94 }))
		begin()
		local ok = true
		for i = 2, #r.points do
			ok = ok and (pawait(nav.move_to(r.points[i], 1)))
		end
		print("arrived", ok)
		report(now)
	end)
end)
"#;

/// Run `command` in the plugin over the recorded login, for `frames` frames once it is typed, and
/// answer the plugin's console lines, each split at its tabs.
fn console(command: &str, frames: u32) -> Vec<Vec<String>> {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!(
        "dere-smooth-movement-{command}-{}",
        std::process::id()
    ));
    let package = dir.join("smooth");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.smooth\"\nname = \"Smooth\"\nversion = \"0.1.0\"\napi = \"0.8\"\n\n\
         [permissions]\n\"act.interactive\" = \"Moves when you type.\"\n\
         \"auto.nav\" = \"Moves on its own.\"\n\
         messages = \"Counts the movement messages the client sends.\"\n\n\
         [capabilities]\nrequired = [\"nav.moveto\", \"nav.path\", \"messages\"]\n",
    )
    .expect("the manifest");
    std::fs::write(package.join("main.lua"), MAIN).expect("the plugin");
    let opts = Options {
        dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
        world: true,
        plugins: vec![package],
        plugin_policy: Some(String::from(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )),
        // What the plugin measures decides the outcome, not how busy the machine is.
        plugin_call_budget_ms: Some(10_000.0),
        ..Options::default()
    };
    let commands = parse(&format!(
        "login first-login-walk-jump +Aldis\n\
         replay 9\n\
         tick 30\n\
         say /{command}\n\
         tick {frames}\n\
         plugin console test.smooth\n\
         quit\n"
    ))
    .expect("the script parses");
    let mut out: Vec<u8> = Vec::new();
    let result = run(&commands, &opts, &mut out);
    let _ = std::fs::remove_dir_all(&dir);
    result.expect("the run finishes");
    let text = String::from_utf8(out).expect("text");
    text.lines()
        .filter_map(|l| l.strip_prefix("console test.smooth: "))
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

/// A number the plugin said, the `at`th word of its `word` line.
fn number(lines: &[Vec<String>], word: &str, at: usize) -> f64 {
    line(lines, word)[at]
        .parse()
        .unwrap_or_else(|_| panic!("the {word} line's word {at} is no number: {lines:?}"))
}

/// Behaviour: movement.server-control.turning-the-run-lock-on-takes-control-back-before-the-run-starts
/// Entered over a recorded login, the server's own movement of the character still stands; the
/// plugin turns the run lock on, runs eight seconds and lets it go. The client sends two movement
/// events (the run lock on, then off) and the body, once it runs, never slows under 1 m/s.
///
/// Falsified by taking control back only at the frame's own retake, once the run is under way:
/// it stops the running body and starts it again, a stop and a run sent between the two.
#[test]
fn turning_the_run_lock_on_runs_without_a_stop_and_sends_on_and_off_alone() {
    let lines = console("run", 360);
    assert_eq!(
        line(&lines, "events"),
        ["events", "2", "stops", "1"],
        "{lines:?}"
    );
    assert!(number(&lines, "slowest", 1) >= 1.0, "{lines:?}");
}

/// Behaviour: plugins.nav.a-plugins-heading-corrections-while-running-send-only-position-reports
/// Running by the run lock, the plugin corrects its heading 8° either side of north every second,
/// ten times. Each correction is set at once and reaches the server in the position reports: the
/// client sends only the run lock's two movement events, and the body never slows under 1 m/s.
///
/// Falsified by a movement event for each heading set at once (twelve in all), or by a correction
/// that stops the run.
#[test]
fn narrow_corrections_while_running_send_no_movement_event_and_never_slow_the_run() {
    let lines = console("narrow", 480);
    assert_eq!(
        line(&lines, "events"),
        ["events", "2", "stops", "1"],
        "{lines:?}"
    );
    assert!(number(&lines, "slowest", 1) >= 1.0, "{lines:?}");
}

/// Behaviour: plugins.nav.a-wide-turn-while-running-sends-a-key-turns-two-movement-events
/// Running by the run lock, the plugin turns 60° each second, ten times, 30° either side of
/// north. Each turn is a turn key held while running, as a player's key turn is: two movement
/// events (the key down and up), so twenty-two with the run lock's on and off; the body never
/// slows under 1 m/s.
///
/// Falsified by a third event for the rest of a turn set at once, or a turn that stops the run.
#[test]
fn wide_turns_while_running_send_a_key_turns_two_events_and_never_slow_the_run() {
    let lines = console("wide", 600);
    assert_eq!(
        line(&lines, "events"),
        ["events", "22", "stops", "1"],
        "{lines:?}"
    );
    assert!(number(&lines, "slowest", 1) >= 1.0, "{lines:?}");
}

/// Behaviour: plugins.nav.a-held-control-runs-on-through-the-plugins-turns
/// The plugin holds the forward key with a motion that has no time, and corrects its heading 8°
/// either side of north every second, ten times. The forward key stays held through every turn,
/// its motion still pending at the end; the client sends the key's press and release alone, and
/// the body never slows under 1 m/s.
///
/// Falsified by a turn that replaces the held motion, letting the forward key go and standing the
/// character for the rest.
#[test]
fn a_held_forward_key_runs_on_through_the_plugins_turns() {
    let lines = console("held", 480);
    assert_eq!(line(&lines, "held"), ["held", "pending"], "{lines:?}");
    assert_eq!(
        line(&lines, "events"),
        ["events", "2", "stops", "1"],
        "{lines:?}"
    );
    assert!(number(&lines, "slowest", 1) >= 1.0, "{lines:?}");
}

/// Behaviour: movement.position-report.a-turn-to-heading-sends-no-movement-event
/// Standing, the plugin turns the character 60° six times with the client's turn-to-heading. The
/// turn changes nothing the body holds, so no movement event is sent; the heading reaches the
/// server in the position reports.
///
/// Falsified by a movement event for each turn asked for.
#[test]
fn a_turn_where_the_character_stands_sends_no_movement_event() {
    let lines = console("stand", 240);
    assert_eq!(
        line(&lines, "events"),
        ["events", "0", "stops", "0"],
        "{lines:?}"
    );
}

/// Behaviour: plugins.nav.a-turn-at-once-sets-the-heading-on-the-spot
/// Standing, the plugin turns the character 150° six times at once. Each turn is done within a
/// frame and sends no movement event: the heading reaches the server in the position reports, as
/// a heading set on the body does. A turn at once asked while the client's own turn-to-heading is
/// under way leaves the body where it set it.
///
/// Falsified by an at-once turn made as a turn-to-heading (each takes most of a second), or by one
/// that leaves the client's turn under way to carry the body on to 180°.
#[test]
fn a_turn_at_once_where_the_character_stands_is_done_in_a_frame_and_sends_no_movement_event() {
    let lines = console("snap", 360);
    assert_eq!(
        line(&lines, "events"),
        ["events", "0", "stops", "0"],
        "{lines:?}"
    );
    assert!(number(&lines, "longest", 1) < 0.1, "{lines:?}");
    assert_eq!(line(&lines, "after"), ["after", "90"], "{lines:?}");
}

/// Behaviour: plugins.nav.a-move-along-the-clients-route-stands-only-to-turn-at-a-sharp-corner
/// Walked corner by corner along the client's route round a building, each leg a move to the
/// next corner, the character turns as it runs and stands only to turn at the sharp corner, for
/// less than a second, and nowhere for more than eight tenths of one.
///
/// Falsified by a move that stops to turn whenever its target drifts 15° off, runs again before
/// its turn is done, and waits two seconds to ask for the rest: it stands a second and more, time
/// and again.
#[test]
fn a_route_walked_a_corner_at_a_time_stands_only_to_turn_at_its_sharp_corner() {
    let lines = console("route", 600);
    assert_eq!(line(&lines, "arrived"), ["arrived", "true"], "{lines:?}");
    assert!(number(&lines, "slowest", 3) <= 0.8, "{lines:?}");
    assert!(number(&lines, "slowest", 5) < 1.0, "{lines:?}");
}
