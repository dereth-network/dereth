-- What the Quest Tracker shows of the character's contracts: their order, what each is waiting on,
-- the countdowns and places as words, and what it keeps of each character for the others. Times
-- are Unix seconds on the game's clock.

local M = {}

-- A wait longer than this is no wait: the server's way of saying a contract can't be done again.
local NEVER = 10 * 365 * 86400

-- `seconds` as a countdown: "2d 4h", "3h 12m", "13m 05s", "42s"; "never" past ten years.
function M.countdown(seconds)
	if seconds > NEVER then
		return "never"
	end
	local s = math.max(0, math.floor(seconds))
	local d, h, m = math.floor(s / 86400), math.floor(s % 86400 / 3600), math.floor(s % 3600 / 60)
	if d > 0 then
		return string.format("%dd %dh", d, h)
	elseif h > 0 then
		return string.format("%dh %02dm", h, m)
	elseif m > 0 then
		return string.format("%dm %02ds", m, s % 60)
	end
	return string.format("%ds", s % 60)
end

-- The contract's name, or its number where the game has no record of it.
function M.label(q)
	return q.name or ("Contract " .. q.id)
end

-- Where the ready-first order puts a state.
local RANK = { available = 1, waiting = 2, in_progress = 3, done = 4, other = 5 }

-- The state as of `now`: a contract waiting whose time has come is available.
function M.state(q, now)
	if q.state == "waiting" and q.ready_at and q.ready_at <= now then
		return "available"
	end
	return q.state
end

-- The contracts whose name or description holds `filter` (case aside), in order: `ready` (the
-- default) puts those available first, then those waiting by when they are ready, then those
-- under way, then those done, ties by name; `name` by name.
function M.order(list, now, filter, sort)
	local f = (filter or ""):lower()
	local out = {}
	for _, q in ipairs(list) do
		local text = (M.label(q) .. " " .. (q.description or "")):lower()
		if f == "" or text:find(f, 1, true) then
			table.insert(out, q)
		end
	end
	table.sort(out, function(a, b)
		if sort ~= "name" then
			local ra, rb = RANK[M.state(a, now)] or 9, RANK[M.state(b, now)] or 9
			if ra ~= rb then
				return ra < rb
			end
			if ra == RANK.waiting and a.ready_at ~= b.ready_at then
				return a.ready_at < b.ready_at
			end
		end
		local na, nb = M.label(a), M.label(b)
		if na ~= nb then
			return na < nb
		end
		return a.id < b.id
	end)
	return out
end

-- What a contract is waiting on, in a word or a countdown, as of `now`.
function M.waiting_on(q, now)
	local state = M.state(q, now)
	if state == "available" then
		return "Ready"
	elseif state == "waiting" then
		return M.countdown(q.ready_at - now)
	elseif state == "in_progress" then
		return q.step and ("step " .. q.step) or "under way"
	elseif state == "done" then
		return "done"
	end
	return q.status or ""
end

-- A place as the map says it: "42.1N, 33.6E", or "Indoors".
function M.place(p)
	if p == nil then
		return ""
	end
	if p.ns == nil then
		return "Indoors"
	end
	local function axis(v, pos, neg)
		return string.format("%.1f%s", math.abs(v), v < 0 and neg or pos)
	end
	return axis(p.ns, "N", "S") .. ", " .. axis(p.ew, "E", "W")
end

-- What the other characters' tab keeps of a character's contracts: each one's name, state and
-- when it is ready, and when they were seen.
function M.remember(list, now)
	local kept = {}
	for _, q in ipairs(list) do
		table.insert(kept, { name = M.label(q), state = q.state, ready_at = q.ready_at })
	end
	return { seen = now, quests = kept }
end

-- The other characters' rows, from what was kept of each by name: a row a contract, the ready
-- ones first, then by when each is ready; `me` is left out.
function M.others(kept, me, now)
	local rows = {}
	for who, k in pairs(kept or {}) do
		if who ~= me then
			for _, q in ipairs(k.quests or {}) do
				local state = M.state(q, now)
				if state == "available" or state == "waiting" then
					table.insert(rows, { who = who, quest = q, wait = state == "waiting" and q.ready_at - now or 0, seen = k.seen })
				end
			end
		end
	end
	table.sort(rows, function(a, b)
		if a.wait ~= b.wait then
			return a.wait < b.wait
		end
		if a.who ~= b.who then
			return a.who < b.who
		end
		return a.quest.name < b.quest.name
	end)
	return rows
end

-- A one-time flag: solved at most once, with no wait between solves (an augmentation, a society
-- rank, a key).
function M.one_time(f)
	return f.max_solves == 1 and (f.delay == nil or f.delay == 0)
end

-- Solves, out of the most there may be where the server gives one.
function M.solves(f)
	if f.max_solves ~= nil and f.max_solves >= 0 then
		return string.format("%d / %d", f.solves, f.max_solves)
	end
	return tostring(f.solves)
end

-- The server's flags whose name or text holds `filter` (case aside), split: the timed ones, those
-- ready first, then by when each is ready, then those done for good; and the one-time flags, by
-- name. Each timed row carries `wait` (seconds until ready, nil when done for good).
function M.flag_rows(flags, now, filter)
	local f = (filter or ""):lower()
	local timed, once = {}, {}
	for _, q in ipairs(flags or {}) do
		local text = (q.name .. " " .. (q.message or "")):lower()
		if f == "" or text:find(f, 1, true) then
			if M.one_time(q) then
				table.insert(once, q)
			else
				local wait = q.ready_at and math.max(0, q.ready_at - now)
				table.insert(timed, { flag = q, wait = wait })
			end
		end
	end
	table.sort(timed, function(a, b)
		local wa, wb = a.wait or math.huge, b.wait or math.huge
		if wa ~= wb then
			return wa < wb
		end
		return a.flag.name < b.flag.name
	end)
	table.sort(once, function(a, b)
		return a.name < b.name
	end)
	return timed, once
end

-- The society a character belongs to, by its membership bits.
function M.society(bits)
	if bits == nil or bits == 0 then
		return nil
	elseif bits % 2 == 1 then
		return "Celestial Hand", 287
	elseif math.floor(bits / 2) % 2 == 1 then
		return "Eldrytch Web", 288
	elseif math.floor(bits / 4) % 2 == 1 then
		return "Radiant Blood", 289
	end
	return nil
end

return M
