-- Read the character's enchantments to decide what is still needed from a buffbot.
-- A renewal can replace just one spell. Keep the other categories across visits.
local S = require("settings")
local C = {}

local state = {
	result = nil, -- the last check: { ready, expected, missing, why, … }; or nil
}

function C.result() return state.result end
function C.set_result(v) state.result = v end

local plans, last, empty
local ranks = {}

function C.reset()
	plans, last, empty = nil, nil, nil
	ranks = {}
end

local function identity(name, request)
	return string.lower(name), string.lower(string.gsub(request, "^%s*(.-)%s*$", "%1"))
end

function C.plan(name, request)
	local source, word = identity(name, request)
	if not plans then
		plans = store.character.tank_buffbot_sets or {}
		-- Adopt an older character's last visit under the request it was using.
		if #plans == 0 and (store.character.tank_buffbot_source or source) == source then
			local buffs = store.character.tank_buffbot_buffs
			if buffs and #buffs > 0 then
				plans[1] = { source = source, request = word, buffs = buffs }
			end
		end
	end
	for _, plan in ipairs(plans) do
		if plan.source == source and plan.request == word then return plan end
	end
	-- Keep the first selection stable across live updates, before the first save.
	if not empty or empty.source ~= source or empty.request ~= word then
		empty = { source = source, request = word, buffs = {} }
	end
	return empty
end

local function save(E, plan)
	last, empty = nil, nil
	for i, p in ipairs(plans) do
		if p.source == plan.source and p.request == plan.request then
			table.remove(plans, i)
			break
		end
	end
	table.insert(plans, 1, plan)
	if #plans > 8 then table.remove(plans) end
	local ok = pcall(function() store.character.tank_buffbot_sets = plans end)
	if not ok then E.note("buffbot: could not save the buff list for next login") end
end

-- Look up the spell's level only for a selected or pinned family.
function C.rank(spell)
	if not spell then return end
	if not ranks[spell] then
		local info = magic.spell(spell)
		if info and info.level and info.level > 0 then ranks[spell] = info.level end
	end
	return ranks[spell]
end

local function family(e)
	return (e.category and e.category > 0 and e.category) or (e.spell and -e.spell)
end

-- Offer the strongest timed benefit in each family for selection. A
-- permanent item can cover the family but it cannot be requested again.
local function offer(timed, cat, e)
	local old = timed[cat]
	if old then
		local rank, previous = C.rank(e.spell) or 0, C.rank(old.spell) or 0
		if rank < previous or rank == previous and e.remaining <= old.remaining then return end
	end
	timed[cat] = e
end

-- Use spell IDs for worlds without categories. A pinned family needs a
-- spell at or above its minimum rank even if a weaker one lasts longer.
local function snapshot(effects, plan, caster, timed)
	local out, required = {}, {}
	if plan then
		for _, b in ipairs(plan.buffs) do required[b.category] = b.rank end
	end
	for _, e in ipairs(effects or game.player.enchantments or {}) do
		local cat = family(e)
		local remaining = e.remaining or math.huge
		if cat and e.beneficial ~= false and remaining > 0 and (not caster or e.caster == caster) then
			if timed and e.beneficial and remaining < math.huge then offer(timed, cat, e) end
			local old, rank = out[cat], required[cat]
			local weak = rank and (C.rank(e.spell) or 0) < rank
			-- A permanent, weaker enchantment can outlast a good cast.
			if not old or (old.weak and not weak) or (old.weak == weak and remaining > old.remaining) then
				out[cat] = { name = e.name or tostring(e.spell), remaining = remaining, caster = e.caster,
					spell = e.spell, beneficial = e.beneficial, weak = weak }
			end
		end
	end
	return out
end

local function learned(cat, e)
	return { category = cat, name = e.name or tostring(e.spell), half = e.remaining < math.huge and e.remaining / 2 or nil }
end

local function application(e, cat)
	return tostring(e.spell or cat) .. "/" .. tostring(e.caster)
end

