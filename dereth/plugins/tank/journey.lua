-- Journeys: far travel by the client's own planner, the portals and dungeon entrances on the way,
-- the place to hunt at and the way back to it, and the mapping of the dungeon there.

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
local S = require("settings")
local bb = require("buffbot")
local patrol = require("patrol")
local feedback = require("feedback")

local journey = {}
parts.journey = journey

local state = {
	hunt = nil, -- the place to hunt at (`/tank hunt`), or nil for wherever the run was started
	hunt_name = nil,
	hunt_due = false, -- whether it is yet to be reached
	hunt_entrance = nil, -- the entrance its dungeon was first gone in by: { entrance, block }
	hunt_tried = false, -- whether the way back to it was tried since the route was last near
	far_fails = 0, -- how many journeys back in a row have failed
	destination_error = nil, -- why the place could not be reached, for the window
	going = nil, -- the journey the player asked for with no run on (`/tank go`): { name }
	return_failed = nil, -- why the way back from the buffbot failed
	-- The way into each dungeon the character went into from beside a portal, by landblock: the
	-- portal it stood at as portal space began. A portal used by hand or walked into may be one no
	-- journey has learned, and a journey back into the dungeon then goes in by it.
	entrances = {},
	entering = nil, -- set while going in by such an entrance
	entry_teleport = nil, -- whether the character was in portal space at the last look
	entry_stood = nil, -- where it stood at the last look, and the portal beside it
	hunt_scan = nil, -- the mapping of a dungeon under way
	scan_status = nil, -- how far it has come, in words
}

function journey.hunt() return state.hunt end
function journey.hunt_name() return state.hunt_name end
function journey.hunt_due() return state.hunt_due end
function journey.hunt_entrance() return state.hunt_entrance end
function journey.entrances() return state.entrances end
function journey.hunt_scan() return state.hunt_scan end
function journey.scan_status() return state.scan_status end
function journey.destination_error() return state.destination_error end
function journey.going() return state.going end
function journey.return_failed() return state.return_failed end
function journey.set_destination_error(v) state.destination_error = v end
function journey.set_hunt_due(v) state.hunt_due = v end
function journey.set_going(v) state.going = v end
function journey.set_return_failed(v) state.return_failed = v end
function journey.set_scan_status(v) state.scan_status = v end

-- The highest drop off a ledge a journey steps down when only that drop leads on, metres: what the
-- body steps down without falling. And how many it steps down on one journey.
local STEP_DOWN, STEP_DOWNS = 1.5, 3

-- The drop a journey's failure names (`only_by_drop`): its height, where to stand at the ledge's
-- edge and where the body lands, each a cell and offset; or nil.
local function drop_of(r)
	local n = "([%-%d.]+)"
	local h, c1, x1, y1, z1, c2, x2, y2, z2 = string.match(tostring(r),
		"^only_by_drop: a drop of ([%d.]+) m, off the ledge at (%x+) %(" .. n .. ", " .. n .. ", " .. n
		.. "%) to (%x+) %(" .. n .. ", " .. n .. ", " .. n .. "%)")
	if h == nil then
		return nil
	end
	local place = function(c, x, y, z)
		return { cell = tonumber(c, 16), x = tonumber(x), y = tonumber(y), z = tonumber(z) }
	end
	return tonumber(h), place(c1, x1, y1, z1), place(c2, x2, y2, z2)
end

-- Whether a portal's refusal is the server's few seconds after the last teleport, which passes.
function journey.too_recent(why)
	local s = string.lower(tostring(why or ""))
	return string.find(s, "0x04a7", 1, true) ~= nil or string.find(s, "teleported too recently", 1, true) ~= nil
end

-- A teleport refused for coming too soon after the last: how long until the next try, seconds, and how
-- many tries a journey and a portal get.
local TOO_RECENT_WAIT, JOURNEY_TRIES, PORTAL_TRIES = 4, 3, 3
-- How often a journey is looked at, and how long a swing under way is given to end first, milliseconds.
local JOURNEY_WATCHED, SWING_ENDS = 200, 500
-- How long until health is looked at again: normally, after a heal, and after one that failed, seconds.
local HEALTH_AGAIN, HEALED_AGAIN, FAILED_AGAIN = 1, 2, 8

