-- What the character fights with: the weapon, caster, ammunition or grenade for a monster, taken up
-- when it is needed, and how hard to swing it.

local parts = require("parts")
local run = require("run")
local domains = require("domains")
local vitals = require("vitals")
local targets = require("targets")
local S = require("settings")
local monsters = require("monsters")
local craft = require("craft")
local gear = require("gear")
local feedback = require("feedback")
local buffs = require("buffs")
local fight = require("dereth.combat")

local arms = {}
parts.arms = arms

local state = {
	missile = false, -- whether a missile weapon is in hand
	put_away = nil, -- the weapon put away for a spell or a grenade, to be taken up again
	backup = nil, -- the weapon fought with while the style's own is out of supplies (see gear.lua)
	disarmed = nil, -- a death left the character nothing to fight with, until the corpse gives it back
	rearm_at = nil, -- when the pack is compared again for a better weapon, between fights
	rearm_check = nil, -- when the hand is next checked for the style's own weapon
	magic_blocked_until = 0, -- with no caster to take up, when it is next tried
	offhand_missing = {}, -- the shields and offhand weapons found missing, so each is said once
	attack_types = {}, -- each weapon's attack type, by id
}

function arms.magic_blocked_until() return state.magic_blocked_until end
function arms.missile() return state.missile end
function arms.put_away() return state.put_away end
function arms.rearm_at() return state.rearm_at end
function arms.rearm_check() return state.rearm_check end
function arms.backup() return state.backup end
function arms.disarmed() return state.disarmed end
function arms.offhand_missing() return state.offhand_missing end
function arms.set_rearm_check(v) state.rearm_check = v end
function arms.set_put_away(v) state.put_away = v end
function arms.set_disarmed(v) state.disarmed = v end
function arms.set_backup(v) state.backup = v end
function arms.set_rearm_at(v) state.rearm_at = v end
function arms.set_magic_blocked_until(v) state.magic_blocked_until = v end
function arms.set_missile(v) state.missile = v end

arms.is_ammo = craft.is_ammo

-- A grenade: a thrown weapon the Consumables list names (VTank's alchemical grenades, which it
-- uses from its Consumables). A look through the pack reads the list once and gives it to each
-- item as `listed` (from `S.lookup`).
function arms.is_grenade(it, listed)
	if it.class ~= "MissileWeapon" or arms.is_ammo(it) then
		return false
	end
	return (listed or S.lookup("Consumables"))[string.lower(it.name or "")] == true
end

-- How many items of a pack are looked at between looks at the time.
local A_LOOK = 16

function arms.reset()
	state.rearm_at = nil
	state.backup = nil
	state.magic_blocked_until = 0
	state.offhand_missing = {}
end

-- Keep a named or held weapon. Otherwise compare the melee weapons,
-- then the launchers if none of the melee weapons can be wielded.
function arms.arm()
	if not S.get("EnableCombat") or not domains.can("combat") then return end
	local style = gear.style()
	if style ~= "auto" then
		local weapon = gear.equip(parts.engine, style)
		if weapon and state.missile then arms.ready_ammo() end
		return weapon
	end
	local me = game.player.id
	local weapon = nil
	-- The weapon named in the settings, taken up in place of any other.
	local want = S.get("Weapon")
	if want ~= "" then
		local choices, held = {}, {}
		for _, it in ipairs(game.world:find({ inventory = true, name_contains = want })) do
			if string.lower(it.name or "") == string.lower(want) and gear.primary(it) then
				table.insert(choices, it)
				if it.wielder == me then held[it.id] = 1 end
			end
		end
		local named = gear.rank(choices, function(it) return held[it.id] end)[1]
		if not run.active() then return end
		if named == nil then
			run.note("no %s in the pack", want)
		elseif named.wielder ~= me then
			local ok, why = gear.take_up(named, parts.engine)
			run.note(ok and "wielding %s" or "could not wield %s: %s", named.name, tostring(why))
		end
	end
	for _, it in ipairs(game.world:find({ wielder = me })) do
		if gear.primary(it) then
			weapon = it
		end
	end
	if weapon == nil then
		local listed = S.lookup("Consumables")
		for _, class in ipairs({ "MeleeWeapon", "MissileWeapon" }) do
			if weapon then break end
			local choices = {}
			for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
				if i % A_LOOK == 0 then task.checkpoint() end
				if not run.active() then return end
				if gear.primary(it) and not arms.is_grenade(it, listed) then
					table.insert(choices, it)
				end
			end
			for _, it in ipairs(gear.rank(choices)) do
				if not run.active() or gear.style() ~= style then return end
				local ok, why = pawait(items.wield(it.id))
				if ok then
					weapon = it
					run.note("wielding %s", it.name)
					break
				else
					run.note("could not wield %s: %s", it.name, tostring(why))
				end
			end
		end
	end
	if weapon ~= nil and weapon.class == "MissileWeapon" then
		arms.ready_ammo()
	end
	state.missile = weapon ~= nil and weapon.class == "MissileWeapon"
	return weapon
