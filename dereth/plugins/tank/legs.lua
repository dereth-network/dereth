-- The legs of the route: one at a time on to the next waypoint, round what is in the way, stopping
-- for anything more pressing.

local parts = require("parts")
local run = require("run")
local places = require("places")
local domains = require("domains")
local vitals = require("vitals")
local track = require("track")
local targets = require("targets")
local arms = require("arms")
local walk = require("walk")
local doors = require("doors")
local journey = require("journey")
local waypoints = require("waypoints")
local follow = require("follow")
local S = require("settings")
local retreat = require("retreat")
local patrol = require("patrol")
local bb = require("buffbot")

local legs = {}
parts.legs = legs

local state = {
	leg_started = nil, -- when the leg under way was begun
	-- Whether the step just made reached a plain waypoint with another place to run on to: the next
	-- is made at the next frame, while the run is still held for it.
	rolling = false,
	-- The waypoint the character is stuck on the way to, and how many times in a row.
	stuck_route = nil,
	stuck_at = nil,
	stuck_count = 0,
	reroute_fails = 0, -- how many waypoints in a row were skipped with no way round to them
}

function legs.rolling() return state.rolling end
function legs.set_rolling(v) state.rolling = v end

-- Whether a leg under way is to be stopped for something more pressing.
function legs.interrupted()
	if run.died_at() or bb.trip() or parts.refill.trip() or (journey.hunt_due() and journey.hunt()) then return true end
	local r = track.route()
	if r and r.dungeon and patrol.block(game.player.position) ~= r.dungeon then
		parts.engine.stop(journey.left_dungeon())
		return true
	end
	-- An entrance has come into view since the current walk was planned.
	-- Stop once so the next leg checks it from the character's new position.
	if r and r.dungeon and (not r.portals or r.remap and not r.modified) then return true end
	if not run.running() or run.paused() then
		return true
	end
	if (not arms.disarmed() and targets.near()) or bb.due() or parts.refill.due() or retreat.in_path(parts.engine) then
		return true
	end
	if S.get("EnableLooting") and parts.looting.profile() ~= nil and not parts.looting.pack_full() and parts.looting.next_corpse() ~= nil then
		return true
	end
	local h = vitals.share("health")
	-- Reassess a fresh wound on a long leg even if the character can
	-- still fight. The next leg is allowed to proceed at the same health.
	if vitals.hurt_at() and vitals.hurt_at() > (state.leg_started or 0)
		and S.get("RestWhenIdle") and S.get("EnableCombat") and h
		and (h < (S.share("Recharge-Norm-HitP") + S.share("Recharge-NoTarg-HitP")) / 2
			or (not parts.rest.weapon_hunt() and not parts.rest.mana_for_patrol())) then return true end
	return h ~= nil and h < S.share("Recharge-Norm-HitP") and (parts.healing.can_heal()
		or (S.get("RestWhenIdle") and S.get("EnableCombat") and domains.can("combat")))
end

-- How near a waypoint out of sight the character comes, on the last leg of the client's route to
-- it, before the route on to the next waypoint out of sight is asked for, metres: far enough for
-- the answer to come before it arrives, near enough that the route from there passes it.
local AHEAD_METRES = 8
-- How often that is looked at, milliseconds; and how many corners of a way are checked a frame.
local AHEAD_WATCHED, CORNERS_A_FRAME = 50, 12

