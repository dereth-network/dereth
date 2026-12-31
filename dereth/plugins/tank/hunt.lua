-- The fight: one step at a time against the target, and defending an errand.

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local domains = require("domains")
local track = require("track")
local recovery = require("recovery")
local targets = require("targets")
local arms = require("arms")
local casting = require("casting")
local S = require("settings")
local metas = require("metas")
local retreat = require("retreat")
local patrol = require("patrol")
local monsters = require("monsters")
local bb = require("buffbot")
local gear = require("gear")
local feedback = require("feedback")
local kills = require("kills")

local hunt = {}
parts.hunt = hunt

local state = {
	launcher_check = nil, -- the launcher last appraised for its speed: { id, at }
}

-- The longest straight walk the host can check against the loaded ground, meters.
local WALK_CHECKED = 48

-- A clear line of sight need not be a safe charge.
local function crosses_drop(position)
	if not nav.walkable or not host.has("nav.path") or (places.metres_to(position) or math.huge) >= WALK_CHECKED then
		return false
	end
	local walk = nav.walkable(game.player.position, position)
	if walk and walk.busy then
		-- Out of sight lines this frame: not known yet.
		return nil
	end
	return walk and walk.why == "drop"
end

local function avoid_drop(o)
	if patrol.crosses_trap(track.route(), game.player.position, o.position) then
		targets.blacklist(o.id, o.name, "a buff loss spot in the way")
		return true
	end
	if patrol.crosses_portal(track.route(), game.player.position, o.position) then
		targets.blacklist(o.id, o.name, "a portal in the way")
		return true
	end
	if S.get("AvoidDrops") then
		local drop = crosses_drop(o.position)
		if drop == nil then
			-- Wait for the answer rather than charge.
			return true
		end
		if drop then
			targets.blacklist(o.id, o.name, "a drop in the way")
			return true
		end
	end
	return false
end

-- People never fought: a melee charge stops against them as against a wall.
local PEOPLE = { Npc = true, Vendor = true, Player = true }
-- How near the straight line to a monster someone stands in its way, metres: the two bodies'
-- widths.
local BODY = 1.0
-- Nobody fits between two this near, meters. How many objects are looked at between looks at the time.
local TOUCHING, A_LOOK = 0.5, 16

-- Who stands in the way of a melee attack on `o`: a person (a townsperson, a vendor, a player)
-- within a body's width of the straight line from the character to it, on its floor, or nil.
-- From beyond the server's own reach a melee attack is a charge straight at the monster, and a
-- body across the line stops the charge short: the server charges on into it, and no blow is
-- struck until the attack gives up. Lines of sight see through people.
function hunt.in_the_way(o)
	local ax, ay, az = places.global_of(game.player.position)
	local bx, by = places.global_of(o.position)
	if ax == nil or bx == nil then
		return nil
	end
	local dx, dy = bx - ax, by - ay
	local len2 = dx * dx + dy * dy
	if len2 < TOUCHING ^ 2 then
		return nil
	end
	for i, p in ipairs(game.world:find({ within = math.sqrt(len2) + BODY })) do
		if i % A_LOOK == 0 then task.checkpoint() end
		if PEOPLE[p.class] and p.id ~= game.player.id and p.id ~= o.id and not people.visiting(p) then
			local x, y, z = places.global_of(p.position)
			if x ~= nil and math.abs(z - az) <= targets.FLOOR then
				local t = ((x - ax) * dx + (y - ay) * dy) / len2
				if t > 0 and t < 1 and math.sqrt((x - (ax + t * dx)) ^ 2 + (y - (ay + t * dy)) ^ 2) <= BODY then
					return p
				end
			end
		end
	end
	return nil
end

-- A stop or a kill can arrive while checking the crowd along a charge.
function hunt.fighting(o)
	return run.active() and targets.fight_with(o.id) and game.world:get(o.id)
		and S.get("EnableCombat") and domains.can("combat")
end

-- How long after combat mode was refused it is asked for again, milliseconds.
local NO_COMBAT = 1000
-- The times combat mode was entered: a refusal is said again only after one.
local entered = 0

-- Into combat mode, from peace. Answers false after a refusal, waited out.
local function into_combat()
	if (game.player.combat_mode or 1) > 1 then return true end
	local ok, why = pawait(combat.set_mode("combat"))
	if ok then
		entered = entered + 1
		return true
	end
	run.note_once(entered, "could not enter combat mode: " .. tostring(why))
	task.sleep(NO_COMBAT)
	return false
