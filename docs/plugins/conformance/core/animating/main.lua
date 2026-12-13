-- Whether the character is animating: settled before a change of stance, animating while the
-- change plays, settled again once it has.
commands.add("stance", "change the stance and read the body", function()
	task.spawn(function()
		local before = game.player.animating
		await(combat.set_mode("combat"))
		task.sleep(300)
		local during = game.player.animating
		task.sleep(1000)
		print("animating", tostring(before), tostring(during), tostring(game.player.animating))
	end)
end)
