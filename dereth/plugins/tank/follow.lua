-- Following a character: a follow route (VTank's, which follows another player; its MiniRemote's
-- FC follows the selected one). The follower closes to within NavCloseStopRange (VTank's
-- "Follow/Nav Min"; 2 m at least) of its leader and holds there, between its fights, loots and
-- heals: by the client's own follow, which turns as it runs and keeps the leader's pace, or with
-- FollowAroundCorners along the leader's own way, the places it passed. A leader the client does
-- not see is walked to where its own Tank on this machine last said it was (a fellow on the
-- machine's bus, see fellows.lua).

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local track = require("track")
local walk = require("walk")
local journey = require("journey")
local S = require("settings")
local fellows = require("fellows")

local follow = {}
parts.follow = follow

local state = {
	-- The places the leader passed, oldest first, as global metres { x, y, place }: what the follower
	-- walks around corners.
	crumbs = {},
}

-- How far apart the places kept are, metres, and the most kept.
local CRUMB, MAX_CRUMBS = 1.5, 400

function follow.forget()
	state.crumbs = {}
end

-- The leader a follow route names: by its object id while the client knows it (and it bears the
-- name), else the nearest of its name.
function follow.leader(r)
	local o = r.target_id ~= nil and r.target_id ~= 0 and game.world:get(r.target_id) or nil
	if o ~= nil and r.target ~= nil and r.target ~= "" and not people.same_name(o.name, r.target) then
		o = nil
	end
	if o == nil and r.target ~= nil and r.target ~= "" then
		o = people.named(r.target)
	end
	if o ~= nil and o.id == game.player.id then
		return nil
	end
	return o
end

-- Where the leader is, a few times a second, kept as its way while the follower follows it round
-- corners.
function follow.watch_leader()
	local r = track.route()
	if not run.running() or r == nil or r.kind ~= "follow" or not S.get("FollowAroundCorners") then
		return
	end
	local o = follow.leader(r)
	local x, y = nil, nil
	if o ~= nil then
		x, y = places.global_of(o.position)
	end
	if x == nil then
		return
	end
	local last = state.crumbs[#state.crumbs]
	if last == nil or math.sqrt((x - last.x) ^ 2 + (y - last.y) ^ 2) >= CRUMB then
		table.insert(state.crumbs, { x = x, y = y, place = o.position })
		if #state.crumbs > MAX_CRUMBS then
			table.remove(state.crumbs, 1)
		end
	end
end

-- How often the leader is looked at, milliseconds; within how far it has stood still, meters; and for
-- how many looks in a row before it is let go of.
local LOOKED_AT, STOOD, LOOKS = 300, 0.2, 5

-- Follow the leader `o` by the client's own follow, held within `reach`: it turns as it runs and
-- keeps the leader's pace, where a walk to the leader would stop to turn whenever the leader is
-- off to the side. It is stopped for anything more pressing (a fight, a corpse, a heal), when the
-- route is changed or cleared or navigation turned off, and once the follower is caught up with a
-- leader who has stood still a moment (a leader on the move is never let go of), so the macro's
-- other work has its turn; the next step takes it up again. Answers ok, why.
local function follow_leader(o, reach, r)
	local p = nav.follow(o.id, reach)
	-- How many looks in a row have found the leader where it was, and where that was.
	local still, lx, ly = 0, nil, nil
	local cancel = walk.watch_action(LOOKED_AT, function()
		local x, y = places.global_of(o.position)
		if x ~= nil and lx ~= nil and math.sqrt((x - lx) ^ 2 + (y - ly) ^ 2) < STOOD then
			still = still + 1
		else
			still = 0
		end
		lx, ly = x, y
		local d = o:distance()
		local caught_up = d ~= nil and d <= reach and still >= LOOKS
		return track.route() ~= r or not S.get("EnableNav") or caught_up or parts.legs.interrupted()
	end)
	local ok, why = pawait(p)
	cancel()
	return ok, why
end

-- A leader out of sight is walked to when it is this much further off than the reach, and traveled to
-- when it is this far, meters.
local OUT_OF_REACH, TRAVELLED = 3, 150
-- Moments waited beside the leader, and with nobody to follow or a follow that failed, milliseconds.
local BESIDE, NOBODY = 250, 500

-- One step of following: to the leader, or along its way, stopping for anything more pressing.
function follow.step(r)
	run.set_state("Following")
	local reach = track.reach()
	local o = follow.leader(r)
	if o == nil then
		-- Out of the client's sight: where its own Tank last said it was.
		local heard = fellows.heard_place(r.target)
		local d = heard and places.metres_to(heard)
		if d ~= nil and d > reach + OUT_OF_REACH then
			if d > TRAVELLED and journey.travel(heard, "after " .. tostring(r.target)) then
				return
			end
			walk.to(heard, reach, parts.legs.interrupted)
			return
		end
		task.sleep(NOBODY)
		return
	end
	local d = o:distance()
	if d == nil or d <= reach then
		-- Caught up: the way behind is walked no more.
		state.crumbs = {}
		task.sleep(BESIDE)
		return
	end
	if S.get("FollowAroundCorners") then
		-- The places reached are dropped; the next is walked to, the leader's own way.
		local mx, my = places.global_of(game.player.position)
		while state.crumbs[1] ~= nil and mx ~= nil and math.sqrt((state.crumbs[1].x - mx) ^ 2 + (state.crumbs[1].y - my) ^ 2) <= CRUMB do
			table.remove(state.crumbs, 1)
		end
		local next_place = state.crumbs[1]
		if next_place ~= nil then
			local ok, why = walk.to(next_place.place, CRUMB / 2, parts.legs.interrupted)
			if not ok and why ~= "stopped" then
				-- A place the follower cannot reach is passed over.
				table.remove(state.crumbs, 1)
				run.log_as("Timers", "following %s: %s", tostring(o.name), tostring(why))
			end
			return
		end
	end
	local ok, why = follow_leader(o, reach, r)
	if not ok and why ~= "stopped" then
		run.log_as("Timers", "following %s: %s", tostring(o.name), tostring(why))
		task.sleep(NOBODY)
	end
end

return follow
