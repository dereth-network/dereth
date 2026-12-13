//! Rays, straight walks, places to stand, what ground a place is on, shots and rooms, asked of the
//! retail data in a session the player entered at Holtburg, answered from the client's own physics
//! world and its planner: a ray stops at a building's wall facing back along the ray, and at the
//! ground under the character, and passes a vendor; a straight walk up the open street gets there,
//! one into a building stops short of what stands in the way; a place to stand at the building's
//! wall is moved off it onto the ground, one high in the air comes down to the ground under it, and
//! none is found nearer than asked; the street, the place behind the building and the inside of a
//! building share the land's area, a dungeon has its own; a lob down the street reaches its place
//! at the closed form's elevation, and a shot behind the building meets its wall; a building's rooms
//! have doors and ways out, a dungeon's none out; and nothing past the loaded ground is told. The
//! desktop client runs the same runtime and the same plugin host, so these are its answers too.
//! Fixture: the shipped retail DAT records, first-login-walk-jump's recorded login into the world
//! (fed on to the moment the server shows the character), and a plugin written for the test.

use dereth_headless::run::Options;
use dereth_headless::{parse, run};

/// The plugin: on `/ground`, it asks rays, walks, places to stand and what ground places are on,
/// and prints what it found.
const MAIN: &str = r#"
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
local function up(q, h)
	return { ns = q.ns, ew = q.ew, z = q.z + h }
end
-- Twenty-five metres south-west, behind a building; twenty north, up the street; a building
-- fifty metres west, through its door; the vendor six metres away; and a dungeon's cell.
local BEHIND = { ns = 42.2029, ew = 33.7378, z = 94 }
local OPEN = { ns = 42.2550 + 20 / 240, ew = 33.828, z = 94 }
local INSIDE = { ns = 42.255, ew = 33.778, z = 94 }
local VENDOR = 2056994894
local DUNGEON = { cell = 0x01D90108, x = 0, y = 0, z = 0 }
commands.add("ground", "ask the ground", function()
	task.spawn(function()
		local p = game.player.position
		local wall = nav.ray(up(p, 1), up(BEHIND, 1))
		print("ray wall", wall.what, metres(p, wall.at) < 20, math.abs(wall.normal.z) < 0.1)
		local ground = nav.ray(up(p, 5), up(p, -5))
		print("ray ground", ground.what, ground.normal.z > 0.9, math.abs(ground.at.z - p.z) < 0.3)
		local v = game.world:get(VENDOR).position
		print("ray vendor", nav.ray(up(p, 1), up(v, 1)).clear)
		local open = OPEN
		open.z = nav.ray(up(OPEN, 10), up(OPEN, -20)).at.z
		print("walk open", nav.walkable(p, open).clear)
		local into = nav.walkable(p, INSIDE)
		print("walk into", into.clear, into.why == "wall" or into.why == "object", metres(p, into.stop) < 10)
		local stood = nav.stand(wall.at)
		print("stand wall", stood.distance > 0.5, stood.distance < 2, math.abs(stood.ground - p.z) < 0.5)
		local air = nav.stand(up(open, 6), { within = 10 })
		print("stand air", math.abs(air.ground - open.z) < 0.3, nav.stand(up(open, 6)).at)
		local route = await(nav.path(INSIDE))
		local inside = route.points[#route.points]
		local here, behind = await(nav.where(p)), await(nav.where(BEHIND))
		local building, dungeon = await(nav.where(inside)), await(nav.where(DUNGEON))
		print("where", here.kind, behind.area == here.area, building.kind, building.area == here.area)
		print("dungeon", dungeon.kind, dungeon.area ~= nil and dungeon.area ~= here.area)
		local far = { ns = p.ns + 12, ew = p.ew, z = p.z }
		print("far", nav.ray(p, far), nav.stand(far), (pcall(nav.walkable, p, far)))
	end)
end)
"#;

/// Behaviour: plugins.nav.on-the-retail-data-rays-walks-places-to-stand-and-ground-answer-what-a-plugin-asks
/// In a replayed login at Holtburg: a ray toward the place behind a building stops at its wall,
/// facing back level, and one straight down stops on the ground under the character, facing up;
/// one through the vendor passes him. A straight walk up the street gets there; one into a
/// building stops short of what stands in the way. A place to stand at the wall the ray met is a
/// metre or so off it, on the ground; one six metres up comes down to the ground when asked within
/// ten metres, and is not found within two. The street, the place behind the building and the
/// inside of a building share the land's area; a dungeon has its own. Past the loaded ground a
/// ray and a place to stand cannot be told, and a walk that long is refused.
///
/// Falsified by a ray that names the ground a wall or lets the vendor stop it, a walk that goes
/// through the building, a place to stand left in the wall or in the air, or areas that do not
/// tell the land from a dungeon.
#[test]
fn on_the_retail_data_rays_walks_places_to_stand_and_ground_answer_what_a_plugin_asks() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!("dere-ground-{}", std::process::id()));
    let package = dir.join("ground");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.ground\"\nname = \"Ground\"\nversion = \"0.1.0\"\napi = \"0.13\"\n\n\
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
         say /ground\n\
         tick 1800\n\
         plugin console test.ground\n\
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
        .filter_map(|l| l.strip_prefix("console test.ground: "))
        .collect();
    assert_eq!(
        console,
        [
            "ray wall\twall\ttrue\ttrue",
            "ray ground\tground\ttrue\ttrue",
            "ray vendor\ttrue",
            "walk open\ttrue",
            "walk into\tfalse\ttrue\ttrue",
            "stand wall\ttrue\ttrue\ttrue",
            "stand air\ttrue\tnil",
            "where\toutdoors\ttrue\tbuilding\ttrue",
            "dungeon\tdungeon\ttrue",
            "far\tnil\tnil\tfalse",
        ],
        "{text}"
    );
}

