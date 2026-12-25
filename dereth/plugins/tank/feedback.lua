-- Actual combat notices are distinct from the requests sent by the macro.
-- Some worlds do not report spells, pets, or every type of attack this way.
local S = require("settings")
local F = {}

local attackers = {}
-- Names that landed a blow in the last few seconds: name -> until. Two monsters of one name
-- cannot be told apart by the hit, but the one at hand is a threat either way.
local struck_by = {}
local swing
local blows = {}
local enabled = host.has("messages") and permissions.has("messages")

-- Base the margin on an actual hit. A change to the health bar can
-- combine several blows or include health spent on a transfer spell.
local function hurt(t, amount, kind)
	if not amount or amount <= 0 then return end
	if #blows >= 64 then table.remove(blows, 1) end
	table.insert(blows, { amount = amount, at = os.clock() })
	t.last_hit, t.last_hit_kind, t.last_attacker = amount, kind, nil
end

-- Keep a short history so the next largest hit still counts when a
-- heavier one expires. Bound the work even on a flood of messages.
function F.damage()
	local now = os.clock()
	local sum, largest, burst = 0, 0, 0
	for i = #blows, 1, -1 do
		local b = blows[i]
		if now - b.at >= 6 then break end
		if now - b.at < 2 then burst = burst + b.amount end
		sum, largest = sum + b.amount, math.max(largest, b.amount)
	end
	return sum, math.max(largest, burst)
end

-- Several attackers can land blows in the time one potion takes.
-- Give that burst the same weight as one big hit until it lets up.
function F.pressure()
	if #blows == 0 then return 0 end
	local _, incoming = F.damage()
	return incoming
end

function F.resisting(focus)
	return focus and (focus.resists or 0) >= 2 and os.clock() - focus.last_resist < 6
		and S.get("TargetSelectMethod") == 4
end

function F.reset(tally)
	swing = nil
	attackers = {}
	struck_by = {}
	blows = {}
	tally.last_hit, tally.last_hit_kind, tally.last_attacker = nil, nil, nil
	tally.spell_hits, tally.spell_damage, tally.spell_damage_taken, tally.spells_resisted = 0, 0, 0, 0
	if enabled then
		tally.hits, tally.criticals, tally.damage, tally.misses = 0, 0, 0, 0
		tally.hits_taken, tally.damage_taken, tally.evades = 0, 0, 0
	end
end

function F.removed(id)
	if swing and id == swing.id then swing = nil end
	attackers[id] = nil
end

function F.threat(id)
	return attackers[id] and attackers[id] > os.clock()
end

-- Break an otherwise equal choice only for a clear source of heavy
-- damage. A few points' difference between two foes should not make
-- the character turn back and forth instead of finishing the fight.
function F.heaviest()
	if #blows == 0 then return end
	local h = game.player.health
	if not h or not h.max or h.max <= 0 then return end
	local now, total = os.clock(), {}
	for i = #blows, 1, -1 do
		local b = blows[i]
		if now - b.at >= 6 then break end
		if b.id and F.threat(b.id) then
			total[b.id] = (total[b.id] or 0) + b.amount
		end
	end
	local id, most, second = nil, 0, 0
	for source, amount in pairs(total) do
		if amount > most then
			id, most, second = source, amount, most
		else
			second = math.max(second, amount)
		end
	end
	if most >= 0.2 * h.max and most >= 1.5 * second then return id end
end

-- Whether a monster of this name struck the character in the last few seconds.
function F.struck_by(name)
	local t = name and struck_by[name]
	return t ~= nil and t > os.clock()
end

-- A cast completing does not mean the projectile reached the target.
-- Count only accepted shots at a known health fraction. A hit, a
-- resist or a change in health all break the series.
function F.volley(focus, target)
	if not focus or focus.id ~= target.id or S.get("TargetSelectMethod") ~= 4
		or not S.get("EnableNav") or S.get("TargetLock") then return end
	local hp = target:health()
	local f = hp and hp.fraction
	if not f or f <= 0 then focus.volley = nil return end
	local v = focus.volley
	if not v or v.health ~= f or (v.last and os.clock() - v.last > 6) then
		focus.volley = { health = f, count = 0 }
	end
	return focus.volley
end

-- A recent ordinary hit can justify one more shot against the same
-- wounded creature. Never rely on repeating a critical or a drain.
local function impact(focus, name, damage)
	if focus and focus.ranged and name == focus.name and damage and damage > 0 then
		focus.impact = { damage = damage, at = os.clock() }
	end
end

function F.finish(focus, target, after_heal)
	-- A potion can take most of the interval between two casts. Count
	-- the last ordinary hit for one more decision after a successful heal.
	if not focus or focus.id ~= target.id or not focus.impact
		or os.clock() - focus.impact.at > (after_heal and 6 or 4) then
		return false
	end
	local h = target:health()
	-- A second attacker arriving in melee is less reason to switch if
	-- another ordinary hit would remove the first one beside us.
	return h and h.max and h.max > 0 and h.fraction and h.fraction > 0 and h.fraction <= 0.5
		and h.fraction * h.max <= focus.impact.damage + 0.01
		and (h.fraction <= 0.25 or after_heal or (target:distance() or math.huge) <= 4)
end

