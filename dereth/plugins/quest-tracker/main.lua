-- Quest Tracker: the character's contracts as the game's quest tracker keeps them, the ones ready
-- now first and a live countdown for the rest; the contracts other characters on this world were
-- last seen with; the server's own quest list, where it shares one; and the character's society,
-- augmentations and enlightenment. Nothing about any
-- contract ships with it: the names, places and timers are the game's and the server's.

local tracker = require("tracker")

local READY = "#80E080"
local SORTS = { "Ready first", "Name" }

local list = {}
local shown = {}
local filter = ""
local sort = "ready"
local chosen = nil
local armed = nil
local note = ""

-- The character's integer properties the Character tab reads.
local P = { SOCIETY = 281, ENLIGHTENMENT = 390 }

local win = ui.window({
	id = "main",
	title = "Quests",
	width = 56,
	height = 24,
	resizable = true,
	min_width = 40,
	ui.tabs({
		id = "tabs",
		grow = 1,
		ui.group({
			title = "Contracts",
			ui.row({
				ui.input({ id = "filter", placeholder = "Filter by name", grow = 1 }),
				ui.choice({ id = "sort", options = SORTS, value = SORTS[1], min_width = 14 }),
			}),
			ui.list({
				id = "contracts",
				grow = 2,
				columns = { { title = "Contract", grow = 1, min_width = 16 }, { title = "When", width = 12 } },
				rows = {},
			}),
			ui.label({ id = "description", text = "" }),
			ui.label({ id = "contact", text = "" }),
			ui.label({ id = "area", text = "" }),
			ui.row({
				ui.button({ id = "go", text = "Go there", enabled = false }),
				ui.button({ id = "abandon", text = "Abandon", enabled = false }),
				ui.button({ id = "page", text = "Game's quest page" }),
			}),
			ui.label({ id = "status", text = "" }),
		}),
		ui.group({
			title = "Other characters",
			ui.list({
				id = "others",
				grow = 1,
				columns = {
					{ title = "Character", width = 14 },
					{ title = "Contract", grow = 1, min_width = 14 },
					{ title = "When", width = 10 },
				},
				rows = {},
			}),
		}),
		ui.group({
			title = "Server",
			ui.row({
				ui.button({ id = "refresh", text = "Refresh" }),
				ui.label({ id = "server_status", text = "", grow = 1 }),
			}),
			ui.list({
				id = "server_timers",
				grow = 2,
				columns = {
					{ title = "Quest", grow = 1, min_width = 14 },
					{ title = "Solves", width = 8 },
					{ title = "When", width = 10 },
				},
				rows = {},
			}),
			ui.list({
				id = "server_flags",
				grow = 1,
				columns = { { title = "Flag", grow = 1, min_width = 14 }, { title = "Solved", width = 11 } },
				rows = {},
			}),
		}),
		ui.group({
			title = "Character",
			ui.label({ id = "society", text = "" }),
			ui.label({ id = "augmentations", text = "" }),
			ui.label({ id = "enlightenment", text = "" }),
		}),
	}),
})

local function find(id)
	for _, q in ipairs(list) do
		if q.id == id then
			return q
		end
	end
end

local function show_details()
	local q = chosen and find(chosen)
	if q == nil then
		chosen, armed = nil, nil
	end
	win:get("description").text = q and (q.description or "") or ""
	local contact = ""
	if q and q.contact then
		contact = "See " .. q.contact
		if q.contact_place then
			contact = contact .. " (" .. tracker.place(q.contact_place) .. ")"
		end
	end
	win:get("contact").text = contact
	local area = q and q.area_place and ("Takes place at " .. tracker.place(q.area_place)) or ""
	if q and q.timer_ends_at then
		area = area .. (area ~= "" and "; " or "") .. "timer " .. tracker.countdown(q.timer_ends_at - os.time())
	end
	win:get("area").text = area
	win:get("go").enabled = q ~= nil and q.contact_place ~= nil and host.has("nav.journey")
	win:get("abandon").enabled = q ~= nil
	win:get("abandon").text = (q and armed == q.id) and "Press again to abandon" or "Abandon"
	win:get("page").enabled = host.has("retail_ui")
	win:get("status").text = note
end

local function show_contracts()
	local now = os.time()
	shown = tracker.order(list, now, filter, sort)
	local rows, selected = {}, nil
	for i, q in ipairs(shown) do
		local when = tracker.waiting_on(q, now)
		if when == "Ready" then
			when = { text = when, color = READY }
		end
		table.insert(rows, { tracker.label(q), when })
		if q.id == chosen then
			selected = i
		end
	end
	local node = win:get("contracts")
	node.rows = rows
	node.selected = selected
	show_details()
end

