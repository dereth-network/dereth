-- A typed command runs the character through places given packed, as parallel lists of numbers,
-- that bend gently north-east: each is told in order as it is reached, as the place the lists'
-- entries make. Empty lists and lists of different lengths are refused.
local points = { ns = { 42.24, 42.28, 42.32, 42.36 }, ew = { 33.8, 33.81, 33.83, 33.86 } }
commands.add("go", "run through four places", function()
	print("none", (pcall(nav.move_along, { ns = {}, ew = {} })))
	print("lists of different lengths", (pcall(nav.move_along, { ns = { 42.24, 42.28 }, ew = { 33.8 } })))
	task.spawn(function()
		local r = await(nav.move_along(points, {
			range = 1,
			on_point = function(i, p)
				local me = game.player.position
				-- Within range, and what the event's frame and the place's rounding add.
				local near = math.sqrt(((me.ns - p.ns) * 240) ^ 2 + ((me.ew - p.ew) * 240) ^ 2) <= 1.5
				print("reached", i, p.ns == points.ns[i] and p.ew == points.ew[i], near)
			end,
		}))
		print("arrived", r.points, r.distance <= 1)
	end)
end)
