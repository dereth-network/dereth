-- The route being walked: which it is, whether it was changed since it was saved, and how far the
-- character is from it.

local parts = require("parts")
local run = require("run")
local places = require("places")
local S = require("settings")
local route_files = require("routes")

local track = {}
parts.track = track

local state = {
	route = nil, -- { kind, points, at (the waypoint walked to), step, … }; see routes.lua and patrol.lua
	route_name = nil, -- its file, or what it is called
	route_edited = false, -- whether it was made or changed in the game and not saved since
	route_done = false, -- whether its end was reached, or nothing more of it can be walked this run
}

function track.route() return state.route end
function track.name() return state.route_name end
function track.edited() return state.route_edited end
function track.done() return state.route_done end
function track.set_name(v) state.route_name = v end
function track.set_done(v) state.route_done = v end
function track.set_edited(v) state.route_edited = v end

-- For a range check, finding any point within range suffices. Most hunts
-- need only the current leg, even on a circuit of hundreds of rooms.
function track.distance(within)
	local mx, my = places.global_of(game.player.position)
	if mx == nil or state.route == nil then
		return nil
	end
	local route = state.route
	if within and route.at then
		local p = route.points[route.at]
		local d = p and p.position and places.metres_to(p.position)
		if d and d <= within then return d end
	end
	local best = nil
	for _, p in ipairs(route.points) do
		local x, y = places.global_of(p.position)
		if x ~= nil then
			local d = (x - mx) ^ 2 + (y - my) ^ 2
			if within and within >= 0 and d <= within * within then return math.sqrt(d) end
			if best == nil or d < best then
				best = d
			end
		end
	end
	return best and math.sqrt(best)
end

-- The index of the route's waypoint nearest the character (indoors too).
function track.nearest()
	local mx, my, mz = places.global_of(game.player.position)
	if mx == nil or state.route == nil then
		return nil
	end
	local best, best_d = nil, nil
	for i, p in ipairs(state.route.points) do
		local x, y, z = places.global_of(p.position)
		if x ~= nil then
			local d = (x - mx) ^ 2 + (y - my) ^ 2 + (z - mz) ^ 2
			if best_d == nil or d < best_d then
				best, best_d = i, d
			end
		end
	end
	return best
end

-- A route the macro can walk: one of points, or a follow route naming the player it follows.
-- Answers nil and why for one it cannot.
local function walkable(r)
	if r ~= nil and r.kind == "follow" then
		if (r.target == nil or r.target == "") and (r.target_id or 0) == 0 then
			return nil, "a follow route names no one to follow"
		end
		r.points = r.points or {}
		return r
	end
	if r ~= nil and r.points == nil then
		return nil, "a route of no waypoints"
	end
	return r
end

-- A route in words, for the log: its kind and waypoints, or whom it follows.
function track.words(r)
	if r.kind == "follow" then
		return "following " .. tostring(r.target ~= "" and r.target or r.target_id)
	end
	return string.format("%s, %d waypoints", tostring(r.kind), #(r.points or {}))
end

-- Use `r` as the route (a meta's embedded route, a route loaded by name; nil for none), from its
-- nearest waypoint.
function track.set(r, name)
	local why
	r, why = walkable(r)
	if why ~= nil then
		run.note("route %s: %s", name or "from the meta", why)
		return
	end
	state.route = r
	parts.targets.forget_detours()
	parts.journey.set_destination_error(nil)
	state.route_done = false
	parts.follow.forget()
	if r ~= nil then
		-- A portal may have appeared while the scan was yielding.
		if r.dungeon then r.portals = nil end
		r.at = nil
		run.note("route %s: %s", name or "from the meta", track.words(r))
	else
		run.note("route cleared")
	end
end

-- Take `r` for the route as it is, called `name`; `edited` when no file has it as it stands.
function track.use(r, name, edited)
	state.route = r
	state.route_name = name
	state.route_edited = edited or false
end

function track.forget()
	track.use(nil)
end

-- The route the settings name, read from the plugin's folders.
function track.load()
	-- A route made or changed in the game stays until it is saved or another is chosen.
	local mapped = state.route and state.route.dungeon and state.route_name
	local edited = (state.route_edited or mapped) and state.route or nil
	state.route = nil
	local r = S.get("Route")
	if edited ~= nil then
		state.route = edited
	elseif r ~= "" then
		local text = parts.engine.read_file("routes", r)
		if text == nil then
			run.note("no route routes/%s", r)
		else
			local ok, route = pcall(route_files.load, text)
			local why = nil
			if ok then
				route, why = walkable(route)
			end
			if not ok then
				run.note("route %s does not read: %s", r, run.plain_error(route))
			elseif why ~= nil then
				run.note("route %s: %s", r, why)
			else
				state.route = route
				if route.dungeon then state.route_name = r end
				run.note("route %s: %s", r, track.words(route))
			end
		end
	end
end

-- The nearest the character comes to a waypoint or a leader, whatever NavCloseStopRange says, meters.
local REACH_LEAST = 2

-- How near a waypoint or a leader counts as there, meters.
function track.reach()
	return math.max(S.metres("NavCloseStopRange"), REACH_LEAST)
end

return track
