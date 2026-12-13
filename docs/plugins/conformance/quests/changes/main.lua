-- Each frame's changes to the contracts, as one event: added, sent again, and taken away, after
-- the list shows them.
on("quests.changed", function(e)
	local held = {}
	for _, q in ipairs(quests.list()) do
		table.insert(held, q.id .. ":" .. q.stage)
	end
	print("changed", table.concat(e.added, " "), table.concat(e.updated, " "), table.concat(e.removed, " "), table.concat(held, " "))
	local q = quests.get(7)
	if q and q.step then
		print("step", q.step, q.status)
	end
end)
