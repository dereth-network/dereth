-- The server's Yes/No question after the plugin's own give, and its question before an augmentation
-- the plugin used, come to the plugin, and its answers go to the server.
local NPC, TOKEN, GEM = 0x80000081, 0x80000082, 0x80000083
on("session.login", function()
	task.spawn(function()
		items.give(TOKEN, NPC)
		-- The give's question comes at a second, and the use goes after it.
		task.sleep(1500)
		act.use(GEM)
	end)
end)
on("game.confirm", function(e)
	task.spawn(function()
		local mine = e.object == (e.after == "give" and NPC or GEM)
		print("asked", e.type, e.after, mine, e.text)
		print("confirmed", pawait(act.confirm(e.question, e.after == "give")))
		print("again", pawait(act.confirm(e.question, true)))
	end)
end)
