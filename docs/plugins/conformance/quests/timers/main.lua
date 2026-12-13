-- A contract's timers count down on the game's clock from when the server sent them, the instant
-- each runs out stays put until the server sends the contract again, and a done contract with no
-- timer is available again only when it repeats.
local first = {}
local function whole(v)
	return v and math.floor(v + 0.5)
end
commands.add("read", "read the contracts", function()
	for _, q in ipairs(quests.list()) do
		local same = first[q.id] == nil or first[q.id] == q.ready_at
		first[q.id] = first[q.id] or q.ready_at
		local gap = q.ready_at and q.timer_ends_at and q.ready_at - q.timer_ends_at
		print(q.id, q.state, whole(q.ready_in), whole(q.timer_left), same, gap, (q.status:gsub(" %(.* to Repeat%)$", " (to Repeat)")))
	end
end)