end

-- Throw `grenade` at `target`: taken up in place of the weapon (the shield or offhand weapon kept),
-- the weapon remembered to be taken up again, then a missile attack.
local function throw_grenade(grenade, target)
	local now = arms.wielded()
	if now ~= nil and now.id ~= grenade.id and not arms.is_grenade(now) and arms.put_away() == nil then
		arms.set_put_away(now)
	end
	run.note("throwing %s at %s", grenade.name, target.name)
	if not arms.take_up(grenade.name, grenade.id) or not into_combat() then
		return
	end
	kills.attack(run.tally(), target, grenade.name)
	run.count("grenades")
	local ok, why = pawait(combat.attack(target, { power = S.share("AttackPower") }))
	if not ok and why ~= "stopped" then
		run.note("throw at %s: %s", target.name, tostring(why))
	end
end

function hunt.reset()
	state.launcher_check = nil
end

-- A launcher's speed, meters a second: its figure, or as an appraisal tells it; and the most one has.
local SPEED, SPEED_APPRAISED, SPEED_MOST = 0x0A00000D, 26, 200
-- How often a launcher is appraised for it, and how long the answer is waited for, seconds.
local APPRAISE_AGAIN, APPRAISE_WAIT = 60, 0.5
-- The furthest an arc is tested, and the furthest a launcher is shot, meters.
local ARC_TESTED, SHOT_MOST = 100, 75
-- With the arc blocked, the share of the way walked before it is tested again.
local SHORTER_LEG = 0.7

-- A ranged fighter need not run into melee to start a fight. Check the next spell at
-- current skill or the launcher's arc. Keep the configured approach boundary.
function hunt.firing_range(target, row, d, weapon, reach)
	if not weapon or not S.get("UseRangedReach") or not S.get("EnableNav") then return reach end
	local limit = targets.engage_distance()
	if weapon.class == "WandStaffOrb" then
		local spell = casting.due_debuff(target, row) or casting.attack_spell(target, row, casting.damage_of(target, row))
		local info = spell and magic.spell(spell.id)
		if info and info.range and info.range > 0 then return math.min(limit, info.range) end
	elseif weapon.class == "MissileWeapon" and not arms.is_grenade(weapon) then
		local speed = weapon:float(SPEED) or weapon:float(SPEED_APPRAISED)
		if not speed and d > reach and not weapon.appraised and host.has("nav.path") then
			local now = os.clock()
			local check = state.launcher_check
			if not check or check.id ~= weapon.id or now - check.at > APPRAISE_AGAIN then
				state.launcher_check = { id = weapon.id, at = now }
				act.appraise(weapon.id)
				return nil
			elseif now - check.at < APPRAISE_WAIT then
				return nil
			end
		end
		if d <= ARC_TESTED and speed and speed > 1 and speed <= SPEED_MOST and host.has("nav.path") then
			local shot = nav.shot(game.player.position, target, { speed = speed })
			if shot and (shot.reach == false or shot.clear == false) then
				-- Take a shorter leg, then test the arc from the new position.
				return math.max(targets.MELEE, math.min(reach, d * SHORTER_LEG))
			end
		end
		return math.max(reach, math.min(SHOT_MOST, limit))
	end
	return reach
end

-- A server charge can wait many seconds for a target. Check vitals and
-- range during that wait, just as on a walking leg.
local function urgent(target)
	if not run.running() or run.paused() or not targets.fight_with(target.id) then return true end
	if not S.get("EnableCombat") or not domains.can("combat") or parts.healing.needed() then return true end
	if not game.world:get(target.id) then return true end
	local d = target:distance()
	if not d or d > targets.engage_distance() then return true end
	-- Use the same ordering as the next decision, including player locks.
	-- Canceling for a monster we would not choose can starve the attack.
	if d > targets.AT_HAND and targets.near(targets.AT_HAND) then
		local other, _, distance = targets.choose(nil, false, targets.attack_distance())
		if other and other.id ~= target.id and distance <= targets.AT_HAND then return true end
	end
	return false
end

