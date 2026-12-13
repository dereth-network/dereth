-- Lines of sight to many targets in one call. Walls and closed doors block a line, and creatures
-- only when asked; a margin keeps a line clear of a wall's end; a line from elsewhere is looked
-- along from there; a target on ground the world has not loaded cannot be told. A frame tests at
-- most 128 lines: past them a target answers busy, and the next frame answers again.
local WALLED, DOORED, OPEN, BEHIND = 0x80000040, 0x80000041, 0x80000042, 0x80000043
local EDGE = { ns = 42.2 - 10 / 240, ew = 33.8 }
local UNLOADED = { ns = 42.2, ew = 34.2 }

local function verdict(s)
	if s.busy then
		return "busy"
	end
	return tostring(s.clear)
end

commands.add("sights", "look along lines of sight", function()
	local seen = nav.sights({ WALLED, DOORED, OPEN, BEHIND, EDGE, UNLOADED })
	local out = {}
	for i, s in ipairs(seen) do
		out[i] = verdict(s)
	end
	print("seen", table.concat(out, " "))
	print("wall", seen[1].object, math.abs(seen[1].at.ew - 33.820833) < 0.002)
	print("door", seen[2].object == 0x80000044)
	local creatures = nav.sights({ BEHIND }, { creatures = true })
	print("creatures", verdict(creatures[1]), creatures[1].object == OPEN)
	print("margin", verdict(nav.sights({ EDGE }, { margin = 0.5 })[1]))
	print("from", verdict(nav.sights({ WALLED }, { from = { ns = 42.2, ew = 33.8 + 15 / 240 } })[1]))
	print("one", nav.sight(BEHIND), nav.sight(BEHIND, nil, { creatures = true }), nav.sight(UNLOADED))
	local many = {}
	for i = 1, 65 do
		many[i] = OPEN
	end
	print("too many", (pcall(nav.sights, many)))
end)

commands.add("budget", "spend a frame's lines of sight", function()
	local many = {}
	for i = 1, 64 do
		many[i] = OPEN
	end
	local first, second = nav.sights(many), nav.sights(many)
	print("spent", verdict(first[64]), verdict(second[64]), verdict(nav.sights({ OPEN })[1]), nav.sight(OPEN))
	task.after(100, function()
		print("next frame", verdict(nav.sights({ OPEN })[1]))
	end)
end)
