-- Choose equipment from the public slots. Two weapons can have the same name, so the
-- choice and the equip request stay tied to an object id.
local S = require("settings")
local spells = require("spells")
local craft = require("craft")
local feedback = require("feedback")
local G = {}

local LEFT, TWO_HANDED, LOCATIONS, COMBAT_USE = game.slots.shield, game.slots.two_handed, 0x0D00000E, 0x0D00000F
local ARMOR_LEVEL = 28
local ammo = { bow = "arrow", crossbow = "bolt", atlatl = "dart" }
G.magic = { war = true, drain = true, harm = true, void = true }

function G.ranged(style)
	return G.magic[style] or ammo[style] ~= nil
end

local function two_handed(it)
	return it:int(COMBAT_USE) == 5 or bit32.band(it.slot or it:int(LOCATIONS) or it:int(9) or 0, TWO_HANDED) ~= 0
end

function G.primary(it)
	return it.slot ~= LEFT and (it.class == "MeleeWeapon" or it.class == "WandStaffOrb"
		or (it.class == "MissileWeapon" and not craft.is_ammo(it)))
end

-- A trip can begin with the wand out and the usual weapons in the pack.
-- Protect the actual pieces, leaving identically named loot eligible.
local used = {}

function G.clear_used()
	used = {}
end

function G.protected(item)
	return used[item.id] == true
end

-- What is actually equipped, including the second weapon and the loaded stack.
local function equipped(remember)
	local me = game.player.id
	if not me then return end
	local weapon, left, loaded
	for _, it in ipairs(game.world:find({ wielder = me })) do
		if remember then used[it.id] = true end
		if it.slot == LEFT then
			left = it
		elseif it.slot == game.slots.missile_ammo then
			loaded = it
		elseif G.primary(it) then
			weapon = it
		end
	end
	return weapon, left, loaded
end

function G.worn()
	return equipped(false)
end

function G.remember_worn()
	return equipped(true)
end

function G.matches(it, style)
	if style == "auto" then return G.primary(it) end
	if G.magic[style] then return it.class == "WandStaffOrb" end
	if ammo[style] then
		return it.class == "MissileWeapon" and not craft.is_ammo(it)
			and craft.launcher_kind(it) == ammo[style]
	end
	return it.class == "MeleeWeapon" and it.slot ~= LEFT and two_handed(it) == (style == "2h")
end

-- Appraisals carry weapon figures outside the normal property tables.
-- Older worlds and scripted items sometimes supply just the properties.
local TIME, SKILL, DAMAGE = 0x0D00001F, 0x0D000020, 0x0D000022
local VARIANCE, OFFENSE, MULTIPLIER = 0x0A00000B, 0x0A00000C, 0x0A00000E
local requirements = { 158, 270, 273, 276 }
local training = { untrained = 1, trained = 2, specialized = 3 }

local function usable(it, skills)
	if it.wielder == game.player.id then return true end
	for _, key in ipairs(requirements) do
		local kind = it:int(key)
		if kind and kind > 0 then
			local need = it:int(key+2)
			local skill = skills[it:int(key+1)]
			local have
			if kind == 7 then have = game.player.level
			elseif skill then
				if kind == 1 then have = skill.current
				elseif kind == 2 then have = skill.base
				elseif kind == 8 then have = training[skill.training] end
			end
			if need and have and have < need then return false end
		end
	end
	return true
end

-- Compare weapons of the same kind by expected damage, favoring a
-- trained skill, higher accuracy and shorter attack time. The server
-- still decides whether a weapon with undisclosed requirements fits.
local function rating(it, skills)
	local skill = skills[it:int(SKILL) or it:int(48)]
	local trained = skill and (training[skill.training] or 0) >= 2
	local damage
	if it.class == "MissileWeapon" then
		damage = it:float(MULTIPLIER) or it:float(63)
	elseif it.class == "MeleeWeapon" then
		damage = it:int(DAMAGE) or it:int(44)
	elseif it.class == "Armor" then
		return false, it:int(ARMOR_LEVEL) or 0
	else
		return false, 0
	end
	local variance = it:float(VARIANCE) or it:float(22) or 0
	local speed = it:int(TIME) or it:int(49) or 0
	local offense = it:float(OFFENSE) or it:float(62) or 1
	local accuracy = (100 + (skill and skill.current or 0)) * offense
	return trained or false, (damage or 0) * (1 - variance/2) * accuracy / (100 + math.max(0, speed))
