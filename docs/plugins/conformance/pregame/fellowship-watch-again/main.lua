-- Asks once, before any character is in the world, for its fellows' vitals to be kept live: the
-- client asks the server for them each time a character enters the world. In the third session it
-- wants them no more.
social.fellowship_watch(true)
local round = 0
on("session.pregame", function()
	if round < 4 then
		session.select_character(round == 1 and "Bravo" or "Alpha")
	end
end)
on("session.login", function(e)
	round = round + 1
	print("in the world", round, e.character)
	task.after(500, function()
		if round == 3 then
			social.fellowship_watch(false)
		end
	end)
	task.after(1000, function()
		session.logout()
	end)
end)
