-- Rays, straight walks and places to stand, asked of the world at once. A ray stops at a wall
-- (its face toward the ray), at a closed door (naming it) and at the ground; a straight walk stops
-- short of a wall and of a closed door, and at a ledge as a drop; a place to stand near a wall is
-- moved clear of it, and none is found nearer than asked; an end off the loaded ground cannot be
-- told; a straight walk costs four lines of sight of the frame's budget.
local DOOR = 0x80000050
local function at(n, e, z)
	return { ns = 42.2 + n / 240, ew = 33.8 + e / 240, z = z or 0 }
end
local function metres(a, b)
	return math.sqrt(((a.ns - b.ns) * 240) ^ 2 + ((a.ew - b.ew) * 240) ^ 2)
end
local UNLOADED = { ns = 42.2, ew = 34.2, z = 0 }

commands.add("ground", "ask rays, walks and places to stand", function()
	local wall = nav.ray(at(0, 0, 1), at(0, 10, 1))
	print("ray wall", wall.clear, wall.what, wall.normal.x, math.abs(metres(wall.at, at(0, 0)) - 5) < 0.1)
	local door = nav.ray(at(0, 0, 1), at(0, -10, 1))
	print("ray door", door.what, door.object == DOOR)
	local ground = nav.ray(at(0, 0, 2), at(0, 0, -2))
	print("ray ground", ground.what, ground.normal.z, math.abs(ground.at.z) < 0.01)
	print("ray open", nav.ray(at(0, 0, 1), at(10, 0, 1)).clear, nav.ray(at(0, 0, 1), UNLOADED))

	print("walk open", nav.walkable(at(0, 0), at(10, 0)).clear)
	local w = nav.walkable(at(0, 0), at(0, 10))
	print("walk wall", w.clear, w.why, metres(w.stop, at(0, 0)) < 5, metres(w.stop, at(0, 0)) > 4)
	local d = nav.walkable(at(0, 0), at(0, -10))
	print("walk door", d.why, d.object == DOOR)
	local l = nav.walkable(at(0, 0), at(-12, 0))
	print("walk drop", l.why, math.abs(metres(l.stop, at(0, 0)) - 8) < 0.1)
	print("walk far", (pcall(nav.walkable, at(0, 0), at(50, 0))), nav.walkable(at(0, 60), at(0, 80)))

	local open = nav.stand(at(10, 0))
	print("stand open", open.distance, open.ground)
	local near = nav.stand(at(0, 4.9))
	print("stand wall", near.distance > 0.2, near.distance < 0.5)
	print("stand door", nav.stand(at(0, -5), { within = 0.5 }).at, nav.stand(at(0, -5)).distance > 0.9)
	print("stand far", nav.stand(UNLOADED), (pcall(nav.stand, at(0, 0), { within = 11 })))
end)

commands.add("budget", "spend a frame's lines of sight on walks", function()
	local walked = 0
	for _ = 1, 32 do
		if nav.walkable(at(0, 0), at(10, 0)).clear then
			walked = walked + 1
		end
	end
	print("walks", walked, nav.walkable(at(0, 0), at(10, 0)).busy, nav.ray(at(0, 0, 1), at(10, 0, 1)).busy)
end)
