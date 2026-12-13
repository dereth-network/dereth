-- A give to an object the world does not hold is refused by the server, and the item stays in the
-- pack; the same item given to one the world holds goes.
local TOKEN, NPC, NOBODY = 0x80000082, 0x80000081, 0x80000099
on("session.login", function()
	task.spawn(function()
		print("absent", pawait(items.give(TOKEN, NOBODY)))
		print("still held", game.world:get(TOKEN).container == game.player.id)
		print("present", pawait(items.give(TOKEN, NPC)))
	end)
end)
