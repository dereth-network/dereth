-- Where things are: places in meters, how far off and which way they lie.

local parts = require("parts")
local patrol = require("patrol")

local places = {}
parts.places = places

-- Degrees the character turns to face `o` (0 to 180).
function places.turn_to(o)
	local ax, ay = places.global_of(game.player.position)
	local bx, by = places.global_of(o.position)
	local h = game.player.heading
	if ax == nil or bx == nil or h == nil then
		return 0
	end
	local bearing = math.deg(math.atan2(bx - ax, by - ay))
	return math.abs(((bearing - h + 540) % 360) - 180)
end

-- A landblock's side, meters; a degree of map coordinates, meters; and the map coordinate of the
-- world's corner, west and south of its middle.
local LANDBLOCK, DEGREE, CORNER = 192, 240, 101.9
-- The first room of a landblock: the cells under it are its land.
local FIRST_ROOM = 0x100
-- How far above or below a place still counts as on its floor, meters.
places.SAME_FLOOR = 3

-- The number of a position's landblock, in a dungeon or out, or nil.
function places.landblock(p)
	return p and p.cell and bit32.rshift(p.cell, 16) or nil
end

-- A landblock's place in the world, counted east and north from the corner.
local function landblock_at(cell)
	return bit32.rshift(cell, 24), bit32.band(bit32.rshift(cell, 16), 0xFF)
end

-- How far from its landblock's corner a place inside a dungeon lies at most, metres: a dungeon's
-- rooms spread a few hundred metres; a place further is on the land.
local DUNGEON_REACH = 1000

-- A place a route names by map coordinates, taken inside the dungeon the character stands in: the
-- character's own cell (which names the dungeon to the client's planner) and the place's offset in
-- the landblock, as a dungeon's own places are given. Map coordinates alone name the land above
-- it, and a journey there would leave the dungeon. Anything else is as it was.
function places.in_dungeon(where)
	local me = game.player.position
	if type(where) ~= "table" or where.ns == nil or where.ew == nil or me == nil or me.ns ~= nil
		or me.cell == nil or bit32.band(me.cell, 0xFFFF) < FIRST_ROOM then
		return where
	end
	local bx, by = landblock_at(me.cell)
	local x = (where.ew + CORNER) * DEGREE - bx * LANDBLOCK
	local y = (where.ns + CORNER) * DEGREE - by * LANDBLOCK
	if math.abs(x) > DUNGEON_REACH or math.abs(y) > DUNGEON_REACH then
		return where
	end
	return { cell = me.cell, x = x, y = y, z = where.z or 0 }
end

-- The bearing from the character to `o`, degrees clockwise from north.
function places.bearing_to(o)
	local ax, ay = places.global_of(game.player.position)
	local bx, by = places.global_of(o.position)
	if ax == nil or bx == nil then
		return game.player.heading or 0
	end
	return math.deg(math.atan2(bx - ax, by - ay)) % 360
end

-- Metres from the character to `place`, or nil.
function places.metres_to(place)
	local ax, ay = places.global_of(game.player.position)
	local bx, by = places.global_of(place)
	if ax == nil or bx == nil then
		return nil
	end
	return math.sqrt((bx - ax) ^ 2 + (by - ay) ^ 2)
end

-- Meters from the character to `place`, height counted (a dungeon's floors), or nil.
function places.metres_3d(place)
	local ax, ay, az = places.global_of(game.player.position)
	local bx, by, bz = places.global_of(place)
	if ax == nil or bx == nil then
		return nil
	end
	return math.sqrt((bx - ax) ^ 2 + (by - ay) ^ 2 + ((bz or 0) - (az or 0)) ^ 2)
end

-- A point outdoors and a dungeon can share coordinates. Return to the same
-- side of the portal and the same floor where the trip started.
function places.return_distance(place)
	local here = game.player.position
	if not here or not place or patrol.block(here) ~= patrol.block(place) then return nil end
	local d = places.metres_to(place)
	if not d or not patrol.block(place) then return d end
	local dz = (here.z or 0) - (place.z or 0)
	if math.abs(dz) > places.SAME_FLOOR then return nil end
	return math.sqrt(d * d + dz * dz)
end

-- A place in metres from the world's corner, from a position (cell and offset) or map
-- coordinates. Inside one landblock this holds indoors too, which is how routes name dungeon
-- places.
function places.global_of(p)
	if p == nil then
		return nil
	end
	if p.cell ~= nil and p.x ~= nil then
		local bx, by = landblock_at(p.cell)
		return bx * LANDBLOCK + p.x, by * LANDBLOCK + p.y, p.z or 0
	end
	if p.ns ~= nil and p.ew ~= nil then
		return (p.ew + CORNER) * DEGREE, (p.ns + CORNER) * DEGREE, p.z or 0
	end
	return nil
end

return places
