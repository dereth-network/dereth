-- Doors (VTank's OpenDoors). Before a leg of the route is walked, a closed door standing across it
-- (within DoorOpenRange of the way) is opened: used, and waited for until it stands open
-- (ethereal), as the client's own journeys open the doors on their way. A door that does not open
-- is locked: its lock is looked at (an appraisal, from within DoorIDRange) and picked with a lockpick
-- the Consumables allow when the character's lockpicking and the pick's bonus beat the lock's
-- resistance by DoorLockpickDiffExcessThreshold (VTank's lockpicks for doors), then the door is used
-- again. One it cannot pick is left as it is: the leg is walked as before (its stuck recovery may
-- find a way round, or the waypoint is skipped), and the route says once that a locked door blocks
-- it. A walk to a monster or a corpse along the client's route opens the doors that route passes
-- the same way.

local parts = require("parts")
local run = require("run")
local places = require("places")
local track = require("track")
local walk = require("walk")
local S = require("settings")
local retreat = require("retreat")
local recharge = require("recharge")

local doors = {}
parts.doors = doors

local state = {
	locked = {}, -- the doors found locked this run, by id
	pick_bonus = {}, -- the lockpicks' bonuses, by id: each is appraised once
}

-- How long a used door is waited for, seconds; and how many times a lock is picked at.
local DOOR_WAIT, PICK_TRIES = 3, 3
-- The properties an appraisal tells: a lock's resistance to picking, a lockpick's bonus.
local RESIST_LOCKPICK, LOCKPICK_MOD = 173, 88

-- A new run tries every door again.
function doors.reset()
	state.locked = {}
	state.pick_bonus = {}
end

-- A leg shorter than this has no door on it; how far past the leg's end a door is looked for; and how
-- far above or below the leg it may stand, meters.
local SHORT_LEG, PAST_END, LEVEL = 0.5, 2, 2

-- The nearest closed door across the leg from the character to `to`, or nil.
function doors.door_across(to)
	local ax, ay, az = places.global_of(game.player.position)
	local bx, by, bz = places.global_of(to)
	if ax == nil or bx == nil then
		return nil
	end
	local dx, dy = bx - ax, by - ay
	local len2 = dx * dx + dy * dy
	if len2 < SHORT_LEG ^ 2 then
		return nil
	end
	if not S.get("OpenDoors") then
		return nil
	end
	local reach = S.metres("DoorOpenRange")
	local best, best_t = nil, nil
	for _, d in ipairs(game.world:find({ class = "Door", within = math.sqrt(len2) + reach + PAST_END })) do
		if d.open == false and not state.locked[d.id] then
			local x, y, z = places.global_of(d.position)
			if x ~= nil then
				local t = ((x - ax) * dx + (y - ay) * dy) / len2
				-- Stacked rooms share door coordinates. Check the height along
				-- the route so a ramp can still reach a door at its far end.
				local height = az + t * ((to.z and bz or az) - az)
				if t > 0 and t < 1 and math.abs(z - height) <= LEVEL then
					local off = math.sqrt((x - (ax + t * dx)) ^ 2 + (y - (ay + t * dy)) ^ 2)
					if off <= reach and (best_t == nil or t < best_t) then
						best, best_t = d, t
					end
				end
			end
		end
	end
	return best
end

-- Use `door` and wait for it to stand open. Answers whether it did, and the use's failure.
local function use_door(door)
	local ok, why = pawait(act.use(door.id))
	local opened = ok and walk.wait_for(function()
		local d = game.world:get(door.id)
		return d == nil or d.open == true
	end, DOOR_WAIT)
	return opened, ok and nil or why
end

-- The character's lockpicking skill, or nil when it has none trained.
local function lockpicking()
	for _, sk in ipairs(game.player.skills or {}) do
		if sk.name == "Lockpick" then
			return sk.training ~= "untrained" and sk.current or nil
		end
	end
	return nil
end

-- The lockpick to pick with: of those the Consumables allow, the one of the highest bonus (each
-- appraised once), and its bonus. Or nil.
local function lockpick()
	local best, best_b = nil, nil
	local allowed = recharge.consumables()
	for _, it in ipairs(game.inventory.items()) do
		if it.class == "Lockpick" and allowed(it.name) and (it.uses == nil or it.uses > 0) then
			local b = state.pick_bonus[it.id]
			if b == nil then
				local ok, a = pawait(act.appraise(it.id))
				b = ok and a and a.ints and a.ints[LOCKPICK_MOD] or 0
				state.pick_bonus[it.id] = b
			end
			if best == nil or b > best_b then
				best, best_b = it, b
			end
		end
	end
	return best, best_b or 0
end

-- Pick the lock of `door` and open it, when the character can (VTank's
-- DoorLockpickDiffExcessThreshold): its lock looked at from within DoorIDRange, then picked at a
-- few times, the door used after each. Answers whether it opened, and why not.
local function pick_lock(door)
	local skill = lockpicking()
	if skill == nil then
		return false, "no lockpicking skill"
	end
	local pick, bonus = lockpick()
	if pick == nil then
		return false, "no lockpick"
	end
	local d = door:distance()
	if d ~= nil and d > S.metres("DoorIDRange") then
		walk.to(door, S.metres("DoorIDRange"))
	end
	local ok, a = pawait(act.appraise(door.id))
	local resist = ok and a and a.ints and a.ints[RESIST_LOCKPICK] or nil
	if resist ~= nil and skill + bonus < resist + S.get("DoorLockpickDiffExcessThreshold") then
		return false, string.format("its lock (%d) is beyond picking (%d)", resist, skill + bonus)
	end
	for i = 1, PICK_TRIES do
		local picked, why = pawait(act.use_on(pick.id, door.id))
		if not picked then
			run.note("picking %s with %s: %s", tostring(door.name), pick.name, tostring(why))
		end
		if use_door(door) then
			run.count("picked")
			run.note("picked the lock of %s (%d tries)", tostring(door.name), i)
			return true
		end
	end
	return false, string.format("its lock did not give in %d tries", PICK_TRIES)
end

-- Use `door` and wait for it to stand open, picking its lock when it is locked and the character
-- can. Answers true once it stands open; one that does not is taken for locked (false, and why).
function doors.open(door)
	local opened, why = use_door(door)
	if not opened then
		opened, why = pick_lock(door)
	end
	if opened then
		run.count("doors")
		retreat.opened_door()
		return true
	end
	state.locked[door.id] = true
	return false, why
end

-- Open the closed door across the leg to `to`, if there is one; answers when it stands open, or
-- once it is taken for locked.
function doors.open_across(to)
	local door = doors.door_across(to)
	if door == nil then
		return
	end
	run.note("route: opening %s", tostring(door.name))
	local opened, why = doors.open(door)
	if opened then
		run.note("route: %s is open", tostring(door.name))
		return
	end
	run.note("route: a locked door (%s) blocks the way to waypoint %d%s", tostring(door.name), track.route() and track.route().at or 0,
		why and (" (" .. tostring(why) .. ")") or "")
	return "locked"
end

return doors
