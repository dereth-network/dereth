-- Resting: when a stop is needed to recover, and the stop itself, sitting where it is safe.

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local domains = require("domains")
local vitals = require("vitals")
local track = require("track")
local recovery = require("recovery")
local targets = require("targets")
local arms = require("arms")
local casting = require("casting")
local journey = require("journey")
local healing = require("healing")
local S = require("settings")
local buffs = require("buffs")
local feedback = require("feedback")
local retreat = require("retreat")
local recharge = require("recharge")
local bb = require("buffbot")
local gear = require("gear")

local rest = {}
parts.rest = rest

local state = {
	rest_detail = nil, -- how the rest under way is going, for the window
}

function rest.detail() return state.rest_detail end

-- A patrol goes on above this share of the idle mana mark, with the mana for this many attacks.
local PATROL_MANA, PATROL_ATTACKS = 0.75, 3

-- Mana comes back while running. Leave enough for three ordinary
-- attacks and the combat mark. Once a rest starts it still tops up to
-- the full idle mark, so a short fight won't cause another stop.
function rest.mana_for_patrol()
	local m, level = game.player.mana, vitals.share("mana")
	return level and level >= math.max(S.share("Recharge-Norm-Mana"), S.share("Recharge-NoTarg-Mana") * PATROL_MANA)
		and m.current >= (casting.attack_mana() or 0) * PATROL_ATTACKS
end

-- Weapon users can recover mana on the move. A caster still needs a reserve for the next room.
function rest.weapon_hunt()
	local style = gear.style()
	local hand = style == "auto" and arms.wielded()
	return not gear.magic[style] and (style ~= "auto" or arms.put_away() ~= nil or (hand and hand.class ~= "WandStaffOrb"))
end

-- Whether a patrol is held up for mana, so no new chase is begun.
function rest.recovering_mana()
	if not track.route() or track.done() or parts.refill.trip() or bb.trip() or recovery.corpse() or journey.hunt_due() or run.buff_only()
		or not S.get("EnableNav") or not S.get("RestWhenIdle") or S.get("Consumables") ~= ""
		or (vitals.share("mana") or 1) >= S.share("Recharge-NoTarg-Mana") then return false end
	return (run.state() == "Resting" or not rest.mana_for_patrol()) and not rest.weapon_hunt()
end

-- With no monster near: stamina or mana under the top-off marks, to be waited back up.
function rest.needed(stamina_only)
	if not S.get("RestWhenIdle") then
		return false
	end
	local s, m = vitals.share("stamina"), vitals.share("mana")
	return (s ~= nil and s < S.share("Recharge-NoTarg-Stam"))
		or (not stamina_only and m ~= nil and m < S.share("Recharge-NoTarg-Mana"))
end

-- Under this share of health the character sits only after a longer quiet, seconds.
local BADLY_HURT, LONG_QUIET = 0.5, 10
-- How far round and how many monsters are looked at before sitting; how near one keeps the character on
-- its feet, meters; and after how long in its sight it is taken not to be coming, seconds.
local AROUND, AROUND_MOST, TOO_NEAR, NOT_COMING = 25, 8, 10, 30

