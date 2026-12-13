-- Abandoning a contract: only from the player's click or command, refused for one not held, and
-- settled once the server takes it away.
local tried = false
on("quests.changed", function(e)
	print("changed", table.concat(e.added, " "), table.concat(e.updated, " "), table.concat(e.removed, " "))
	if not tried then
		tried = true
		local ok = pcall(quests.abandon, 8)
		print("unasked", ok)
	end
end)
commands.add("abandon", "abandon a contract", function(args)
	local id = tonumber(args)
	task.spawn(function()
		print("abandon", id, pawait(quests.abandon(id)))
		print("held", quests.get(id) ~= nil)
	end)
end)