-- How long a monster's health is waited for before the first drain, seconds.
local HEALTH_WAIT = 0.3
-- With the monster between these, a fighter still to take up a bow or a caster remembers the way back
-- to cover, meters.
local COVER_FROM, COVER_TO = 7, 20
-- How often an attack under way is looked at, milliseconds; how long a melee charge may take, seconds.
local WATCHED, CHARGE = 250, 3
-- Attacks refused as unready in a row before the monster is left alone.
local UNREADY = 8
-- Moments waited, milliseconds: for an answer or a swing under way; after a failed attack; for the
-- character to come to rest and a busy one to finish.
local SHORT, SWING, FAILED, SETTLE, BUSY = 150, 100, 500, 700, 750

-- One fighting step on `target`: into combat, close in if needed, one attack.
function hunt.step(target, reason, defending)
	-- A long search may have yielded while a stop, a pause or a kill arrived.
	task.checkpoint()
	if not run.active() or game.world:get(target.id) == nil
		or not S.get("EnableCombat") or not domains.can("combat") then
		return
	end
	local distance = target:distance()
	if not distance or distance > targets.engage_distance()
		or not targets.eligible(target, distance, S.metres("AttackMinimumDistance"), game.player.position) then
		return
	end
	run.set_state("Fighting")
	if not targets.fight_with(target.id) then
		feedback.stop_repeat()
		targets.set_current({ id = target.id, name = target.name, since = os.clock(), taken_at = targets.damage_taken_total() })
		run.note("target %s (%.1f m)", target.name, target:distance() or -1)
		-- Ask about the chosen monster, without delaying the attack or
		-- spending the appraisal allowance on the rest of the room.
		if targets.by_threat() then monsters.maxhp(target) end
	end
	local focus = targets.current()
	focus.reason = reason
	local row = monsters.match(target, metas.state())
	if os.clock() - focus.since > S.get("GiveUpSeconds") then
		feedback.stop()
		targets.blacklist(target.id, target.name, string.format("not killed in %d s", S.get("GiveUpSeconds")))
		return
	end
	-- The health tracker: a target whose health has not changed in GhostDeleteHPTrackerSeconds
	-- of fighting it is a ghost.
	if S.get("DeleteGhostMonstersByHPTracker") then
		local h = target:health()
		local f = h and h.fraction
		if focus.hp_at == nil or f ~= focus.hp then
			focus.hp, focus.hp_at = f, os.clock()
		elseif os.clock() - focus.hp_at > S.get("GhostDeleteHPTrackerSeconds") then
			feedback.stop()
			targets.ghost(target.id, target.name,
				string.format("its health has not changed in %d s of fighting", S.get("GhostDeleteHPTrackerSeconds")))
			return
		end
	end
	local d = target:distance() or 0
	-- Within the attack distance, and in a straight line of sight, the attack is made at once: a
	-- melee attack's last steps are the server's (it moves the character into reach). Further
	-- off, in approach distance, or with a wall between (what a bolt or an arrow would hit), the
	-- character walks to the monster first, along the client's route round walls and through
	-- doors, a corner a step. One no route reaches is left alone a while. A wall or a ledge
	-- counts within melee distance too: the server's charge at a monster a step away across one
	-- goes the long way round and gives up ("You charged too far!"). Walked right up to it once
	-- and still out of sight, the monster is attacked: the charge decides. Someone standing across
	-- the line beyond melee distance (a townsperson the charge would run into) is walked round
	-- first, as a wall is.
	local style = gear.style()
	if (style == "drain" or row.damage == "drain") and not target:health() and not target.appraised then
		-- Ask once for the starting health before choosing a percentage drain.
		-- A server that does not disclose it must not hold the fight up.
		if not focus.health_checked then
			focus.health_checked = os.clock()
			monsters.maxhp(target)
		end
		if os.clock() - focus.health_checked < HEALTH_WAIT then task.sleep(SWING) return end
	end
	local preset = style ~= "auto" and (row.weapon or "") == ""
	local weapon_name, weapon_id
	if not preset then
		weapon_name, weapon_id = arms.for_target(target, row)
		if not hunt.fighting(target) then return end
	end
	local held = arms.wielded()
	-- When combat starts mid-patrol, measure reach with the chosen
	-- caster or launcher before walking any closer.
	if preset and gear.ranged(style) and (not held or not gear.matches(held, style)) then
		if d > COVER_FROM and d <= COVER_TO and not focus.ranged then focus.watch = retreat.watch(parts.engine) end
		held = gear.equip(parts.engine, style)
		if not held or not hunt.fighting(target) or gear.style() ~= style then return end
		d = target:distance()
		if not d or d > targets.engage_distance() then return end
	end
	local reach = math.max(S.metres("AttackDistance"), targets.MELEE)
	if held and ((preset and gear.matches(held, style)) or (not preset and (not weapon_id or held.id == weapon_id)
		and (not weapon_name or weapon_name == "" or string.lower(weapon_name) == string.lower(held.name or "")))) then
		reach = hunt.firing_range(target, row, d, held, reach)
		if not reach then task.sleep(SHORT) return end
	end
	local close = d <= targets.AT_HAND
	if focus.charge_failed and not close then reach = targets.AT_HAND end
	local walk_first = d > reach or (not targets.in_sight(target) and not (close and focus.walked_up))
		or (d > targets.MELEE and hunt.in_the_way(target) ~= nil)
	task.checkpoint()
	if not hunt.fighting(target) then return end
	if walk_first then
		if defending then return "out of reach" end
		focus.reason = "approaching"
		if avoid_drop(target) then return end
		if close then
			focus.walked_up = true
		end
		focus.pursuing = track.route()
		local ok, why = parts.walk.approach(target, math.max(reach - 1, targets.MELEE), function()
			return urgent(target)
		end, true)
		-- Interrupted (the server moved the character, say) is tried again at the next step.
		if not ok and why ~= "walking" and why ~= "stopped" and why ~= "target_gone" and why ~= "interrupted" then
			if why == "stuck" then
				retreat.unstick(parts.engine)
			end
			targets.blacklist(target.id, target.name, "cannot reach it: " .. tostring(why))
		end
		return
	end
	if retreat.before_shot(parts.engine, reach, run.set_state, d) then return end
	if d > targets.attack_distance() then focus.reason = "clear shot" end
	-- VTank's SwitchWandsToDebuff: a monster the row fights with a weapon is debuffed with a
	-- caster first (CasterWeapon, else the first in the pack); the weapon is taken up again after.
	if S.get("SwitchWandsToDebuff") and (held == nil or held.class ~= "WandStaffOrb") and not arms.caster_named(weapon_name)
		and (casting.due_debuff(target, row) ~= nil or casting.debuff_first(target, row) ~= nil) then
		if arms.ready_magic() then
			casting.debuff_cast(target, row)
			return
		end
	end
	if preset and (not held or not gear.matches(held, style)) then
		if not gear.equip(parts.engine, style) then return end
	elseif weapon_name ~= nil and weapon_name ~= "" and not arms.take_up(weapon_name, weapon_id) then
		run.note_once(S.gear_revision, string.format("no %s to fight %s with", weapon_name, target.name))
	end
	local weapon = arms.wielded()
	if (not weapon or weapon.class == "MeleeWeapon") and avoid_drop(target) then return end
	if weapon ~= nil and weapon.class == "MeleeWeapon" then
		if not gear.offhand(parts.engine, weapon, row, arms.offhand_missing()) then return end
	end
	-- Check before changing stance. With an empty launcher the server can refuse to
	-- enter missile combat, leaving no opportunity to ready a weapon after the change.
	if weapon and weapon.class == "MissileWeapon" and not arms.is_grenade(weapon) and not arms.ready_ammo() then
		arms.no_supplies(row, "out of ammunition", nil, weapon)
		return
	end
	if not into_combat() then return end
	if weapon ~= nil and weapon.class == "WandStaffOrb" then
		casting.step(target, row)
		return
	end
	-- A row marked for rings, fought with a weapon: a grenade from the Consumables list, thrown
	-- when the crowd a ring would be cast for is about.
	if casting.ring_wanted(row) then
		local g = arms.grenade_for(row)
		if g ~= nil then
			throw_grenade(g, target)
			return
		end
	end
	if row.attack == false then
		-- Debuff only, and no caster held: nothing to do to it with this weapon.
		targets.blacklist(target.id, target.name, "set to debuff only, and no caster is held")
		return
	end
	if not run.going() or not targets.fight_with(target.id) then
		return
	end
	local power = arms.swing_power(weapon, row)
	local id = weapon and weapon.id
	local height, by_armor = monsters.aim(target)
	focus.aim = by_armor and (height .. " by armor") or height
	focus.missile = weapon and weapon.class == "MissileWeapon"
	focus.accuracy = focus.missile and math.round(power * 100) or nil
	if feedback.continuing(target.id, id, power, height) then
		kills.continue_attack(target)
		task.sleep(SWING)
		return
	end
	feedback.stop_repeat()
	kills.attack(run.tally(), target, weapon and weapon.name or "Unarmed")
	focus.ranged, focus.impact = focus.missile, nil
	local request = combat.attack(target, { power = power, height = height })
	local began = os.clock()
	focus.engaged = true
	local cancel = parts.walk.watch_action(WATCHED, function()
		if urgent(target) then return true end
		if not arms.missile() and os.clock() - began >= CHARGE and S.get("EnableNav") and domains.can("nav")
			and (target:distance() or 0) > targets.AT_HAND then
			focus.charge_failed = true
			return true
		end
		return false
	end, feedback.stop)
	local ok, why = pawait(request)
	cancel()
	if not run.going() then return end
	if not ok and why == "refused (0x001D)" then
		-- The character is busy. This says nothing about the target's reachability.
		-- Give the current action time to finish and recheck vitals before trying again.
		task.sleep(BUSY)
		return
	end
	if not ok and why ~= "stopped" then
		run.note("attack on %s: %s", target.name, tostring(why))
	end
	if not targets.fight_with(target.id) then return end
	if not ok and why ~= "stopped" then
		-- The client sends an attack only from the ready position: a character still moving (a
		-- leg of the route just stopped, a turn) has it dropped. It stops and settles first; only
		-- a run of these leaves the monster alone.
		if why == "refused by the client" then
			nav.stop()
			focus.unready = (focus.unready or 0) + 1
			if focus.unready >= UNREADY then
				targets.blacklist(target.id, target.name, "the client will not attack it")
			end
			task.sleep(SETTLE)
			return
		end
		-- A monster the attacks keep failing on (out of reach, behind a wall) is left alone a while.
		focus.failed = (focus.failed or 0) + 1
		-- An attack that times out never reached the monster (the server could not walk to it):
		-- it is out of reach from here. Other failures get BlacklistMonsterAttemptCount tries.
		if why == "timeout" or focus.failed >= S.get("BlacklistMonsterAttemptCount") then
			targets.blacklist(target.id, target.name, why == "timeout" and "out of reach" or "attacks keep failing")
		end
		task.sleep(FAILED)
	elseif ok then
		-- With repeating attacks off a successful swing also ends with ActionCancelled.
		-- Only an actual refusal, disappearance or health change tells us to move on.
		focus.failed, focus.unready = 0, 0
		feedback.started(target.id, id, power, height, why)
		if arms.missile() then
			casting.jiggle(target)
		end
	end
