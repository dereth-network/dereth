-- A typed command walks the character east by three moves of about 5 m, each asked for when the
-- one before arrives: the run lock is kept across them, and let go after the last.
commands.add("go", "walk east in three moves", function()
	task.spawn(function()
		local start = game.player.position
		for i = 1, 3 do
			await(nav.move_to({ ns = start.ns, ew = start.ew + 0.02 * i }, 1))
			print("arrived", i)
		end
	end)
end)
