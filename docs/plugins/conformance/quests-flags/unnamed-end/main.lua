-- A server whose answer to an unknown command names none: that answer, to a command the player
-- sent or to the request's own bound, is no end; the list's lines after it are taken in, and the
-- list ends ten seconds after the request.
commands.add("refresh", "ask", function()
	task.spawn(function()
		local ok, a = pawait(quests.refresh_flags())
		local names = {}
		for _, f in ipairs(a.flags or {}) do
			table.insert(names, f.name)
		end
		print("answer", ok, a.state, table.concat(names, " "))
	end)
end)