end

-- Ammunition readied for a missile weapon, when none is: taking up a caster puts it away. With
-- CraftAmmo, ammunition is made first when the pack holds none for the launcher, or holds the heads
-- and shafts for better and no monster is near; then the best of the launcher's kind is readied.
function arms.ready_ammo()
	local me = game.player.id
	local named = S.get("Ammo") or ""
	local launcher, equipped = nil, nil
	local listed = S.lookup("Consumables")
	for _, it in ipairs(game.world:find({ wielder = me, class = "MissileWeapon" })) do
		if arms.is_ammo(it) and craft.allowed_ammo(it, named) then
			equipped = it
		end
		if not arms.is_ammo(it) and not arms.is_grenade(it, listed) then
			launcher = it
		end
	end
	if launcher ~= nil then
		local kind = craft.launcher_kind(launcher)
		if equipped and craft.ammo_kind(equipped) == kind then return true end
		if domains.can("craft") then
			local _, line = craft.make_ammo(kind, named, craft.loose(kind, named)[1], targets.near())
			if line ~= nil then
				run.note("%s", line)
			end
		end
		for _, it in ipairs(craft.loose(kind, named)) do
			local ok = pawait(items.wield(it.id))
			if ok then
				run.note("readying %s", it.name)
				return true
			end
		end
		return false
	end
	if equipped then return true end
	for _, it in ipairs(game.world:find({ inventory = true, class = "MissileWeapon" })) do
		if arms.is_ammo(it) and it.wielder ~= me and craft.allowed_ammo(it, named) then
			local ok = pawait(items.wield(it.id))
			if ok then
				run.note("readying %s", it.name)
				return true
			end
		end
	end
	return false
end

-- The weapon wielded now (a melee or missile weapon, or a caster), or nil.
function arms.wielded()
	local me = game.player.id
	for _, it in ipairs(game.world:find({ wielder = me })) do
		if gear.primary(it) then
			return it
		end
	end
	return nil
end

-- Take up the weapon named for a monster, if it is not already held. Answers false when it could
-- not be taken up.
function arms.take_up(name, id)
	if name == nil or name == "" then
		return true
	end
	local now = arms.wielded()
	if now ~= nil and (not id or now.id == id) and string.lower(now.name or "") == string.lower(name) then
		return true
	end
	local want = nil
	for _, it in ipairs(game.world:find({ inventory = true, name_contains = name })) do
		if (not id or it.id == id) and string.lower(it.name or "") == string.lower(name) and it.wielder ~= game.player.id then
			want = it
		end
	end
	if want == nil then
		return false
	end
	local ok, why = gear.take_up(want, parts.engine)
	if not run.active() then return false end
	if ok then
		run.note("taking up %s", want.name)
	else
		run.note_once(S.gear_revision, string.format("could not take up %s: %s", want.name, tostring(why)))
	end
	state.missile = ok and want.class == "MissileWeapon" or false
	-- A thrown weapon is its own ammunition.
	if state.missile and not arms.is_grenade(want) then
		arms.ready_ammo()
	end
	return ok
end

-- With no caster to take up, how long before it is tried again, seconds.
local CASTER_AGAIN = 60

-- Spells are cast in magic stance. Into it for a spell: the caster (CasterWeapon, else the first
-- in the pack) taken up, and the weapon put away remembered so the next fight takes it up again.
-- With no caster to take up, spells wait before it is tried again.
function arms.ready_magic()
	if os.clock() < state.magic_blocked_until then
		return false
	end
	local name = S.get("CasterWeapon")
	if vitals.stance() ~= "magic" then gear.remember_worn() end
	local ok, put = fight.ready_magic({ caster = name ~= "" and name or nil })
	if ok then
		if put ~= nil then
			state.put_away = put
		end
		return true
	end
	run.note("not in magic stance: %s", tostring(put))
	state.magic_blocked_until = os.clock() + CASTER_AGAIN
	return false
