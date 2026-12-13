-- A long walk the player cuts short with a movement key of their own.
commands.add("go", "walk east", function()
	task.spawn(function()
		local me = game.player.position
		print("move", pawait(nav.move_to({ ns = me.ns, ew = me.ew + 0.4 }, 1)))
	end)
end)
