-- Buffs: the character's own, from its spells and what the pack holds; harmful ones dispelled; and
-- a protection now and then for a player nearby. Which buffs are due is in buffs.lua.

local parts = require("parts")
local run = require("run")
local people = require("people")
local domains = require("domains")
local vitals = require("vitals")
local arms = require("arms")
local rest = require("rest")
local S = require("settings")
local spells = require("spells")
local buffs = require("buffs")
local recharge = require("recharge")

local buffing = {}
parts.buffing = buffing

local state = {
	dispel_at = nil, -- when a dispel was last tried, so one that does not take is not tried again at once
	helped_at = nil, -- when a player nearby was last given a protection
}

-- The longest the character moves backward for one fast-cast buff, milliseconds: let go when the
-- cast ends.
local FAST_CAST_MS = 5000

-- The mana wanted over what the spell costs; and the share of stamina under which mana is not made of it.
local MANA_OVER, STAMINA_LOW = 5, 0.4

-- Mana Conversion takes less than a spell's mana: the share of it each of the last buffs took.
local paid = {}

local function converts_mana()
	for _, sk in ipairs(game.player.skills or {}) do
		if sk.name == "Mana Conversion" then
			return sk.training ~= "untrained"
		end
	end
	return false
end

-- The share of a spell's mana to allow for: the largest the last buffs took, or all of it until
-- a few have been seen.
local function mana_share()
	if #paid < 3 then return 1 end
	local most = 0.25
	for _, s in ipairs(paid) do
		most = math.max(most, s)
	end
	return math.min(most, 1)
end

