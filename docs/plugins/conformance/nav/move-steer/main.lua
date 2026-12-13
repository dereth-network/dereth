-- Two moves, the first to a place 30° off the way the character faces and the next 30° off the
-- way it then runs, asked as the first arrives: each turns as it runs, the run lock kept between
-- them, and none stops to turn in place.
commands.add("go", "walk north-east, then east", function()
	task.spawn(function()
		local start = game.player.position
		local a = await(nav.move_to({ ns = start.ns + 10 * math.cos(math.rad(30)) / 240, ew = start.ew + 10 * math.sin(math.rad(30)) / 240 }, 1))
		print("first", a.distance <= 1)
		local me = game.player.position
		local b = await(nav.move_to({ ns = me.ns + 10 * math.cos(math.rad(60)) / 240, ew = me.ew + 10 * math.sin(math.rad(60)) / 240 }, 1))
		print("second", b.distance <= 1)
	end)
end)