end

-- The furthest a melee fighter on an errand goes to meet an attacker, meters.
local MEET = 8

-- Answer direct attacks during errands. A melee charge at a known
-- attacker can cover a few steps, never a long chase or a detour.
function hunt.defense_range()
	local weapon = arms.wielded()
	local ranged = weapon and (weapon.class == "WandStaffOrb" or weapon.class == "MissileWeapon")
	if ranged and recovery.corpse() and recovery.corpse().killer and not bb.trip() and not parts.refill.trip()
		and targets.by_threat() and S.get("UseRangedReach") then return targets.engage_distance() end
	return ranged and targets.attack_distance() or math.min(MEET, targets.attack_distance())
end

function hunt.defend_trip(allowed, buffs)
	if allowed then
		local target, reason = targets.choose(hunt.defense_range(), false, nil, true)
		if target then
			if buffs and domains.can("nav") then bb.step(true) end
			if hunt.step(target, reason, true) ~= "out of reach" then return true end
		end
	end
	feedback.stop_repeat()
	targets.set_current(nil)
	return false
end

-- Step: the monster to fight picked, and fought before any looting when it is at hand.
function hunt.at_hand(now)
	now.reach = targets.attack_distance()
	if not now.nearby or not now.allowed then return false end
	now.target, now.reason, now.distance = targets.choose(nil, false, now.reach)
	if not run.going() then return true end
	if not now.target or now.distance > now.reach then return false end
	hunt.step(now.target, now.reason)
	return true
end

-- Step: one further off gone to, once the loot is done.
function hunt.further_off(now)
	if not now.target then return false end
	hunt.step(now.target, now.reason)
	return true
end

return hunt