end

-- The game's properties a weapon's appraisal tells: its damage type and its imbued effects; and
-- the figure its damage type is known by where it has not been appraised.
local DAMAGE_TYPE, IMBUED, DAMAGE_TYPE_SEEN = 45, 179, 0x0D000021
-- The damage type bits, and the rending imbue of each type.
local DAMAGE_BITS = { slash = 0x1, pierce = 0x2, blunt = 0x4, cold = 0x8, fire = 0x10, acid = 0x20, lightning = 0x40, nether = 0x400 }
local REND_BITS = { slash = 0x8, pierce = 0x10, blunt = 0x20, acid = 0x40, cold = 0x80, lightning = 0x100, fire = 0x200, nether = 0x4000 }
-- The imbues that pay on a monster already made vulnerable: critical strike, crippling blow and
-- armor rending.
local STRIKES = 0x1 + 0x2 + 0x4

-- What each is worth in the choice: the row's damage type, a rending imbue of it and a strike, on a
-- monster made vulnerable already and on one that is not.
local OF_TYPE = 2
local REND_VULNERABLE, REND, STRIKE_VULNERABLE, STRIKE = 1, 3, 4, 1

-- VTank's automatic weapon choice, for a row whose weapon is `auto`: of the weapons the Weapons
-- setting names (else every melee and missile weapon in the pack), the one that strikes with the
-- row's damage type; of those, a rending weapon of that type first, but on a monster made
-- vulnerable already, a critical-strike, crippling-blow or armor-rending one first.
function arms.choose(o, row)
	local named = S.lookup("Weapons")
	local listed = S.lookup("Consumables")
	local style = gear.style()
	local choices = {}
	for _, class in ipairs({ "MeleeWeapon", "MissileWeapon" }) do
		for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
			if i % A_LOOK == 0 then task.checkpoint() end
			if (next(named) == nil or named[string.lower(it.name or "")])
				and gear.primary(it) and not arms.is_grenade(it, listed)
				and (gear.magic[style] or gear.matches(it, style)) then
				table.insert(choices, it)
			end
		end
	end
	local vul = parts.casting.vulned(o)
	local damage, rend = DAMAGE_BITS[row.damage], REND_BITS[row.damage]
	return gear.rank(choices, function(it)
		local kind, imbued = it:int(DAMAGE_TYPE) or it:int(DAMAGE_TYPE_SEEN) or 0, it:int(IMBUED) or 0
		local score = 0
		if damage and bit32.band(kind, damage) ~= 0 then score = score + OF_TYPE end
		if rend and bit32.band(imbued, rend) ~= 0 then score = score + (vul and REND_VULNERABLE or REND) end
		if bit32.band(imbued, STRIKES) ~= 0 then score = score + (vul and STRIKE_VULNERABLE or STRIKE) end
		return score
	end)[1]
end

-- How long an automatic choice is kept, seconds.
local CHOICE_KEPT = 5

-- A row can name a weapon, request an automatic choice, or leave the
-- choice to the character. Keep the particular item through a spell.
function arms.for_target(target, row)
	local name = row.weapon
	if name and string.lower(name) == "auto" then
		local current = targets.current()
		local c = current.choice
		local vul, style = parts.casting.vulned(target), gear.style()
		if c and c.vul == vul and c.damage == row.damage and c.style == style and c.weapons == S.get("Weapons")
			and c.consumables == S.get("Consumables") and os.clock() < c.until_at then
			local it = game.world:get(c.id)
			if it and it.wielder == game.player.id and gear.primary(it) then return it.name, it.id end
		end
		local w = arms.choose(target, row)
		if w then
			current.choice = { id = w.id, vul = vul, style = style, damage = row.damage,
				weapons = S.get("Weapons"), consumables = S.get("Consumables"), until_at = os.clock() + CHOICE_KEPT }
			return w.name, w.id
		end
		name = ""
	end
	if not name or name == "" then
		name = S.get("Weapon")
		if name == "" and state.put_away then return state.put_away.name, state.put_away.id end
	end
	return name
