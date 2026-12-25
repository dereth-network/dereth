-- Walking: to a place or an object, round walls and through doors, stopping for whatever is more
-- pressing. The ways walked are the client's own (its `nav.path` capability); without it, every
-- walk goes straight.

local parts = require("parts")
local run = require("run")
local places = require("places")
local track = require("track")
local targets = require("targets")
local hunt = require("hunt")
local S = require("settings")
local feedback = require("feedback")

local walk = {}
parts.walk = walk

local state = {
	-- The walking routes to monsters and corpses, by id: { points, doors, at, gx, gy, next }, `next`
	-- the corner walked to next and `gx`, `gy` where the object stood when it was planned.
	routes = {},
}

-- Watch a step under way: every `ms` milliseconds `interrupt()` is asked, and once it says
-- something more pressing has come up the step is stopped (`stop()`, else the walk). Answers a
-- function that ends the watch.
-- A check for an approaching monster can need a whole crowd's rules. Timer callbacks
-- cannot yield. Run at most one check at a time in a task and never let a late answer
-- stop the next leg.
function walk.watch_action(ms, interrupt, stop)
	local active, checking = true, nil
	local timer = task.every(ms, function()
		if checking and coroutine.status(checking) ~= "dead" then return end
		checking = task.spawn(function()
			if interrupt() and active then (stop or nav.stop)() end
		end)
	end)
	return function()
		active = false
		task.cancel(timer)
	end
end

-- How often a walk is looked at for what is more pressing, and a condition waited for, milliseconds.
local WALK_WATCHED, WAITED = 300, 200

-- Walk to `where` (an object or a place) within `range`, stopping early when `interrupt()` says
-- something more pressing has come up. A `leg` of the route is run with the forward key, steered
-- (`nav.move_along`), where the host can, so the next waypoint's leg takes the run over; `leg`
-- may be a list of places, run through as one movement, with `on_point(i)` hearing each reached.
-- Answers ok, why.
function walk.to(where, range, interrupt, leg, on_point)
	local p
	if leg and host.has("nav.journey") then
		p = nav.move_along(type(leg) == "table" and leg or { where }, { range = range, on_point = on_point })
	else
		p = nav.move_to(where, range)
	end
	local cancel = interrupt and walk.watch_action(WALK_WATCHED, interrupt)
	local ok, why = pawait(p)
	if cancel then cancel() end
	return ok, why
end

-- Wait up to `secs` seconds for `cond()`; answers whether it came true.
function walk.wait_for(cond, secs)
	local until_t = os.clock() + secs
	while os.clock() < until_t do
		if cond() then
			return true
		end
		task.sleep(WAITED)
	end
	return cond()
end

-- A route is planned again once its object has moved this far from where it stood, metres, or
-- once it is this old, seconds.
local REROUTE_METRES, REROUTE_SECONDS = 3, 10
-- How near a corner of a route counts as reaching it, metres.
walk.CORNER = 1

-- A new run plans every walk again.
function walk.reset()
	state.routes = {}
end

-- An object gone from the world: the way to it is let go.
function walk.forget(id)
	state.routes[id] = nil
end

