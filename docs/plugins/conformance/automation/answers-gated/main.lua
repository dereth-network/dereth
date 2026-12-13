-- Where the world allows social actions only from a gesture, a plugin's answer of its own is refused
-- and its answer from the player's command goes. The question after the plugin's own give is its own
-- (game.confirm), never a social.question.
local NPC, TOKEN = 0x80000081, 0x80000082
local open
on("session.login", function()
	items.give(TOKEN, NPC)
end)
on("game.confirm", function(e)
	task.spawn(function()
		print("own", e.question, pawait(act.confirm(e.question, true)))
	end)
end)
on("social.question", function(e)
	print("asked", e.question, e.type)
	open = e.question
	task.spawn(function()
		print("alone", e.question, pawait(social.answer(e.question, true)))
	end)
end)
on("social.question_ended", function(e)
	print("ended", e.question, e.by, e.yes)
end)
commands.add("yes", "answers the open question Yes", function()
	task.spawn(function()
		print("bidden", open, pawait(social.answer(open, true)))
	end)
end)
