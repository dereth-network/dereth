-- The shortcut bar read and used: what each slot holds, told again whenever that changes, and what a
-- slot holds used as `act.use` uses it, with no gesture needed. An empty slot, or one out of 1 to 18,
-- fails at the call.
local function show(slots)
	local out = {}
	for _, s in ipairs(slots) do
		table.insert(out, string.format("%d %s 0x%08X %s", s.slot, s.kind, s.item or 0, tostring(s.name)))
	end
	return table.concat(out, ",")
end
on("session.login", function()
	print("bar", show(toolbar.get().slots))
end)
on("toolbar.changed", function(e)
	print("changed", show(e.slots), show(e.slots) == show(toolbar.get().slots))
end)
commands.add("pin", "pin the stone", function()
	task.spawn(function()
		print("pin", pawait(character.set_shortcut(3, 0x80000021)))
	end)
end)
-- Long after the command's gesture has run out: a use needs none.
task.after(40000, function()
	print("empty slot", (pcall(character.use_shortcut, 4)))
	print("out of range", (pcall(character.use_shortcut, 19)))
	print("use", (pcall(character.use_shortcut, 3)))
end)
