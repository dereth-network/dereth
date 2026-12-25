-- Logs out four times: with a notice to be made one plain line, with one too long, with one that
-- has nothing to show, and with none.
local notices = { "Stopped:\n  died\t3 ti\u{200B}mes\u{202E}.", string.rep("x", 250), " \n\u{200B} " }
local round = 0
on("session.pregame", function()
	if round < 4 then
		session.select_character("Alpha")
	end
end)
on("session.login", function()
	round = round + 1
	if round == 1 then
		print("a number", (pcall(session.logout, { notice = 5 })))
	end
	task.spawn(function()
		local ok
		if round < 4 then
			ok = pawait(session.logout({ notice = notices[round] }))
		else
			ok = pawait(session.logout())
		end
		print("logged out", round, ok)
	end)
end)
