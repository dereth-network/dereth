-- What ground a place is on, and whether two places join on foot: places in the open share an
-- area, a place walled in has another, shared with the places beside it, and a place off the loaded
-- ground is outdoors with no area to tell.
local function at(n, e)
	return { ns = 42.2 + n / 240, ew = 33.8 + e / 240, z = 0 }
end

commands.add("where", "ask what ground places are on", function()
	task.spawn(function()
		local here = await(nav.where(game.player.position))
		local open = await(nav.where(at(10, 0)))
		local walled = await(nav.where(at(20, 0)))
		local beside = await(nav.where(at(20.5, 0.5)))
		local off = await(nav.where({ ns = 42.2, ew = 34.2 }))
		print("kind", here.kind, here.landblock == 0xA9B4, here.area ~= nil)
		print("open", open.area == here.area)
		print("walled", walled.area ~= nil, walled.area ~= here.area, beside.area == walled.area)
		print("off", off.kind, off.area)
		print("nothing", (pcall(nav.where, nil)))
	end)
end)