end

-- Ask in batches of at most one second's allowance. Move on to the
-- next group if a world withholds details of these weapons.
local auto_cache = { at = -math.huge }
local asked, next_batch = {}, 0
local function inspect(items, single)
	local now = os.clock()
	if #items < 2 and not single then return end
	if now < next_batch then return next_batch end
	for id, at in pairs(asked) do
		if now - at >= 30 then asked[id] = nil end
	end
	local pending, more = {}, false
	for i, it in ipairs(items) do
		if not it.appraised and not asked[it.id] then
			if #pending == 5 then more = true break end
			asked[it.id], next_batch = now, now + 1
			act.appraise(it.id)
			table.insert(pending, it.id)
		end
		if i % 16 == 0 then task.checkpoint() end
	end
	if #pending == 0 then return end
	local until_at = os.clock() + 0.4
	while #pending > 0 and os.clock() < until_at do
		task.sleep(50)
		for i = #pending, 1, -1 do
			local it = game.world:get(pending[i])
			if not it or it.appraised then table.remove(pending, i) end
		end
	end
	-- The weapon skill or a requirement can change the style itself.
	auto_cache.at = -math.huge
	if more or #pending > 0 then return next_batch end
end

function G.rank(items, priority, single)
	if #items == 0 then return {} end
	local later = inspect(items, single)
	local skills, ranked = {}, {}
	for _, sk in ipairs(game.player.skills or {}) do skills[sk.id] = sk end
	for i, item in ipairs(items) do
		local it = game.world:get(item.id)
		if it and usable(it, skills) then
			local trained, value = rating(it, skills)
			table.insert(ranked, { it = it, priority = priority and priority(it) or 0,
				trained = trained, value = value, held = it.wielder == game.player.id, index = i })
		end
		if i % 8 == 0 then task.checkpoint() end
	end
	table.sort(ranked, function(a, b)
		if a.priority ~= b.priority then return a.priority > b.priority end
		if a.trained ~= b.trained then return a.trained end
		if a.value ~= b.value then return a.value > b.value end
		if a.held ~= b.held then return a.held end
		return a.index < b.index
	end)
	local out = {}
	for i, entry in ipairs(ranked) do out[i] = entry.it end
	return out, later
end

-- Recheck ownership of the swap after each round trip. Pause can
-- arrive while leaving combat or putting away the old weapon.
function G.take_up(it, E)
	if it.wielder == game.player.id then return true end
	local style = G.style()
	if (game.player.combat_mode or 1) > 1 then
		feedback.stop()
		local ok, why = pawait(combat.set_mode("peace"))
		if not ok or not E.active_run() or G.style() ~= style then return false, why end
	end
	local held = G.remember_worn()
	if held then
		local ok, why = pawait(items.unwield(held.id))
		if not ok or not E.active_run() or G.style() ~= style then return false, why end
	end
	return pawait(items.wield(it.id))
end

-- Match old and new skill names to Tank's styles. Dual Wield is
-- checked separately since it needs a primary weapon skill.
local SKILL_STYLES = {
	["Heavy Weapons"] = "1h", ["Light Weapons"] = "1h", ["Finesse Weapons"] = "1h",
	["Two Handed Combat"] = "2h", ["Dual Wield"] = "dual", ["Missile Weapons"] = "missile",
	["War Magic"] = "war", ["Void Magic"] = "void", ["Life Magic"] = "drain",
	-- Before the weapon skills were merged.
	Axe = "1h", Dagger = "1h", Mace = "1h", Spear = "1h", Staff = "1h", Sword = "1h",
	["Unarmed Combat"] = "1h", Bow = "bow", Crossbow = "crossbow", ["Thrown Weapon"] = "atlatl",
}
-- Keep a spell school visible while changing weapons to buff. For
-- physical attacks prefer the weapon's own skill over a stronger one
-- the character has trained for a different weapon.
local defense = { ["Melee Defense"] = "melee", ["Missile Defense"] = "missile", ["Magic Defense"] = "magic" }
function G.report_skills(out, weapon)
	local style = out.style_used
	if style == "harm" then style = "drain" elseif style == "dual" then style = "1h" end
	local id = weapon and not G.magic[style] and weapon.class ~= "WandStaffOrb"
		and (weapon:int(SKILL) or weapon:int(48))
	local used, best
	for _, sk in ipairs(game.player.skills or {}) do
		local key = defense[sk.name]
		if key then
			out[key .. "_defense"], out[key .. "_base"] = sk.current, sk.base
		else
			local kind = SKILL_STYLES[sk.name]
			if kind and id == sk.id then used = sk end
			if (kind == style or (kind == "missile" and ammo[style])) and (training[sk.training] or 0) >= 2
				and (not best or sk.current > best.current) then best = sk end
		end
	end
	local skill = used or best
	if skill then out.attack_skill, out.attack_value, out.attack_base = skill.name, skill.current, skill.base end
