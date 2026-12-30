-- The macro: one loop that, a few times a second, picks the most pressing thing to do and does a step
-- of it. What comes before what is the list `STEPS`, below. Every step is short (one swing, one heal,
-- one corpse, one leg of the route), so a monster that comes near while walking, or health that drops
-- while fighting, is answered at the next one; a leg of the route is stopped as soon as something more
-- pressing appears.
--
-- This file starts, pauses and stops a run and keeps its loop. What a step does is in the modules, each
-- with its state in one table at its top, which others read and change by its functions:
--
--   run        whether a run is on, what it says it is doing, its tally and its log
--   domains    what the world lets the macro do unattended
--   vitals     health, stamina and mana, and when the character was last struck
--   places     distances, bearings and floors
--   people     characters by name, and whose pet a monster is
--
--   targets    the monsters about: which to leave alone, which to fight next
--   arms       the weapon, caster, ammunition or grenade for a monster
--   casting    debuffs, rings and attack spells
--   hunt       a fight, a step at a time
--
--   track      the route being walked
--   legs       its legs, one waypoint to the next
--   waypoints  the waypoints that ask for something: a chat line, a jump, a portal, a person, a vendor
--   follow     following a character
--   walk       walking to a place or an object, round walls
--   doors      opening doors, and picking their locks
--   journey    far travel, the place to hunt at and the way back to it
--
--   looting    corpses, and what the loot profile takes from them
--   healing    healing, and stamina and mana from what the pack and the spell book offer
--   rest       resting, and when to
--   buffing    buffs, dispels, and protections for others
--   upkeep     worn items' mana, kits and ammunition made, salvage, the pack in order
--   refill     when supplies are due, and the trip to the vendor
--   recovery   the corpses to go back for
--   death      what a death ends, and taking everything back
--
-- Tank's other files (gear, buffbot, vendor, retreat, …) are handed this one as `E`; what they may call
-- on it is listed at its end.

local parts = require("parts")
local S = require("settings")
local trips = require("trips")
local retreat = require("retreat")
local monsters = require("monsters")
local spells = require("spells")
local buffs = require("buffs")
local recharge = require("recharge")
local vendors = require("vendor")
local fellows = require("fellows")
local pets = require("pets")
local bb = require("buffbot")
local craft = require("craft")
local gear = require("gear")
local metas = require("metas")
local feedback = require("feedback")
local recovery = require("recovery")
local fight = require("dereth.combat")
local kills = require("kills")

local E = {}
parts.engine = E
local run = require("run")
local places = require("places")
local people = require("people")
local domains = require("domains")
local vitals = require("vitals")
local track = require("track")
local targets = require("targets")
local arms = require("arms")
local casting = require("casting")
local hunt = require("hunt")
local walk = require("walk")
local doors = require("doors")
local journey = require("journey")
local follow = require("follow")
local legs = require("legs")
local looting = require("looting")
local healing = require("healing")
local rest = require("rest")
local refill = require("refill")
local death = require("death")
local buffing = require("buffing")
local upkeep = require("upkeep")
fellows.E = E
pets.E = E
gear.E = E
bb.E = E

-- What Tank's other files ask of the modules, or tell them.
craft.note = function(...)
	run.note(...)
end
buffs.note = function(fmt, ...)
	run.log_as("SpellCast", fmt, ...)
end
recharge.ready = arms.ready_magic
recharge.blocked = function() return os.clock() < arms.magic_blocked_until() end
recharge.active = run.active
recharge.stamina_reserve = refill.stamina_reserve

run.reset_tally()
feedback.listen(E, targets.engage_distance)

-- What is looked at all the while, run or no run: the way into each dungeon, and the way a leader goes;
-- how often, milliseconds.
local ENTRANCES_WATCHED, LEADER_WATCHED = 500, 250
task.every(ENTRANCES_WATCHED, journey.watch_entrances)
task.every(LEADER_WATCHED, follow.watch_leader)

