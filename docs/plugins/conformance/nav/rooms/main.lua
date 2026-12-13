-- The rooms of the inside a place is in, and the ways between them: a doorway with a closed door
-- standing in it, a ledge a body drops off one way from the higher room, and a way out to the land,
-- each with its width; one at a time; none outdoors; off the loaded ground it fails.
local DOOR = 0x80000050
local function at(n, e, z)
	return { ns = 42.2 + n / 240, ew = 33.8 + e / 240, z = z or 0 }
end
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
local function round(x)
	return math.floor(x * 10 + 0.5) / 10
end
local function find(list, keep)
	for _, v in ipairs(list) do
		if keep(v) then
			return v
		end
	end
	return {}
end

commands.add("rooms", "ask the rooms", function()
	task.spawn(function()
		local asked = nav.rooms(at(0, 0))
		print("one at a time", (pcall(nav.rooms, at(0, 0))))
		local r = await(asked)
		local first = find(r.rooms, function(room)
			return room.cells[1] == 0x01D90101
		end)
		print("inside", r.kind, #r.rooms, first.id ~= nil, round(first.size), metres(first.middle, at(0, 0)) < 0.5)
		local door = find(r.ways, function(w)
			return w.door ~= nil
		end)
		print("door", door.a, door.b, round(door.width), door.door == DOOR, door.one_way, door.drop)
		local drop = find(r.ways, function(w)
			return w.drop ~= nil
		end)
		print("drop", drop.a, drop.b, round(drop.width), round(drop.drop), drop.one_way)
		local out = find(r.ways, function(w)
			return w.outside
		end)
		print("out", out.a, round(out.width), out.b)
		local outdoors = await(nav.rooms(at(30, 30)))
		print("outdoors", outdoors.kind, #outdoors.rooms, #outdoors.ways)
		print("unknown", (pawait(nav.rooms({ ns = 42.2, ew = 34.6, z = 0 }))))
	end)
end)
