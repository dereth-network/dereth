-- The player's keys, by what they do. A plugin reads the keys on an action, as names; only after the
-- player's gesture does it ask for a key (the host's own prompt, answered with the key's name and a
-- token) and give it to an action, after reading what the key would be taken from; the key comes
-- off whatever had it. A key an action the player may not change keeps is refused, and Esc cancels
-- the prompt.
local function names(list)
	return table.concat(list, ",")
end
local function from(answer)
	local out = {}
	for _, h in ipairs(answer.from or {}) do
		table.insert(out, type(h) == "table" and h.command or h)
	end
	return answer.state .. ":" .. names(out)
end
on("session.login", function()
	print("of", names(bindings.of("UseQuickSlot_5")))
	print("no such action", (pcall(bindings.of, "NoSuchAction")))
	print("capture without a gesture", (pcall(bindings.capture)))
	print("bind without a gesture", (pcall(bindings.bind, "UseQuickSlot_5", 1)))
end)
commands.add("keys", "give a key", function()
	task.spawn(function()
		local k = await(bindings.capture())
		print("pressed", k.key, type(k.token))
		print("check", from(bindings.check("UseQuickSlot_5", k.token)))
		print("check own", from(bindings.check("UseQuickSlot_6", k.token)))
		local ok, taken = pawait(bindings.bind("UseQuickSlot_5", k.token))
		print("bind", ok, names(taken))
		print("now", names(bindings.of("UseQuickSlot_5")), names(bindings.of("UseQuickSlot_6")))
		print("unbind", (pawait(bindings.unbind("UseQuickSlot_5", "5"))))
		print("now", names(bindings.of("UseQuickSlot_5")))
		print("unbind none", (pawait(bindings.unbind("UseQuickSlot_5", "5"))))
		local w = await(bindings.capture())
		print("check kept", from(bindings.check("UseQuickSlot_5", w.token)))
		print("bind kept", (pawait(bindings.bind("UseQuickSlot_5", w.token))))
		print("cancelled", pawait(bindings.capture()))
	end)
end)
