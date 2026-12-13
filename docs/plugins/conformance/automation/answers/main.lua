-- The questions put to the character come to every plugin as social.question, and social.answer
-- answers them, once: a fellowship invitation it answers Yes, an allegiance sworn to the character
-- that the player answers first, a Yes/No it answers No, and one the server takes back.
on("social.question", function(e)
	print("asked", e.question, e.type, e.text)
	if e.type == "fellowship" or e.question == 0x97 then
		task.spawn(function()
			print("answered", e.question, pawait(social.answer(e.question, e.type == "fellowship")))
			print("again", e.question, pawait(social.answer(e.question, true)))
		end)
	end
end)
on("social.question_ended", function(e)
	print("ended", e.question, e.by, e.yes, e.plugin)
	if e.by ~= "plugin" then
		task.spawn(function()
			print("late", e.question, pawait(social.answer(e.question, true)))
		end)
	end
end)