-- Another character: what was kept for the last one is let go.
function E.forget_kept_log()
	trips.reset()
	run.forget_log()
	refill.forget()
end

-- An object gone from the world: what is known of it is let go. A monster that was being fought
-- and has gone is a kill once its corpse appears.
function E.object_removed(id)
	feedback.removed(id)
	targets.forget(id)
	walk.forget(id)
	monsters.removed(id)
	kills.removed(id)
end

function E.object_created(id)
	kills.appeared(id)
	local o = game.world:get(id)
	if o and o.class == "Portal" and track.route() and track.route().dungeon then track.route().portals = nil end
	if o ~= nil and o.class == "Corpse" then
		looting.corpse_appeared(o)
	end
end

---------------------------------------------------------------------------------------------------
-- Stopping, pausing and resuming a run.

-- What the plugin bar shows for the Tank: running, paused (stopped by a meta, or a domain it may
-- not automate) or idle.
local shown = nil
function E.show_status()
	local s = journey.going() and "running" or "idle"
	if run.running() then
		s = "running"
		if run.paused() or next(domains.paused()) ~= nil then
			s = "paused"
		end
	end
	if s ~= shown and ui.status ~= nil then
		shown = s
		ui.status(s)
	end
	if E.publish_running ~= nil then
		E.publish_running()
	end
end

function E.stop(why)
	if not run.running() then
		return
	end
	trips.interrupted(E, why == "left the world" and "logged out" or "stopped")
	bb.interrupted()
	run.set_running(false)
	journey.set_hunt_due(false)
	run.tally().ended_at = os.time()
	if journey.hunt_scan() then journey.stop_mapping() end
	run.set_paused(false)
	run.set_why_paused(nil)
	targets.set_current(nil)
	refill.set_trip(nil)
	run.set_trip_only(false)
	bb.set_trip(nil)
	run.set_btrip_only(false)
	arms.set_backup(nil)
	E.show_status()
	run.set_why_stopped(why)
	if E.on_stop then
		E.on_stop()
	end
	run.set_state("Stopped")
	feedback.stop()
	nav.stop()
	run.note("stopped: %s", why)
	run.note("tally: %s", E.tally_text())
	run.save_log()
	-- The weapon put away for spells is taken up again, so the character is left as it was found.
	local weapon = arms.put_away()
	arms.set_put_away(nil)
	if weapon ~= nil and why ~= "left the world" then
		task.spawn(function()
			local ok, err = fight.take_up(game.world:get(weapon.id) or weapon.name)
			run.note(ok and "took up %s again" or "could not take up %s again: %s", weapon.name, tostring(err))
			if ok and arms.missile() then
				arms.ready_ammo()
			end
		end)
	end
end

