-- Shots, asked of the world at once: a shot launched at a speed reaches as far as the speed carries
-- it, along the flat arc or the lob the closed form gives, over a wall a straight shot meets, and
-- onto a roof over the place it is aimed at; past its reach it says so; an end off the loaded ground cannot be told; each
-- part of an arc swept costs a line of sight of the frame's budget.
local function at(n, e, z)
	return { ns = 42.2 + n / 240, ew = 33.8 + e / 240, z = z or 0 }
end
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
-- Eighty metres east: off the loaded ground, within a shot's look.
local UNLOADED = { ns = 42.2, ew = 33.8 + 80 / 240, z = 0 }

-- The closed form of an arc on level ground at speed v to d metres away: the flat elevation and
-- the lob, in degrees, the highest point and the seconds in the air.
local G = 9.8
local function closed(v, d, high)
	local root = math.sqrt(v ^ 4 - (G * d) ^ 2)
	local tan = ((high and (v * v + root)) or (v * v - root)) / (G * d)
	local theta = math.atan(tan)
	local up = v * math.sin(theta)
	return math.deg(theta), up * up / (2 * G), 2 * up / G
end
local function near(a, b, by)
	return math.abs(a - b) < by
end

commands.add("shot", "ask shots", function()
	local s = nav.shot(at(0, 0), at(0, 30), { straight = true })
	print("straight", s.reach, s.clear, s.what, near(metres(s.at, at(0, 0)), 15, 0.3))
	local angle, apex, seconds = closed(25, 30, false)
	local f = nav.shot(at(0, 0), at(0, 30), { speed = 25 })
	print("flat", f.reach, f.clear, near(f.angle, angle, 0.05), near(f.apex, apex, 0.01), near(f.seconds, seconds, 0.01))
	angle = closed(25, 30, true)
	local l = nav.shot(at(0, 0), at(0, 30), { speed = 25, high = true })
	print("lob", l.reach, l.clear, near(l.angle, angle, 0.05), l.apex > 25)
	local c = nav.shot(at(0, 0), at(0, 50), { speed = 25 })
	print("ceiling", c.reach, c.clear, c.what, near(c.at.z, 3, 0.15), metres(c.at, at(0, 0)) > 35)
	local far = nav.shot(at(0, 0), at(0, 70), { speed = 25 })
	print("far", far.reach, nav.shot(at(0, 0), at(0, 70), { speed = 40 }).reach, nav.shot(at(0, 0), at(0, 70), { straight = true }).reach)
	print(
		"unknown",
		nav.shot(at(0, 0), UNLOADED, { speed = 40 }),
		(pcall(nav.shot, at(0, 0), at(0, 30))),
		(pcall(nav.shot, at(0, 0), at(0, 120), { straight = true }))
	)
end)

commands.add("budget", "spend a frame's lines of sight on shots", function()
	-- Ten metres at 25 metres a second: an arc of six parts, the fewest.
	local shot = 0
	for _ = 1, 22 do
		if nav.shot(at(0, 0), at(10, 0), { speed = 25 }).clear then
			shot = shot + 1
		end
	end
	print("shots", shot, nav.shot(at(0, 0), at(10, 0), { speed = 25 }).busy, nav.ray(at(0, 0, 1), at(10, 0, 1)).busy)
end)
