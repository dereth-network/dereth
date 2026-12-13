-- Every capability the host says it has is backed: each event the capability brings can be heard.
-- The table is the plugin API's own (each capability's events), and a test holds the two together.
local brings = {
	["map.clicks"] = { "map.clicked" },
	["world.picks"] = { "world.picked" },
	["messages"] = { "messages.any" },
	["nav.journey"] = { "nav.journey_planned", "nav.journey_leg", "nav.journey_learned" },
	["nav.moveto"] = { "nav.point_reached" },
	["peers.local"] = { "peers.message" },
	["quests"] = { "quests.changed" },
	["quests.flags"] = { "quests.flags_changed" },
	["session.pregame"] = { "session.pregame", "session.login", "session.login_failed" },
	["status"] = { "status.changed" },
	["toolbar"] = { "toolbar.changed" },
	["ui.drag"] = { "ui.dropped", "ui.drag_ended" },
	["ui.immediate"] = { "ui.immediate.screen", "ui.immediate.input" },
	["ui.window"] = { "ui.clicked", "ui.closed" },
}
local names = {}
for name in pairs(brings) do
	table.insert(names, name)
end
table.sort(names)
local offered = 0
for _, name in ipairs(names) do
	if host.has(name) then
		offered = offered + 1
		for _, event in ipairs(brings[name]) do
			local ok, err = pcall(on, event, function() end)
			if not ok then
				print(name, "names", event, "but it cannot be heard:", err)
			end
		end
	end
end
print("checked", offered > 0)
