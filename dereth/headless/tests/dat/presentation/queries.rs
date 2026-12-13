//! What a plugin asks of the world on the retail data, in a session the player entered at
//! Holtburg: lines of sight to many targets at once from the client's own physics world, and
//! walking routes from its own planner with the options a plugin gives. A line behind a vendor is
//! clear until creatures are asked to block it, and then stops at the vendor; one behind a
//! building stops at its wall; at the building's edge a margin blocks a line that is clear
//! without one; a line to a place far off the loaded ground cannot be told. A route from a place
//! up the street starts there; one to a place no walk reaches ends near it when asked to; and one
//! to a place far off the loaded ground ends on the way there, not complete. The desktop client
//! runs the same runtime and the same plugin host, so these are its answers too.
//! Fixture: the shipped retail DAT records, first-login-walk-jump's recorded login into the world
//! (fed on to the moment the server shows the character), and a plugin written for the test.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The plugin: on `/ask`, it looks along lines of sight and asks for routes, and prints what it
/// found.
const MAIN: &str = r#"
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
-- Twenty-five metres south-west, behind a building; twenty north, up the street; a place
-- thirty-two metres east that no walk reaches; and the vendor six metres away.
local BEHIND = { ns = 42.2029, ew = 33.7378, z = 94 }
local OPEN = { ns = 42.2550 + 20 / 240, ew = 33.828, z = 94 }
local SHUT = { ns = 42.255, ew = 33.828 + 32 / 240, z = 94 }
local VENDOR = 2056994894
commands.add("ask", "ask the world", function()
	task.spawn(function()
		local p = game.player.position
		local seen = nav.sights({ BEHIND, OPEN })
		print("wall", seen[1].clear, seen[1].at ~= nil and metres(p, seen[1].at) < 20, seen[2].clear)
		-- A place four metres behind the vendor, on the line from the character through him.
		local v = game.world:get(VENDOR).position
		local d = metres(p, v)
		local beyond = { ns = v.ns + (v.ns - p.ns) / d * 4, ew = v.ew + (v.ew - p.ew) / d * 4, z = p.z }
		local by = nav.sights({ beyond }, { creatures = true })[1]
		print("vendor", nav.sights({ beyond })[1].clear, by.clear, by.object == VENDOR,
			math.abs(metres(p, by.at) - d) < 1)
		-- The building's edge, on a circle of 25 metres from BEHIND's bearing to OPEN's: the first
		-- clear line, found by halving, a frame each.
		local a0 = math.atan2(BEHIND.ew - p.ew, BEHIND.ns - p.ns)
		local a1 = math.atan2(OPEN.ew - p.ew, OPEN.ns - p.ns)
		local function on(t)
			local a = a0 + (a1 - a0) * t
			return { ns = p.ns + math.cos(a) * 25 / 240, ew = p.ew + math.sin(a) * 25 / 240, z = p.z }
		end
		local lo, hi = 0, 1
		for _ = 1, 20 do
			local mid = (lo + hi) / 2
			if nav.sight(on(mid)) then
				hi = mid
			else
				lo = mid
			end
			task.sleep(50)
		end
		print("edge", nav.sight(on(hi)), nav.sights({ on(hi) }, { margin = 0.5 })[1].clear)
		local far = { ns = p.ns + 12, ew = p.ew, z = p.z }
		local unknown = nav.sights({ far })[1]
		print("far sight", nav.sight(far), unknown.clear, unknown.busy)
		local off = await(nav.path(far))
		local edge = metres(p, off.points[#off.points])
		print("far route", off.complete, edge > 200, edge < metres(p, far) - 200)
		print("shut", pawait(nav.path(SHUT)))
		local near = await(nav.path(SHUT, { near = 10 }))
		print("near", metres(near.points[#near.points], SHUT) <= 10, near.complete)
		local from = { ns = 42.255, ew = 33.828 + 10 / 240, z = 94 }
		local r = await(nav.path(BEHIND, { from = from }))
		print("from", metres(r.points[1], from) < 1, metres(r.points[#r.points], BEHIND) < 2, r.complete)
	end)
end)
"#;

/// Behaviour: plugins.nav.on-the-retail-data-sights-and-routes-answer-what-a-plugin-asks
/// In a replayed login at Holtburg: a line behind the vendor is clear, and stopped at the vendor
/// once creatures block it; one behind a building stops short at its wall, and the one up the
/// street is clear; at the building's edge a margin of half a metre blocks the first clear line;
/// a line far off the loaded ground cannot be told; a route to a place no walk reaches fails,
/// and asked to end within 10 metres ends there; one from a place up the street starts there;
/// and one far off the loaded ground ends on the way, not complete.
///
/// Falsified by a sight that lets creatures pass when asked, ignores the margin or answers past
/// the loaded ground; or a route that ignores where it is asked to start from, or to end near.
#[test]
fn on_the_retail_data_sights_and_routes_answer_what_a_plugin_asks() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!("dere-queries-{}", std::process::id()));
    let package = dir.join("ask");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.ask\"\nname = \"Ask\"\nversion = \"0.1.0\"\napi = \"0.12\"\n\n\
         [capabilities]\nrequired = [\"nav.path\"]\n",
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
         say /ask\n\
         tick 2400\n\
         plugin console test.ask\n\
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
        .filter_map(|l| l.strip_prefix("console test.ask: "))
        .collect();
    assert_eq!(
        console,
        [
            "wall\tfalse\ttrue\ttrue",
            "vendor\ttrue\tfalse\ttrue\ttrue",
            "edge\ttrue\tfalse",
            "far sight\tnil\tnil\tnil",
            "far route\tfalse\ttrue\ttrue",
            "shut\tfalse\tno_route",
            "near\ttrue\ttrue",
            "from\ttrue\ttrue\ttrue",
        ],
        "{text}"
    );
}
