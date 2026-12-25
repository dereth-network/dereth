-- A short history of town visits. Record only facts about the trip, never
-- request text, chat, command arguments or the contents of the run log.
local H = {}
local saved, shown, latest, writable

function H.reset()
	saved, shown, latest, writable = nil, nil, nil, nil
end

local function read()
	if saved then return saved end
	-- The last update can arrive as the character store closes. Keep
	-- events in memory and never replace a history we could not read.
	local ok, rows = pcall(function() return store.character.tank_trips end)
	writable = ok and (rows == nil or type(rows) == "table")
	saved = writable and rows or {}
	for i = #saved, 1, -1 do
		if saved[i].result then latest = saved[i] break end
	end
	return saved
end

local function clip(s, n)
	if #s <= n then return s end
	-- Keep the last character whole on worlds with multi-byte names.
	while n > 0 and string.byte(s, n + 1) >= 128 and string.byte(s, n + 1) < 192 do n = n - 1 end
	return string.sub(s, 1, n)
end

local function add(kind, text, issue, result)
	local rows = read()
	text = string.gsub(text, "%c", " ")
	if #text > 220 then text = clip(text, 217) .. "..." end
	local row = { at = os.time(), kind = kind, text = text, issue = issue or nil, result = result or issue or nil }
	table.insert(rows, row)
	if #rows > 96 then table.remove(rows, 1) end
	if row.result then latest = row end
	shown = nil
	if not writable then return end
	local ok = pcall(function() store.character.tank_trips = rows end)
	if not ok then print("Tank could not save trip history for the next login") end
end

local function stop(t)
	return string.format("%d/%d %s", t.at, #t.stops, t.vendor.name)
end

function H.shop(t, what, issue)
	add("shop", stop(t) .. " • " .. what, issue)
end

function H.receipt(name, sold, bought, before, after, issue, empty_sale)
	local actions = {}
	if #sold > 0 then table.insert(actions, "sold " .. #sold)
	elseif empty_sale then table.insert(actions, empty_sale) end
	if #bought > 0 then table.insert(actions, "bought " .. table.concat(bought, ", ")) end
	if #actions == 0 then table.insert(actions, "nothing traded") end
	local text = string.format("%s • %s • %d to %d pyreals", name, table.concat(actions, ", "), before, after)
	add("shop", text .. (issue and " • " .. issue or ""), issue ~= nil, true)
end

function H.visit(result)
	local text = string.format("%d landed", result.landed or 0)
	if (result.kept or 0) > 0 then text = text .. string.format(" • %d already active", result.kept) end
	if (result.other or 0) > 0 then text = text .. string.format(" • %d from others", result.other) end
	if result.announced then text = text .. string.format(" • %d announced", result.announced) end
	return text
end

function H.buffs(t, action, result, issue)
	local text = t.bot.name .. " • " .. action
	if result and result.expected > 0 then
		text = text .. string.format(" • %d/%d ready", result.ready, result.expected)
		if result.missing then text = text .. " • needs " .. result.missing end
	end
	if result then text = text .. " • " .. H.visit(result) end
	add("buff", text, issue, result ~= nil)
end

function H.loss(message)
	add("buff", message, true)
end

function H.interrupted(E, why)
	local t = E.trip()
	if t then H.shop(t, why .. " while " .. (t.action or t.stage), true) end
	t = E.btrip()
	if t and not E.trip() then H.buffs(t, why .. " while " .. t.stage, t.plan and E.buff_check(), true) end
end

-- Sample only during an errand. A delayed callback is useful evidence,
-- even if the character recovered before anyone saw the window.
function H.tick(E, window, now)
	local t = E.trip() or E.btrip()
	if not t then return end
	local tick = t.trip_tick
	if tick and now - tick >= 3 then
		H.interrupted(E, string.format("%d s update gap%s", math.floor(now - tick + 0.5), window and " (" .. window .. ")" or ""))
	end
	t.trip_tick = now
	if t.action and not E.paused() then
		if t.action ~= t.last_action or t.at ~= t.last_stop then
			t.last_action, t.last_stop, t.action_at = t.action, t.at, now
		elseif t.action_at and now - t.action_at >= 15 then
			H.shop(t, "still " .. t.action .. " after 15 s" .. (window and " (" .. window .. ")" or ""), true)
			t.action_at = nil
		end
	else
		t.last_action = nil
	end
end

function H.snapshot(out)
	read()
	if latest then
		out.last_trip, out.trip_at, out.trip_kind = latest.text, latest.at, latest.kind
		out.trip_issue = latest.issue == true
	end
end

local function time(row, fmt)
	return os.date(fmt, row.at)
end

function H.print(args)
	local n = tonumber(args[2] or "10")
	if args[3] or not n or n < 1 or n > 30 or n ~= math.floor(n) then
		chat.print("[Tank] /tank trips [1-30]")
		return
	end
	local rows = read()
	if #rows == 0 then chat.print("[Tank] No trips recorded yet.") end
	for i = math.max(1, #rows - n + 1), #rows do
		local row = rows[i]
		chat.print("[Tank] " .. time(row, "%m/%d %H:%M:%S") .. (row.issue and " ! " or " ") .. row.text)
	end
end

-- Newest first. Split at word boundaries so a long receipt fits the compact
-- Activity window. Rebuild the rows only when another event arrives.
function H.rows()
	if shown then return shown end
	local rows = read()
	shown = {}
	if #rows == 0 then table.insert(shown, { "", "No trips recorded yet." }) end
	local day
	for i = #rows, 1, -1 do
		local row = rows[i]
		local date = time(row, "%m/%d")
		if date ~= day then
			day = date
			table.insert(shown, { day, "Trips" })
		end
		local stamp = time(row, "%H:%M")
		local line = row.issue and "!" or ""
		local function append(part)
			table.insert(shown, { stamp, part })
			stamp = ""
		end
		-- Prefer keeping amounts with their items and each buff count
		-- with its label, even if the next column has room for a word.
		for part in string.gmatch(row.text .. " • ", "(.-) • ") do
			local next_line = line == "" and part or line .. (line == "!" and " " or " • ") .. part
			if #next_line > 50 and #line > 1 then
				append(line)
				next_line = part
			end
			while #next_line > 50 do
				local chunk = clip(next_line, 50)
				chunk = string.match(chunk, "^(.+) ") or chunk
				append(chunk)
				next_line = string.gsub(string.sub(next_line, #chunk + 1), "^ +", "")
			end
			line = next_line
		end
		if line ~= "" then append(line) end
		if #shown >= 96 then break end
	end
	return shown
end

return H