-- Sitting speeds up health and stamina recovery but costs defense.
-- Count even ignored monsters beyond the edge of a short pull range.
-- `anywhere`: away from the hunt (in town after a death), where no route is needed to sit.
function rest.can_sit(health_mark, resting_for, anywhere)
	if not nav.sit or not host.has("nav.sit") or not S.get("SitWhenSafe")
		or not S.get("RestWhenIdle") or domains.missing("nav") or run.died_at() then return false, "Resting standing up" end
	if not anywhere and (not S.get("EnableNav") or not track.route() or track.done()
		or parts.refill.trip() or bb.trip() or recovery.corpse() or journey.hunt_due()) then return false, "Resting standing up" end
	if (game.player.combat_mode or 1) > 1 then return false, "Leaving combat" end
	if not vitals.quiet() then return false, "Waiting for a quiet moment" end
	local h = vitals.share("health")
	if not h then return false, "Standing at low health" end
	-- Badly hurt, sitting is still the fastest way back, but only with nothing about at all:
	-- a longer quiet and a wider look.
	local low = h < BADLY_HURT
	if low and not vitals.quiet(LONG_QUIET) then return false, "Waiting for a quiet moment" end
	if h >= (health_mark or 0) and (vitals.share("stamina") or 1) >= S.share("Recharge-NoTarg-Stam") then
		return false, "Recovering mana"
	end
	-- Sitting changes nothing a monster notices; it costs defense against the first blow, and a
	-- blow stands the character up. So only a monster that could come at it soon keeps it on its
	-- feet: one close by, or one nearer that can see it. One that has stood off in another
	-- room, or across a hall without coming, is no reason to recover at a walk.
	local nearby = game.world:find({ monster = true, within = AROUND, limit = AROUND_MOST, sort = "distance" })
	for i, o in ipairs(nearby) do
		local owner = people.owner(o)
		if i == AROUND_MOST or not owner or owner ~= game.player.id then
			local hp = o:health()
			local alive = not hp or hp.fraction ~= 0
			-- Half a minute in its sight without it coming: it is not coming.
			local waited = (resting_for or 0) > NOT_COMING
			if alive and ((o:distance() or 0) <= TOO_NEAR or (not waited and nav.sight(o) ~= false)) then
				return false, "Standing near a monster"
			end
		end
	end
	return true, "Sitting to recover"
end

-- How often a rest is looked at for an errand come due, seconds.
local ERRAND_AGAIN = 2
-- Cover is looked for when health is this far under its mark, a share.
local WORTH_COVER = 0.05
-- The longest a rest takes, with nothing to heal with and otherwise, seconds.
local LONGEST_UNHEALED, LONGEST = 600, 120
-- How often a rest is looked at sitting and standing, milliseconds.
local SITTING, STANDING = 200, 1000

-- Recover before another pull. Even an attack dodged from outside
-- melee range interrupts the rest.
function rest.step(mana_needed, stamina_only, health_mark, anywhere, seconds)
	local started, health = os.clock(), vitals.share("health")
	local trip, visit = parts.refill.trip(), bb.trip()
	-- A rest can outlast the remaining protection. Once well enough
	-- to travel, take a due supply or buff trip and finish resting there.
	local next_check = started
	local function errand()
		if anywhere or trip or visit or mana_needed or os.clock() < next_check then return false end
		next_check = os.clock() + ERRAND_AGAIN
		if (vitals.share("health") or 0) < S.share("Recharge-Norm-HitP")
			or (vitals.share("stamina") or 0) < S.share("Recharge-Norm-Stam") then return false end
		-- At a break before a distant pull, take a due refill before
		-- sitting. The trip itself gives stamina time to come back.
		if health_mark == 0 then return parts.refill.before_pull() and parts.refill.restock() end
		-- In an empty room the fresh count can arrive after the vital
		-- update, while an idle rest is already in progress.
		if parts.refill.due() and not targets.near() and parts.refill.restock() then return true end
		if not health_mark or not run.active() or parts.refill.trip() or bb.trip() or recovery.corpse() or run.buff_only() or run.trip_only() or run.btrip_only()
			or not S.get("EnableNav") or domains.missing("nav") or not vitals.quiet() then return false end
		local why = bb.due()
		if why and not targets.near() then
			bb.start(why)
			return bb.trip() ~= nil
		end
		return false
	end
	if errand() or not run.active() then return end
	local low_mana = not stamina_only and not rest.weapon_hunt() and not rest.mana_for_patrol()
	if not anywhere and (low_mana or (health_mark or 0) - (health or 1) >= WORTH_COVER)
		and retreat.before_rest(parts.engine, vitals.last_threat(), run.set_state) then return end
	run.set_state("Resting")
	state.rest_detail = nil
	targets.set_current(nil)
	run.count("rests")
	run.note("resting at %s", vitals.text())
	nav.stop()
	if (game.player.combat_mode or 1) > 1 and domains.can("combat") then
		pawait(combat.set_mode("peace"))
	end
	local seat, tried
	-- Rest only brings health back without a kit or a potion, and slowly: take the time it needs.
	local longest = (health_mark or 0) > 0 and not healing.can_heal() and LONGEST_UNHEALED or LONGEST
	if seconds then longest = math.min(seconds, longest) end
	while run.active() and not run.died_at() and os.clock() - started < longest do
		-- A hit can arrive from outside the search radius, even while
		-- changing stance. Reassess before waiting for stamina or mana.
		if health and (vitals.share("health") or 0) < health and recharge.low("health", "Recharge-Norm-HitP") then break end
		if vitals.last_threat() >= started or (not mana_needed and not S.get("RestWhenIdle")) then break end
		if targets.near(health_mark and targets.attack_distance() or nil) then break end
		if parts.refill.trip() ~= trip or bb.trip() ~= visit or errand() then break end
		local s, m = vitals.share("stamina") or 1, vitals.share("mana") or 1
		local mana = game.player.mana
		local enough = not mana_needed or not mana or mana.current >= math.min(mana_needed, mana.max)
		if enough and (vitals.share("health") or 1) >= (health_mark or 0)
			and s >= S.share("Recharge-NoTarg-Stam") and (stamina_only or m >= S.share("Recharge-NoTarg-Mana")) then
			break
		end
		-- Once the player takes over, leave the rest of this stop to them.
		if seat and seat.state ~= "pending" then
			seat = nil
			state.rest_detail = "Sitting interrupted"
		end
		if seat or not tried then
			local safe, detail = rest.can_sit(health_mark, os.clock() - started, anywhere)
			state.rest_detail = detail
			if safe and not tried then
				seat, tried = nav.sit(), true
				run.note("sitting to recover")
			elseif not safe and seat then
				nav.stop(seat)
				seat = nil
			end
		end
		task.sleep(seat and SITTING or STANDING)
	end
	if seat then nav.stop(seat) end
	state.rest_detail = nil
	run.note("rested to %s", vitals.text())
