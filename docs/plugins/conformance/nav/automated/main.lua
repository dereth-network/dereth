-- With no gesture a movement needs the world's leave for navigation.
on("session.login", function()
	task.spawn(function()
		local me = game.player.position
		print("automated", pawait(nav.move_to({ ns = me.ns + 0.1, ew = me.ew })))
	end)
end)
