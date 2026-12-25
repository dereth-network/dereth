-- Healing, and stamina and mana brought back by what the pack and the spell book offer (see
-- recharge.lua); resting is in rest.lua.

local parts = require("parts")
local run = require("run")
local domains = require("domains")
local vitals = require("vitals")
local recovery = require("recovery")
local targets = require("targets")
local arms = require("arms")
local hunt = require("hunt")
local S = require("settings")
local recharge = require("recharge")
local bb = require("buffbot")
local feedback = require("feedback")

local healing = {}
parts.healing = healing

local state = {
	heal_marks = {}, -- the last heals: { at, before (health's share before it) }, oldest first
	last_heal = nil, -- when healing was last tried
}

function healing.marks() return state.heal_marks end
function healing.last_heal() return state.last_heal end

-- Health is critical under this share: the emergency ways of healing are open then.
local CRITICAL = 0.15

function healing.can_heal(save_items)
	local h = vitals.share("health")
	return recharge.can("health", vitals.stance(), h ~= nil and h < CRITICAL, save_items)
end

-- Above the combat mark the character is healed when what it has left is under this many blows.
local BLOWS = 2.25
-- Hit without landing a spell, it is healed to the idle mark this often, seconds.
local RESISTED_AGAIN = 6
-- Healed this lately (seconds), against blows that take this share of its health, it strikes back first
-- while what it has left is over this many of them.
local JUST_HEALED, HEAVY_BLOW, STRIKE_BACK = 3, 0.2, 1.1
-- The share of its health a blow takes for the same on an errand.
local HEAVY_ERRAND = 0.3
-- What it has left, in blows, to risk a shot at the monster in front of it.
local SHOOT_BACK = 1.4
-- When healing does not keep up, it fights on above this share of its health, with this much more left
-- than the blows of the last moments took.
local FIGHTS_ON, OUTLASTS = 0.3, 1.4

-- Whether the character is to be healed before anything else: below the combat mark, or below the
-- idle one and close to falling to the blows it is taking.
function healing.needed()
	local low = recharge.low("health", "Recharge-Norm-HitP")
	local hit = not low and feedback.pressure()
	if hit and hit > 0 and S.get("Recharge-Norm-HitP") > 0 then
		-- A cast or kit can take more than one swing. Allow two more
		-- blows or bursts and a small margin. If we keep getting hit
		-- without landing spells, use the idle mark once before retrying.
		local h = game.player.health
		local recover = feedback.resisting(targets.current()) and (not state.last_heal or os.clock() - state.last_heal > RESISTED_AGAIN)
		low = h and h.current and h.max and h.current < h.max * S.share("Recharge-NoTarg-HitP")
			and (recover or h.current < BLOWS * hit)
		-- Against a heavy hitter a series of small potions can use the
		-- entire interval between shots. Once back above the normal heal
		-- mark with room for another hit, give a direct counterattack time.
		local last = state.heal_marks[#state.heal_marks]
		if low and last and os.clock() - last.at < JUST_HEALED and hit >= h.max * HEAVY_BLOW
			and h.current > hit * STRIKE_BACK and not arms.disarmed() and S.get("EnableCombat") and domains.can("combat") then
			if (bb.trip() or parts.refill.trip() or recovery.corpse()) and hit >= h.max * HEAVY_ERRAND
				and targets.choose(hunt.defense_range(), true, nil, true) then return false end
			-- On patrol, only risk the shot against the attacker in front of
			-- us, at the regular health mark with a margin for another blow.
			local focus = targets.current()
			if focus and focus.ranged and focus.impact and h.current > hit * SHOOT_BACK
				and feedback.struck_by(focus.name) and not feedback.resisting(focus) then
				local target = targets.choose(targets.attack_distance(), false)
				if target and feedback.finish(focus, target, true)
					and (target:distance() or math.huge) <= targets.AT_HAND and targets.in_sight(target) then
					return false
				end
			end
		end
	end
	-- Drinking as fast as the blows take it back away: the fight is what ends the blows, so it is
	-- fought on rather than every turn spent on another potion.
	if low and healing.losing_ground() and (vitals.share("health") or 0) > FIGHTS_ON and not arms.disarmed() and targets.close() then
		local h = game.player.health
		local _, burst = feedback.damage()
		if h and h.current and h.current > burst * OUTLASTS then return false end
	end
	return low and domains.can("heal") and healing.can_heal()
end

function healing.forget()
	state.heal_marks = {}
	state.last_heal = nil
end

-- Healing loses ground when this many heals within this long of each other, the last this lately
-- (seconds), brought health up by at most this share.
local HEALS, HEALS_WITHIN, HEALS_LATELY, GAINED = 3, 15, 30, 0.05

-- Whether the blows take away what the last few heals gave.
function healing.losing_ground()
	local m = state.heal_marks
	if #m < HEALS then return false end
	local first, last = m[#m - HEALS + 1], m[#m]
	return last.at - first.at <= HEALS_WITHIN and os.clock() - last.at <= HEALS_LATELY
		and (vitals.share("health") or 1) <= first.before + GAINED
end

-- How many tries at healing a turn takes, and how many heals are remembered.
local TRIES, REMEMBERED = 3, 8
-- Moments waited, milliseconds: for a swing to end, for a busy character, and after a heal that failed.
local SWING_ENDS, BUSY, HEAL_AGAIN = 300, 400, 500

-- Heal up to `to` (a share) by VTank's list for health: a few tries at most, so a failed heal does
-- not empty the kit.
function healing.heal_to(to, save_items)
	if not recharge.active() then return end
	run.set_state("Healing")
	-- A kit is not used while a swing is under way.
	if combat.fighting() then
		feedback.stop()
		task.sleep(SWING_ENDS)
	end
	local tries = 0
	while not run.died_at() and run.active() and (vitals.share("health") or 1) < to and tries < TRIES do
		tries = tries + 1
		local before = vitals.share("health") or 0
		local ok, line, missing = recharge.step("health", vitals.stance(), before < CRITICAL, save_items)
		if run.died_at() or not run.active() then return end
		if line == nil then
			break
		end
		if ok then
			run.count("heals")
			table.insert(state.heal_marks, { at = os.clock(), before = before })
			if #state.heal_marks > REMEMBERED then table.remove(state.heal_marks, 1) end
			run.note("healed %d%% -> %d%% (%s)", math.floor(before * 100), math.floor((vitals.share("health") or 0) * 100), line)
		else
			run.note("heal failed: %s", line)
			local busy = string.find(line, "0x001D", 1, true) ~= nil
			if busy then
				-- "You're too busy": a swing or a motion is still under way. Stop it and try
				-- again at once rather than go back to the fight unhealed.
				feedback.stop()
				task.sleep(BUSY)
			elseif not missing then
				task.sleep(HEAL_AGAIN)
			end
			if busy then continue end
		end
		-- In combat reassess the danger after each heal. Between fights
		-- finish topping off before pulling another monster.
		if targets.close() or os.clock() - (vitals.hurt_at() or -vitals.QUIET) < vitals.QUIET then break end
	end
	state.last_heal = os.clock()
end

-- How far past the combat mark a heal in a fight goes, a share.
local PAST_MARK = 0.1

-- Heal in a fight: past the combat mark, to the idle one where that is higher.
function healing.heal_now()
	healing.heal_to(math.max(S.share("Recharge-Norm-HitP") + PAST_MARK, S.share("Recharge-NoTarg-HitP")))
end

-- Stamina is spent under this share; it comes before health above this share of it, with this many more
-- blows left.
local SPENT, HEALTH_ENOUGH, BLOW_LEFT = 0.05, 0.30, 1.25

-- An exhausted defender can lose the ability to evade the next hit.
-- Leave critical health first, including while an appraisal is pending.
function healing.stamina_first()
	return run.tally().defended_at and os.clock() - run.tally().defended_at < vitals.QUIET
		and (vitals.share("stamina") or 1) <= SPENT and (vitals.share("health") or 0) >= HEALTH_ENOUGH
		and (game.player.health.current or 0) > feedback.pressure() * BLOW_LEFT
end

-- A way of recharging that failed is given a moment before the next, milliseconds.
local RECHARGE_AGAIN = 1000

-- Bring `vital` (stamina or mana) up when it is under the setting `mark`, one way at a time;
-- `still_needed(way)` asked again once the way is chosen. Answers true when it did something.
function healing.restore(vital, mark, save_items, still_needed)
	if not recharge.low(vital, mark) then return false end
	local health = vitals.share("health")
	local way = recharge.choose(vital, vitals.stance(), false, save_items)
	-- An appraisal can outlive the run or the need for that potion.
	if not recharge.active() then return true end
	if not way or not recharge.low(vital, mark) or (still_needed and not still_needed(way)) then return false end
	if health and (vitals.share("health") or 0) < health and recharge.low("health", "Recharge-Norm-HitP") then return true end
	run.set_state("Recharging")
	local ok, line = recharge.apply(vital, way)
	-- This dose may have reached the refill point since the last pack scan.
	if ok and way.kind == "food" then parts.refill.count_again() end
	if not line then return true end
	run.note("%s", line)
	if ok then
		run.count("recharges")
	else
		task.sleep(RECHARGE_AGAIN)
	end
	return true
end

-- Step: the last of the stamina brought back under attack, before health.
function healing.stamina_under_attack()
	return healing.stamina_first() and domains.can("heal")
		and healing.restore("stamina", "Recharge-Norm-Stam", false, healing.stamina_first)
end

-- Step: healed when health is low.
function healing.heal()
	if not healing.needed() then return false end
	-- Healing can take several turns while a bot is still casting.
	if bb.trip() and domains.can("nav") then bb.step(true) end
	healing.heal_now()
	return true
end

-- Step: with a monster near, mana and stamina kept above the combat marks.
function healing.restore_near_monsters(now)
	return now.nearby and domains.can("heal")
		and (healing.restore("mana", "Recharge-Norm-Mana") or healing.restore("stamina", "Recharge-Norm-Stam"))
end

-- Step: with none near, mana and stamina brought up to the idle marks.
function healing.restore_idle(now)
	return not now.nearby and domains.can("heal")
		and ((not now.moving_with_mana and healing.restore("mana", "Recharge-NoTarg-Mana", now.save_items))
			or healing.restore("stamina", "Recharge-NoTarg-Stam", now.save_items))
end

-- How long after a heal health is topped off again, seconds.
local TOP_OFF_AGAIN = 5

-- Step: nothing to fight, health topped off.
function healing.top_off(now)
	local h = vitals.share("health")
	if h == nil or h >= S.share("Recharge-NoTarg-HitP") or not domains.can("heal")
		or state.last_heal ~= nil and os.clock() - state.last_heal <= TOP_OFF_AGAIN or not healing.can_heal(now.save_items) then
		return false
	end
	healing.heal_to(S.share("Recharge-NoTarg-HitP"), now.save_items)
	return true
end

return healing
