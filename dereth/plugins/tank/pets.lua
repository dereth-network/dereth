-- Summoning, as VTank summons (its SummonPets and pet options, its monster list's PetDmg column):
-- with SummonPets on and no pet of the character's out, once PetMonsterDensity monsters that their
-- rows summon for (PetDmg not none, priority 0 or more) are within the pet range (PetRangeMode 0:
-- AttackDistance; 1: PetCustomRange), a summoning device is used: one the Pets setting names (VTank's
-- Items tab; empty: any in the pack), of the character's summoning mastery, its skill enough for it,
-- with charges left; its element chosen by the row of the highest-priority monster in range:
-- `pauto` (VTank's PAuto, the default) the element the character fights it with, else the first of
-- the auto list it has a device of; `auto` that first; or an element. How VTank refills a device's
-- charges (PetRefillCount-Idle, -Normal) is not published, so it is not carried.

local S = require("settings")
local monsters = require("monsters")
local spells = require("spells")

local P = {}

-- The macro (set by the engine).
P.E = nil

-- The property numbers a device's appraisal tells: the mastery it needs, the skill and level of
-- it, and its icon effects (its element).
local MASTERY, NEEDS_SKILL_LEVEL, EFFECTS = 362, 367, 0x0D000010
-- The character's own mastery.
local PLAYER_MASTERY = 362
-- The elements, by a device's effect bits.
local ELEMENT_BITS = { fire = 0x20, lightning = 0x40, cold = 0x80, acid = 0x100, blunt = 0x200, slash = 0x400,
	pierce = 0x800, nether = 0x1000 }

-- How long after a summon (or a try) before another is tried, seconds.
local AGAIN, AFTER_FAILURE = 10, 30
local tried_at, wait = nil, 0
local pending, failed = nil, {}
local issued, active_until = nil, 0
local last_pet, missing_since
-- The pet out, by name, and how the last summon went, for the window.
local pet_name, pet_status = nil, nil
function P.name() return pet_name end
function P.status() return pet_status end

function P.forget()
	tried_at, wait = nil, 0
	pending, failed = nil, {}
	issued, active_until = nil, 0
	last_pet, missing_since = nil, nil
	pet_name, pet_status = nil, nil
end

-- A pet can still be active out of sight after its essence is ready.
-- Only the server's error during our own use counts. It can arrive on
-- either side of the use result. Do not punish the device or count a spawn.
function P.chat_line(e)
	if not issued or e.type ~= 26 or os.clock() > issued.until_at then return end
	if type(e.text) ~= "string" or not string.match(e.text, "^.+ is already active%.?$") then return end
	failed[issued.id] = nil
	issued, pending, tried_at = nil, nil, nil
	active_until, wait = os.clock() + 5, os.clock() + 0.5
	pet_status = "Pet already active"
end

-- The pet range, metres.
function P.range()
	if S.get("PetRangeMode") == 1 then
		return S.metres("PetCustomRange")
	end
	return S.metres("AttackDistance")
end

-- A device's element, from its effects, or nil.
function P.element(it)
	local fx = it:int(EFFECTS) or 0
	for name, bit in pairs(ELEMENT_BITS) do
		if bit32.band(fx, bit) ~= 0 then
			return name
		end
	end
	return nil
end

-- Whether an item is a summoning device (an essence).
local function is_device(it)
	return it.wielder == nil and string.find(string.lower(it.name or ""), "essence", 1, true) ~= nil
		and (#S.list("Pets") == 0 or S.listed("Pets", it.name))
end

-- The character's summoning skill, or nil.
local function summoning()
	for _, sk in ipairs(game.player.skills or {}) do
		if sk.name == "Summoning" then
			return sk.current, sk.training
		end
	end
	return nil
end

-- The devices the character may summon from now: of its mastery, its skill enough, with charges
-- left. Each is appraised once for what it needs.
function P.devices()
	local out = {}
	local cooldown, retry
	local mine = game.player_int(PLAYER_MASTERY)
	local skill = summoning()
	for i, it in ipairs(game.world:find({ inventory = true, name_contains = "essence" })) do
		if i % 32 == 0 then task.checkpoint() end
		if is_device(it) then
			if not it.appraised then
				pawait(act.appraise(it.id))
			end
			local needs = it:int(MASTERY)
			local level = it:int(NEEDS_SKILL_LEVEL)
			local charged = it.uses == nil or it.uses > 0
			if charged and (needs == nil or needs == 0 or mine == nil or needs == mine)
				and (level == nil or skill == nil or skill >= level) then
				local left = it.cooldown
				local delay = (failed[it.id] or 0) - os.clock()
				if left then
					cooldown = math.min(cooldown or left, left)
				elseif delay > 0 then
					retry = math.min(retry or delay, delay)
				else
					table.insert(out, it)
				end
			end
		end
	end
	return out, cooldown, retry
end

-- The server's owner id takes precedence. Older worlds may only include the
-- owner's name. The displayed staff prefix is not part of the pet's name.
function P.pet_out()
	local me = game.player.name
	if not me or not game.player.id then return nil end
	local owned = game.world:first({ where = { { type = "iid", key = 44, op = "==", value = game.player.id } } })
	if owned and (owned.class == "Npc" or owned.class == "Monster") then return owned end
	local prefix = string.lower((string.gsub(me, "^%+", "")) .. "'s ")
	for _, o in ipairs(game.world:find({ name_contains = prefix, within = 60 })) do
		local name = string.lower((string.gsub(o.name or "", "^%+", "")))
		if (o.class == "Npc" or o.class == "Monster") and string.sub(name, 1, #prefix) == prefix and not o:iid(44) then
			return o
		end
	end
	return nil
end

-- The monsters in pet range that their rows summon for, the highest priority first: each { o, row }.
function P.targets(meta_state)
	local out = {}
	for i, o in ipairs(game.world:find({ monster = true, within = P.range(), sort = "distance" })) do
		if i % 16 == 0 then task.checkpoint() end
		local row = monsters.match(o, meta_state)
		if (row.priority or 1) >= 0 and (row.petdmg or "pauto") ~= "none" and not o:iid(44) then
			table.insert(out, { o = o, row = row })
		end
	end
	table.sort(out, function(a, b)
		return (a.row.priority or 1) > (b.row.priority or 1)
	end)
	return out
end

-- The device to summon for a monster's row: its PetDmg's element (pauto: the element the
-- character fights it with), else the first of the auto list a device has.
function P.choose(devices, row, damage)
	local by = {}
	for _, it in ipairs(devices) do
		local e = P.element(it) or "none"
		by[e] = by[e] or it
	end
	local want = row.petdmg or "pauto"
	if want == "pauto" then
		if damage ~= nil and by[damage] ~= nil then
			return by[damage], damage
		end
		want = "auto"
	end
	if want == "auto" then
		for _, t in ipairs(spells.auto_order()) do
			if by[t] ~= nil then
				return by[t], t
			end
		end
		local any = devices[1]
		return any, any and P.element(any)
	end
	return by[want], want
end

-- Why no pet would be summoned now, or nil and the device and element that would be (`damage`, the
-- element the macro fights the first monster with). VTank's /vt testpet.
function P.test(meta_state, damage_of)
	if not S.get("SummonPets") then
		return "SummonPets is off"
	end
	local pet = P.pet_out()
	pet_name = pet and pet.name
	if pet then
		last_pet, missing_since = pet.id, nil
		return "a pet of yours is out"
	end
	if os.clock() < active_until then return "Pet already active" end
	-- A turn in a corridor can hide a pet until it catches up.
	if last_pet then
		missing_since = missing_since or os.clock()
		if os.clock() - missing_since < 4 then return "Waiting for pet to catch up" end
	end
	local targets = P.targets(meta_state)
	if #targets < math.max(1, S.get("PetMonsterDensity")) then
		return string.format("%d monsters to summon for within %d m, %d wanted", #targets, math.floor(P.range()),
			S.get("PetMonsterDensity"))
	end
	local devices, cooldown, retry = P.devices()
	if #devices == 0 then
		if cooldown == 0 then return "Waiting for the server to clear the cooldown" end
		if cooldown then return string.format("Essence ready in %d s", math.ceil(cooldown)) end
		if retry then return string.format("Retrying essence in %d s", math.ceil(retry)) end
		return "no summoning device of your mastery, with charges, that your skill uses"
	end
	local first = targets[1]
	local it, element = P.choose(devices, first.row, damage_of and damage_of(first.o, first.row) or nil)
	if it == nil then
		return "no device of the element " .. tostring(first.row.petdmg) .. " for " .. tostring(first.o.name)
	end
	return nil, it, element, first.o
end

-- One summon, when one is wanted. Answers true when it used a device.
function P.step(meta_state, damage_of)
	if not S.get("SummonPets") or os.clock() < wait then
		return false
	end
	local E = P.E
	if pending then
		-- Using an essence can succeed without creating a pet. Continue fighting
		-- while waiting for its spawn, then try a different device if necessary.
		local pet = P.pet_out()
		if pet then
			pet_name, pet_status = pet.name, nil
			if pending.before ~= pet.id then
				E.count("summons")
				E.note("summoned %s", pet.name)
			end
			last_pet, missing_since = pet.id, nil
			pending, issued = nil, nil
		elseif os.clock() >= pending.until_at then
			failed[pending.id] = os.clock() + AFTER_FAILURE
			pet_status = "No pet appeared from " .. pending.name
			E.note("%s", pet_status)
			pending, issued, tried_at = nil, nil, nil
		else
			wait = os.clock() + 0.5
			return false
		end
	end
	if tried_at ~= nil and os.clock() - tried_at < AGAIN then
		return false
	end
	local why, it, element, monster = P.test(meta_state, damage_of)
	if why ~= nil then
		pet_status = why
		wait = os.clock() + 1
		return false
	end
	if not E.active_run() or not S.get("SummonPets") or P.pet_out() or it.cooldown then return false end
	tried_at = os.clock()
	E.set_state("Summoning")
	E.count("summon_attempts")
	local attempt = { id = it.id, name = it.name, until_at = tried_at + 5, before = last_pet }
	issued = attempt
	local ok, err = pawait(act.use(it.id))
	if not E.active_run() then return false end
	if issued ~= attempt then return true end
	E.note(ok and "summoning from %s (%s) for %s" or "summoning from %s (%s) for %s: %s", it.name, element or "auto",
		monster.name, tostring(err))
	if ok then
		attempt.until_at = os.clock() + 5
		pending = attempt
		pet_status = "Waiting for " .. it.name
	else
		attempt.until_at = os.clock() + 1
		pet_status = "Could not use " .. it.name
		failed[it.id] = os.clock() + AFTER_FAILURE
		tried_at, wait = nil, os.clock() + 1
	end
	return true
end

return P
