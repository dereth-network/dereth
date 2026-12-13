-- The server's quest flags: nothing before the first answer; two asks at once send one request,
-- its lines kept out of the chat and read once for both; a pause inside the list ends nothing;
-- the player's own @myquests stays in the chat and is taken in; a plugin with no chat lines left
-- cannot ask.
local function show(a)
	if a == nil then
		return "nil"
	end
	if a.state ~= "shared" then
		return a.state .. " " .. a.why
	end
	local out = {}
	for _, f in ipairs(a.flags) do
		table.insert(out, string.format("%s:%d:%s:%s:%s:%s", f.name, f.solves, tostring(f.message), tostring(f.max_solves), tostring(f.delay), tostring(f.ready_at)))
	end
	return "shared " .. table.concat(out, " ")
end
print("before", show(quests.flags()))
on("quests.flags_changed", function(e)
	print("changed", e.state, show(quests.flags()))
end)
commands.add("refresh", "ask twice", function()
	local one, two = quests.refresh_flags(), quests.refresh_flags()
	task.spawn(function()
		local ok, a = pawait(one)
		print("first", ok, show(a))
		local ok2, b = pawait(two)
		print("second", ok2, show(b))
	end)
end)
commands.add("busy", "say twice, then ask", function()
	chat.say("hello")
	chat.say("again")
	local ok = pcall(quests.refresh_flags)
	print("busy", ok)
end)
