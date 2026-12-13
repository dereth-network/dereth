-- Held motions: two seconds stepping to the right; a second walking forward, then a second running;
-- and a motion this host does not have. Each move is judged by the way it went and against the
-- other, never by how far: speeds are each client's own.
local function offset(a, b)
	local dn, de = (b.ns - a.ns) * 240, (b.ew - a.ew) * 240
	return math.sqrt(dn * dn + de * de), (math.deg(math.atan2(de, dn)) - a.heading) % 360
end

commands.add("side", "two seconds to the right", function()
	task.spawn(function()
		local from = game.player.position
		local ok, r = pawait(nav.motion("strafe_right", 2000))
		local d, way = offset(from, game.player.position)
		-- To the right: within 30 degrees of square to the way it faced.
		print("side", ok, r.held >= 2000 and r.held < 2100, d > 0.5 and math.abs(way - 90) < 30)
	end)
end)

commands.add("stroll", "a second's walk forward, then a second's run", function()
	task.spawn(function()
		local from = game.player.position
		local ok = pawait(nav.motion("forward", 1000, { walk = true }))
		local walked = offset(from, game.player.position)
		local mid = game.player.position
		local ran_ok = pawait(nav.motion("forward", 1000))
		local ran = offset(mid, game.player.position)
		-- A walk covers clearly less ground than a run in the same time: at most about four fifths of
		-- it on any client, whatever its run rate.
		print("stroll", ok, ran_ok, walked > 0.5 and walked < 0.9 * ran)
	end)
end)

commands.add("fly", "no such motion", function()
	print("fly", (pcall(nav.motion, "fly", 100)))
	print("forever", (pcall(nav.motion, "forward", 60000)))
end)
