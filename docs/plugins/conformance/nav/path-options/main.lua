-- A walking route planned from elsewhere starts there; one asked to end within a distance of a
-- place no walk reaches ends at the nearest place a walk does, within it; one to a place off the
-- ground the world has loaded ends on that ground on the way there, not complete; and a distance
-- that is no number of metres from just over 0 to 50 is refused.
local function close(a, b)
	return math.abs(a.ns - b.ns) < 0.001 and math.abs(a.ew - b.ew) < 0.001
end
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
local FROM = { ns = 42.2, ew = 33.8 + 15 / 240 }
local TO = { ns = 42.2, ew = 33.8 + 20 / 240 }
local WALLED_IN = { ns = 42.283333, ew = 33.8 }
local UNLOADED = { ns = 42.2, ew = 34.3 }

commands.add("route", "ask for routes with options", function()
	task.spawn(function()
		local from = await(nav.path(TO, { from = FROM }))
		print("from", close(from.points[1], FROM), close(from.points[#from.points], TO), from.length < 6, from.complete)
		local near = await(nav.path(WALLED_IN, { near = 10 }))
		local last = near.points[#near.points]
		print("near", metres(last, WALLED_IN) <= 10, metres(last, WALLED_IN) > 2, near.complete)
		print("walled in", pawait(nav.path(WALLED_IN)))
		local off = await(nav.path(UNLOADED))
		local edge = off.points[#off.points]
		print("unloaded", #off.points >= 2, edge.ew < 34.1, edge.ew > 34.0, off.complete)
		print("near 0", (pcall(nav.path, TO, { near = 0 })), "near 60", (pcall(nav.path, TO, { near = 60 })))
	end)
end)
