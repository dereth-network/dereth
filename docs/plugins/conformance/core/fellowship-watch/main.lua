-- Two plugins want their fellows' vitals live, one after the other: the server is asked for each,
-- and told to stop only when neither wants them, the other having been unloaded and this one having
-- said so. Said twice at once, a want asks once; said again a second later, it asks again.
on("session.login", function()
	print("not true or false", (pcall(social.fellowship_watch, "yes")), (pcall(social.fellowship_watch)))
	task.after(500, function()
		social.fellowship_watch(true)
		social.fellowship_watch(true)
	end)
	-- The other is unloaded at 1 s.
	task.after(2500, function()
		social.fellowship_watch(true)
	end)
	task.after(4000, function()
		social.fellowship_watch(false)
		social.fellowship_watch(false)
	end)
	task.after(5500, function()
		social.fellowship_watch(true)
	end)
end)
