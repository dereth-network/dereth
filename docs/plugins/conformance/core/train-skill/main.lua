-- Training a skill spends skill credits, so it is a character's advancement: refused outright without
-- a gesture. Asked by a command the player typed, it sends the training at the skill's price in
-- credits; a skill the character has trained already, or one it doesn't have, fails at the call.
on("session.login", function()
	local ok = pcall(character.train_skill, 6)
	print("automated train", ok)
end)
commands.add("train", "train a skill", function()
	local ok, err = pcall(character.train_skill, 99)
	print("no such skill", ok, string.find(tostring(err), "99", 1, true) ~= nil)
	task.spawn(function()
		print("train", pawait(character.train_skill(6)))
	end)
end)
