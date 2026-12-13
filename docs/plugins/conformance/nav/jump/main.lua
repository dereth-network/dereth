-- Jumps: one charged half a second toward the east, walking and forward; one straight up at once;
-- one the player cuts short while it charges; one charged longer than the power bar runs. A leap
-- is judged where it lands.
local function moved(a, b)
	local dn, de = (b.ns - a.ns) * 240, (b.ew - a.ew) * 240
	return math.sqrt(dn * dn + de * de)
end
-- The bearing from `a` to `b`, degrees clockwise from north.
local function bearing(a, b)
	return math.deg(math.atan2((b.ew - a.ew) * 240, (b.ns - a.ns) * 240)) % 360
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

commands.add("hop", "a jump to the east", function()
	task.spawn(function()
		local from = game.player.position
		local ok, r = pawait(nav.jump({ heading = 90, ms = 500, walk = true, direction = "forward" }))
		-- It leaps the way it was aimed: half a meter or more, within 45 degrees of east (a client's
		-- own speeds decide how far).
		local to = landed()
		local d = moved(from, to)
		local east = math.abs(bearing(from, to) - 90) < 45
		print("hop", ok, r.held >= 500 and r.held < 600, r.heading, d > 0.5 and east)
	end)
end)

commands.add("up", "a jump straight up", function()
	task.spawn(function()
		local from = game.player.position
		local ok = pawait(nav.jump())
		print("up", ok, moved(from, game.player.position) < 0.1)
	end)
end)

commands.add("charge", "a full charge", function()
	task.spawn(function()
		print("charge", pawait(nav.jump({ ms = 1000 })))
	end)
end)

commands.add("long", "a charge past the bar", function()
	print("long", (pcall(nav.jump, { ms = 1500 })))
	print("sideways", (pcall(nav.jump, { direction = "up" })))
end)