-- An attack-done with error zero is a swing in a continuing sequence.
-- Keep that attack until the server ends it or goes silent.
function F.started(id, weapon, power, height, result)
	if enabled and type(result) == "table" and (result.ended == "done" or result.ended == "commenced") then
		swing = { id = id, weapon = weapon, power = power, height = height, last = os.clock() }
	end
end

function F.continuing(id, weapon, power, height)
	if not swing then return false end
	local selected = game.selection()
	return swing.id == id and weapon == swing.weapon and height == swing.height and power == swing.power
		and selected and selected.id == id and os.clock() - swing.last < 4
end

function F.stop()
	swing = nil
	combat.stop()
end

function F.stop_repeat()
	if swing then F.stop() end
end

-- Spell effects come as combat text on many worlds. Only read the
-- relevant system channels. Neither the line nor its names leave here.
local channels = { magic = true, combat = true, combat_self = true, combat_enemy = true }
local prefixes = { ["Critical hit"] = true, Overpower = true, ["Sneak Attack"] = true,
	Recklessness = true, Reckless = true }
local function spell(t, e, focus)
	if not channels[e.kind] or type(e.text) ~= "string" or #e.text > 512 then return end
	local line = e.text
	for _ = 1, 4 do
		local label, rest = line:match("^(%a[%a ]-)!%s+(.+)$")
		if not prefixes[label] then break end
		line = rest
	end
	local victim, dealt = line:match("^You %S+ (.+) for (%d+) points? with ")
	local drained, from = line:match("^With .+ you drain (%d+) points? of [Hh]ealth from (.+)")
	if from then from = from:gsub("%.$", "") end
	local resisted = line:match("^(.+) resists your spell")
	if focus and focus.name and (victim == focus.name or from == focus.name or resisted == focus.name) then
		focus.volley = nil
		-- Count at most one notice for each attack we actually tried.
		-- Successful damage breaks a streak, even on a critical.
		if victim == focus.name or from == focus.name then
			focus.resists = 0
		elseif focus.cast_at and os.clock() - focus.cast_at < 6 then
			local now = os.clock()
			focus.resists = focus.last_resist and now - focus.last_resist < 6 and focus.resists + 1 or 1
			focus.last_resist = now
		end
		focus.cast_at = nil
	end
	if victim and e.text == line then impact(focus, victim, tonumber(dealt)) end
	dealt = dealt or drained
	if dealt then
		t.spell_hits = t.spell_hits + 1
		t.spell_damage = t.spell_damage + tonumber(dealt)
	elseif resisted then
		t.spells_resisted = t.spells_resisted + 1
	else
		local source, taken = line:match("^(.+) %S+ you for (%d+) points? with ")
		if not taken then
			source, taken = line:match("^(.+) casts .+ and drains (%d+) points? of your [Hh]ealth")
		end
		if taken and #taken <= 10 then
			hurt(t, tonumber(taken), "spell")
			t.spell_damage_taken = t.spell_damage_taken + tonumber(taken)
			if tonumber(taken) > 0 then return source end
		end
	end
end

function F.listen(E, range)
	-- The server reports who struck us by name. Only give a hit priority
	-- if we can associate it with one object.
	local function attacker(name, evaded)
		if not name or name == "" then return end
		local nearby = game.world:find({ monster = true, name = name, within = range(), limit = 2 })
		-- Only export the name on a real monster, never a substring
		-- taken from a message or the name of another player.
		if nearby[1] and not evaded then
			E.tally().last_attacker = nearby[1].name
			struck_by[nearby[1].name] = os.clock() + 6
		end
		if #nearby == 1 then
			E.attacker_seen(nearby[1].id)
			attackers[nearby[1].id] = os.clock() + 6
			if not evaded and blows[#blows] then blows[#blows].id = nearby[1].id end
		end
	end
	on("chat.line", function(e)
		if E.running() and not E.paused() then attacker(spell(E.tally(), e, E.target())) end
	end)
	if not enabled then return end
	messages.on("Combat_HandleAttackDoneEvent", function(m)
		if not swing or m.dir ~= "received" or not m.fields then return end
		if m.fields.error == 0 then swing.last = os.clock() else swing = nil end
	end)
	local function listen(event, action)
		messages.on("Combat_Handle" .. event .. "NotificationEvent", function(m)
			if E.running() and not E.paused() and m.dir == "received" and m.fields then
				action(E.tally(), m.fields)
			end
		end)
	end
	listen("Attacker", function(t, f)
		t.hits = t.hits + 1
		t.damage = t.damage + (f.damage or 0)
		if (f.critical or 0) ~= 0 then
			t.criticals = t.criticals + 1
		else
			impact(E.target(), f.defender_name, f.damage)
		end
	end)
	listen("EvasionAttacker", function(t, f)
		t.misses = t.misses + 1
		local focus = E.target()
		if focus and focus.missile and f.defender_name == focus.name then
			focus.evaded = true
		end
	end)
	listen("EvasionDefender", function(t, f)
		t.evades = t.evades + 1
		attacker(f.attacker_name, true)
		t.defended_at = os.clock()
	end)
	listen("Defender", function(t, f)
		hurt(t, f.damage, "weapon")
		t.defended_at = os.clock()
		t.hits_taken = t.hits_taken + 1
		t.damage_taken = t.damage_taken + (f.damage or 0)
		if (f.damage or 0) > 0 then attacker(f.attacker_name) end
	end)
end

function F.clear_threats()
	attackers = {}
	struck_by = {}
	blows = {}
end

return F