-- One buff step for `wanted` (a buff `buffs.needed` answered): into magic stance, the mana cycle
-- when there is too little for it, then the cast. Answers true when it did something.
function buffing.step(wanted, on_route)
	if wanted == nil or not domains.can("buff") or not (vitals.stance() == "magic" or domains.can("combat")) then
		return false
	end
	-- Too little mana for the buff: the mana cycle first. Stamina to Mana while there is the
	-- stamina for it, else Revitalize (stamina back for mana) while there is the mana for that.
	local mana = game.player.mana
	local share_paid = mana_share()
	local need = math.ceil((wanted.spell.mana or 0) * share_paid) + MANA_OVER
	-- A new character may only have the spell's base cost. At full mana let
	-- the server decide what the spell costs after mana conversion.
	if mana and mana.max then need = math.min(need, mana.max) end
	if on_route and mana and mana.current < need then return false end
	if not arms.ready_magic() or not run.active() then return false end
	run.set_state("Buffing")
	-- Refill while there is still the mana to do it: a Revitalize and a Stamina to Mana are
	-- held back from the buffs.
	local keep = need
	if not on_route and mana and mana.max then
		local restam = recharge.cost("stamina") * share_paid
		local refill = math.ceil(restam + recharge.cost("mana") * share_paid)
		-- Between fights a Revitalize takes the stamina back too. Where the character's mana does
		-- not hold that as well, it would fall under this again each time, and no buff be cast.
		if buffs.forcing() or need + refill + restam <= mana.max then
			keep = math.min(need + refill, mana.max)
		end
	end
	if mana ~= nil and mana.current ~= nil and mana.current < keep then
		local tried = false
		local stam = vitals.share("stamina") or 0
		local order = stam < STAMINA_LOW and { "stamina", "mana" } or { "mana" }
		for _, vital in ipairs(order) do
			local ok, line = recharge.step(vital, "magic", false)
			if line ~= nil then
				tried = true
				run.note("%s (for %s, %d mana wanted)", line, wanted.spell.name, need)
				if ok then
					run.count("recharges")
					return true
				end
			end
		end
		-- Neither: a rest gets it back.
		if mana.current < need then
			rest.step(need)
			return true
		end
		-- A fizzle is tried again before the buff spends what is left.
		if tried then return true end
	end
	-- Fast-cast buffs (VTank's): the character moves backward while it casts, which casts sooner.
	local backing = S.get("FastCastBuffs") and domains.can("nav") and nav.motion("backward", FAST_CAST_MS) or nil
	local before = game.player.mana and game.player.mana.current
	local ok, line = buffs.cast(wanted)
	local after = game.player.mana and game.player.mana.current
	local base = wanted.spell.mana or 0
	if ok and base > 0 and before and after and after < before and converts_mana() then
		table.insert(paid, (before - after) / base)
		if #paid > 10 then table.remove(paid, 1) end
	elseif not ok and string.find(line, "too little mana", 1, true) then
		paid = {}
	end
	recharge.other_cast()
	if backing ~= nil then
		nav.stop()
	end
	if ok then
		run.count("buffs")
	end
	run.log_as("SpellCast", "buff: %s", line)
	return true
end

-- The level from which a vulnerability is worth a dispel, as VTank has it.
local HEAVY = 7

-- The harmful vulnerability of level 7 or more on the character (an element's vulnerability or
-- Imperil), or nil: what VTank dispels.
local function heavy_vuln()
	for _, e in ipairs(game.player.enchantments or {}) do
		local name = e.name or ""
		if e.beneficial == false and (string.find(name, "Vulnerability", 1, true) or string.find(name, "Imperil", 1, true)) then
			local _, level = spells.family(name)
			if level == nil then
				local sp = magic.spell(e.spell)
				level = sp and sp.level
			end
			if (level or 0) >= HEAVY then
				return e
			end
		end
	end
	return nil
end

-- The dispel items: Gems of Stillness, the dispel potions and gems, Runes of Dispel, Black Potions,
-- by what their names hold.
local DISPEL_WORDS = { "stillness", "dispel", "black potion" }

-- The dispel item in the pack the Consumables list allows, or nil.
local function dispel_item()
	local allowed = recharge.consumables()
	for _, it in ipairs(game.inventory.items()) do
		local n = string.lower(it.name or "")
		if it.wielder == nil and allowed(it.name) then
			for _, w in ipairs(DISPEL_WORDS) do
				if string.find(n, w, 1, true) then
					return it
				end
			end
		end
	end
	return nil
end

local DISPEL_AGAIN = 3

function buffing.reset()
	state.dispel_at = nil
end

-- VTank's UseDispelItems and CastDispelSelf: with a vulnerability of level 7 or more on the
-- character, a dispel item is used, else Eradicate Life Magic Self cast. Answers true when it
-- tried one.
function buffing.dispel()
	if not S.get("UseDispelItems") and not S.get("CastDispelSelf") then
		return false
	end
	if state.dispel_at ~= nil and os.clock() - state.dispel_at < DISPEL_AGAIN then
		return false
	end
	local v = heavy_vuln()
	if v == nil then
		return false
	end
	if S.get("UseDispelItems") then
		local it = dispel_item()
		if it ~= nil then
			state.dispel_at = os.clock()
			run.set_state("Dispelling")
			local ok, why = pawait(act.use(it.id))
			run.note(ok and "dispelling %s with %s" or "dispelling %s with %s: %s", tostring(v.name), it.name, tostring(why))
			return true
		end
	end
	if S.get("CastDispelSelf") then
		local s = spells.best(spells.DISPEL)
		if s ~= nil and arms.ready_magic() then
			state.dispel_at = os.clock()
			run.set_state("Dispelling")
			local ok, why = pawait(magic.cast(s.id, nil, { purpose = "heal" }))
			run.note(ok and "dispelling %s with %s" or "dispelling %s with %s: %s", tostring(v.name), s.name, tostring(why))
			return true
		end
	end
	return false
end

-- VTank's RandomHelperBuffs: every RandomHelperIntervalSeconds, with nothing to fight, a
-- protection at random on a player at random within reach, remembering nothing of it.
local HELPER_PROTECTIONS = {
	"Blade Protection Other", "Piercing Protection Other", "Bludgeoning Protection Other", "Fire Protection Other",
	"Cold Protection Other", "Acid Protection Other", "Lightning Protection Other",
}
spells.want(HELPER_PROTECTIONS)
-- How near a player is for one, meters.
local HELPER_REACH = 20

function buffing.help_nearby()
	if not S.get("RandomHelperBuffs") or not domains.can("support") then
		return false
	end
	if state.helped_at ~= nil and os.clock() - state.helped_at < S.get("RandomHelperIntervalSeconds") then
		return false
	end
	state.helped_at = os.clock()
	local players = {}
	for _, o in ipairs(game.world:find({ class = "Player", within = HELPER_REACH })) do
		if o.id ~= game.player.id and not people.visiting(o) then
			table.insert(players, o)
		end
	end
	local known = {}
	for _, f in ipairs(HELPER_PROTECTIONS) do
		local s = spells.best(f, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Buff"))
		if s ~= nil then
			table.insert(known, s)
		end
	end
	if #players == 0 or #known == 0 or not arms.ready_magic() then
		return false
	end
	local who, s = players[math.random(#players)], known[math.random(#known)]
	run.set_state("Buffing")
	local ok, why = pawait(magic.cast(s.id, who.id))
	run.log_as("SpellCast", ok and "helper buff: %s on %s" or "helper buff: %s on %s: %s", s.name, who.name, tostring(why))
	return true
end

-- One use of a buff item from the Consumables that a buff wants (`idle`: the idle top-off's
-- margin). Answers true when it used one.
function buffing.use_item(idle)
	if not S.get("EnableBuffing") or not domains.can("buff") or not domains.can("nav") then
		return false
	end
	local margin = idle and S.get("IdleBuffTopoffTimeSeconds") or S.get("RebuffTimeRemainingSeconds")
	local item, spell = buffs.next_consumable(margin)
	if item == nil then
		return false
	end
	run.set_state("Buffing")
	local ok, why = pawait(act.use(item.id))
	buffs.used_consumable(item, ok)
	run.log_as("SpellCast", ok and "buff: used %s (%s)" or "buff: could not use %s (%s): %s", item.name, spell.name, tostring(why))
	if ok then
		run.count("buffs")
	end
	return true
end

-- Step: a heavy vulnerability on the character is dispelled.
function buffing.dispel_step()
	return domains.can("heal") and buffing.dispel()
end

-- Step: a force buff under way: the player asked for the buffs now.
function buffing.forced()
	return buffs.forcing() and buffing.step(buffs.needed(false))
end

-- Step: the buffs running out, and with nothing in range a top-off; then the buffs the Consumables'
-- buff items give (beers, foods, gems); then a protection for a player nearby, now and then
-- (RandomHelperBuffs).
function buffing.keep_up(now)
	return buffing.step(buffs.needed(S.get("IdleBuffTopoff") and not now.nearby), now.weapon_hunt)
		or buffing.use_item(S.get("IdleBuffTopoff") and not now.nearby)
		or not now.nearby and buffing.help_nearby()
end

return buffing