end

-- A build can include more than one one-handed skill. A high Sword
-- skill says little about the Dagger in the pack. Where appraisals do
-- not say which skill a weapon uses, keep it as a candidate.
local function fits(it, style, pack, skill)
	if not pack then return true end
	local skills = pack.skills
	if not usable(it, skills) then return false end
	local name = string.lower(it.name or "")
	if pack.consumables[name] then return false end
	if G.magic[style] then return true end
	local listed = pack.listed
	if next(listed) and not listed[name] then return false end
	if style == "1h" and skill then
		local actual = skills[it:int(SKILL) or it:int(48)]
		if actual and SKILL_STYLES[actual.name] == style and actual.id ~= skill.id then return false end
	end
	return true
end

local function carried(style, pack, skill)
	local class = G.magic[style] and "WandStaffOrb" or ammo[style] and "MissileWeapon" or "MeleeWeapon"
	local count = 0
	for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
		if i % 16 == 0 then task.checkpoint() end
		if (style == "dual" and not two_handed(it) or G.matches(it, style)) and fits(it, style, pack, skill) then
			count = count + 1
			if style ~= "dual" or count >= 2 then return true end
		end
	end
	return false
end

-- A named primary can be from a different skill than the highest.
-- CasterWeapon alone can be for buffing and leaves this choice open.
local function named_style(skills)
	local want = string.lower(S.get("Weapon"))
	if want == "" then return end
	for i, it in ipairs(game.world:find({ inventory = true, name_contains = want })) do
		if i % 16 == 0 then task.checkpoint() end
		if G.primary(it) and string.lower(it.name or "") == want and usable(it, skills) then
			if it.class == "WandStaffOrb" then return "caster" end
			if it.class == "MeleeWeapon" then return two_handed(it) and "2h" or "1h" end
			local kind = craft.launcher_kind(it)
			for style, value in pairs(ammo) do if value == kind then return style end end
		end
	end
end

-- A single Missile Weapons skill covers all three launchers. Check the
-- pack once. Keep a usable launcher in hand and still pick one when
-- everything is empty so the usual crafting and restock rules can run.
local function launcher(skills)
	local want, named = S.get("Ammo"), string.lower(S.get("Weapon"))
	local weapons, consumables = S.lookup("Weapons"), S.lookup("Consumables")
	local have, supplies, preferred, held = {}, {}
	for i, it in ipairs(game.world:find({ inventory = true, class = "MissileWeapon" })) do
		if i % 16 == 0 then task.checkpoint() end
		if craft.is_ammo(it) then
			local kind = craft.ammo_kind(it)
			if kind and craft.allowed_ammo(it, want) then
				supplies[kind] = math.max(supplies[kind] or 0, craft.rank(it.name))
			end
		else
			local name = string.lower(it.name or "")
			local pick = named ~= "" and named == name
			if (pick or not consumables[name] and (not next(weapons) or weapons[name])) and usable(it, skills) then
				local kind = craft.launcher_kind(it)
				have[kind] = true
				if pick then preferred = kind end
				if it.wielder == game.player.id then held = kind end
			end
		end
	end
	local first, ready, worn, best = nil, nil, nil, -1
	for _, style in ipairs({ "bow", "crossbow", "atlatl" }) do
		local kind = ammo[style]
		if preferred == kind then return style end
		if have[kind] then
			first = first or style
			if held == kind then worn = style end
			if supplies[kind] and supplies[kind] > best then
				ready, best = style, supplies[kind]
			end
		end
	end
	if worn and supplies[held] then return worn end
	return ready or worn or first
end

local function shield(it)
	return it.class == "Armor" and bit32.band(it.slot or it:int(LOCATIONS) or it:int(9) or 0, LEFT) ~= 0
end

