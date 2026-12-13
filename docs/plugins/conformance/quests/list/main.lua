-- The character's contracts as the game's quest tracker keeps them: those the server sends at
-- login are announced as added, and each reads with its stage, its state and the game's text for
-- it; one the game's data has no record of keeps its numbers.
local function place(p)
	if not p then
		return "none"
	end
	if p.ns then
		return string.format("%.1f %.1f", p.ns, p.ew)
	end
	return string.format("cell %x", p.cell)
end
on("quests.changed", function(e)
	print("changed", table.concat(e.added, " "), table.concat(e.updated, " "), table.concat(e.removed, " "))
	for _, q in ipairs(quests.list()) do
		print(q.id, q.stage, q.state, q.step, q.name, q.description, q.status, q.contact, place(q.contact_place), place(q.area_place))
	end
	print("get", quests.get(8).name, quests.get(99))
end)