-- The route to `o`, planned again when it has moved or the route is old. Answers it, or nil and
-- why there is none (`no_route` when no way walks there).
local function route_to(o)
	local r = state.routes[o.id]
	local gx, gy = places.global_of(o.position)
	if r ~= nil and os.clock() - r.at < REROUTE_SECONDS
		and (gx == nil or r.gx == nil or math.sqrt((gx - r.gx) ^ 2 + (gy - r.gy) ^ 2) <= REROUTE_METRES) then
		return r
	end
	local ok, got = pawait(nav.path(o))
	if not ok then
		state.routes[o.id] = nil
		return nil, got
	end
	r = { points = got.points or {}, doors = got.doors or {}, length = got.length, at = os.clock(), gx = gx, gy = gy, next = 2 }
	state.routes[o.id] = r
	-- A route that bends or passes a door is told; a straight one is a plain walk.
	if #r.points > 2 or #r.doors > 0 then
		run.note("route to %s: %d corners, %.0f m%s", tostring(o.name), #r.points, got.length or 0,
			#r.doors > 0 and string.format(", %d doors", #r.doors) or "")
	end
	return r
end

-- Whether `o` is within `reach`, and with `sight` in a straight line of sight too, with nobody
-- standing in the way of a charge at it from beyond melee distance.
local function close_to(o, reach, sight)
	local d = o:distance()
	return d ~= nil and d <= reach
		and (not sight or (targets.in_sight(o, true) and (d <= targets.MELEE or hunt.in_the_way(o) == nil)))
end

-- How often a walk along the way is looked at, milliseconds.
local ALONG_WATCHED = 250

-- Along the client's own walking route to `where` (an object or a place), round walls and through
-- doors, followed whole by its travel (a journey that only walks: no portal, no recall), until
-- `arrived()` says the character is there, `interrupt()` says something more pressing has come
-- up, or, for an object, it has moved off the route's end. Answers true once arrived; otherwise
-- false and why: `walking` when the journey ended short of it or it moved, `stopped` when
-- interrupted, else the journey's failure.
function walk.along(where, arrived, interrupt)
	local gx, gy = nil, nil
	if type(where) == "table" and where.id ~= nil and where.position ~= nil then
		gx, gy = places.global_of(where.position)
	end
	local stopped = nil
	local p = nav.path_to(places.in_dungeon(where), { portals = false, recalls = false, show = false })
	local cancel = walk.watch_action(ALONG_WATCHED, function()
		if stopped ~= nil then
			return
		end
		if arrived() then
			stopped = "arrived"
		elseif interrupt ~= nil and interrupt() then
			stopped = "stopped"
		elseif gx ~= nil and where.position ~= nil then
			local x, y = places.global_of(where.position)
			if x ~= nil and math.sqrt((x - gx) ^ 2 + (y - gy) ^ 2) > REROUTE_METRES then
				stopped = "walking"
			end
		end
		return stopped ~= nil
	end)
	local ok, why = pawait(p)
	cancel()
	if arrived() then
		return true
	end
	if stopped ~= nil and stopped ~= "arrived" then
		return false, stopped
	end
	if ok then
		return false, "walking"
	end
	return false, why
end

-- Whether walks may follow the client's journeys: it can plan them, NavJourneys is on and
-- NavStraightLegs (VTank's straight walks) is off.
function walk.by_journey()
	return not S.get("NavStraightLegs") and S.get("NavJourneys") and host.has("nav.path")
		and host.has("nav.journey")
end

-- Whether a straight walk to `where` (an object or a place) goes, as VTank walks: the client
-- cannot plan, NavStraightLegs asks for it or NavJourneys is off, or nothing stands in the way of
-- the straight line there.
function walk.straight(where)
	if not walk.by_journey() then
		return true
	end
	local object = type(where) == "table" and where.id ~= nil
	return nav.sight(object and where or places.in_dungeon(where)) ~= false
end

-- The least time a walk to an object is given, seconds; a longer way gets a second a meter.
local APPROACH_LEAST = 20

-- One step toward `o`. Behind a wall (no straight line of sight), or with `sight` and someone in
-- the way of a charge at it, and no closed door on the way, along the client's whole route to it,
-- followed by its travel, until `o` is within `reach` (and in sight with nobody in the way, with
-- `sight`) or `interrupt()` says something more pressing has come up. Otherwise
-- (in sight, a door to open on the way, or no journeys) along the client's route to it a corner a
-- step: the doors the next leg passes opened, then on to the route's next corner (straight at `o`
-- past the last), stopping early as above. Answers true once `o` is within reach (and in sight);
-- otherwise false and why the step ended: `walking` when a corner was reached or the walk ended
-- short, else the walk's or the route's failure.
function walk.approach(o, reach, interrupt, sight)
	if close_to(o, reach, sight) then
		return true
	end
	if sight and not hunt.fighting(o) then return false, "stopped" end
	if not host.has("nav.path") then
		return walk.to(o, reach, interrupt)
	end
	local r, why = route_to(o)
	if r == nil then
		return false, why
	end
	if sight and track.route() and not track.done() and targets.by_threat()
		and (r.length or 0) > targets.engage_distance() and not feedback.threat(o.id) then
		local lock = S.get("TargetLock") and game.selection()
		local d = o:distance()
		if d and d > targets.AT_HAND and not (lock and lock.id == o.id) and not targets.in_sight(o, true) then
			targets.pass_over(o.id, d)
			state.routes[o.id] = nil
			if targets.fight_with(o.id) then targets.set_current(nil) end
			run.note("staying on patrol: %.0f m around the wall to %s", r.length, o.name)
			return false, "stopped"
		end
	end
	-- Round what stands in the way, with no closed door on the way (the Tank opens those itself,
	-- picking their locks): the whole route, followed by the client's travel, which goes round the
	-- people standing on it too.
	local person = sight and walk.by_journey() and hunt.in_the_way(o) ~= nil
	if sight and not hunt.fighting(o) then return false, "stopped" end
	if #r.doors == 0 and ((#r.points > 2 and not walk.straight(o)) or person) then
		-- A walk of a few metres is a few seconds: one pressing into a door it took for open, or
		-- a ledge, for longer than its length allows at a crawl is stuck, and given up.
		local started, limit, late = os.clock(), math.max(APPROACH_LEAST, r.length or 0), false
		local ok, why2 = walk.along(o, function()
			return close_to(o, reach, sight)
		end, function()
			late = os.clock() - started > limit
			return late or (interrupt ~= nil and interrupt())
		end)
		if late and not ok then
			state.routes[o.id] = nil
			return false, "stuck"
		end
		if ok or why2 == "walking" or why2 == "stopped" then
			if not ok then
				state.routes[o.id] = nil
			end
			return ok, why2
		end
		-- No walking journey there: a corner a step, below.
		run.note("route to %s: %s; a corner at a time", tostring(o.name), tostring(why2))
	end
	local i = r.next
	for _, d in ipairs(r.doors) do
		-- A door walked to (to use a key on it) is the walk's end, not a door on the way.
		local door = d.at == i - 1 and d.object ~= o.id and game.world:get(d.object) or nil
		if door ~= nil and door.open == false and S.get("OpenDoors") then
			run.note("opening %s on the way to %s", tostring(door.name), tostring(o.name))
			if not parts.doors.open(door) then
				state.routes[o.id] = nil
				return false, "a locked door"
			end
			-- Opening the door can clear a shot before we cross the threshold.
			if close_to(o, reach, sight) then return true end
			if interrupt and interrupt() then return false, "stopped" end
		end
	end
	local stop = function()
		return close_to(o, reach, sight) or (interrupt ~= nil and interrupt())
	end
	local last = i >= #r.points
	-- The last leg, when `o` is to be in sight: on toward it until it is, as near as melee
	-- distance. Below the edge of a ramp the line to it is cut though the walk there is straight.
	local near = sight and math.min(reach, targets.MELEE) or reach
	if last and sight and reach > targets.MELEE and (o:distance() or 0) > reach and targets.in_sight(o, true) then
		near = reach
	end
	local ok, why2 = walk.to(last and o or r.points[i], last and near or walk.CORNER, stop)
	if ok and not last then
		r.next = i + 1
		return false, "walking"
	end
	if close_to(o, reach, sight) then
		return true
	end
	if ok then
		-- At it, but no clear line yet: planned again from here.
		state.routes[o.id] = nil
		return false, "walking"
	end
	if why2 == "stuck" or why2 == "timeout" then
		state.routes[o.id] = nil
	end
	return false, why2
end

return walk