-- A buff is useful until it reaches its renewal threshold. On short
-- duration worlds wait at least half the original duration between visits.
local function check(plan, active, soon, trip, details, bot_id, choices)
	local announced = trip and trip.announced
	local observed = trip and trip.asked_at and trip.before
	local kept, other = 0, 0
	local minutes, minimum = S.get("BuffbotMinutes"), S.get("BuffbotMinimum")
	local required, extra
	local need = math.max(#plan.buffs, plan.count or 0, announced or 0, minimum)
	if plan.required then
		required = {}
		for _, cat in ipairs(plan.required) do required[cat] = true end
		need = math.max(#plan.required, minimum)
		if minimum > #plan.required then extra = {} end
	end
	local ready, missing, why, due, first = 0
	local function include(name, left, row, cat)
		if left >= 0 then
			ready = ready + 1
			if observed then
				-- Count only the effect that actually covers this family.
				-- A new cast can sit under a permanent item effect.
				local seen = observed[application(active[cat], cat)]
				if seen and seen.source == "other" then other = other + 1
				elseif seen and not seen.source then kept = kept + 1 end
			end
		end
		if not details then return end
		if #details < 128 then table.insert(details, row) end
		if minutes > 0 and left < (due or math.huge) then
			due, first = math.max(0, left), name
		end
	end
	for _, b in ipairs(plan.buffs) do
		local mandatory = not required or required[b.category] == true
		if not mandatory and not choices and not extra then continue end
		local e = active[b.category]
		local cover = b.other
		local half = cover and e and cover.spell == e.spell and cover.caster == e.caster and cover.half or b.half
		local threshold = math.min(minutes * 60, half or math.huge) + (soon or 0)
		local left = e and not e.weak and e.remaining - threshold or -1
		local row
		if details or choices then
			local remaining = e and e.remaining or 0
			local status = not e and "missing" or e.weak and "weak" or left < 0 and "renew"
				or bot_id and e.caster and bot_id ~= e.caster and "covered" or "ready"
			local label = b.rank and string.format("%s (%d+)", b.name, b.rank) or b.name
			row = { label, remaining == math.huge and -1 or math.ceil(remaining), status }
			if choices then
				table.insert(choices, { category = b.category, required = mandatory, row = row,
					spell = e and e.spell, rank = b.rank, added = b.added,
					applied = e and b.name ~= e.name and e.name or nil })
			end
		end
		if mandatory then
			include(b.name, left, row, b.category)
			if left < 0 and not missing then
				missing = b.name
				why = not e and (b.name .. " is gone") or e.weak and string.format("%s needs rank %d", b.name, b.rank)
					or string.format("%s has %d min left", b.name, math.floor(e.remaining / 60))
			end
		elseif extra and left >= 0 then
			table.insert(extra, { name = b.name, left = left, row = row, category = b.category })
		end
	end
	-- A minimum above the chosen list requires some extra buffs. Prefer
	-- the longest lasting ones. Extras cannot stand in for a required spell.
	if extra then
		table.sort(extra, function(a, b) return a.left > b.left end)
		for i = 1, math.min(#extra, minimum - #plan.required) do
			local b = extra[i]
			include(b.name, b.left, b.row, b.category)
		end
	end
	if ready < need and not why then
		why = string.format("%d/%d buffs ready", ready, need)
	end
	if details and minutes > 0 and ready < need then due, first = 0, missing end
	local result = { ready = ready, expected = need, missing = missing, why = why, due = due and math.ceil(due),
		first = first, required = plan.required and #plan.required }
	if observed then
		local landed = 0
		for _ in pairs(trip.landed) do landed = landed + 1 end
		result.landed, result.kept, result.other, result.announced = landed, kept, other, announced
	end
	return result
end

-- Refresh on inspection, including while stopped or paused. An unfinished
-- visit has its own working list until we know which spells landed.
function C.report(E, effects, choices, show_active)
	local trip = E.btrip()
	local name = trip and trip.bot.name or S.get("Buffbot")
	if not name or name == "" then return nil end
	local request = trip and trip.request or S.get("BuffbotRequest")
	local plan = trip and trip.plan or C.plan(name, request)
	local bot = trip and trip.bot or (store.character.tank_buffbots or {})[string.lower(name)]
	local timed = choices and {}
	local rows, active = {}, snapshot(effects, plan, nil, timed)
	local result = check(plan, active, nil, trip, rows, bot and bot.id, choices)
	-- Even after import, pinning a rank refers to the timed buff when
	-- a longer item effect covers the same family at a lower rank.
	if choices then
		for _, b in ipairs(choices) do
			local effect = timed[b.category]
			b.timed = effect
			if effect and not b.rank and effect.spell ~= b.spell
				and (C.rank(effect.spell) or 0) > (C.rank(b.spell) or 0) then
				b.spell = effect.spell
			end
		end
	end
	-- A server can apply a package under the character's own ID. Offer
	-- timed benefits for explicit selection without treating them as bot casts.
	if show_active and choices then
		local known, extras = {}, {}
		for _, b in ipairs(choices) do known[b.category] = true end
		for cat, e in pairs(timed) do
			if not known[cat] then
				table.insert(extras, { category = cat, available = true, spell = e.spell, timed = e,
					row = { e.name or tostring(e.spell), math.ceil(e.remaining), "active" } })
			end
		end
		table.sort(extras, function(a, b)
			if a.row[1] == b.row[1] then return a.category < b.category end
			return a.row[1] < b.row[1]
		end)
		for _, b in ipairs(extras) do
			if #choices >= 128 then break end
			table.insert(choices, b)
		end
	end
	result.buffs, result.name = rows, name
	return result, plan, active
end

-- Third-party worlds sometimes credit the whole set to the recipient.
-- Only import timed families the player saw. Keep missing requirements
-- and exclusions. A new rank can raise a minimum, never lower it.
function C.add_active(E, shown, choices, with_ranks)
	local trip, name, request = E.btrip(), S.get("Buffbot"), S.get("BuffbotRequest")
	if not name or name == "" then return "Choose a buffbot first." end
	if trip and trip.stage ~= "holding" then return "Wait for the current buffbot request." end
	local plan = trip and trip.plan or C.plan(name, request)
	if shown and shown ~= plan or trip and (trip.bot.name ~= name or trip.request ~= request) then
		return "Check the current buffs again."
	end
	local offered, add, raises = {}, {}, {}
	C.report(E, nil, offered, true)
	for i, b in ipairs(offered) do
		local seen = choices and choices[i]
		if choices and (not seen or seen.category ~= b.category or seen.spell ~= b.spell
			or seen.available ~= b.available or with_ranks and
				(seen.timed and seen.timed.spell) ~= (b.timed and b.timed.spell)) then
			return "The buffs changed. Check the list again."
		end
		if b.available then table.insert(add, learned(b.category, b.timed)) end
		if with_ranks and b.timed and (b.available or b.required) then
			local rank = C.rank(b.timed.spell)
			if rank and rank > (b.rank or 1) then
				raises[b.category] = { rank = rank, effect = b.timed }
			end
		end
	end
	if choices and #choices ~= #offered then return "The buffs changed. Check the list again." end
	if #add == 0 and not next(raises) then
		return with_ranks and "No new buffs or higher ranks to require." or "No new timed buffs to require."
	end
	for _, b in ipairs(add) do
		table.insert(plan.buffs, b)
		if plan.required then table.insert(plan.required, b.category) end
		if trip then trip.known[b.category] = #plan.buffs end
	end
	local changed = 0
	for _, b in ipairs(plan.buffs) do
		local up = raises[b.category]
		if up then
			b.name, b.half, b.rank = up.effect.name or b.name, up.effect.remaining / 2, up.rank
			changed = changed + 1
		end
	end
	save(E, plan)
	state.result = check(plan, snapshot(nil, plan), nil, trip)
	local levels = with_ranks and string.format(" Set %d minimum rank%s.", changed, changed == 1 and "" or "s") or ""
	return string.format("Added %d active buff%s.%s Now %d/%d ready.", #add, #add == 1 and "" or "s",
		levels, state.result.ready, state.result.expected)
end

-- Use the world's spell table even when the character cannot cast
-- the buff. Several entries can share a name. Never guess between
-- different spell families or ranks.
local function named(text)
	local query = string.match(tostring(text or ""), "^%s*(.-)%s*$")
	local bad = "Enter the exact name or ID of a timed buff."
	if query == "" then return nil, bad end
	local list
	if string.match(query, "^%d+$") then
		local id = tonumber(query)
		if not id or id < 1 or id > 4294967295 then return nil, bad end
		list = { magic.spell(id) }
	else
		list = magic.find(query)
	end
	local found
	for _, s in ipairs(list) do
		if s.beneficial and s.duration and s.duration > 0 then
			if found and ((found.category or -found.id) ~= (s.category or -s.id) or found.level ~= s.level) then
				return nil, string.format("Several buffs match. Use a spell ID such as %d or %d.", found.id, s.id)
			end
			found = found or s
		end
	end
	return found, bad
end

-- Add a floor to Auto without discarding an announced or learned
-- order. A locked list still takes only the selected families.
function C.add(E, text, shown)
	local trip, name, request = E.btrip(), S.get("Buffbot"), S.get("BuffbotRequest")
	if not name or name == "" then return "Choose a buffbot first." end
	if trip and trip.stage ~= "holding" then return "Wait for the current buffbot request." end
	local plan = trip and trip.plan or C.plan(name, request)
	if shown and shown ~= plan or trip and (trip.bot.name ~= name or trip.request ~= request) then
		return "Check the current buffs again."
	end
	local spell, why = named(text)
	if not spell then return why end
	local cat, entry = spell.category or -spell.id
	for _, b in ipairs(plan.buffs) do
		if b.category == cat then entry = b break end
	end
	if not entry then
		if #plan.buffs >= 128 then return "The buff list is full." end
		entry = { category = cat, name = spell.name, half = spell.duration / 2, added = true }
		table.insert(plan.buffs, entry)
		if trip then trip.known[cat] = #plan.buffs end
	end
	if (spell.level or 0) > (entry.rank or 1) then
		entry.name, entry.rank = spell.name, spell.level
	end
	if plan.required and not table.find(plan.required, cat) then table.insert(plan.required, cat) end
	save(E, plan)
	state.result = check(plan, snapshot(nil, plan), nil, trip)
	return "Required: " .. entry.name, cat
end

-- Recheck the spell the player saw before changing the list. A timed
-- choice may have expired while its family still has an item effect.
local function selected_effect(choice)
	local timed = {}
	local active = snapshot(nil, nil, nil, timed)
	local was_timed = choice.timed and choice.timed.spell == choice.spell
	local e = (was_timed and timed or active)[choice.category]
	if e and e.spell == choice.spell then return e end
end

-- Act on the selected family even if a late cast has changed the row order.
-- Freeze the selection across visits, including when the bot adds spells.
function C.choose(E, shown, action, choice)
	local trip = E.btrip()
	if trip and trip.stage ~= "holding" then return "wait for the current buffbot request" end
	local name, request = S.get("Buffbot"), S.get("BuffbotRequest")
	if not name or name == "" or not shown then return "choose a buffbot first" end
	local plan = trip and trip.plan or C.plan(name, request)
	if shown ~= plan
		or trip and (trip.bot.name ~= name or trip.request ~= request) then return "check the current buffs again" end
	local category = choice and choice.category
	local rank, effect
	if action == "rank" then
		if not choice then return "select a spell first" end
		if not choice.rank then
			effect = selected_effect(choice)
			rank = effect and C.rank(effect.spell)
			if not rank or rank <= 1 then return "check the active rank again" end
		end
	end
	if choice and choice.available and (action == "require" or action == "rank") then
		local e = effect or selected_effect(choice)
		if not e then return "select an active buff" end
		for _, b in ipairs(plan.buffs) do
			if b.category == category then return "check the current buffs again" end
		end
		if #plan.buffs >= 128 then return "the buff list is full" end
		table.insert(plan.buffs, learned(category, e))
		if trip then trip.known[category] = #plan.buffs end
	end
	if #plan.buffs == 0 then return "learn a full set of buffs first" end
	if action == "remove" then
		local index
		for i, b in ipairs(plan.buffs) do
			if b.category == category and b.added then index = i break end
		end
		if not index then return "select a named buff first" end
		if plan.required then
			local i = table.find(plan.required, category)
			if i and #plan.required == 1 and #plan.buffs > 1 then return "keep at least one required spell" end
			if i then table.remove(plan.required, i) end
			if #plan.required == 0 then plan.required = nil end
		end
		table.remove(plan.buffs, index)
		if trip then
			trip.known = {}
			for i, b in ipairs(plan.buffs) do trip.known[b.category] = i end
		end
	elseif action == "auto" then
		plan.required = nil
		for _, b in ipairs(plan.buffs) do b.rank = nil end
	else
		local selected, picked = {}, nil
		for _, b in ipairs(plan.buffs) do
			local required = not plan.required or table.find(plan.required, b.category)
			if action ~= "lock" and b.category == category then
				picked, required = b, action ~= "optional"
			end
			if required then table.insert(selected, b.category) end
		end
		if action ~= "lock" and not picked then return "select a spell first" end
		if #selected == 0 then return "keep at least one required spell" end
		plan.required = selected
		if picked then
			picked.rank = rank
			if effect then picked.name = effect.name end
		end
	end
	save(E, plan)
	state.result = check(plan, snapshot(nil, plan), nil, trip)
	if not plan.required then return "using all learned buffs for " .. name end
	local n = #plan.required
	return string.format("%d required buff%s for %s", n, n == 1 and "" or "s", name)
end

function C.due(E, name, soon)
	local request, now = S.get("BuffbotRequest"), os.clock()
	-- A walk checks several times a second. Reuse its last check briefly.
	if not soon and last and now < last.until_at and last.name == name and last.request == request
		and last.minutes == S.get("BuffbotMinutes") and last.minimum == S.get("BuffbotMinimum") then
		return last.why, last.expected
	end
	local plan = C.plan(name, request)
	local result = check(plan, snapshot(nil, plan), soon)
	local why = #plan.buffs == 0 and ("no buffs from " .. name .. " yet") or result.why
	if not soon then
		state.result = result
		last = { name = name, request = request, minutes = S.get("BuffbotMinutes"), minimum = S.get("BuffbotMinimum"),
			until_at = now + 1, why = why, expected = result.expected }
	end
	return why, result.expected
end

-- Coverage needs one effect per family, but every actual cast extends
-- the wait. A long item effect can hide a shorter spell in that family.
local function applications(effects)
	local out = {}
	for _, e in ipairs(effects) do
		local cat, remaining = family(e), e.remaining or math.huge
		if cat and e.beneficial ~= false and remaining > 0 then
			local key = application(e, cat)
			if not out[key] or remaining > out[key].remaining then
				out[key] = { category = cat, spell = e.spell, name = e.name or tostring(e.spell), remaining = remaining, caster = e.caster }
			end
		end
	end
	return out
end

function C.begin(t)
	if t.plan then
		-- The first request can follow a long wait for an absent bot.
		if not t.asked_at then t.before = applications(game.player.enchantments or {}) end
		return
	end
	local kept = C.plan(t.bot.name, t.request)
	t.plan = { source = kept.source, request = kept.request, buffs = {}, count = kept.count, required = kept.required }
	t.known, t.landed, t.before = {}, {}, applications(game.player.enchantments or {})
	for i, b in ipairs(kept.buffs) do
		t.plan.buffs[i] = table.clone(b)
		t.known[b.category] = i
	end
end

-- Only an observed application counts as a new cast. A different player
-- can cover a known category but cannot add a new one to the bot's list.
function C.observe(E, t)
	local now, effects = os.clock(), game.player.enchantments or {}
	local current = applications(effects)
	-- One frame after a long pause gives just one observation of silence.
	t.quiet = (t.quiet or 0) + math.min(2, now - (t.last_check or now))
	t.last_check = now
	for key, e in pairs(current) do
		local cat, was = e.category, t.before[key]
		e.source = was and was.source
		local from_bot = not e.caster or t.bot.id == e.caster
		if t.asked_at and (from_bot or t.known[cat]) and (not was or e.remaining > was.remaining + 2) then
			e.source = from_bot and "bot" or "other"
			t.last_buff, t.answered, t.quiet = now, true, 0
			-- A long set can outlast the original wait. Measure inactivity
			-- from the latest observed cast, even on a server without tells.
			t.deadline = now + S.get("BuffbotWaitSeconds")
			local i = t.known[cat] or #t.plan.buffs + 1
			local entry = t.plan.buffs[i]
			if not from_bot then
				-- A server may credit a short buff to the recipient. Keep its
				-- observed renewal time separate from the bot's own casts.
				if e.remaining < math.huge and (not entry.rank or (C.rank(e.spell) or 0) >= entry.rank) then
					entry.other = { spell = e.spell, caster = e.caster, half = e.remaining / 2 }
					t.covered = true
				end
				continue
			end
			if not t.landed[cat] then
				E.logk("SpellCast", "buffbot: %s landed", e.name)
			end
			t.landed[cat] = true
			if not entry or (not entry.rank and not entry.added) then
				t.known[cat], t.plan.buffs[i] = i, learned(cat, e)
			elseif e.remaining < math.huge and (not entry.rank or (C.rank(e.spell) or 0) >= entry.rank) then
				entry.half = e.remaining / 2
			end
		end
	end
	t.before = current
	state.result = check(t.plan, snapshot(effects, t.plan), nil, t)
	return state.result
end

function C.save(E, t)
	if t.plan and (next(t.landed) or t.covered) then
		if not t.plan.required and next(t.landed) then t.plan.count = math.max(t.plan.count or 0, t.announced or 0) end
		save(E, t.plan)
	end
end

-- An explicit replacement for a changed profile, or a known good suit
-- the character was wearing before starting Tank.
function C.learn(E, bot)
	if E.btrip() then return "finish the current buffbot trip first" end
	if not bot or not bot.id then return "select your buffbot and use /tank buffbot set first" end
	local active, buffs = snapshot(nil, nil, bot.id), {}
	for cat, e in pairs(active) do table.insert(buffs, learned(cat, e)) end
	if #buffs == 0 then return "no active buffs from " .. bot.name end
	table.sort(buffs, function(a, b) return a.name < b.name end)
	local old = C.plan(bot.name, S.get("BuffbotRequest"))
	local plan = { source = old.source, request = old.request, buffs = buffs }
	save(E, plan)
	state.result = check(plan, active)
	return string.format("learned %d active buffs from %s", #buffs, bot.name)
end

return C