-- The waypoint route `r` runs to after waypoint `at`, as its step will take it, or nil past the
-- end of a route run once.
local function after(r, at)
	local step = r.step or (r.reversed and -1 or 1)
	local nexti = at + step
	if nexti <= #r.points and nexti >= 1 then
		return nexti
	elseif r.kind == "circular" then
		return step > 0 and 1 or #r.points
	elseif r.kind == "linear" then
		return math.max(1, math.min(#r.points, at - step))
	end
	return nil
end

-- Waypoint `at` of route `r`, at `where` and out of sight: walked through the corners of the
-- client's walking route there as one movement, within `reach` of each, until `interrupt()` says
-- something more pressing has come up. On the last leg the route on to the next waypoint, where
-- that is out of sight too, is asked for, so the walk there runs on from this one without a stop;
-- `ahead` is such a route asked for on the way here, taken where it is one straight leg or its
-- first corner is in sight. A route with a closed door on it, or one the client cannot plan whole,
-- is walked as the client's journey instead. Answers as `walk` does, or as `route_walk` for a
-- journey.
local function round_to_waypoint(r, at, where, reach, interrupt, ahead, hazard)
	local ok, path = false, nil
	if not hazard and ahead ~= nil and ahead.at == at then
		ok, path = pawait(ahead.path)
		ok = ok and (#path.points == 2 or (#path.points > 2 and nav.sight(path.points[2]) ~= false))
	end
	if not ok then
		ok, path = pawait(nav.path(places.in_dungeon(where)))
	end
	if r.dungeon then
		-- The straight line after a chase may cross a ledge or a portal even
		-- though the actual walk through the intervening rooms is safe.
		if hazard and hazard ~= "unknown" and (not ok or path.complete == false or #path.points <= 2) then
			return false, hazard
		end
		if ok then
			local a = game.player.position
			for i = 2, #path.points do
				local b = places.in_dungeon(path.points[i])
				local danger = patrol.hazard(r, a, b)
				if danger and danger ~= "unknown" then return false, danger end
				a = b
				if i % CORNERS_A_FRAME == 0 then task.sleep(0) end
			end
			if track.route() ~= r or at ~= r.at or not run.active() then return false, "stopped" end
		end
	end
	if not ok or #path.doors > 0 or path.complete == false or not host.has("nav.journey") then
		return walk.along(where, function()
			local d = places.metres_to(where)
			return d ~= nil and d <= reach
		end, interrupt)
	end
	local corners = {}
	for i = 2, #path.points do
		table.insert(corners, path.points[i])
	end
	if #corners == 0 then
		return true
	end
	if r.dungeon then
		-- A complete path covers rooms beyond the character's sight. Check
		-- each leg again at the corner once its collision has loaded.
		return walk.to(where, reach, interrupt, corners, function(k)
			local next_corner = corners[k + 1]
			if next_corner then
				local danger = patrol.hazard(r, game.player.position, places.in_dungeon(next_corner))
				if danger and danger ~= "unknown" then nav.stop() end
			end
		end)
	end
	local nexti = after(r, at)
	local q = nexti ~= nil and r.points[nexti] or nil
	if q == nil or q.kind ~= "point" or q.position == nil
		or nav.sight(places.in_dungeon(q.position), places.in_dungeon(where)) ~= false then
		return walk.to(where, reach, interrupt, corners)
	end
	local last_leg = #corners == 1
	local watch = task.every(AHEAD_WATCHED, function()
		local d = places.metres_to(where)
		if last_leg and r.ahead == nil and d ~= nil and d <= AHEAD_METRES then
			r.ahead = { at = nexti, path = nav.path(places.in_dungeon(q.position)) }
		end
	end)
	local walked, why = walk.to(where, reach, interrupt, corners, function(k)
		last_leg = k >= #corners - 1
	end)
	task.cancel(watch)
	return walked, why
end

-- How many waypoints in a row are skipped before the patrol stays where it is.
local SKIPS = 5

-- Waypoint `at` of patrol `r` cannot be reached the way it is walked (`guarded`: something not to
-- be fought stands there, by name): another way through the dungeon's rooms, or on to the next
-- waypoint. Answers true when another way was found.
local function reroute(r, at, guarded)
	local function active()
		return run.going() and track.route() == r and r.at == at
			and patrol.block(game.player.position) == r.dungeon
	end
	if not active() then return end
	nav.stop()
	local next_route = r.rooms and patrol.avoid(r, game.player.position, r.points[at].position.cell, active)
	if not active() then return end
	if next_route then
		if guarded then
			run.note("patrol: avoiding %s near waypoint %d", guarded, at)
		else
			run.note("patrol: avoiding blocked passage to waypoint %d", at)
		end
		track.set_name(string.format("Patrol %04X", r.dungeon))
		track.set_edited(true)
		track.set(next_route, track.name())
		next_route.at = 1
		return true
	elseif not guarded then
		-- No way round from here: skip the waypoint and go on with the patrol, as a route outside
		-- does. Only after several in a row with nothing reached between does it stay put.
		local nexti = after(r, at)
		state.reroute_fails = (state.reroute_fails or 0) + 1
		if nexti and nexti ~= at and state.reroute_fails <= SKIPS then
			run.note("patrol: no way round to waypoint %d; skipping it", at)
			r.at = nexti
			return
		end
		track.set_done(true)
		run.note("patrol: no other way through, staying here")
	end
end

-- The most waypoints run as one movement.
local STRETCH = 64
-- How near a waypoint between traps is come to, meters.
local TIGHT = 0.7
-- A patrol goes round a monster it keeps clear of when it is at least this far off, meters.
local GOES_ROUND = 10
-- After a lap with nothing to fight, how long is left for the monsters to come back, seconds.
local RESPAWN = 45
-- Moments waited, milliseconds: for enemies, for a monster to move away, and after a leg that failed.
local FOR_ENEMIES, FOR_CLEAR, LEG_AGAIN = 250, 500, 1000

-- One leg of the route: on to the current waypoint, stopping for anything more pressing.
function legs.step()
	local r = track.route()
	if r.kind == "follow" then
		follow.step(r)
		return
	end
	if r.remap and r.rooms and not r.modified and patrol.block(game.player.position) == r.dungeon then
		if not journey.hunt_scan() then journey.map_dungeon(game.player.position, r.dungeon, r) end
		return
	end
	if r.wait_until then
		if r.lap_kills == run.tally().kills and os.clock() < r.wait_until and not r.modified then
			run.set_state("Waiting for enemies")
			task.sleep(FOR_ENEMIES)
			return
		end
		r.wait_until, r.wait_reason = nil, nil
	end
	run.set_state("Navigating")
	state.leg_started = os.clock()
	retreat.resume()
	if r.at == nil then
		r.at = track.nearest() or 1
		run.note("route: starting at waypoint %d of %d%s", r.at, #r.points, r.reversed and ", reversed" or "")
	end
	-- Run too far off its route, the macro turns navigation off (VTank's NavFarStopRange).
	local far = track.distance(S.metres("NavFarStopRange"))
	if far ~= nil and far > S.metres("NavFarStopRange") then
		S.set("EnableNav", false, false)
		run.note("route: %d m from the route, further than NavFarStopRange: navigation off", math.floor(far))
		return
	end
	local at = r.at
	local p = r.points[at]
	local done = false
	-- The route set again (a meta entering its state anew) or started over (a death, a vendor
	-- trip's end) while this step waited: the next step takes it up from its nearest waypoint.
	local function started_over()
		return not run.going() or track.route() ~= r or r.at ~= at
	end
	if p.kind == "pause" then
		task.sleep(p.ms or 0)
		done = true
	elseif p.kind == "recall" then
		run.note("route: recalling (spell %d)", p.spell or 0)
		pawait(magic.cast(p.spell))
		done = true
	elseif p.position ~= nil then
		local guard = retreat.in_path(parts.engine)
		if guard then
			if not r.guard or r.guard.id ~= guard.id or r.guard.at ~= at then
				r.guard = { id = guard.id, at = at }
				run.note("patrol: keeping clear of %s near waypoint %d", guard.name, at)
				if retreat.escape(parts.engine, run.set_state, true) or started_over() then return end
				if r.rooms and (guard:distance() or 0) >= GOES_ROUND and p.position.cell ~= game.player.position.cell then
					if reroute(r, at, guard.name) or started_over() then return end
				end
			end
			run.set_state("Keeping clear")
			task.sleep(FOR_CLEAR)
			return
		end
		r.guard = nil
		local hazard = patrol.hazard(r, game.player.position, p.position)
		if hazard == "busy" then return end
		if hazard == "unknown" and not walk.by_journey() then hazard = nil end
		if hazard and not walk.by_journey() then
			run.count("skipped")
			reroute(r, at)
			return
		end
		-- The route on to this waypoint, asked for on the way to the last: taken here, or let go.
		local ahead = r.ahead
		r.ahead = nil
		local locked = doors.open_across(p.position)
		if started_over() then return end
		-- A mapped dungeon has other ways round a door that will not open: take one at once
		-- rather than walk into the door until the stuck recovery gives up.
		if locked and r.dungeon and r.rooms then
			run.count("skipped")
			reroute(r, at)
			return
		end
		local reach = p.tight and TIGHT or track.reach()
		local ok, why
		local straight = not hazard and walk.straight(p.position)
		if straight and p.tight then
			-- Stop on each checked corner. Running through with the normal
			-- waypoint tolerance could clip the trigger on a turn.
			ok, why = walk.to(p.position, reach, legs.interrupted, true)
			if ok then
				-- A completed move holds forward briefly for the next leg.
				nav.stop()
				task.sleep(0)
			end
		elseif straight and p.kind == "point" and host.has("nav.journey") then
			-- In a straight line of sight: the plain waypoints from here on, as far as the next
			-- with something to do, the route's end or its turn, are run through as one movement.
			-- It is broken off where the next leg is out of sight or has a closed door across it
			-- (to be walked as below), or the route changed.
			local step = r.step or (r.reversed and -1 or 1)
			local indices, stops = { at }, { p.position }
			while #indices < STRETCH do
				local q = r.points[indices[#indices] + step]
				if q == nil or q.tight or q.kind ~= "point" or q.position == nil then
					break
				end
				table.insert(indices, indices[#indices] + step)
				table.insert(stops, q.position)
			end
			if #indices > 1 then
				run.note("route: running through waypoints %d to %d", indices[1], indices[#indices])
			end
			local cut = false
			ok, why = walk.to(p.position, reach, legs.interrupted, stops, function(k)
				if cut or k >= #stops then
					return
				end
				run.count("waypoints")
				patrol.reached(r, indices[k])
				state.stuck_at, state.stuck_count = nil, 0
				r.at = indices[k + 1]
				at = r.at
				if track.route() ~= r or doors.door_across(stops[k + 1]) ~= nil or not walk.straight(stops[k + 1])
					or retreat.in_path(parts.engine) or patrol.hazard(r, game.player.position, stops[k + 1]) then
					cut = true
					nav.stop()
				end
			end)
			if cut or started_over() then
				return
			end
			if ok then
				at = indices[#indices]
				r.at = at
				p = r.points[at]
			end
		elseif straight then
			-- In a straight line of sight (VTank's leg): walked straight at it.
			ok, why = walk.to(p.position, reach, legs.interrupted, true)
		else
			-- Round a corner or behind a wall: along the client's route there from the start,
			-- round the corner and through the doors on the way.
			if r.planned_note ~= at then
				r.planned_note = at
				if hazard and hazard ~= "unknown" then
					run.note("patrol: looking for a way around a %s to waypoint %d", hazard, at)
				else
					run.note("route: waypoint %d is out of sight; walking the client's route to it", at)
				end
			end
			ok, why = round_to_waypoint(r, at, p.position, reach, legs.interrupted, ahead, hazard)
			if started_over() then
				return
			end
			if not ok and why == "busy" then
				return
			elseif not ok and (why == "portal" or why == "drop" or why == "trap") then
				local via = patrol.via(r, game.player.position, p.position.cell, walk.CORNER)
				if started_over() then return end
				local danger = via and patrol.hazard(r, game.player.position, via)
				if danger == "busy" then return end
				if not via or (danger and danger ~= "unknown") or not walk.straight(via) then
					run.count("skipped")
					reroute(r, at)
					return
				end
				-- Keep the original waypoint until the character actually reaches it.
				doors.open_across(via)
				if started_over() then return end
				ok, why = walk.to(via, walk.CORNER, legs.interrupted, true)
				if ok then
					state.stuck_at, state.stuck_count = nil, 0
					return
				end
			elseif not ok and hazard and why == "walking" then
				-- Check what is still in the way from the new position.
				return
			elseif not ok and why == "walking" then
				-- Short of it: what is left is walked straight, as a leg is.
				ok, why = walk.to(p.position, reach, legs.interrupted, true)
			elseif not ok and r.dungeon and r.rooms and string.find(tostring(why), "^door_shut") then
				run.note("route: waypoint %d is behind a door that will not open; going round", at)
				run.count("skipped")
				reroute(r, at)
				return
			elseif not ok and not hazard and why ~= "stopped" then
				run.note("route: no walking route to waypoint %d (%s); straight at it", at, tostring(why))
				ok, why = walk.to(p.position, reach, legs.interrupted, true)
			end
		end
		if started_over() then
			return
		end
		if ok then
			state.stuck_at, state.stuck_count, state.reroute_fails = nil, 0, 0
			if p.kind ~= "point" then
				-- What is done at it is done standing.
				nav.stop()
				task.sleep(0)
			end
			done = waypoints.reached(r, p)
		elseif why == "stuck" or why == "timeout" or string.find(tostring(why), "^door_shut")
			or string.find(tostring(why), "^blocked") then
			-- A door the leg could not open, or a creature it could not pass, is a way to find round, as
			-- being stuck is.
			if state.stuck_route ~= r or state.stuck_at ~= at then
				state.stuck_route, state.stuck_at, state.stuck_count = r, at, 0
			end
			state.stuck_count = state.stuck_count + 1
			if state.stuck_count > S.get("StuckTries") then
				run.count("skipped")
				if r.dungeon then
					state.stuck_route, state.stuck_at, state.stuck_count = nil, nil, 0
					reroute(r, at)
					return
				end
				run.note("route: skipping waypoint %d (stuck %d times)", at, state.stuck_count - 1)
				state.stuck_at, state.stuck_count = nil, 0
				done = true
			elseif r.dungeon then
				-- The scan covers this dungeon only. Stay here for the retry.
				retreat.unstick(parts.engine)
			else
				-- A journey finds a way round what stopped the straight walk; backing off is the
				-- fallback.
				run.count("stuck")
				local found = journey.travel(p.position, string.format("round to waypoint %d", at))
				if found then
					done = true
					state.stuck_at, state.stuck_count = nil, 0
				else
					retreat.unstick(parts.engine)
				end
			end
		elseif why ~= "stopped" then
			run.note("route: waypoint %d: %s", at, tostring(why))
			task.sleep(LEG_AGAIN)
		end
	else
		done = true
	end
	if started_over() then
		return
	end
	if done then
		run.count("waypoints")
		patrol.reached(r, r.at)
		-- The way the route is run: from first to last, or reversed (VTank's reverse route, which
		-- runs the points the other way without changing their order).
		local step = r.step or (r.reversed and -1 or 1)
		local nexti = r.at + step
		if nexti > #r.points or nexti < 1 then
			if r.kind == "circular" then
				if r.trap_blocked and not r.modified then
					-- When a trigger cuts the patrol short, leave time for
					-- respawns after a whole lap with nothing to fight.
					if r.lap_kills == run.tally().kills then
						r.wait_until = os.clock() + RESPAWN
						r.wait_reason = "Buff loss blocks part of patrol. /tank traps"
						nav.stop()
						if not r.warned then
							run.note("patrol: %s", r.wait_reason)
							r.warned = true
						end
					end
					r.lap_kills = run.tally().kills
				end
				nexti = step > 0 and 1 or #r.points
			elseif r.kind == "linear" then
				step = -step
				nexti = math.max(1, math.min(#r.points, r.at + step))
			else
				run.note("route: finished")
				track.set_done(true)
				return
			end
		end
		r.step = step
		r.at = nexti
		local ahead = r.points[nexti]
		state.rolling = not r.wait_until and p.kind == "point" and ahead.position ~= nil
			and ahead.kind ~= "pause" and ahead.kind ~= "recall"
	end
end

return legs
