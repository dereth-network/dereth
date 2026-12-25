-- Death: what it ends, how often is too often, and the way back to the corpse and everything in it.
-- The corpse itself, and the ones left before it, are kept in recovery.lua.

local parts = require("parts")
local run = require("run")
local places = require("places")
local domains = require("domains")
local vitals = require("vitals")
local track = require("track")
local recovery = require("recovery")
local targets = require("targets")
local arms = require("arms")
local hunt = require("hunt")
local walk = require("walk")
local journey = require("journey")
local looting = require("looting")
local healing = require("healing")
local S = require("settings")
local trips = require("trips")
local retreat = require("retreat")
local bb = require("buffbot")
local feedback = require("feedback")

local death = {}
parts.death = death

local state = {
	recent_deaths = {}, -- when the character died, of late (os.time)
	respawn_route = nil, -- the mapped route a death took the character out of, until it is back
}

function death.respawn_route() return state.respawn_route end
function death.set_respawn_route(v) state.respawn_route = v end

-- Deaths this close together stop the run: the place, the gear or the settings are wrong for
-- the character, and going back again would only die again.
local DEATHS_TOO_OFTEN, DEATH_WINDOW = 3, 20 * 60

-- Whether the character has died too often of late, in words; the count then begins anew.
function death.too_often()
	local deaths = state.recent_deaths
	while deaths[1] and os.time() - deaths[1] > DEATH_WINDOW do
		table.remove(deaths, 1)
	end
	if #deaths >= DEATHS_TOO_OFTEN then
		state.recent_deaths = {}
		return string.format("died %d times in %d minutes", DEATHS_TOO_OFTEN, DEATH_WINDOW // 60)
	end
end

-- The character has died: its fight, its trips and its walk end, and the way back to its corpse is
-- kept.
function death.died()
	arms.set_backup(nil)
	retreat.clear()
	healing.forget()
	local attacker = run.tally().last_attacker
	local guard = feedback.struck_by(attacker) and attacker or nil
	feedback.clear_threats()
	run.count("deaths")
	table.insert(state.recent_deaths, os.time())
	if guard then
		local d = targets.danger_of(guard)
		if d.fatal and os.time() - d.fatal < DEATH_WINDOW then
			d.unsafe_until = d.fatal + DEATH_WINDOW
			targets.set_danger_until(math.max(targets.danger_until() or 0, d.unsafe_until))
		end
		d.fatal = os.time()
	end
	local killer = guard or (targets.current() and targets.current().name)
	if killer then
		local d = targets.danger_of(killer)
		d.deaths = d.deaths + 1
		if d.deaths == targets.KILLED_BY then run.note("leaving %s alone unless attacked: it killed the character twice", killer) end
	end
	local p = game.player.position
	run.note("died (%d so far)%s", run.tally().deaths,
		p and string.format(" at %08X (%.1f, %.1f, %.1f)", p.cell or 0, p.x or 0, p.y or 0, p.z or 0) or "")
	run.set_died_at(os.clock())
	targets.set_current(nil)
	feedback.stop()
	nav.stop()
	if track.route() ~= nil then
		track.route().at = nil
	end
	trips.interrupted(parts.engine, "died")
	bb.died()
	-- The corpse is where the character fell: gone back to once it is alive again (RecoverCorpse),
	-- unless the game says nothing was left in it.
	if S.get("RecoverCorpse") and p ~= nil then
		recovery.died(p, arms.is_ammo, guard)
	end
end

-- What the character wore when it died, back in the pack from its corpse: worn again.
function death.wear_again(ids)
	if ids == nil or #ids == 0 then return end
	local me, held = game.player.id, {}
	for _, it in ipairs(game.world:find({ inventory = true })) do held[it.id] = true end
	for _, id in ipairs(ids) do
		if not run.active() then return end
		local it = game.world:get(id)
		if it ~= nil and held[id] and it.wielder ~= me then
			local ok, why = pawait(items.wield(id))
			if not run.active() then return end
			run.note(ok and "corpse: wearing %s again" or "corpse: could not wear %s again: %s", tostring(it.name), tostring(why))
		end
	end
end

-- How long monsters may stand over the corpse before it is given up, seconds.
local GUARDED = 180
-- How near the place it fell the character looks for the corpse, meters; and how many looks find none
-- before it is given up.
local AT_PLACE, LOOKS = 3, 10
-- How many times getting to the corpse or opening it is tried, and how long it is given to open, seconds.
local TRIES, OPENS = 3, 3
-- A moment waited by the corpse, and how often the way to it is looked at, milliseconds.
local BESIDE, WATCHED = 1000, 250

-- One step of the recovery: to the corpse, then everything in it taken.
function death.step()
	local c = recovery.corpse()
	run.set_state("Recovering the corpse")
	if os.time() - (c.died or os.time()) > recovery.TIMEOUT then
		run.note("corpse: given up after %d min", math.floor(recovery.TIMEOUT / 60))
		recovery.advance(c)
		recovery.set_lost(recovery.lost() or string.format("gave up the corpse after %d min", math.floor(recovery.TIMEOUT / 60)))
		return
	end
	local o = recovery.find(c)
	-- The body can already be in sight when a group moves over it.
	-- Check while walking, before the character is in melee range.
	local function defend_recovery()
		if run.died_at() or not run.running() or run.paused() or c ~= recovery.corpse() then return true end
		local guard, crowd = recovery.risk(c, o)
		if guard or crowd then return true end
		return not arms.disarmed() and S.get("EnableCombat")
			and domains.can("combat") and targets.choose(hunt.defense_range(), true, nil, true) ~= nil
	end
	local function unsafe()
		local guard, crowd, blocked = recovery.risk(c, o)
		if not guard and not crowd then
			c.crowd_since, c.crowd_said = nil, nil
			return false
		end
		c.crowd_since = c.crowd_since or os.clock()
		if os.clock() - c.crowd_since > GUARDED then
			parts.engine.give_in(guard and (guard .. " still blocks recovery")
				or blocked and string.format("%d monsters still block recovery", crowd)
				or string.format("the corpse lies among %d monsters", crowd), "failed corpse recovery")
			return true
		end
		if not c.crowd_said then
			if guard then
				run.note("corpse: waiting for %s to move away", guard)
			elseif blocked then
				run.note("corpse: %d monsters block the way; waiting for them to move", crowd)
			else
				run.note("corpse: %d monsters stand over it; waiting for them to thin", crowd)
			end
			c.crowd_said = true
		end
		if not retreat.escape(parts.engine, run.set_state, true) then
			run.set_state("Waiting by the corpse")
			task.sleep(BESIDE)
		end
		return true
	end
	if unsafe() then return end
	if o == nil then
		-- Where the character fell, in three dimensions: in a dungeon a corpse a floor below is not
		-- seen from above.
		local d = places.metres_3d(c.at)
		if d ~= nil and d <= AT_PLACE then
			-- At the place, and no corpse of its name: looked for a moment, then given up.
			c.missing = (c.missing or 0) + 1
			if c.missing >= LOOKS then
				run.note("corpse: not where the character fell")
				recovery.advance(c)
				recovery.set_lost(recovery.lost() or "the corpse was not where the character fell")
			else
				task.sleep(BESIDE)
			end
			return
		end
		local me = game.player.position
		local ok, why
		if places.landblock(me) ~= nil and places.landblock(me) == places.landblock(c.at) then
			-- In the corpse's landblock (its dungeon): walked to, a corner at a time, stopping for
			-- each monster that comes near, as the hunt walks: the monsters that killed the
			-- character are likely still there.
			ok, why = walk.along(c.at, function()
				local dd = places.metres_3d(c.at)
				return recovery.find(c) ~= nil or (dd ~= nil and dd <= AT_PLACE)
			end, defend_recovery)
			if not ok and (why == "walking" or why == "stopped") then
				return
			end
		else
			-- Elsewhere: a journey (through portals, by recalls), stopped once the character is in
			-- the corpse's landblock, from where it walks on as above.
			local watch = task.every(WATCHED, function()
				if places.landblock(game.player.position) == places.landblock(c.at) then
					nav.stop()
				end
			end)
			ok, why = journey.travel(c.at, "back to the corpse")
			task.cancel(watch)
			if not ok and type(why) == "string" and string.find(why, "needs the player", 1, true) then
				-- The way back leaves the Training Academy, and the player has not agreed: no
				-- try will do better.
				run.note("corpse: the way back %s (LeaveAcademy lets it); given up", why)
				recovery.advance(c)
				recovery.set_lost(recovery.lost() or "gave up the corpse: the way back leaves the Training Academy")
				return
			end
			if not ok and why == "no journeys" then
				ok, why = walk.to(c.at, AT_PLACE, defend_recovery)
			end
			if not ok and places.landblock(game.player.position) == places.landblock(c.at) then
				return
			end
		end
		if not ok then
			c.tries = c.tries + 1
			if c.tries >= TRIES then
				run.note("corpse: could not get to it (%s)", tostring(why))
				recovery.advance(c)
			end
		end
		return
	end
	local ok, why = walk.approach(o, math.max(S.metres("CorpseApproachRange-Min"), 1), defend_recovery)
	if not ok then
		if why ~= "walking" and why ~= "stopped" then
			if why == "stuck" then retreat.unstick(parts.engine) end
			if not run.active() or recovery.corpse() ~= c then return end
			c.tries = c.tries + 1
			if c.tries >= TRIES then
				run.note("corpse: could not reach it (%s)", tostring(why))
				recovery.advance(c)
			end
		end
		return
	end
	-- The walk can finish before its next check for approaching guards.
	if not run.active() or recovery.corpse() ~= c or unsafe() then return end
	-- Hit while taking things back, once the weapons are out of it: fight first, then the rest.
	local began = os.clock()
	if game.inventory.open_container ~= o.id then
		ok, why = pawait(act.use(o.id))
		if not (ok and walk.wait_for(function()
			return game.inventory.open_container == o.id
		end, OPENS)) then
			c.tries = c.tries + 1
			run.note("corpse: did not open (%s)", tostring(why))
			if c.tries >= TRIES then
				recovery.advance(c)
			end
			return
		end
	end
	if run.died_at() or recovery.corpse() ~= c or not run.active() then return end
	recovery.opened(c, o.id)
	local again = looting.take_from(o, { items = c.items, everything = true, stop = function()
		if run.died_at() or recovery.corpse() ~= c or not run.active() then return true end
		local attacked = (vitals.hurt_at() or -math.huge) > began
		if not attacked then
			local guard, crowd = recovery.risk(c, o)
			if not guard and not crowd then return false end
		end
		for _, item in ipairs(game.world:find({ container = o.id })) do
			if item.class == "MeleeWeapon" or item.class == "MissileWeapon" or item.class == "WandStaffOrb" then
				return false
			end
		end
		arms.set_disarmed(nil)
		c.spare, c.checked_weapon = nil, nil
		if attacked then run.note("corpse: attacked while looting it; fighting first") end
		return true
	end })
	if run.died_at() or recovery.corpse() ~= c or not run.active() then return end
	local left = #game.world:find({ container = o.id })
	if left > 0 then
		-- Keep the saved location for another run if the character has
		-- no room or the server keeps refusing to return an item.
		if not again or game.inventory.free_slots == 0 then
			c.items = {}
			local why = game.inventory.free_slots == 0 and "pack full" or "pickup failed"
			parts.engine.stop(string.format("corpse: %s, %d left inside", why, left))
		end
		return
	end
	run.count("recovered")
	run.note("corpse: recovered")
	recovery.advance(c, o.id)
	death.wear_again(c.worn)
	if arms.disarmed() and recovery.corpse() and run.active() and not run.died_at() then arms.arm() end
end

-- Step: alive again after a death. The run stops, or gives up, where the settings or too many
-- deaths say so; else it takes up its way back.
function death.back_alive()
	if run.died_at() == nil then return false end
	run.set_died_at(nil)
	if S.get("StopMacroOnDeath") then
		parts.engine.stop("died")
		return true
	end
	local deaths = run.tally().deaths
	if S.get("StopAfterDeaths") > 0 and deaths >= S.get("StopAfterDeaths") then
		parts.engine.give_in(deaths == 1 and "died once" or string.format("died %d times", deaths), "too many deaths")
		return true
	end
	local often = death.too_often()
	if often then
		parts.engine.give_in(often, "too many deaths")
		return true
	end
	-- A respawn can put the character outside a mapped hunt. A buffbot visit and
	-- recovery come first. Entering the dungeon for the corpse also counts as returning.
	local mapped, outside = track.route() and track.route().dungeon, journey.outside()
	state.respawn_route = outside and track.route() or nil
	if journey.hunt() and (not mapped or outside) then journey.set_hunt_due(true) end
	local d = track.distance()
	if recovery.corpse() ~= nil then
		recovery.corpse().notice = nil
		run.note("alive again: back for the corpse first")
	else
		-- Far from the route: back to it by a journey, or the macro gives up.
		run.note("back from death %d m from the route", d and math.floor(d) or -1)
	end
	return false
end

-- Step: back in the dungeon a death took the character out of, so there is no hunt to go back to.
function death.back_in_dungeon()
	if state.respawn_route and not journey.outside() then
		if track.route() == state.respawn_route then journey.set_hunt_due(false) end
		state.respawn_route = nil
	end
	return false
end

-- Step: back to the corpse a death left, and everything in it taken again.
function death.recover(now)
	if recovery.corpse() == nil or not domains.can("nav") or not domains.can("loot") then return false end
	if not hunt.defend_trip(now.nearby and now.allowed) then death.step() end
	return true
end

return death