-- Dual Wield supports the primary weapon skill. Count a weapon already
-- in the other hand, but never replace a worn shield on a guess.
local function paired(skills, prefer_shield)
	local _, left = G.worn()
	local second = string.lower(S.get("Offhand"))
	if second == "" then
		if left and left.class ~= "MeleeWeapon" then return false end
		if not left and prefer_shield and S.get("AutoShield") then
			for i, it in ipairs(game.world:find({ inventory = true, class = "Armor" })) do
				if shield(it) and usable(it, skills) then return false end
				if i % 16 == 0 then task.checkpoint() end
			end
		end
	end
	local first, listed, consumables = string.lower(S.get("Weapon")), S.lookup("Weapons"), S.lookup("Consumables")
	local main, off
	for i, it in ipairs(game.world:find({ inventory = true, class = "MeleeWeapon" })) do
		if i % 16 == 0 then task.checkpoint() end
		if not two_handed(it) and usable(it, skills) then
			local name = string.lower(it.name or "")
			local eligible = not consumables[name] and (not next(listed) or listed[name])
			local primary = it.slot ~= LEFT and (first == "" and eligible or first == name)
			local secondary = second == "" and eligible or second == name
			if primary and off or secondary and main then return true end
			main, off = main or primary, off or secondary
		end
	end
	return false
end

local function stronger(a, b)
	local current, other = a.current or 0, b.current or 0
	if current ~= other then return current > other end
	return (training[a.training] or 0) > (training[b.training] or 0)
end

