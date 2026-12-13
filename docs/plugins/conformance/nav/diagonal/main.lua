-- Two controls held together, a diagonal: a second's run forward and to the right; backward and to
-- the left until the plugin lets go of either; a jump charged half a second forward and to the
-- left; and pairs that make no diagonal, refused. Each move is judged by the way it went from the
-- way the character faced, never by how far: speeds are each client's own. The leap is judged where
-- it lands.
local function offset(a, b)
	local dn, de = (b.ns - a.ns) * 240, (b.ew - a.ew) * 240
	return math.sqrt(dn * dn + de * de), (math.deg(math.atan2(de, dn)) - a.heading) % 360
end
-- Whether the character moved at least half a meter, and strictly between the bearings `from` and
-- `to` (degrees clockwise from the way it faced), a few degrees in from each.
local function went(d, way, from, to)
	return d > 0.5 and way > from + 5 and way < to - 5
end
-- The place once the character is back on its feet: a jump answers a frame after the leap, still
-- in the air, so read until two reads a tenth of a second apart agree to a centimeter (two seconds
-- at most).
local function landed()
	local last = game.player.position
	for _ = 1, 20 do
		task.sleep(100)
		local now = game.player.position
		local dn, de = (now.ns - last.ns) * 240, (now.ew - last.ew) * 240
		if math.sqrt(dn * dn + de * de + (now.z - last.z) ^ 2) < 0.01 then
			return now
		end
		last = now
	end
	return game.player.position
end

commands.add("run", "a second forward and to the right", function()
	task.spawn(function()
		await(nav.face(0, { at_once = true }))
		local from = game.player.position
		local ok = pawait(nav.motion({ "forward", "strafe_right" }, 1000))
		local d, way = offset(from, game.player.position)
		print("run", ok, went(d, way, 0, 90))
	end)
end)

commands.add("back", "backward and to the left until let go", function()
	task.spawn(function()
		await(nav.face(0, { at_once = true }))
		local from = game.player.position
		local held = nav.motion({ "strafe_left", "backward" })
		task.sleep(1000)
		nav.release("strafe_left")
		local ok, r = pawait(held)
		local d, way = offset(from, game.player.position)
		print("back", ok, r.held >= 1000, went(d, way, 180, 270))
	end)
end)

commands.add("leap", "a jump forward and to the left", function()
	task.spawn(function()
		local from = game.player.position
		local ok = pawait(nav.jump({ heading = 0, ms = 500, direction = { "forward", "strafe_left" } }))
		local d, way = offset(from, landed())
		print("leap", ok, went(d, way, 270, 360))
	end)
end)

commands.add("wrong", "pairs that make no diagonal", function()
	print(
		"wrong",
		(pcall(nav.motion, { "strafe_left", "strafe_right" }, 100)),
		(pcall(nav.motion, { "forward", "turn_left" }, 100)),
		(pcall(nav.motion, { "forward", "backward" }, 100)),
		(pcall(nav.jump, { direction = { "forward", "strafe_left", "backward" } }))
	)
end)