end

-- Whether the pack holds a caster of that name.
function arms.caster_named(name)
	if name == nil or name == "" then
		return false
	end
	for _, it in ipairs(game.world:find({ inventory = true, class = "WandStaffOrb", name_contains = name })) do
		if string.lower(it.name or "") == string.lower(name) then
			return true
		end
	end
	return false
end

-- The grenade to throw for `row`: one the Consumables list names, of the row's damage type where
-- one is (by the element its name gives), else any.
local GRENADE_WORDS = {
	fire = { "fire", "flame" }, cold = { "frost" }, acid = { "acid" }, lightning = { "lightning" },
	blunt = { "shock" }, pierce = { "force" }, slash = { "blade" },
}
function arms.grenade_for(row)
	local any = nil
	local listed = S.lookup("Consumables")
	for _, it in ipairs(game.inventory.items()) do
		if arms.is_grenade(it, listed) then
			local n = string.lower(it.name or "")
			for _, word in ipairs(GRENADE_WORDS[row.damage] or {}) do
				if string.find(n, word, 1, true) then
					return it
				end
			end
			any = any or it
		end
	end
	return any
end

-- The weapon's attacks (an appraisal's attack type), by its id; looked up once.
local ATTACK_TYPE = 47

local function attacks_of(weapon)
	local t = state.attack_types[weapon.id]
	if t == nil then
		t = weapon:int(ATTACK_TYPE)
		if t == nil then
			local ok, a = pawait(act.appraise(weapon.id))
			t = ok and a and a.ints and a.ints[ATTACK_TYPE] or 0
		end
		state.attack_types[weapon.id] = t
	end
	return t
end

-- The power bar's mark below which a weapon of both thrusts and slashes thrusts.
local THRUST_BELOW = 0.33
-- The attack type's thrusts and slashes (single, double and triple strikes).
local THRUSTS = 0x2 + 0x80 + 0x100
local SLASHES = 0x4 + 0x20 + 0x40
-- How far under the thrust mark a thrust is swung.
local UNDER = 0.01
-- The band of the power bar Recklessness works in.
local RECKLESS_LOW, RECKLESS_HIGH = 0.2, 0.8

-- The power of a swing at a monster of `row`: AttackPower, or TiredAttackPower when stamina is
-- under Recharge-Norm-Stam. With AutoAttackPower, a melee weapon that both thrusts and slashes is
-- swung on the side of the thrust mark that strikes with the row's damage type (pierce or slash);
-- with UseRecklessness and Recklessness trained, the power stays in Recklessness's band.
function arms.swing_power(weapon, row)
	local stamina = vitals.share("stamina") or 1
	local power = stamina > S.share("Recharge-Norm-Stam") and S.share("AttackPower") or S.share("TiredAttackPower")
	if S.get("AutoAttackPower") and weapon ~= nil and weapon.class == "MeleeWeapon" then
		local t = attacks_of(weapon)
		if bit32.band(t, THRUSTS) ~= 0 and bit32.band(t, SLASHES) ~= 0 then
			if row.damage == "pierce" then
				power = math.min(power, THRUST_BELOW - UNDER)
			elseif row.damage == "slash" then
				power = math.max(power, THRUST_BELOW)
			end
		end
	end
	-- A launcher spends the bar on accuracy. Once this target dodges a
	-- shot, draw fully for the rest of this exchange if stamina permits.
	if weapon and weapon.class == "MissileWeapon" and targets.current() and targets.current().evaded
		and S.get("AutoAttackPower") and targets.by_threat()
		and stamina > S.share("Recharge-Norm-Stam") then
		power = 1
	end
	if S.get("UseRecklessness") then
		for _, sk in ipairs(game.player.skills or {}) do
			if sk.name == "Recklessness" and sk.training ~= "untrained" then
				power = math.min(math.max(power, RECKLESS_LOW), RECKLESS_HIGH)
			end
		end
	end
	return power
end