function G.auto_style(refresh)
	-- A monitor may have looked at the pack before Start or a profile change.
	local now, revision = os.clock(), S.gear_revision
	if not refresh and revision == auto_cache.revision and auto_cache.spells == spells.revision
		and now - auto_cache.at < 10 then return auto_cache.style end
	local options, skills = {}, {}
	local dual, guard
	for _, sk in ipairs(game.player.skills or {}) do
		skills[sk.id] = sk
		local style = SKILL_STYLES[sk.name or ""]
		local rank = training[sk.training] or 0
		if style == "dual" then dual = rank >= 2 and sk
		elseif sk.name == "Shield" then guard = rank >= 2 and sk
		elseif style and rank >= 2 then
			table.insert(options, { style = style, skill = sk, index = #options + 1 })
		end
	end
	-- A specialized starter skill can be hundreds of points behind
	-- the attack the character has invested in.
	table.sort(options, function(a, b)
		if stronger(a.skill, b.skill) then return true end
		if stronger(b.skill, a.skill) then return false end
		return a.index < b.index
	end)
	local pack = { skills = skills, listed = S.lookup("Weapons"), consumables = S.lookup("Consumables") }
	local named = #options > 0 and named_style(skills)
	local chosen
	if named and named ~= "caster" then
		chosen = named
	else
		for _, o in ipairs(options) do
			if G.magic[o.style] then
				local style = spells.fighting_style(o.style)
				if style and (named or carried(style, pack)) then chosen = style end
			elseif not named then
				if o.style == "missile" then chosen = launcher(skills)
				elseif carried(o.style, pack, o.skill) then chosen = o.style end
			end
			if chosen then break end
			task.checkpoint()
		end
	end
	-- Nothing trained to fight with: a melee weapon is what any character can swing. (No skills
	-- read at all says nothing about the build.)
	if not named and not chosen and #options == 0 and #(game.player.skills or {}) > 0 and carried("1h", pack) then
		chosen = "1h"
	end
	if revision ~= auto_cache.revision then auto_cache.single_until = nil end
	if chosen == "1h" and dual and now >= (auto_cache.single_until or 0)
		and paired(skills, guard and not stronger(dual, guard)) then chosen = "dual" end
	auto_cache.at, auto_cache.revision, auto_cache.style = now, revision, chosen
	auto_cache.spells, auto_cache.multiple = spells.revision, #options > 1
	return chosen
end

-- The style the fight is in: the one set, or for "auto" the one the build says, or "auto".
function G.style()
	local style = S.get("CombatStyle")
	local c = G.E and G.E.corpse()
	if c and c.spare and c.preferred == style then return c.spare end
	if style ~= "auto" then return style end
	if G.E and G.E.backup() then return G.E.backup().style end
	return G.auto_style() or "auto"
end

-- A skill can still favor the empty launcher or caster. Keep the
-- usable weapon until matching supplies arrive, including on a trip.
function G.backup(E, preferred, weapon)
	local kind = ammo[preferred]
	local loaded = kind and craft.loose(kind, S.get("Ammo"))[1]
	if not E.active_run() or S.get("CombatStyle") ~= "auto" then return end
	E.set_backup({
		style = two_handed(weapon) and "2h" or "1h", preferred = preferred,
		kind = kind, refused = loaded and loaded.id, check = os.clock() + 3,
		retry = os.clock() + 60, purchases = E.tally().bought or 0,
	})
end

function G.check_backup(E)
	local b = E.backup()
	if not b then return end
	if S.get("CombatStyle") ~= "auto" or S.get("Weapon") ~= ""
		or (not b.kind and S.get("CasterWeapon") ~= "") then
		E.set_backup(nil)
		return
	end
	local now = os.clock()
	if E.trip() or now < b.check then return end
	b.check = now + 3
	local preferred = b.preferred
	if b.kind then
		preferred = G.auto_style(true) or preferred
		local kind = ammo[preferred]
		local stack = kind and craft.loose(kind, S.get("Ammo"))[1]
		if not stack or stack.id == b.refused and now < b.retry then return end
	elseif now < b.retry and (E.tally().bought or 0) == b.purchases then return end
	if E.backup() ~= b or not E.active_run() then return end
	E.set_backup(nil)
	E.set_rearm_check(nil)
	E.note("checking %s supplies again", preferred)
end

-- A temporary melee weapon needs no ammunition or reagents. The
-- override belongs to this recovery and never changes player settings.
function G.recovery_weapon(E)
	local c = E.corpse()
	auto_cache.at = -math.huge
	c.checked_weapon, c.preferred = true, S.get("CombatStyle")
	local style = G.style()
	if style ~= "auto" and not carried(style) then
		if carried("1h") then c.spare = "1h"
		elseif carried("2h") then c.spare = "2h" end
	end
	local weapon = E.arm()
	if not E.active_run() or E.corpse() ~= c then return end
	if c.spare and weapon then E.note("corpse: using %s until the weapon is back", weapon.name) end
end

-- An undisclosed requirement can rule out the highest rated weapon.
-- Try other eligible items after a refusal, while this run still owns
-- the choice. A change of style or a pause cancels the search.
local function try_equipping(E, style, ranked, equip)
	local last, reason
	for _, option in ipairs(ranked) do
		if not E.active_run() or G.style() ~= style or not E.can("combat") then return end
		-- Taking up a refused weapon may have put the previous one away.
		local it = game.world:get(option.id)
		if it then
			local called, ok, why = pcall(equip, it, E)
			if called and ok then used[it.id] = true end
			if not E.active_run() or G.style() ~= style then return end
			if called and ok then return it end
			last, reason = it, called and tostring(why) or E.plain_error(ok)
			-- An unavailable action (such as dual wield on an early
			-- world) cannot succeed by changing the item.
			if not called then break end
		end
	end
	return nil, last, reason
end

-- An explicit style can replace a weak starting weapon. Keep a named
-- choice and break ties in favor of the weapon already in hand.
function G.equip(E, style)
	local choices, preferred = {}, {}
	local named = S.get("Weapon")
	if G.magic[style] and S.get("CasterWeapon") ~= "" then named = S.get("CasterWeapon") end
	named = string.lower(named)
	local offhand = style == "dual" and string.lower(S.get("Offhand")) or ""
	local listed = S.lookup("Weapons")
	local consumables = S.lookup("Consumables")
	local class = G.magic[style] and "WandStaffOrb" or ammo[style] and "MissileWeapon" or "MeleeWeapon"
	for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
		if i % 16 == 0 then task.checkpoint() end
		if G.matches(it, style) then
			local name = string.lower(it.name or "")
			if named ~= "" and name == named then
				table.insert(preferred, it)
			elseif not consumables[name] and (not next(listed) or listed[name] or G.magic[style]) then
				table.insert(choices, it)
			end
		end
	end
	local ranked, later = G.rank(#preferred > 0 and preferred or choices, function(it)
		return offhand ~= "" and string.lower(it.name or "") == offhand and 0 or 1
	end, S.get("CombatStyle") == "auto" and auto_cache.multiple)
	if not E.active_run() or G.style() ~= style then return end
	E.set_rearm_at(later)
	if #ranked == 0 then
		local missing = G.magic[style] and "no caster in the pack" or "no weapon for " .. style
		if E.corpse() then
			-- Left on the corpse by a death: get it back before fighting again.
			if not E.disarmed() then E.note("%s; fighting waits until the corpse is recovered", missing) end
			E.set_disarmed(true)
			return
		end
		E.pause(missing)
		return
	end
	local previous = G.remember_worn()
	local chosen, failed, why = try_equipping(E, style, ranked, G.take_up)
	if not chosen then
		if failed and E.corpse() and E.corpse().spare then
			E.set_disarmed(true)
			E.note("corpse: could not wield %s (%s)", failed.name, why)
		elseif failed then
			E.pause("could not wield " .. failed.name .. " (" .. why .. ")")
		end
		return
	end
	E.set_disarmed(nil)
	if not previous or previous.id ~= chosen.id then E.note("wielding %s", chosen.name) end
	E.set_put_away(nil)
	E.set_missile(chosen.class == "MissileWeapon")
	return chosen
end

local function equip_left(item)
	if item.class == "MeleeWeapon" then
		return pawait(items.wield(item.id, { offhand = true }))
	end
	return pawait(items.wield(item.id))
end

local function no_second_weapon(E, why)
	if S.get("CombatStyle") == "auto" and S.get("Offhand") == "" then
		auto_cache.style, auto_cache.single_until = "1h", os.clock() + 60
		E.note("%s; continuing one-handed", why)
	else
		E.pause(why)
	end
	return false
end

-- A monster's explicit offhand takes precedence. Dual wield needs a second
-- one-handed weapon. A one-handed preset can take a spare shield.
function G.offhand(E, weapon, row, missing)
	if two_handed(weapon) then return true end
	local name = row.offhand
	if not name or name == "" then name = S.get("Offhand") end
	local style = G.style()
	local dual = style == "dual" and (row.offhand or "") == ""
	local automatic = name == "" and style == "1h" and S.get("AutoShield")
	if name == "" and not dual and style ~= "1h" then return true end
	local left
	for _, it in ipairs(game.world:find({ wielder = game.player.id })) do
		if it.slot == LEFT then left = it end
	end
	if left then
		used[left.id] = true
		local same = name ~= "" and string.lower(left.name or "") == string.lower(name)
		if same and (not dual or left.class == "MeleeWeapon") then return true end
		if name == "" and dual and left.class == "MeleeWeapon" then return true end
		if name == "" and style == "1h" then
			if left.class ~= "MeleeWeapon" then return true end
			if not pawait(items.unwield(left.id)) or not E.active_run() or G.style() ~= style then return false end
		end
	end
	if name == "" and not dual and not automatic then return true end
	-- No shield in the pack or the world refused it. Give newly looted
	-- shields a chance without inspecting the pack before every swing.
	if automatic and os.clock() < (missing[0] or 0) then return true end
	local choices = {}
	local listed = dual and S.lookup("Weapons") or {}
	local class = dual and "MeleeWeapon" or automatic and "Armor" or nil
	local filter = { inventory = true, class = class, name_contains = name ~= "" and name or nil }
	for i, it in ipairs(game.world:find(filter)) do
		if i % 16 == 0 then task.checkpoint() end
		if it.id ~= weapon.id then
			local n = string.lower(it.name or "")
			local melee = it.class == "MeleeWeapon" and not two_handed(it)
				and bit32.band(it:int(LOCATIONS) or it:int(9) or 0, game.slots.melee_weapon) ~= 0
			local is_shield = shield(it)
			local match = name ~= "" and n == string.lower(name)
			if (match and (melee or (is_shield and not dual)))
				or (automatic and is_shield)
				or (dual and name == "" and melee and (not next(listed) or listed[n])) then
				if not it.wielder then table.insert(choices, it) end
			end
		end
	end
	local ranked = G.rank(choices)
	if not E.active_run() or G.style() ~= style then return end
	if automatic and (not S.get("AutoShield") or S.get("Offhand") ~= "") then return end
	if #ranked == 0 then
		if automatic then missing[0] = os.clock() + 30 end
		if dual then
			return no_second_weapon(E, "dual wield needs a second one-handed weapon")
		end
		if name ~= "" and not missing[name] then
			missing[name] = true
			E.note("no %s in the pack to take up beside the weapon", name)
		end
		return true
	end
	local chosen, failed, why = try_equipping(E, style, ranked, equip_left)
	if chosen then
		E.note("taking up %s beside the weapon", chosen.name)
		return true
	end
	if not failed then return false end
	if automatic then missing[0] = os.clock() + 30 end
	if dual then
		return no_second_weapon(E, "could not dual wield " .. failed.name .. " (" .. why .. ")")
	end
	if not missing[name] then
		missing[name] = true
		E.note("could not take up %s: %s", failed.name, why)
	end
	return true
end

return G