local function show_others()
	local now = os.time()
	local rows = {}
	for _, r in ipairs(tracker.others(store.world.characters, game.player.name, now)) do
		local when = r.wait > 0 and tracker.countdown(r.wait) or { text = "Ready", color = READY }
		table.insert(rows, { r.who, r.quest.name, when })
	end
	win:get("others").rows = rows
end

local function show_character()
	local society, rank_key = tracker.society(game.player_int(P.SOCIETY))
	win:get("society").text = society and string.format("%s, rank %d", society, game.player_int(rank_key) or 0)
		or "No society"
	local held, kinds = 0, 0
	for _, n in pairs(game.player.augmentations or {}) do
		held, kinds = held + n, kinds + 1
	end
	win:get("augmentations").text = string.format("Augmentations: %d (%d kinds)", held, kinds)
	win:get("enlightenment").text = string.format("Enlightenment: %d", game.player_int(P.ENLIGHTENMENT) or 0)
end

-- The server's quest list (`quests.flags`), where the host reads it.
local asking = false
local function show_server()
	if not host.has("quests.flags") then
		win:get("server_status").text = "This host doesn't read the server's quest list."
		return
	end
	local now = os.time()
	local answer = quests.flags()
	local timed, once = {}, {}
	if answer and answer.state == "shared" then
		timed, once = tracker.flag_rows(answer.flags, now, filter)
	end
	local rows = {}
	for _, r in ipairs(timed) do
		local when
		if r.wait == nil then
			when = "done"
		elseif r.wait == 0 then
			when = { text = "Ready", color = READY }
		else
			when = tracker.countdown(r.wait)
		end
		table.insert(rows, { r.flag.name, tracker.solves(r.flag), when })
	end
	win:get("server_timers").rows = rows
	local flags = {}
	for _, f in ipairs(once) do
		table.insert(flags, { f.name, os.date("%Y-%m-%d", f.last_solved) })
	end
	win:get("server_flags").rows = flags
	local status
	if asking then
		status = "Asking the server..."
	elseif answer == nil then
		status = "Press Refresh to ask the server."
	elseif answer.state ~= "shared" then
		status = answer.why == "no_answer" and "No answer." or "This server does not share its quest list."
	else
		status = string.format("%d timed, %d flags.", #timed, #once)
	end
	win:get("server_status").text = status
end

local function refresh_server()
	if asking or not host.has("quests.flags") then
		return
	end
	local ok, p = pcall(quests.refresh_flags)
	if not ok then
		note = "Couldn't ask the server: " .. tostring(p)
		show_details()
		return
	end
	asking = true
	show_server()
	p:next(function()
		asking = false
		show_server()
	end, function()
		asking = false
		show_server()
	end)
end

local function show()
	show_contracts()
	show_others()
	show_server()
	show_character()
end

-- The list read again, and kept for the other characters.
local function reread()
	list = quests.list()
	local name = game.player.name
	if name then
		local kept = store.world.characters or {}
		kept[name] = tracker.remember(list, os.time())
		store.world.characters = kept
	end
	show()
end

on("quests.changed", function(e)
	for _, id in ipairs(e.removed) do
		if id == chosen then
			chosen, armed = nil, nil
		end
	end
	reread()
end)

if host.has("quests.flags") then
	on("quests.flags_changed", show_server)
end

on("session.login", function()
	list, chosen, armed, note = {}, nil, nil, ""
	reread()
end)

on("ui.changed", function(e)
	if e.id == "filter" then
		filter = tostring(e.value or "")
	elseif e.id == "sort" then
		sort = e.value == "Name" and "name" or "ready"
	end
	show_contracts()
	show_server()
end)

on("ui.selected", function(e)
	if e.id == "contracts" then
		local q = shown[e.rows[1]]
		chosen, armed, note = q and q.id, nil, ""
		show_details()
	end
end)

on("ui.clicked", function(e)
	local q = chosen and find(chosen)
	if e.id == "abandon" and q then
		if armed ~= q.id then
			armed = q.id
		else
			armed = nil
			note = "Abandoning " .. tracker.label(q) .. "..."
			quests.abandon(q.id):next(function()
				note = ""
				show_details()
			end, function(why)
				note = "Couldn't abandon it: " .. tostring(why)
				show_details()
			end)
		end
		show_details()
	elseif e.id == "go" and q and q.contact_place and host.has("nav.journey") then
		nav.path_to(q.contact_place):next(nil, function(why)
			note = "Couldn't get there: " .. tostring(why)
			show_details()
		end)
	elseif e.id == "page" and host.has("retail_ui") then
		retail_ui.open("quests")
	elseif e.id == "refresh" then
		refresh_server()
	end
end)

-- The countdowns, once a second; nothing is read again for them.
task.every(1000, function()
	if game.player.name then
		show()
	end
end)

commands.add("quests", "/quests opens the Quest Tracker", function()
	win:show()
	reread()
end)

-- Loaded with a character already in the world.
if game.player.name then
	reread()
end