end

-- Before the walk back from the buffbot: hurt with nothing to heal with, rested where it stands
-- (beside the bot, away from the fight). Answers whether it rested.
function rest.before_return()
	local h, mark = vitals.share("health"), S.share("Recharge-NoTarg-HitP")
	if not (h and h > 0 and h < mark) or healing.can_heal() or not S.get("RestWhenIdle") or targets.near() then return false end
	rest.step(nil, true, mark, true)
	return true
end

-- Whether the run is at its hunt, on no trip and with no corpse to go back to.
local function no_errand()
	return not parts.refill.trip() and not bb.trip() and not recovery.corpse()
end

-- Step: a distant monster is a possible next pull. Between fights, use
-- spare doses from a standing order or recover stamina naturally.
function rest.before_pull(now)
	if not (now.allowed and now.nearby and not targets.current()
		and S.get("RestWhenIdle") and no_errand() and not journey.hunt_due()
		and (vitals.share("stamina") or 1) < S.share("Recharge-NoTarg-Stam")
		and vitals.quiet() and not targets.close()) then return false end
	if not parts.refill.ordered_stamina() then rest.step(nil, true, 0) end
	return true
end

-- Step: badly hurt with nothing to heal with, at the hunt: resting there is slow and the next monster
-- finds the character sitting. With a buffbot set, recover beside it instead; a monster farther
-- off is no reason to stay (the trip fights one at hand first).
function rest.at_buffbot(now)
	if now.allowed and S.get("RestWhenIdle") and no_errand() and not run.trip_only() and not targets.close() then
		local h = vitals.share("health")
		if h and h > 0 and h < S.share("Recharge-Norm-HitP") and bb.buffbot() ~= nil and not healing.can_heal()
			and not journey.away_from_fight() then
			bb.start(string.format("nothing to heal with at %d%% health; recovering there", math.floor(h * 100)))
		end
	end
	return false
end