-- Pause the run (VTank's Run Macro turned off): the macro does nothing until it is resumed, and
-- keeps what the run knows (its tally, the route's place, the monsters left alone, the corpses to
-- loot, a force buff under way), as VTank's switch works as a pause.
function E.pause(why)
	if not run.running() or run.paused() then
		return
	end
	trips.interrupted(E, "paused")
	run.set_paused(true)
	run.set_why_paused(why)
	retreat.clear()
	feedback.stop()
	nav.stop()
	run.set_state("Paused")
	run.note("paused: %s", why)
	E.show_status()
end

-- Resume a paused run where it left off; answers false when there was none to resume.
function E.resume(why)
	if not run.running() or not run.paused() then
		return false
	end
	run.set_paused(false)
	run.set_why_paused(nil)
	arms.set_backup(nil)
	spells.restock()
	recharge.forget()
	arms.set_magic_blocked_until(0)
	run.note("resumed: %s", why)
	E.show_status()
	if E.on_resume then
		E.on_resume()
	end
	return true
end

-- A run shorter than this has no rate yet, seconds.
local RATE_AFTER = 60

-- Include town trips, recalls and pauses in the cost of the hunt.
function E.xp_hour(t)
	local elapsed = (t.ended_at or os.time()) - t.started_at
	if t.xp and elapsed >= RATE_AFTER then return math.floor(t.xp * 3600 / elapsed + 0.5) end
end

function E.tally_text()
	local t = run.tally()
	local rate = E.xp_hour(t)
	local earned = t.xp and string.format(", %d XP", t.xp) or ""
	if rate then earned = earned .. string.format(" (%d XP/h)", rate) end
	return string.format(
		"%d kills, %d deaths, %d corpses recovered, %d corpses looted, %d items kept, %d stuck recoveries, %d waypoints skipped, %d waypoints, %d heals, %d recharges, %d rests, %d given up, %d attacks, %d debuffs, %d buffs; %d vendor trips, %d sold; %d buffbot trips, %d buffs from it; %d pyreals; %s; %d free slots; %.1f min",
		t.kills, t.deaths, t.recovered or 0, t.looted, t.kept, t.stuck, t.skipped, t.waypoints, t.heals, t.recharges or 0, t.rests,
		t.given_up, t.swings, t.debuffs or 0, t.buffs or 0, t.trips or 0, t.sold or 0, t.buff_trips or 0, t.buffbot_buffs or 0,
		vendors.coins(), vitals.text(), game.inventory.free_slots or -1, ((t.ended_at or os.time()) - t.started_at) / 60) .. earned
end

-- Stopped for good (too many deaths, a corpse given up, a buffbot visit that cannot finish): said in
-- chat and kept for the next login, the run stopped, and with LogOutOnGiveUp the character logged
-- out, rather than left standing. `short` is why in a few words, for the character screen.
function E.give_up_for_good(why, short)
	run.note("stopped for good: %s", why)
	chat.print("[Tank] Stopped: " .. why .. (S.get("LogOutOnGiveUp") and ". Logging out." or "."))
	pcall(function() store.character.tank_last_stop = { why = why, at = os.time() } end)
	E.stop(why)
	if S.get("LogOutOnGiveUp") and session.logout then
		task.spawn(function()
			local ok, err = pawait(session.logout({ notice = "Logged out after stopping: " .. short }))
			if not ok then run.note("could not log out: %s", tostring(err)) end
		end)
	end
end

-- What to do when the pack is full, or the run has died too often: stop, or recall then stop;
-- `for_good`, stopped for good, for these few words (`E.give_up_for_good`).
function E.give_in(why, for_good)
	local spell = S.get("RecallSpell")
	if spell ~= nil and spell > 0 then
		run.set_state("Recalling")
		run.note("%s: recalling (spell %d)", why, spell)
		feedback.stop()
		nav.stop()
		pawait(combat.set_mode("peace"))
		local ok, err = pawait(magic.cast(spell))
		if not ok then
			run.note("recall failed: %s", tostring(err))
		end
	end
	if for_good then
		E.give_up_for_good(why, for_good)
	else
		E.stop(why)
	end
end

---------------------------------------------------------------------------------------------------
-- The steps. Each answers true when it has used the turn, and the ones after it wait for the next.
-- The ones that concern one part of the macro are in its module; those below join several.

-- Moments waited, milliseconds: with nothing to do, and for a force buff's next.
local NOTHING_TO_DO, NEXT_BUFF = 500, 300
-- How long after a death the character is not looked at yet, seconds.
local DEAD_FOR = 8

-- The meta is checked whenever the macro decides what to do, as well as on its timer (VTank
-- checks it so).
local function ask_meta()
	if E.before_tick ~= nil then E.before_tick() end
end

local function wait_while_paused()
	if not run.paused() then return false end
	run.set_state("Paused")
	task.sleep(NOTHING_TO_DO)
	return true
end

-- Portal space, and death until the character stands again.
local function wait_for_world()
	local dead = run.died_at() ~= nil and (os.clock() - run.died_at() < DEAD_FOR or (vitals.share("health") or 1) <= 0)
	if not journey.teleporting() and not dead then return false end
	run.set_state(run.died_at() ~= nil and "Dead" or "Portal")
	task.sleep(NOTHING_TO_DO)
	return true
end

-- A corpse given up leaves the character without what it fell with: the run stops for good.
local function stop_without_corpse()
	local why = recovery.lost()
	if not why then return false end
	recovery.set_lost(nil)
	E.give_in(why, "failed corpse recovery")
	return true
end

-- Outside the route's dungeon with no way back into it.
local function stop_outside_dungeon()
	if not journey.outside() or refill.trip() or bb.trip() then return false end
	local to_corpse = death.respawn_route() == track.route() and recovery.corpse() and domains.can("loot")
	if domains.can("nav") and (to_corpse or journey.hunt_due()) then return false end
	E.stop(journey.left_dungeon())
	return true
end

-- StopAfterMinutes, by the game's clock (wall time), which a busy frame cannot stretch.
local function stop_after_minutes()
	local minutes = S.get("StopAfterMinutes")
	if minutes <= 0 or os.time() - run.tally().started_at <= minutes * 60 then return false end
	E.give_in(string.format("ran %d minutes", minutes))
	return true
end

-- Out of a fight that is going badly.
local function get_away()
	return feedback.pressure() > 0 and retreat.escape(E, run.set_state)
		or feedback.pressure() > 0 and retreat.try(E, targets.engage_distance(), run.set_state)
		or retreat.keep_clear(E, run.set_state)
end

local function stop_if_ended()
	return not run.active()
end

local function help_fellows()
	return fellows.help_step()
end

-- A run started for the vendor trip or a force buff alone ends with it.
local function end_errand()
	if run.trip_only() and refill.trip() == nil then
		E.stop("the vendor trip is done")
		return true
	end
	if not run.buff_only() then return false end
	if not buffs.forcing() then
		E.stop("the force buff is done")
	else
		run.set_state("Buffing")
		task.sleep(NEXT_BUFF)
	end
	return true
end

-- Leave for the corpse with a weapon, even if the preferred
-- one is on the body. Check again as soon as it is picked up.
local function arm_for_corpse()
	if not recovery.corpse() or recovery.corpse().checked_weapon or not S.get("EnableCombat")
		or not domains.can("combat") or not domains.can("loot") then return false end
	gear.recovery_weapon(E)
	return not run.active()
end

-- Whether the macro may fight, and whether there is something to.
local function look_around(now)
	-- Disarmed by a death, nothing is fought until the corpse gives the weapon back.
	if arms.disarmed() and not recovery.corpse() then arms.set_disarmed(nil) end
	-- Recheck permission even after the last kill. Activation may expire before the next pull.
	now.allowed = S.get("EnableCombat") and domains.can("combat") and not arms.disarmed()
	now.nearby = targets.near()
	if not now.allowed or not now.nearby then feedback.stop_repeat() end
	return not run.going()
end

-- The buffbot trip: due when a buff it gave runs low or is gone (a death takes them all), or
-- started by a command; a monster close at hand fought first. A run started for it alone ends with
-- it.
local function visit_buffbot(now)
	if bb.trip() == nil and not run.trip_only() then
		local why = bb.due()
		if why ~= nil then bb.start(why) end
	end
	if bb.trip() == nil then
		if not run.btrip_only() then return false end
		E.stop("the buffbot trip is done")
		return true
	end
	if hunt.defend_trip(now.nearby and now.allowed, true) then return true end
	if domains.can("nav") then
		bb.step()
	else
		task.sleep(NOTHING_TO_DO)
	end
	return true
end

-- A pet is summoned against the monsters about (SummonPets) before they are fought.
local function summon_pet(now)
	return now.allowed and S.get("SummonPets") and domains.can("nav") and pets.step(metas.state(), casting.damage_of)
end

local function stand_down()
	feedback.stop_repeat()
	targets.set_current(nil)
end

local function put_weapon_down()
	if S.get("IdlePeaceMode") and (game.player.combat_mode or 1) > 1 and domains.can("combat") then
		pawait(combat.set_mode("peace"))
	end
end

local function walk_route()
	if not S.get("EnableNav") or track.route() == nil or track.done() or not domains.can("nav") then return false end
	legs.step()
	return true
end

-- With NavPriorityBoost the route is walked before anything is fought or looted.
local function walk_route_first()
	return S.get("NavPriorityBoost") and walk_route()
end

local function idle()
	run.set_state(journey.hunt_scan() and "Mapping" or "Idle")
	task.sleep(NOTHING_TO_DO)
	return true
end

-- What the macro does with a turn: the first of these that has something to do. What they learn on
-- the way they leave for the ones after them in `now`, a table new each turn:
--   allowed, nearby                 whether the macro may fight, and a monster near enough to
--   full                            whether the pack is full
--   salvage_due, corpse             whether there is something to salvage; the corpse to loot next
--   target, reason, distance, reach the monster to fight, why, how far it is and how far it is hit
--   weapon_hunt, moving_with_mana   whether the patrol goes on without the mana for a buff, or for a rest
--   save_items                      whether a rest is to do what the pack's supplies would
local STEPS = {
	ask_meta, -- also while paused
	wait_while_paused,
	wait_for_world,

	-- What ends the run.
	stop_without_corpse,
	death.back_alive,
	death.back_in_dungeon,
	stop_outside_dungeon,
	arms.check_backup,
	stop_after_minutes,

	-- Staying alive.
	get_away,
	healing.stamina_under_attack,
	healing.heal,
	stop_if_ended,
	buffing.dispel_step,
	help_fellows,

	-- What the player asked for.
	buffing.forced,
	end_errand,

	-- Fit to fight, before the next one is begun.
	arm_for_corpse,
	look_around,
	rest.before_pull,
	healing.restore_near_monsters,
	rest.at_buffbot,
	rest.at_hunt,

	-- Trips.
	refill.full_pack,
	refill.low_supplies,
	refill.travel,
	visit_buffbot,
	rest.away_from_hunt,
	death.recover,
	journey.step, -- back to the hunt or the route

	-- Fights and loot.
	looting.look, -- and loots first with LootPriorityBoost
	walk_route_first,
	summon_pet,
	hunt.at_hand,
	upkeep.salvage_due,
	looting.loot,
	rest.before_target,
	hunt.further_off,
	stand_down,

	-- Nothing to fight.
	arms.between_fights,
	rest.look_ahead,
	healing.restore_idle,
	buffing.keep_up,
	arms.own_again,
	healing.top_off,
	upkeep.idle,
	rest.idle,
	put_weapon_down,
	walk_route,
	idle,
}

local function tick()
	local now = {}
	for _, step in ipairs(STEPS) do
		if step(now) then return end
	end
end

-- An error (an overrun of the frame's time too) with where it happened.
local function where(e)
	return debug ~= nil and debug.traceback(tostring(e), 2) or tostring(e)
end

-- Between turns, and after one that failed, milliseconds.
local BETWEEN, AFTER_ERROR = 100, 1000

-- The run's loop: a turn, a moment, and again until the run ends. After an error, noted with where it
-- happened, it goes on in a while.
local function loop()
	while run.running() and run.current() do
		legs.set_rolling(false)
		local ok, err = xpcall(tick, where)
		if not ok then
			run.note("error: %s", run.plain_error(err))
			task.sleep(AFTER_ERROR)
		end
		task.sleep(legs.rolling() and 0 or BETWEEN)
	end
end

-- The way to the route as a run begins: one further off than JourneyToRouteMetres is traveled to
-- (its first point); one further than NavFarStopRange that cannot be is not walked (it would be run
-- at in a straight line). A hunt travels after any due buffbot visit, before following a route.
local function go_to_route()
	local d = not journey.hunt_due() and track.distance() or nil
	if d ~= nil and run.active() and d > S.get("JourneyToRouteMetres") then
		local first = track.route().points[1]
		if first ~= nil and first.position ~= nil and journey.travel(first.position, "to the route's first point") then
			track.route().at = 1
			d = track.distance()
		elseif d > S.metres("NavFarStopRange") then
			run.note("the route is %d m away: not walking it", math.floor(d))
			track.set_done(true)
		end
	end
	if d ~= nil and not track.done() then
		run.note("the route's nearest waypoint is %d m away", math.floor(d))
	end
end

-- What a run does before its first turn. `errand`: it is for an errand alone (a force buff, a trip),
-- and neither arms nor travels to its route.
local function set_out(errand)
	-- Starting took this frame's time (the settings, the route, the profile): the spell book
	-- is read from the next.
	task.sleep(0)
	if not run.running() or not run.current() then return end
	buffs.want_settings()
	local read, known = pcall(spells.refresh, true)
	if not read then
		run.note("could not read the spell book: %s", run.plain_error(known))
	elseif known > 0 then
		run.note("%d spells known", known)
	end
	domains.check()
	if not errand then
		if run.active() then
			local armed, err = pcall(arms.arm)
			if not armed then
				run.note("could not arm: %s", run.plain_error(err))
			end
		end
		go_to_route()
	end
	loop()
end

-- What the last run left behind, let go.
local function start_afresh()
	journey.reset()
	refill.reset()
	if not run.btrip_only() then
		bb.set_trip(nil)
	end
	E.show_status()
	run.set_why_stopped(nil)
	track.set_done(false)
	run.reset_tally()
	if refill.trip() then run.tally().trips = 1 end
	spells.restock()
	recharge.forget()
	doors.reset()
	craft.forget()
	follow.forget()
	pets.forget()
	kills.reset()
	vitals.set_hurt_at(nil)
	healing.forget()
	targets.reset()
	arms.reset()
	casting.reset()
	hunt.reset()
	looting.reset()
	walk.reset()
	buffing.reset()
	run.set_died_at(nil)
end

local function note_start()
	local function max(v)
		local x = game.player[v]
		return x and x.max or 0
	end
	run.note("started%s: level %s, health %d stamina %d mana %d (%s); route %s; loot profile %s",
		run.buff_only() and " for a force buff" or run.trip_only() and " for the vendor trip" or "", tostring(game.player.level), max("health"), max("stamina"), max("mana"),
		vitals.text(), track.name() or S.get("Route") ~= "" and S.get("Route") or "none",
		S.get("LootProfile") ~= "" and S.get("LootProfile") or "none")
end

-- Start a run (`opts.buff_only`: a run for a force buff alone, which ends with it;
-- `opts.trip_only`: a run for the vendor trip alone, which ends with it; `opts.btrip_only`: the
-- same for the buffbot trip). A paused run is resumed instead.
function E.start(opts)
	if run.running() then
		E.resume("started again")
		return
	end
	run.set_running(true)
	recovery.set_lost(nil)
	gear.remember_worn()
	retreat.clear()
	if track.route() and track.route().dungeon then track.route().portals = nil end
	death.set_respawn_route(nil)
	run.set_paused(false)
	run.set_buff_only(opts ~= nil and opts.buff_only == true)
	run.set_trip_only(opts ~= nil and opts.trip_only == true)
	run.set_btrip_only(opts ~= nil and opts.btrip_only == true)
	local errand = run.buff_only() or run.trip_only() or run.btrip_only()
	journey.set_hunt_due(journey.hunt() ~= nil and not errand)
	start_afresh()
	note_start()
	run.set_loop(task.spawn(set_out, errand))
end

-- A file by name: from the player's data folder (in `dir`, or at its top), else from the
-- plugin's own folder `dir`.
function E.read_file(dir, name)
	return files.data(dir .. "/" .. name) or files.data(name) or files.package(dir .. "/" .. name)
end

-- The files the settings name, read from the plugin's folders.
function E.load_files()
	looting.set_profile(nil)
	track.load()
	if E.on_load_meta then
		E.on_load_meta(S.get("Meta"))
	end
	looting.load_profile()
end

---------------------------------------------------------------------------------------------------
-- What Tank's other files call on the engine they are handed, and the module it comes from.

E.retreat = retreat
E.trips = trips
E.died = death.died
E.corpse = recovery.corpse
E.load_corpse = recovery.load
E.corpse_line = recovery.message
E.can_heal = healing.can_heal
E.heal_marks = healing.marks
E.last_heal = healing.last_heal
E.set_stock = refill.set_stock
E.set_supply = refill.set_supply
E.set_vendor_reason = refill.set_vendor_reason
E.stock = refill.stock
E.supply = refill.supply
E.trip = refill.trip
E.vendor_reason = refill.vendor_reason
E.vendor_trip = refill.start_trip
E.rest_before_return = rest.before_return
E.rest_detail = rest.detail
E.hurt_at = vitals.hurt_at
E.set_hurt_at = vitals.set_hurt_at
E.vitals_text = vitals.text
E.btrip = bb.trip
E.buff_check = require("buffcheck").result
E.loot_container = looting.loot_container
E.profile = looting.profile
E.forget_route = track.forget
E.route = track.route
E.route_distance = track.distance
E.route_done = track.done
E.route_edited = track.edited
E.route_name = track.name
E.route_words = track.words
E.set_route = track.set
E.set_route_done = track.set_done
E.set_route_edited = track.set_edited
E.set_route_name = track.set_name
E.use_route = track.use
E.destination_error = journey.destination_error
E.entrances = journey.entrances
E.forget_hunt = journey.forget_hunt
E.going = journey.going
E.set_going = journey.set_going
E.hunt = journey.hunt
E.hunt_at = journey.hunt_at
E.hunt_due = journey.hunt_due
E.hunt_entrance = journey.hunt_entrance
E.hunt_name = journey.hunt_name
E.return_trip = journey.return_trip
E.scan_status = journey.scan_status
E.set_destination_error = journey.set_destination_error
E.set_hunt_due = journey.set_hunt_due
E.set_return_failed = journey.set_return_failed
E.set_scan_status = journey.set_scan_status
E.travel = journey.travel
E.approach = walk.approach
E.route_walk = walk.along
E.walk = walk.to
E.arm = arms.arm
E.backup = arms.backup
E.disarmed = arms.disarmed
E.equip_step_for = arms.equip_step_for
E.ready_magic = arms.ready_magic
E.set_backup = arms.set_backup
E.set_disarmed = arms.set_disarmed
E.set_missile = arms.set_missile
E.set_put_away = arms.set_put_away
E.set_rearm_at = arms.set_rearm_at
E.set_rearm_check = arms.set_rearm_check
E.take_up = arms.take_up
E.wielded_weapon = arms.wielded
E.debuff_list = casting.debuff_list
E.test_pet = casting.test_pet
E.fighting = hunt.fighting
E.attacker_seen = targets.attacker_seen
E.choose_target = targets.choose
E.danger = targets.danger
E.danger_until = targets.danger_until
E.dangerous = targets.dangerous
E.ghost = targets.mark_ghost
E.set_target = targets.set_current
E.target = targets.current
E.can = domains.can
E.missing = domains.missing
E.paused_domains = domains.paused
E.character_named = people.named
E.plain_name = people.plain_name
E.same_name = people.same_name
E.visiting = people.visiting
E.global_of = places.global_of
E.in_dungeon = places.in_dungeon
E.metres_to = places.metres_to
E.return_distance = places.return_distance
E.LOG_TYPES = run.LOG_TYPES
E.active_run = run.active
E.btrip_only = run.btrip_only
E.buff_only = run.buff_only
E.count = run.count
E.log = run.lines
E.log_type = run.log_type
E.logging = run.logging
E.logk = run.log_as
E.note = run.note
E.paused = run.paused
E.plain_error = run.plain_error
E.running = run.running
E.save_log = run.save_log
E.set_state = run.set_state
E.state = run.state
E.tally = run.tally
E.why_paused = run.why_paused
E.why_stopped = run.why_stopped

return E
