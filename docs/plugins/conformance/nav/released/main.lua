-- A long walk, and the player unloads the plugin halfway.
commands.add("go", "walk east", function()
	task.spawn(function()
		local me = game.player.position
		print("move", pawait(nav.move_to({ ns = me.ns, ew = me.ew + 0.4 }, 1)))
	end)
end)
