-- A typed line's verb and arguments, and the names a plugin cannot claim.
commands.add("conf-line", "prints what it was given", function(args, words)
	print("args", "[" .. args .. "]", #words, table.concat(words, "|"))
end)
local ok, err = pcall(commands.add, "plugin", "", function() end)
print("plugin", ok, string.find(tostring(err), "/plugin", 1, true) ~= nil)
print("33 letters", (pcall(commands.add, string.rep("a", 33), "", function() end)))
print("32 letters", (pcall(commands.add, string.rep("a", 32), "", function() end)))
print("a space", (pcall(commands.add, "two words", "", function() end)))
