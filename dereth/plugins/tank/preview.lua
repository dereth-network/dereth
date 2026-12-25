-- Review the next trip and keep selected items out of automatic sales.
local V = require("vendor")
local S = require("settings")
local P = {}
local current

function P.tree()
	return { id = "preview", title = "Tank vendor preview", width = 62, auto_open = false,
		ui.row({
			ui.label({ id = "preview_title", text = "Check your next trip", grow = 1 }),
			ui.button({ id = "preview_refresh", text = "Refresh", tooltip = "Check the pack and settings again" }),
		}),
		ui.list({ id = "preview_rows", columns = { { title = "Action", width = 13 }, "Merchant or item" },
			rows = {}, height = 12, grow = 1 }),
		ui.row({
			ui.label({ id = "preview_choice", text = "Select a sale item", grow = 1 }),
			ui.button({ id = "preview_keep", text = "Always keep", enabled = false,
				tooltip = "Keep every copy with this name on this character, even after logout" }),
			ui.button({ id = "preview_release", text = "Use profile", enabled = false,
				tooltip = "Remove this name from Always keep. Other protections still apply." }),
		}),
		ui.label({ id = "preview_help", text = "Shop prices and stock are checked at the counter." }),
	}
end

function P.close()
	current = nil
end

local function sale(E, shop, add)
	local details, n, reason = V.sale_preview(E, shop)
	if reason then add("Sell", reason) end
	if not details then return "no sale profile" end
	for _, action in ipairs({ "Sell", "Refused", "Keep", "Not new" }) do
		local items = {}
		for name in pairs(details[action]) do table.insert(items, name) end
		table.sort(items)
		for _, name in ipairs(items) do
			add(action, string.format("%d %s", details[action][name], name), name)
		end
	end
	return reason or (n == 1 and "sell 1 item" or string.format("sell %d items", n))
end

local function describe(E, token)
	local rows, lines, seen = {}, {}, {}
	local function add(action, text, name)
		if name then
			local key = string.lower(name)
			if token.kept[key] then action = "Always keep" end
			token.items[#rows + 1], seen[key] = name, true
		end
		table.insert(rows, { action, text })
	end
	local function other_names()
		local names = {}
		for key, name in pairs(token.kept) do
			if not seen[key] then table.insert(names, name) end
		end
		table.sort(names)
		for _, name in ipairs(names) do add("Always keep", name, name) end
	end
	local t = E.trip() or V.plan(E, nil, true)
	if not t then
		other_names()
		return "Select a merchant in Setup > Vendor.", rows
	end
	if not V.unchanged(t) then return "Vendor settings changed during the trip." end
	local revision, step, active = E.profile(), t.at, E.trip()
	local list, held = V.buy_list(), V.held_counts(true)
	for i, stop in ipairs(t.stops) do
		local stage = active and (i < step and "Visited" or i == step and (t.action or t.stage))
		local jobs = {}
		add("Stop " .. i, stop.vendor.name)
		if stage then
			table.insert(jobs, stage)
			add("Status", stage)
		end
		if i >= step and t.stage ~= "returning" then
			if stop.sell then table.insert(jobs, sale(E, stop.vendor, add)) end
			if stop.supplies or stop.listed_notes then
				local count = #jobs
				for _, item in ipairs(list) do
					local key = string.lower(item.name)
					local note = V.is_note(key) and not t.supply_only and (stop.listed_notes
						or (stop.default_shop and S.get("NoteVendor") == ""))
					if note or (stop.orders and stop.orders[key]) then
						local have = held[key] or 0
						if item.count > have then
							local want = string.format("%d %s", item.count - have, item.name)
							table.insert(jobs, want)
							add("Buy", string.format("%s  •  %d/%d held", want, have, item.count))
						end
					end
				end
				if #jobs == count then
					table.insert(jobs, "no listed items needed")
					add("Supplies", "No listed items needed")
				end
			end
			if stop.convert then
				local what = t.short and "skipped after an incomplete order"
					or string.format("%d each, keep %d", S.get("TradeNoteValue"), S.get("NoteReserve"))
				add("Trade notes", what)
				table.insert(jobs, "notes " .. what)
			end
		end
		if #jobs == 0 then table.insert(jobs, "visit") end
		table.insert(lines, string.format("%d/%d %s • %s", i, #t.stops, stop.vendor.name, table.concat(jobs, ", ")))
	end
	if active ~= E.trip() or t.at ~= step or revision ~= E.profile()
		or not V.unchanged(t) or token.version ~= V.keep_version then
		return "Trip changed. Check the plan again."
	end
	if t.unassigned then
		local issue = "No supply shop for " .. t.unassigned
		table.insert(lines, issue)
		add("Missing", issue)
	end
	if E.vendor_reason() then
		table.insert(lines, "Last issue • " .. E.vendor_reason())
		add("Last issue", E.vendor_reason())
	end
	other_names()
	local total = #t.stops
	return string.format("%d stop%s  •  %d pyreals", total, total == 1 and "" or "s", V.coins()), rows, lines
end

function P.select(E, win, row)
	if not current then return end
	local name = current.ready and current.items[row]
	local blocked = name and not V.editable(E)
	if blocked then name = nil end
	current.selected = name
	local kept = name and current.kept[string.lower(name)]
	win:get("preview_keep").enabled = name and not kept or false
	win:get("preview_release").enabled = not not kept
	win:get("preview_choice").text = blocked and "Finish trading first" or name or "Select a sale item"
end

function P.edit(E, win, protect)
	local name = current and current.selected
	if not name or not current.ready or current.version ~= V.keep_version then
		E.note("vendor: select the item again")
	else
		E.note("vendor: %s", V.keep(E, name, protect))
	end
	P.show(E, win)
end

-- Inventory scans can yield. Never publish an older scan over a newer one.
function P.show(E, win, chat_too)
	local token = { version = V.keep_version, items = {}, kept = V.kept_names() }
	if win then
		current = token
		P.select(E, win)
		win:get("preview_rows").selected = nil
		win:get("preview_title").text = "Checking the pack…"
		win:get("preview_rows").rows = {}
	end
	task.spawn(function()
		local title, rows, lines = describe(E, token)
		if win then
			if current ~= token then return end
			token.ready = rows ~= nil
			win:get("preview_title").text = title
			win:get("preview_rows").rows = rows or {}
		end
		if not win or chat_too then
			for _, line in ipairs(lines or { title }) do chat.print("[Tank] " .. line) end
		end
	end)
end

return P