-- Step: hurt or tired at the hunt, with the fight over: rested before another.
function rest.at_hunt(now)
	if not (now.allowed and S.get("RestWhenIdle") and no_errand()) then return false end
	local h = vitals.share("health")
	local normal, idle = S.share("Recharge-Norm-HitP"), S.share("Recharge-NoTarg-HitP")
	local hurt = h and h > 0 and h < math.max(normal, idle)
	local tired = now.nearby and (vitals.share("stamina") or 1) < S.share("Recharge-Norm-Stam")
	if not (hurt or tired) or now.nearby and (not vitals.quiet() or targets.close()) then return false end
	-- Without healing, wait for the idle mark. With only emergency
	-- supplies left, recover halfway from the combat mark to idle
	-- before walking into another fight.
	local goal = 0
	if hurt then
		if h < normal or not healing.can_heal() then
			goal = math.max(normal, idle)
		elseif h < (normal + idle) / 2 and not journey.hunt_due()
			and S.get("EnableNav") and track.route() and not track.done() and S.get("Consumables") == "" then
			if domains.can("heal") and healing.can_heal(true) then
				healing.heal_to(idle, true)
				return true
			end
			goal = (normal + idle) / 2
		end
	end
	if goal <= 0 and not tired then return false end
	rest.step(nil, true, goal)
	return true
end

-- How long is left to reach the corpse when a rest comes first, seconds; and how near the corpse the
-- character takes what it can without one, meters.
local FOR_THE_WALK, AT_CORPSE = 300, 3

-- Step: away from the hunt (back from a death, from the buffbot) and hurt with nothing to heal with:
-- recovered here, out of the fight's way, before walking back into it.
function rest.away_from_hunt(now)
	if now.nearby or bb.trip() ~= nil or parts.refill.trip() ~= nil or not S.get("RestWhenIdle") or not S.get("EnableCombat")
		or run.paused() then return false end
	local h, mark = vitals.share("health"), S.share("Recharge-NoTarg-HitP")
	local c = recovery.corpse()
	if not (h and h > 0 and (h < mark or c and h < S.share("Recharge-Norm-HitP"))) or healing.can_heal() then return false end
	local away, seconds = journey.away_from_fight()
	if c then
		-- Leave time to reach the body. On quiet ground
		-- inside its landblock recover only to the combat mark. Take
		-- gear already within reach before resting.
		seconds = recovery.TIMEOUT - (os.time() - (c.died or os.time())) - FOR_THE_WALK
		if not away and (places.metres_3d(c.at) or 0) > AT_CORPSE then
			away, mark = true, S.share("Recharge-Norm-HitP")
		end
	end
	if not away or h >= mark or seconds and seconds <= 0 then return false end
	rest.step(nil, true, mark, true, seconds)
	return true
end

-- Step: hurt with nothing to heal with: a monster not after the character is not pulled until
-- it has recovered (the rest breaks for one that comes close or strikes).
function rest.before_target(now)
	if not now.target then return false end
	local h, mark = vitals.share("health"), S.share("Recharge-NoTarg-HitP")
	if h and h > 0 and h < mark and S.get("RestWhenIdle") and not feedback.threat(now.target.id)
		and (now.distance or 0) > now.reach and not healing.can_heal() then
		rest.step(nil, true, mark)
		return true
	end
	return false
end

-- Step: what the idle steps after it go by, on a patrol under way.
function rest.look_ahead(now)
	-- A hunter using a weapon can continue the patrol while mana returns for a
	-- routine buff. Keep enough stamina to fight. Casters need both before moving.
	local moving = S.get("EnableNav") and track.route() and not track.done() and domains.can("nav") and not buffs.forcing()
	now.weapon_hunt = moving and rest.weapon_hunt()
	-- Let the idle rest cover an uneventful patrol stop. Explicit
	-- consumables and the normal in-combat thresholds still apply.
	now.save_items = moving and not now.nearby and S.get("RestWhenIdle")
		and S.get("Consumables") == ""
	now.moving_with_mana = now.weapon_hunt or (now.save_items and rest.mana_for_patrol())
	return false
end

-- Step: nothing to fight or keep up: rested when stamina or mana is low.
function rest.idle(now)
	if not rest.needed(now.moving_with_mana) then return false end
	rest.step(nil, now.moving_with_mana)
	return true
end

return rest