/// The plugin: on `/shots`, it asks shots and the rooms of a building and a dungeon, and prints
/// what it found.
const SHOTS: &str = r#"
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
local function up(q, h)
	return { ns = q.ns, ew = q.ew, z = q.z + h }
end
-- Twenty metres north, down the street; twenty-five south-west, behind a building; a building
-- fifty metres west, through its door; and a dungeon's cell.
local OPEN = { ns = 42.2550 + 20 / 240, ew = 33.828, z = 94 }
local BEHIND = { ns = 42.2029, ew = 33.7378, z = 94 }
local INSIDE = { ns = 42.255, ew = 33.778, z = 94 }
local DUNGEON = { cell = 0x01D90108, x = 0, y = 0, z = 0 }
-- The closed form's elevation, in degrees, at speed v to d metres away and h up: the flat arc or
-- the lob.
local G = 9.8
local function closed(v, d, h, high)
	local root = math.sqrt(v ^ 4 - G * (G * d * d + 2 * h * v * v))
	return math.deg(math.atan(((high and (v * v + root)) or (v * v - root)) / (G * d)))
end
local function landblock(cell, of)
	return math.floor(cell / 0x10000) == of
end
local function rooms(r, block)
	local doors, outs, joined = 0, 0, true
	local ids = {}
	for _, room in ipairs(r.rooms) do
		ids[room.id] = true
		joined = joined and landblock(room.cells[1], block)
	end
	for _, w in ipairs(r.ways) do
		doors = doors + ((w.door and 1) or 0)
		outs = outs + ((w.outside and 1) or 0)
		joined = joined and ids[w.a] and (w.outside or ids[w.b]) and w.width > 0
	end
	return #r.rooms, doors, outs, joined
end
commands.add("shots", "ask shots and rooms", function()
	task.spawn(function()
		local p = game.player.position
		local open = OPEN
		open.z = nav.ray(up(OPEN, 10), up(OPEN, -20)).at.z
		local d, h = metres(p, open), open.z - p.z
		local lob = nav.shot(p, open, { speed = 25, high = true })
		print("lob", lob.reach, lob.clear, math.abs(lob.angle - closed(25, d, h, true)) < 0.05)
		local flat = nav.shot(p, open, { speed = 25 })
		print("flat", flat.reach, flat.clear, flat.what, math.abs(flat.angle - closed(25, d, h, false)) < 0.05)
		print("short", nav.shot(p, open, { speed = 10 }).reach)
		local straight = nav.shot(p, BEHIND, { straight = true })
		local arc = nav.shot(p, BEHIND, { speed = 25 })
		print("behind", straight.clear, straight.what, metres(p, straight.at) < 10, arc.clear, arc.what)
		local route = await(nav.path(INSIDE))
		local building = await(nav.rooms(route.points[#route.points]))
		local n, doors, outs, joined = rooms(building, 0xA9B4)
		print("building", building.kind, n > 1, doors > 0, outs > 0, joined)
		local dungeon = await(nav.rooms(DUNGEON))
		n, doors, outs, joined = rooms(dungeon, 0x01D9)
		print("dungeon", dungeon.kind, n > 10, outs, joined)
	end)
end)
"#;

/// Behaviour: plugins.nav.on-the-retail-data-shots-and-rooms-answer-at-holtburg-and-in-a-dungeon
/// In a replayed login at Holtburg: a lob at 25 metres a second down the street, which falls five
/// metres in twenty, reaches its place clear at the elevation the closed form gives; the flat arc
/// at that elevation meets the street where it bulges; at ten metres a second the place is out of
/// reach. A straight shot and the flat arc to the place behind a building meet its wall. The rooms
/// of a building are many, with doors and ways out to the land; a dungeon's are many, with none
/// out; every way joins rooms of the list, all in the landblock asked about.
///
/// Falsified by an arc at the wrong elevation, a shot through a wall or the ground, a reach a speed
/// does not have, or rooms that lose their doors, their ways out, or the landblock.
#[test]
fn on_the_retail_data_shots_and_rooms_answer_at_holtburg_and_in_a_dungeon() {
    dereth_client_sdk::dat::testing::require_dats();
    let dir = std::env::temp_dir().join(format!("dere-shots-{}", std::process::id()));
    let package = dir.join("shots");
    std::fs::create_dir_all(&package).expect("a temporary folder");
    std::fs::write(
        package.join("plugin.toml"),
        "id = \"test.shots\"\nname = \"Shots\"\nversion = \"0.1.0\"\napi = \"0.14\"\n\n\
         [capabilities]\nrequired = [\"nav.path\"]\n",
    )
    .expect("the manifest");
    std::fs::write(package.join("main.lua"), SHOTS).expect("the plugin");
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
         say /shots\n\
         tick 3600\n\
         plugin console test.shots\n\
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
        .filter_map(|l| l.strip_prefix("console test.shots: "))
        .collect();
    assert_eq!(
        console,
        [
            "lob\ttrue\ttrue\ttrue",
            "flat\ttrue\tfalse\tground\ttrue",
            "short\tfalse",
            "behind\tfalse\twall\ttrue\tfalse\twall",
            "building\tbuilding\ttrue\ttrue\ttrue\ttrue",
            "dungeon\tdungeon\ttrue\t0\ttrue",
        ],
        "{text}"
    );
}