-- With automatic targeting and no prescribed weapon, an empty launcher or a depleted
-- caster can switch to a melee weapon from the combat list.
function arms.no_supplies(row, reason, spell, empty)
	local function automatic()
		local name = string.lower(row.weapon or "")
		return S.get("CombatStyle") == "auto"
			and (name == "" or name == "auto") and S.get("Weapon") == ""
			and (not spell or S.get("CasterWeapon") == "")
	end
	if automatic() then
		-- The last shot can empty a stack before the style cache expires.
		-- Give the next attack a supplied launcher before resorting to melee.
		if empty then
			local style = gear.auto_style(true)
			if style and not gear.matches(empty, style) then return end
		end
		local preferred = gear.style()
		local named = S.lookup("Weapons")
		local choices = {}
		for i, it in ipairs(game.world:find({ inventory = true, class = "MeleeWeapon" })) do
			if i % A_LOOK == 0 then task.checkpoint() end
			if gear.primary(it) and it.name and (next(named) == nil or named[string.lower(it.name)]) then
				table.insert(choices, it)
			end
		end
		for _, it in ipairs(gear.rank(choices)) do
			if not run.active() or not automatic() or gear.style() ~= preferred then return end
			if arms.take_up(it.name, it.id) then
				if not automatic() then return end
				if gear.ranged(preferred) then gear.backup(parts.engine, preferred, it) end
				if not run.active() then return end
				state.put_away = nil
				targets.set_current(nil)
				run.note("%s, using %s", reason, it.name)
				return
			end
		end
	end
	if not run.active() or parts.refill.restock(reason, spell) then return end
	if run.active() then parts.engine.pause(reason) end
end

-- VTank's /vt equipitemsfor: one step toward wielding what the monster list says to fight
-- `name` with (the row of that name, else the default row; a row that is an expression is not
-- looked at): to peace mode first, then the weapon. Answers what it did.
function arms.equip_step_for(name)
	local row = monsters.find(name) or monsters.rows()[1]
	local want, id = row and row.weapon or ""
	if want ~= nil and string.lower(want) == "auto" then
		local w = arms.choose(nil, row)
		want, id = w and w.name or "", w and w.id
	end
	if want == nil or want == "" then
		want = S.get("Weapon")
	end
	if want == nil or want == "" then
		return "no weapon is named for " .. name
	end
	local now = arms.wielded()
	if now ~= nil and (not id or id == now.id) and string.lower(now.name or "") == string.lower(want) then
		return want .. " is wielded"
	end
	if (game.player.combat_mode or 1) > 1 then
		feedback.stop()
		local ok, why = pawait(combat.set_mode("peace"))
		return ok and "to peace mode" or ("to peace mode: " .. tostring(why))
	end
	local item = nil
	for _, it in ipairs(game.world:find({ inventory = true, name_contains = want })) do
		if (not id or id == it.id) and string.lower(it.name or "") == string.lower(want) and it.wielder ~= game.player.id then
			item = it
		end
	end
	if item == nil then
		return "no " .. want .. " in the pack"
	end
	local ok, why = pawait(items.wield(item.id))
	return ok and ("wielding " .. item.name) or ("could not wield " .. item.name .. ": " .. tostring(why))
end

-- Step: fighting with a weapon other than the style's own, whether to go on so.
function arms.check_backup()
	if not state.backup then return false end
	gear.check_backup(parts.engine)
	return not run.active()
end

-- How often the hand is looked at for the style's own weapon, seconds.
local HAND_AGAIN = 5

-- Step: between fights, the style's own weapon back in hand.
function arms.between_fights(now)
	if not now.allowed or now.nearby then return false end
	local own = gear.style() ~= "auto"
	-- Compare the rest of a large pack only between fights.
	if state.rearm_at and os.clock() >= state.rearm_at then
		state.rearm_at = nil
		if own then
			arms.arm()
			return true
		end
	end
	return false
end

-- Step: between fights, after the buffs, the style's own weapon back in hand.
function arms.own_again(now)
	if not now.allowed or now.nearby then return false end
	local own = gear.style() ~= "auto"
	-- Something else in hand between fights (a caster a recall took up, say): back to the
	-- style's own weapon before the next monster, not in the middle of it.
	if own and domains.can("combat")
		and not (buffs.busy() and domains.can("buff")) and (state.rearm_check or 0) <= os.clock() then
		state.rearm_check = os.clock() + HAND_AGAIN
		local held = arms.wielded()
		if not held or not gear.matches(held, gear.style()) then
			arms.arm()
			return true
		end
	end
	return false
end

return arms