-- A journey to `where` (a place, an object, or what `nav.path_to` takes), with its legs noted.
-- Answers ok, why. Without the host's journeys, or with them switched off, answers false. Where
-- only a drop off a ledge leads on (the client's journeys leave a drop to the player), one the body
-- steps down without falling is taken: walked to, stepped off, and the journey made again.
function journey.travel(where, why, active, arrived)
	active = active or run.active
	if not active() then return false, "stopped" end
	if not S.get("NavJourneys") or not host.has("nav.journey") then
		return false, "no journeys"
	end
	if type(where) == "table" and rawget(where, "entrance") then
		return journey.enter_portal(where.entrance, active)
	end
	run.count("journey_starts")
	run.note("travelling %s", why)
	local recalling = false
	local opts = {
		-- The server keeps the body busy until recall lands. Stopping
		-- the planner cannot make a potion work during that animation.
		on_leg = function(e) recalling = e.kind == "recall" end,
		on_planned = function(e)
			local kinds = {}
			for i, leg in ipairs(e.legs) do
				kinds[i] = leg.kind == "portal" and ("portal " .. tostring(leg.name))
					or leg.kind == "recall" and ("recall " .. tostring(leg.recall))
					or leg.kind == "hand_back" and ("hand back to " .. tostring(leg.name))
					or leg.kind
			end
			run.note("journey%s: %s (%d s)", e.reason and (" again (" .. e.reason .. ")") or "",
				table.concat(kinds, ", "), math.floor(e.seconds or 0))
		end,
		on_learned = function(e)
			run.note("learned: %s %s", e.kind, tostring(e.name or e.recall))
		end,
		-- Leaving the Training Academy is for good: only with LeaveAcademy; otherwise such a
		-- journey fails at once, saying the player must agree.
		hand_backs = S.get("LeaveAcademy") == true,
	}
	-- An attack still under way (a repeating swing at the last monster) keeps the character busy:
	-- the journey's first use, a recall gem say, would be refused. Stop it first.
	if combat.fighting() then
		feedback.stop()
		task.sleep(SWING_ENDS)
		if not active() then return false, "stopped" end
	end
	-- A walk across several landblocks can keep the hunting loop in
	-- pawait for minutes. Yield the walk for urgent healing, then let
	-- the planner resume from the current position. A standalone /tank go
	-- never starts using the character's supplies.
	local healing = run.active()
	local check_after = 0
	local function go()
		while active() do
			-- A name the world cannot resolve can be refused before it
			-- returns an action. Leave the controls ready for another try.
			recalling = false
			local sent, path = pcall(nav.path_to, places.in_dungeon(where), opts)
			if not sent then
				local reason = tostring(path):match("^[^\r\n]*")
				return false, (reason:gsub("^runtime error: ", ""))
			end
			if not arrived and not healing then return pawait(path) end
			local hurt, heading = false, state.hunt
			local cancel = walk.watch_action(JOURNEY_WATCHED, function()
				if arrived and arrived() then return true end
				if not healing or recalling or os.clock() < check_after or not run.running() or run.paused() then return false end
				local h = vitals.share("health")
				if h and h > 0 and h < S.share("Recharge-Norm-HitP") and not session.info().portal_space then
					-- Rechecking a depleted pack can require a full inventory scan.
					check_after = os.clock() + HEALTH_AGAIN
					hurt = parts.healing.needed() and not recalling
					return hurt
				end
				return false
			end)
			local ok, result = pawait(path)
			cancel()
			if not active() then break end
			if arrived and arrived() then return true, { near = true } end
			if ok or not hurt or not run.active() or state.hunt ~= heading then return ok, result end
			local before, doing = run.tally().heals, run.state()
			if parts.healing.needed() then parts.healing.heal_now() end
			if not active() or not run.active() or state.hunt ~= heading then break end
			run.set_state(doing)
			check_after = os.clock() + (run.tally().heals > before and HEALED_AGAIN or FAILED_AGAIN)
		end
		return false, "stopped"
	end
	local ok, r = go()
	if not active() then return false, "stopped" end
	-- A portal on the way refused for a teleport just before: the journey again once it passes.
	local tries = 1
	while not ok and journey.too_recent(r) and tries < JOURNEY_TRIES do
		tries = tries + 1
		run.note("journey: teleported too recently; again in %d s", TOO_RECENT_WAIT)
		task.sleep(TOO_RECENT_WAIT * 1000)
		if not active() then return false, "stopped" end
		ok, r = go()
		if not active() then return false, "stopped" end
	end
	-- No journey into the hunt's dungeon: in by the entrance it was first entered by, and the
	-- rest walked from where that sets the character down.
	local block = type(where) == "table" and rawget(where, "cell") and patrol.block(where) or nil
	local via = state.hunt_entrance
	if not (via and via.block == block) and block then via = state.entrances[block] end
	if not ok and r ~= "stopped" and via and block == via.block and not via.entrance.refused
		and patrol.block(game.player.position) ~= block and not state.entering then
		run.note("journey failed: %s; going in by %s", tostring(r), via.entrance.name)
		state.entering = true
		local inside, why = journey.enter_portal(via.entrance, active)
		state.entering = nil
		if not active() then return false, "stopped" end
		if inside then
			ok, r = go()
			if not active() then return false, "stopped" end
		else
			r = why
		end
	end
	local downs = 0
	while not ok and downs < STEP_DOWNS do
		local h, stand, land = drop_of(r)
		if h == nil or h > STEP_DOWN then
			break
		end
		downs = downs + 1
		run.note("journey: only a drop of %.1f m off a ledge leads on; stepping down it", h)
		local there, err = pawait(nav.path_to(stand, { portals = false, recalls = false, show = false }))
		if not active() or err == "stopped" then return false, "stopped" end
		if there then
			local _, step_err = pawait(nav.move_to(land, 1))
			if not active() or step_err == "stopped" then return false, "stopped" end
		end
		ok, r = go()
		if not active() then return false, "stopped" end
	end
	if ok then
		run.count("journeys")
		if r.near then
			run.note("in range before reaching the saved spot")
		else
			run.note("arrived %.1f m from it (%d portals, %d recalls)", r.distance or 0, r.portals or 0, r.recalls or 0)
		end
	elseif r == "stopped" then
		run.note("journey stopped")
	else
		run.note("journey failed: %s", tostring(r))
	end
	return ok, r
end

-- Whether the character is in portal space (between a teleport's start and its arrival).
function journey.teleporting()
	local info = session.info()
	return info ~= nil and info.portal_space == true
end

-- How near a portal the character stands when it is the one it goes in by, meters.
local BY_PORTAL = 6

-- Watched all the while: the portal the character stood by as portal space began is the way into the
-- dungeon it comes out in.
function journey.watch_entrances()
	if journey.teleporting() then
		state.entry_teleport = true
		return
	end
	local p = game.player.position
	if not p then return end
	if state.entry_teleport then
		state.entry_teleport = nil
		local before, block = state.entry_stood, patrol.block(p)
		if block and before and before.portal and patrol.block(before.at) ~= block then
			state.entrances[block] = { entrance = before.portal, block = block }
		end
	end
	local near = game.world:find({ class = "Portal", within = BY_PORTAL, sort = "distance", limit = 1 })[1]
	state.entry_stood = { at = p, portal = near and near.position
		and { id = near.id, name = near.name, from = near.position } or nil }
end

-- Why a run left the mapped dungeon, where a way back into it failed.
function journey.left_dungeon()
	local why = state.return_failed
	state.return_failed = nil
	if not why then return "left the mapped dungeon" end
	if string.find(why, "no_path", 1, true) then
		return "could not get back into the dungeon: no portal known leads in (walk in through its portal once so the client learns where it goes)"
	end
	return "could not get back into the dungeon: " .. why
end

-- How near an entrance the character goes before it looks for the portal, and how far from it the
-- character is once through, meters.
local AT_ENTRANCE, THROUGH = 5, 20
-- How long a portal used is given to take the character, and portal space to end, seconds.
local PORTAL_TAKES, PORTAL_SPACE = 8, 60

-- On a first visit the client knows the portal's position but not its landing.
-- A different object with the same id after a town visit must never be used.
function journey.enter_portal(entrance, active)
	if entrance.refused then return false, entrance.refused end
	local function arrival()
		return journey.teleporting() or (game.player.position and (places.metres_to(entrance.from) or 0) > THROUGH)
	end
	if (places.return_distance(entrance.from) or math.huge) > AT_ENTRANCE then
		local ok, why = journey.travel(entrance.from, "to " .. entrance.name, active)
		if not active() then return false, "stopped" end
		if not ok and not journey.teleporting() then return false, why end
	end
	if not arrival() then
		local function nearby()
			local o = game.world:get(entrance.id)
			return o and o.class == "Portal" and o.name == entrance.name
				and (o:distance() or math.huge) <= BY_PORTAL and (places.return_distance(entrance.from) or math.huge) <= BY_PORTAL
		end
		if not nearby() then return false, "entrance out of reach" end
		run.note("using nearby portal %s", entrance.name)
		local ok, why = pawait(act.use(entrance.id))
		if not active() then return false, "stopped" end
		-- Just come through another portal: the server refuses the next for a few seconds.
		local tries = 1
		while not ok and not arrival() and journey.too_recent(why) and tries < PORTAL_TRIES do
			tries = tries + 1
			run.note("portal %s: teleported too recently; trying again in %d s", entrance.name, TOO_RECENT_WAIT)
			-- A collision can still take us through while waiting for
			-- the refusal of our explicit use. Check the world again.
			walk.wait_for(function() return not active() or arrival() end, TOO_RECENT_WAIT)
			if not active() then return false, "stopped" end
			if arrival() then break end
			if not nearby() then return false, "entrance out of reach" end
			ok, why = pawait(act.use(entrance.id))
			if not active() then return false, "stopped" end
		end
		if not ok and not arrival() then
			if journey.too_recent(why) then return false, tostring(why) end
			entrance.refused = tostring(why)
			return false, entrance.refused
		end
		if not walk.wait_for(function() return not active() or arrival() end, PORTAL_TAKES) then
			return false, "portal did not take the character"
		end
	end
	local landed = walk.wait_for(function()
		return not active() or (not journey.teleporting() and game.player.position ~= nil)
	end, PORTAL_SPACE)
	if not active() then return false, "stopped" end
	if not landed then return false, "waiting for portal" end
	run.count("portals")
	return true
end

-- In a mapped dungeon the patrol can walk the last leg while fighting.
-- Stop the journey before leading newly spawned monsters back to
-- the old waypoint. Keep exact returns for edited routes and standalone errands.
function journey.return_trip(t, name, reach)
	local r = t.route
	local interrupt
	if r and r.rooms and not r.modified and r == track.route() and r.dungeon and patrol.block(t.back) == r.dungeon
		and not run.trip_only() and not run.btrip_only() then
		interrupt = function()
			if t.rejoin then return true end
			if not run.running() or run.paused() or recovery.corpse() or state.hunt_due or track.route() ~= r or r.modified or track.done()
				or t.stage ~= "returning" or (bb.trip() ~= t and parts.refill.trip() ~= t) or not S.get("EnableNav")
				or patrol.block(game.player.position) ~= r.dungeon or journey.teleporting() then return false end
			if r.traps and #r.traps > 0 then
				t.rejoin, r.remap = "resuming patrol away from traps", true
				return true
			end
			if S.get("EnableCombat") and not arms.disarmed() and domains.can("combat")
				and targets.choose(hunt.defense_range(), true, nil, true) then
				t.rejoin = "resuming patrol near enemies"
				return true
			end
			return false
		end
	end
	if interrupt and interrupt() then return true end
	local ok, why = journey.travel(t.back, "back from " .. name, nil, interrupt)
	if not ok and why == "no journeys" then
		ok, why = walk.to(t.back, reach, interrupt)
	end
	return ok or t.rejoin ~= nil, why
end

function journey.stop_mapping()
	state.hunt_scan = nil
	state.scan_status = nil
end

-- Map the dungeon the character stands in, and patrol it once it is mapped; or map it again,
-- `replacing` the patrol walked now.
function journey.map_dungeon(here, block, replacing)
	local scan = { owner = run.loop(), hunt = state.hunt, traps = replacing and replacing.traps }
	state.destination_error = nil
	state.hunt_scan = scan
	state.scan_status = "Mapping dungeon"
	-- The fighting loop keeps reacting while a cold data store reads the rooms.
	-- An old scan cannot replace a new route, even after stopping and restarting.
	local function active()
		return state.hunt_scan == scan and run.running() and scan.owner == run.loop()
			and track.route() == replacing and state.hunt == scan.hunt and S.get("EnableNav")
			and (not replacing and S.get("AutoPatrol")
				or replacing and not replacing.modified and replacing.traps == scan.traps)
			and patrol.block(game.player.position) == block
	end
	task.spawn(function()
		task.sleep(0)
		local ok, route, why = pcall(patrol.plan, here, active, function(n)
			if active() then
				state.scan_status = string.format("Mapping dungeon • %d cells", n)
				run.on_state()
			end
		end, replacing and replacing.covered)
		if state.hunt_scan ~= scan then return end
		local ready = active()
		state.hunt_scan, state.scan_status = nil, nil
		run.on_state()
		if not ready then return end
		if replacing then replacing.remap = nil end
		if ok and route then
			track.set_name(string.format("Patrol %04X", block))
			track.set_edited(true)
			track.set(route, track.name())
		else
			if replacing then track.set_done(true) end
			state.destination_error = (why or "Dungeon data unavailable.") .. " Hunting here."
			run.note("patrol: %s", state.destination_error)
			if not ok then run.note("Dungeon scan: %s", tostring(route)) end
		end
	end)
end

-- How far a portal is in sight, meters; how many are looked through; and how long they are waited for,
-- seconds.
local PORTALS_SEEN, PORTALS_MOST, PORTALS_WAIT = 60, 16, 5

-- The portal in sight whose name names `want` (a dungeon's name, lowercase), or the only portal
-- in sight; or nil. The objects about a landing arrive a moment after it.
function journey.portal_named(want)
	local found
	walk.wait_for(function()
		local all = game.world:find({ class = "Portal", within = PORTALS_SEEN, sort = "distance", limit = PORTALS_MOST })
		for _, o in ipairs(all) do
			local name = string.lower(o.name or "")
			if o.position and (name == want or string.find(name, want, 1, true)) then
				found = o
				return true
			end
		end
		if #all == 1 and all[1].position then found = all[1] end
		return false
	end, PORTALS_WAIT)
	return found
end

function journey.reached_hunt()
	local want = state.hunt and rawget(state.hunt, "portal_named")
	if want then
		local o = journey.portal_named(want)
		if o then
			-- Through it next: the hunt is in the dungeon it leads to.
			run.note("at %s; going in by %s", tostring(state.hunt_name), tostring(o.name))
			state.hunt = { entrance = { id = o.id, name = o.name, from = o.position } }
			state.hunt_due = true
			return
		end
		run.note("no portal to %s in sight; hunting here", want)
	end
	run.note("hunting at %s", tostring(state.hunt_name))
	local here = game.player.position
	local block = patrol.block(here)
	-- Hunting from where the entrance set the character down. The entrance is kept: a portal
	-- used by hand is not one the client's journeys learn, so a journey back into the dungeon
	-- (from the buffbot, a vendor or a death) may know no other way in.
	if here and state.hunt and state.hunt.entrance then
		state.hunt_entrance = block and { entrance = state.hunt.entrance, block = block } or nil
		state.hunt = here
	end
	if block and not track.route() and S.get("EnableNav") and S.get("AutoPatrol") then
		journey.map_dungeon(here, block)
	end
end

function journey.reset()
	state.far_fails, state.hunt_tried = 0, false
end

-- Hunt at `place`, called `name`; nil for wherever the character stands.
function journey.hunt_at(place, name)
	state.hunt = place
	state.hunt_name = name
	state.hunt_entrance = nil
end

-- Another character: where the last one hunted, and the ways in it knew, are let go.
function journey.forget_hunt()
	journey.hunt_at(nil)
	state.hunt_due = false
	state.entrances = {}
	state.scan_status = nil
	state.destination_error = nil
end

-- Away from where it fights: out of its corpse's landblock, or far from its route.
function journey.away_from_fight()
	local me = places.landblock(game.player.position)
	if recovery.corpse() then return me ~= nil and me ~= places.landblock(recovery.corpse().at) end
	if not (S.get("EnableNav") and track.route() and not track.done()) then return false end
	local d = track.distance(S.get("JourneyToRouteMetres"))
	return d ~= nil and d > S.get("JourneyToRouteMetres")
end

-- Back to the route from afar (further than JourneyToRouteMetres, which a walk does not go): by a
-- journey to the hunting place when there is one (`/tank hunt`; a dungeon's entrance, say, which
-- the route's map coordinates cannot name from outside it), once, else to the route's nearest
-- waypoint; and to the hunting place at once when `/tank hunt` is typed while the macro runs.
-- FAR_FAILS journeys that fail in a row stop the macro. Answers true when it did something.
local FAR_FAILS = 3
function journey.step()
	if not domains.can("nav") then
		return false
	end
	local d = (S.get("EnableNav") and track.route() ~= nil and not track.done()) and track.distance(S.get("JourneyToRouteMetres")) or nil
	local far = d ~= nil and d > S.get("JourneyToRouteMetres")
	local hunt_now = state.hunt_due and state.hunt ~= nil
	if not hunt_now and not far then
		state.far_fails, state.hunt_tried = 0, false
		return false
	end
	run.set_state("Travelling")
	-- Told to hunt somewhere: there. Far from the route: to the hunting place, else (none, or still
	-- far once there) to the route's nearest waypoint.
	local where, why
	local to_hunt = hunt_now or (state.hunt ~= nil and not state.hunt_tried)
	if to_hunt then
		where, why = state.hunt, "to " .. tostring(state.hunt_name)
	else
		local p = track.route().points[track.nearest() or 1]
		where, why = p and p.position, "back to the route"
	end
	local ok, r = false, "no place to go"
	local here = game.player.position
	local block = hunt_now and patrol.block(here)
	if block and block == patrol.block(where) and (where.drop or (not where.x and here.cell == where.cell)) then
		-- Map from the character's actual room, even while the room data
		-- loads. Keep the original destination for the next trip back.
		ok = true
	elseif where ~= nil then
		ok, r = journey.travel(where, why)
	end
	if not run.going() or (hunt_now and where ~= state.hunt) then return true end
	if ok then
		state.hunt_due = false
		if hunt_now then journey.reached_hunt() end
		state.far_fails = 0
		state.hunt_tried = state.hunt_tried or to_hunt
		if track.route() ~= nil then
			track.route().at = nil
		end
		return true
	end
	state.far_fails = state.far_fails + 1
	if state.far_fails >= FAR_FAILS then
		if hunt_now then
			parts.engine.stop("could not travel to " .. tostring(state.hunt_name) .. ": " .. tostring(r))
		else
			parts.engine.stop(string.format("the route is %d m away and no journey reaches it (%s)", math.floor(d or -1), tostring(r)))
		end
	end
	return true
end

-- Whether the route is in a dungeon and the character is outside it.
function journey.outside()
	local mapped = track.route() and track.route().dungeon
	return mapped and patrol.block(game.player.position) ~= mapped
end

return journey
