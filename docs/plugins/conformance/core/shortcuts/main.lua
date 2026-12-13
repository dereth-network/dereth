-- The shortcut bar is the character's own: a plugin changes it only after the player's gesture. Asked
-- by a typed command, an object goes into a slot as the player's drop there would put it, and a slot
-- is emptied; an empty slot to empty, or a slot out of 1 to 18, fails at the call.
on("session.login", function()
	local ok = pcall(character.set_shortcut, 3, 0x80000021)
	print("automated shortcut", ok)
end)
commands.add("pin", "pin the stone", function()
	print("out of range", (pcall(character.set_shortcut, 19, 0x80000021)))
	print("empty slot", (pcall(character.set_shortcut, 4, nil)))
	task.spawn(function()
		print("pin", pawait(character.set_shortcut(3, 0x80000021)))
		print("unpin", pawait(character.set_shortcut(3, nil)))
	end)
end)
