-- Looting: the corpses of the macro's kills (and others', where it is told to), what the loot
-- profile takes from them, and the scrolls worth reading.

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local domains = require("domains")
local targets = require("targets")
local walk = require("walk")
local S = require("settings")
local retreat = require("retreat")
local spells = require("spells")
local recharge = require("recharge")
local vendors = require("vendor")
local pack = require("pack")
local lootlib = require("dereth.loot")
local kills = require("kills")

local looting = {}
parts.looting = looting

local state = {
	profile = nil, -- the loot profile
	-- Corpses waiting to be looted: id -> { name, at, opens, next_try, items }, `opens` the tries at
	-- opening it, `items` the tries at taking each of its items, by id.
	corpses = {},
	-- Corpses done with: id -> true (looted, or left), or the clock time until which one that would
	-- not open is left alone.
	looted = {},
	corpse_asked = {}, -- when each corpse was last appraised, by id
}

function looting.profile() return state.profile end
function looting.set_profile(v) state.profile = v end

-- Corpses this near are opened where the character stands, and of those the one it turns least
-- to face is looted first (VTank's corpse choice); further ones are walked to, nearest first.
local NEAR_CORPSE = 3.0

-- A new run leaves the corpses of the last.
function looting.reset()
	state.corpses = {}
	state.looted = {}
	state.corpse_asked = {}
end

-- A corpse has appeared: where it is that of a monster the macro fought, the kill is counted and the
-- corpse kept to be looted.
function looting.corpse_appeared(o)
	local id = o.id
	if state.corpses[id] or state.looted[id] then return end
	local mid, a, identified = kills.match(o, places.global_of)
	if not mid then return end
	if targets.fight_with(mid) and targets.current().taken_at and a.name then
		local d = targets.danger_of(a.name)
		local was = targets.dangerous(a.name)
		d.kills, d.taken = d.kills + 1, d.taken + math.max(0, targets.damage_taken_total() - targets.current().taken_at)
		if not was and targets.dangerous(a.name) then
			run.note("leaving %s alone unless attacked: %d health a kill", a.name, math.floor(d.taken / d.kills))
		end
	end
	if not a.gone then
		targets.fallen(mid, identified)
		if targets.fight_with(mid) then targets.set_current(nil) end
	end
	run.count("kills")
	run.note("killed %s (%d so far)", a.name, run.tally().kills)
	state.corpses[id] = { name = o.name, at = os.clock(), opens = 0, items = {} }
end

-- Whether a corpse is done with, or left alone for now.
local function corpse_done(id)
	local l = state.looted[id]
	return l == true or (type(l) == "number" and os.clock() < l)
end

-- Other corpses (not of the macro's own kills) and what each one's appraisal tells: who killed it
-- ("Killed by …" in its description) and whether it generated a rare. Asked for once a while, by id.
local LONG_DESC = 16

-- A corpse's killer and whether it generated a rare, from its appraisal; nil before one.
local function corpse_facts(o)
	if not o.appraised then
		return nil
	end
	local d = o:str(LONG_DESC) or ""
	return { killer = string.match(d, "Killed by (.-)%."), rare = string.find(d, "generated a rare", 1, true) ~= nil }
end

-- Whether corpse `o` is one to loot (`own`: of one of the macro's kills): with
-- LootOnlyRareCorpses only one that generated a rare; another's by who killed it, the
-- character's own, a fellow's with LootFellowCorpses, anyone else's with LootAllCorpses (VTank's
-- options, as its advanced options describe them).
local function corpse_wanted(o, own)
	local f = corpse_facts(o)
	if S.get("LootOnlyRareCorpses") and not (f ~= nil and f.rare) then
		return false
	end
	if own then
		return true
	end
	if f == nil or f.killer == nil then
		return false
	end
	if people.is_me(f.killer) then
		return true
	elseif people.is_fellow(f.killer) then
		return S.get("LootFellowCorpses") == true
	end
	return S.get("LootAllCorpses") == true
end

-- How often a corpse's appraisal is asked for, seconds.
local ASK_AGAIN = 10

-- The corpses in reach whose appraisals the choice needs (others' with LootAllCorpses or
-- LootFellowCorpses; every one with LootOnlyRareCorpses) asked for, each once in a
-- while. Called from the loop, as it can wait.
function looting.ask()
	local others = S.get("LootAllCorpses") or S.get("LootFellowCorpses")
	if not others and not S.get("LootOnlyRareCorpses") then
		return
	end
	for _, o in ipairs(game.world:find({ class = "Corpse", within = S.metres("CorpseApproachRange-Max") })) do
		local own = state.corpses[o.id] ~= nil
		if not o.appraised and state.looted[o.id] == nil and (own or others)
			and (state.corpse_asked[o.id] == nil or os.clock() - state.corpse_asked[o.id] > ASK_AGAIN) then
			state.corpse_asked[o.id] = os.clock()
			act.appraise(o.id)
		end
	end
end

-- The corpse to loot next, within CorpseApproachRange-Max: of those near enough to open where the
-- character stands, the one it turns least to face; else the nearest (VTank's corpse choice).
-- A kill's corpse is remembered CorpseCacheTimeoutMinutes; another's corpse is taken in as the
-- loot options say.
function looting.next_corpse()
	local keep = S.get("CorpseCacheTimeoutMinutes") * 60
	local reach = S.metres("CorpseApproachRange-Max")
	if S.get("LootAllCorpses") or S.get("LootFellowCorpses") then
		for _, o in ipairs(game.world:find({ class = "Corpse", within = reach })) do
			if state.corpses[o.id] == nil and state.looted[o.id] == nil and corpse_wanted(o, false) then
				state.corpses[o.id] = { name = o.name or "", at = os.clock(), opens = 0, items = {}, other = true }
				run.log_as("Loot", "%s: %s", o.name or "a corpse", "another's kill, to loot")
			end
		end
	end
	local near, near_turn, far, far_d = nil, nil, nil, nil
	for id, c in pairs(state.corpses) do
		local o = game.world:get(id)
		if o == nil or state.looted[id] == true or os.clock() - c.at > keep then
			state.corpses[id] = nil
		elseif not corpse_done(id) and (c.next_try == nil or os.clock() >= c.next_try) and corpse_wanted(o, true) then
			local d = o:distance()
			if d ~= nil and d <= reach then
				if d <= NEAR_CORPSE then
					local t = places.turn_to(o)
					if near == nil or t < near_turn then
						near, near_turn = o, t
					end
				elseif far == nil or d < far_d then
					far, far_d = o, d
				end
			end
		end
	end
	return near or far
end

function looting.pack_full()
	local free = game.inventory.free_slots
	return free ~= nil and free < S.get("MinFreeSlots")
end

-- Whether a rule the profile matched takes the item from the corpse. Every rule's action does, as
-- this plugin reads VTank's loot actions (VTank's own handling of Sell, Read and User rules is not
-- published): Keep and Keep # rules keep it; a Salvage rule takes it to be salvaged; a Sell rule
-- takes it to sell at a vendor; a Read rule takes it to read; a User rule takes it for the player.
local TAKES = { keep = true, keep_up_to = true, salvage = true, sell = true, read = true, user1 = true,
	user2 = true, user3 = true, user4 = true, user5 = true }
function looting.takes(hit)
	return hit ~= nil and TAKES[hit.action] == true
end

-- How many items the pack holds that the profile's rule `rule` matches (stacks counted whole).
local function held_by_rule(rule)
	local n = 0
	for _, it in ipairs(game.inventory.items()) do
		if it.wielder == nil then
			local hit = state.profile:classify(it)
			if hit ~= nil and hit.name == rule then
				n = n + (it.stack or 1)
			end
		end
	end
	return n
end

-- A scroll's spell: the spell its properties name, else the first its appraisal lists.
local SPELL = 28
local function scroll_spell(item)
	local id = item:did(SPELL)
	if id == nil or id == 0 then
		local a = item:appraisal()
		id = a and a.spells and a.spells[1] or nil
	end
	return id
end

-- How far under a spell's difficulty the skill may be to learn it from a scroll (VTank's rule).
local LEARN_UNDER = 15

-- Whether the character can learn a scroll: it does not know the spell, and its buffed skill in
-- the spell's school is near enough to the spell's difficulty.
local function learnable(item)
	if item.class ~= "Scroll" then
		return false
	end
	local id = scroll_spell(item)
	local sp = id and magic.spell(id)
	if sp == nil or sp.known or sp.difficulty == nil then
		return false
	end
	local skill = spells.skill(sp.school)
	return skill ~= nil and skill >= sp.difficulty - LEARN_UNDER, sp
end

-- Take a scroll the character can learn and read it.
local function read_scroll(item)
	local _, sp = learnable(item)
	local took, why = pawait(items.move(item.id))
	if not took then
		run.log_as("Loot", "could not take %s to read it: %s", item.name, tostring(why))
		return
	end
	local ok, why2 = pawait(act.use(item.id))
	run.count("scrolls")
	run.log_as("Loot", ok and "read %s (%s)" or "could not read %s (%s): %s", item.name, sp and sp.name or "?", tostring(why2))
end

-- A corpse's contents have all come once no more have for this long, seconds.
local CONTENTS_STEADY = 0.6
-- What is taken first from the character's own corpse; anything else comes after.
local OWN_FIRST, OWN_LAST = { MeleeWeapon = 0, MissileWeapon = 0, WandStaffOrb = 0, Armor = 1, Clothing = 1 }, 2

-- Take from open container `corpse` what the profile's rules take (`c` its record: the tries at
-- each item), then read the unknown scrolls the character can learn and what Read rules took.
-- Answers whether an item would not come and is to be tried again.
function looting.take_from(corpse, c)
	-- The contents arrive with the opening: waited for until they stop coming (a moment with no
	-- more), CorpseItemAppearanceTimeoutSeconds at most.
	local count, steady = -1, os.clock()
	walk.wait_for(function()
		local n = #game.world:find({ container = corpse.id })
		if n ~= count then
			count, steady = n, os.clock()
		end
		return os.clock() - steady >= CONTENTS_STEADY
	end, S.get("CorpseItemAppearanceTimeoutSeconds"))
	local contents = game.world:find({ container = corpse.id })
	-- The character's own corpse: its weapons and casters first, then what it wore, so a fight
	-- that finds it there is fought armed.
	if c.everything then
		local order = {}
		for i, item in ipairs(contents) do order[item] = i end
		table.sort(contents, function(a, b)
			local ra, rb = OWN_FIRST[a.class] or OWN_LAST, OWN_FIRST[b.class] or OWN_LAST
			if ra ~= rb then return ra < rb end
			return order[a] < order[b]
		end)
	end
	-- Their appraisals, all asked for at once and waited for together, CorpseItemIDTimeoutSeconds
	-- at most.
	local asked = {}
	for _, item in ipairs(contents) do
		if not item.appraised and not c.everything and state.profile ~= nil
			and (state.profile:needs_appraisal(item) or (item.class == "Scroll" and S.get("ReadUnknownScrolls"))) then
			act.appraise(item.id)
			table.insert(asked, item)
		end
	end
	if #asked > 0 then
		walk.wait_for(function()
			for _, item in ipairs(asked) do
				if not item.appraised then
					return false
				end
			end
			return true
		end, S.get("CorpseItemIDTimeoutSeconds"))
	end
	local kept, again, to_read, to_use = 0, false, {}, {}
	-- The corpse of a character of the player's own name is never salvaged from (VTank's guard
	-- [log 0.3.1.37]).
	local own_body = corpse.name == "Corpse of " .. tostring(game.player.name)
	for _, item in ipairs(contents) do
		-- Hit while taking things back: the rest waits for the fight (`c.stop`).
		if c.stop and c.stop() then
			again = true
			break
		end
		-- The character's own corpse gives back everything.
		local hit = c.everything and { keep = true, action = "keep", name = "the character's own" }
			or (state.profile ~= nil and state.profile:classify(item) or nil)
		if not looting.takes(hit) and recharge.wants_stone(item) then
			hit = { keep = true, action = "keep", name = "mana stone" }
		end
		-- A keep-up-to rule keeps its items until the pack holds its count.
		if hit ~= nil and hit.action == "keep_up_to" and hit.count ~= nil then
			local held = held_by_rule(hit.name)
			if held >= hit.count then
				run.log_as("RuleInfo", "left %s: %d held of %s's %d", item.name, held, hit.name, hit.count)
				hit = nil
			end
		end
		local take = looting.takes(hit)
		if not take and S.get("ReadUnknownScrolls") and learnable(item) then
			table.insert(to_read, item)
		elseif not take then
			local line = recharge.drain_into_stone(item)
			if line ~= nil then
				run.note("%s", line)
			end
		end
		if take then
			if not c.everything and looting.pack_full() then
				run.log_as("Loot", "no room for %s", item.name)
			else
				local id, name, stack = item.id, item.name, item.stack
				local from_corpse = not c.everything and not own_body and corpse.class == "Corpse"
				local took, why2 = pawait(items.move(id))
				if took then
					if from_corpse then vendors.picked_up(id, name, stack) end
					kept = kept + 1
					run.count("kept")
					run.log_as("Loot", "%s %s (%s)", hit.action == "salvage" and "took to salvage" or hit.action == "sell"
						and "took to sell" or hit.action == "read" and "took to read" or "kept", item.name, hit.name)
					if hit.action == "salvage" and not own_body then
						-- Its appraisal says whether it was tinkered or inscribed, which are kept.
						if not item.appraised then
							pawait(act.appraise(item.id))
						end
						if pack.salvageable(item) then
							pack.take(item)
						else
							run.log_as("SalvageList", "%s is tinkered or inscribed: kept, not salvaged", item.name)
						end
					elseif hit.action == "read" then
						table.insert(to_use, item)
					end
					if parts.engine.on_loot then
						parts.engine.on_loot(item.name, hit.name)
					end
				else
					local tries = (c.items[item.id] or 0) + 1
					c.items[item.id] = tries
					if tries < S.get("CorpseLootItemMaxAttempts") then
						again = true
						run.log_as("Loot", "could not take %s (try %d): %s", item.name, tries, tostring(why2))
					else
						run.log_as("Loot", "left %s after %d tries: %s", item.name, tries, tostring(why2))
					end
				end
			end
		end
	end
	run.log_as("Loot", "looted %s: kept %d of %d", corpse.name or "corpse", kept, #contents)
	-- The scrolls once the corpse is done, as VTank reads them; and what Read rules took, read.
	for _, item in ipairs(to_read) do
		read_scroll(item)
	end
	for _, item in ipairs(to_use) do
		local ok, why3 = pawait(act.use(item.id))
		run.log_as("Loot", ok and "read %s" or "could not read %s: %s", item.name, tostring(why3))
	end
	return again
end

-- How long a corpse is given to open, and until what would not come from it is tried again, seconds.
local CORPSE_OPENS, TAKE_AGAIN = 2, 1

-- Loot one corpse by the profile: walk to it, open it, take what the profile keeps (a keep-up-to
-- rule's items until the pack holds its count), then read the unknown scrolls the character can
-- learn (ReadUnknownScrolls) that the profile does not keep. A corpse that does not open is tried
-- again after CorpseOpenTimeoutSeconds, BlacklistCorpseOpenAttemptCount times; an item that will
-- not come is tried again, CorpseLootItemMaxAttempts times.
function looting.step(corpse)
	run.set_state("Looting")
	local c = state.corpses[corpse.id]
	local ok, why = walk.approach(corpse, math.max(S.metres("CorpseApproachRange-Min"), 1), targets.close)
	if not ok then
		if why ~= "stopped" and why ~= "walking" then
			run.log_as("Loot", "cannot reach %s: %s", corpse.name or "the corpse", tostring(why))
			if why == "stuck" then
				retreat.unstick(parts.engine)
			end
			state.looted[corpse.id] = true
		end
		return
	end
	if game.inventory.open_container ~= corpse.id then
		ok, why = pawait(act.use(corpse.id))
		local opened = ok and walk.wait_for(function()
			return game.inventory.open_container == corpse.id
		end, CORPSE_OPENS)
		if not opened then
			c.opens = c.opens + 1
			if c.opens >= S.get("BlacklistCorpseOpenAttemptCount") then
				state.looted[corpse.id] = os.clock() + S.get("BlacklistCorpseOpenTimeoutSeconds")
				run.log_as("Loot", "%s would not open (%d tries): left for %d s", corpse.name or "the corpse", c.opens,
					S.get("BlacklistCorpseOpenTimeoutSeconds"))
			else
				c.next_try = os.clock() + S.get("CorpseOpenTimeoutSeconds")
				run.log_as("Loot", "%s did not open (%s): tried again in %d s", corpse.name or "the corpse",
					ok and "no contents" or tostring(why), S.get("CorpseOpenTimeoutSeconds"))
			end
			return
		end
	end
	if not c.counted then
		c.counted = true
		run.count("looted")
	end
	if looting.take_from(corpse, c) then
		c.next_try = os.clock() + TAKE_AGAIN
	else
		state.looted[corpse.id] = true
	end
end

-- VTank's "Loot this Container": the container open now (a chest, a corpse the player opened)
-- taken from by the loot profile, as a corpse the macro loots is. Answers whether it was looted, and
-- why not.
function looting.loot_container()
	local id = game.inventory.open_container
	local o = id and game.world:get(id)
	if o == nil then
		return false, "no container is open"
	end
	if state.profile == nil then
		return false, "no loot profile is loaded"
	end
	looting.take_from(o, { items = {} })
	return true
end

-- The loot profile the settings name, read from the plugin's folders.
function looting.load_profile()
	local l = S.get("LootProfile")
	if l ~= "" then
		local text = parts.engine.read_file("profiles", l)
		if text == nil then
			run.note("no loot profile profiles/%s", l)
		else
			local ok, profile = pcall(lootlib.load, text)
			if ok then
				state.profile = profile
				run.note("loot profile %s: %d rules", l, #profile:rules())
			else
				run.note("loot profile %s does not read: %s", l, tostring(profile))
			end
		end
	end
end

-- Step: what there is to salvage and to loot; with LootPriorityBoost, done before any fight.
function looting.look(now)
	looting.ask()
	-- What the loot profile's Salvage rules took is salvaged before the next corpse is looted, as
	-- VTank does.
	now.salvage_due = S.get("EnableLooting") and #pack.waiting() > 0 and domains.can("craft")
	if now.salvage_due and S.get("LootPriorityBoost") and parts.upkeep.salvage() then return true end
	now.corpse = S.get("EnableLooting") and state.profile ~= nil and not looting.pack_full() and looting.next_corpse() or nil
	if now.corpse ~= nil and not domains.can("loot") then
		now.corpse = nil
	end
	return S.get("LootPriorityBoost") and looting.loot(now)
end

-- Step: the next corpse looted.
function looting.loot(now)
	if now.corpse == nil then return false end
	looting.step(now.corpse)
	return true
end

return looting
