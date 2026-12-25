-- A second death can leave gear in two places. Visit the newest body
-- first, then work back through the saved death positions. Keep the
-- current position at the top level for older character stores.

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local vitals = require("vitals")
local retreat = require("retreat")
local bb = require("buffbot")

local recovery = {}
parts.recovery = recovery

local state = {
	-- The corpse gone back to: { at, died, name, deaths, worn, id, killer, tries, items, earlier,
	-- handled, … }; or nil.
	corpse = nil,
	lost = nil, -- why a corpse was given up, until the run is stopped for it
}

function recovery.corpse() return state.corpse end
function recovery.lost() return state.lost end
function recovery.set_lost(v) state.lost = v end

-- How long after the death a corpse is gone back for, seconds.
recovery.TIMEOUT = 30 * 60
-- How many deaths on the way back give it up.
local RETRIES = 3

local function record(c)
	return {
		at = c.at, died = c.died, name = c.name, deaths = c.deaths,
		worn = c.worn, id = c.id, killer = c.killer,
	}
end

local function save(c)
	state.corpse = c
	local saved
	if c then
		saved = record(c)
		saved.earlier, saved.handled = c.earlier, c.handled
	end
	store.character.tank_corpse = saved
end

local function pending(c, earlier, handled)
	c.earlier, c.handled = earlier or {}, handled or {}
	c.tries, c.items = 0, {}
	return c
end

function recovery.load()
	local c = store.character.tank_corpse
	state.corpse = c and pending(record(c), c.earlier, c.handled) or nil
end

function recovery.died(p, is_ammo, killer)
	local previous = state.corpse
	local again = previous and (previous.deaths or 0) + 1 or 0
	if again >= RETRIES then
		run.note("corpse: given up after dying %d times on the way back", again)
		save(nil)
		state.lost = string.format("gave up the corpse after dying %d times on the way back", again)
		return
	end
	-- Include gear still on a previous corpse. Either one might be
	-- the first to give it back when the bodies are side by side.
	local worn, earlier, handled = {}, {}, {}
	if previous then
		earlier, handled = previous.earlier, previous.handled
		table.insert(earlier, record(previous))
		for _, id in ipairs(previous.worn or {}) do worn[#worn + 1] = id end
	end
	for _, it in ipairs(game.world:find({ wielder = game.player.id })) do
		if it.class ~= "MeleeWeapon" and it.class ~= "MissileWeapon" and it.class ~= "WandStaffOrb"
			and not is_ammo(it) and not table.find(worn, it.id) then
			worn[#worn + 1] = it.id
		end
	end
	save(pending({
		at = { cell = p.cell, x = p.x, y = p.y, z = p.z }, died = os.time(),
		name = "Corpse of " .. tostring(game.player.name), deaths = again, worn = worn, killer = killer,
		notice = true,
	}, earlier, handled))
end

-- How near the body the killer stands over it, meters.
local OVER_BODY = 6

-- Combat notices identify a monster by name. Only treat that name as a
-- threat when it is standing over this body and on the same floor.
function recovery.guard(o)
	local c = state.corpse
	if not c or not c.killer or c.killer ~= o.name or bb.trip() or parts.refill.trip() then return false end
	local p = o.position
	local x, y, z = places.global_of(p)
	local cx, cy, cz = places.global_of(c.at)
	return x and cx and math.abs(z - cz) <= places.SAME_FLOOR and (x - cx)^2 + (y - cy)^2 <= OVER_BODY^2
end

-- Arm's reach of the body, and how far off the group must keep to finish it, meters.
local ARMS_REACH, KEPT_OFF = 2, 8

-- A group can stop just outside aggro range after the weapon is out.
-- Only finish an already opened body, from arm's reach, after the group
-- stays back for six quiet seconds. A new hit or approach resets the wait.
local function can_finish(c, body, nearest)
	if not c.id or c.id ~= body.id or nearest < KEPT_OFF^2 or (places.return_distance(body.position) or math.huge) > ARMS_REACH then
		c.clear_since, c.nearest = nil, nil
		return false
	end
	local distance, now = math.sqrt(nearest), os.clock()
	if not c.clear_since or distance < c.nearest - 1 then
		c.clear_since, c.nearest = now, distance
	elseif distance > c.nearest then
		c.nearest = distance
	end
	return now - math.max(c.clear_since, vitals.hurt_at() or 0, run.tally().defended_at or 0) >= vitals.QUIET
end

-- How far the monsters about the body are looked for, and how many of them; how near it one is part of
-- the group, and stands close, meters.
local AROUND, AROUND_MOST, IN_GROUP, STANDS_CLOSE = 60, 32, 18, 12
-- What a character cannot take on: one close with this many in the group, or, with nothing to fight or
-- heal with, two close.
local GROUP, PAIR = 3, 2

-- Recheck the approach while walking and the area around the body
-- between pickups. A group can follow the character in from a hallway.
function recovery.risk(c, body)
	local on_path = retreat.in_path(parts.engine, c.at)
	if on_path then return on_path.name end
	local nearby = game.world:find({ monster = true, within = AROUND, limit = AROUND_MOST, sort = "distance" })
	local blocked = retreat.crowd_in_path(parts.engine, c.at, nearby)
	if blocked then return nil, blocked, true end
	if not body then return end
	local at = body.position
	local cx, cy, cz = places.global_of(at)
	if not cx then return end
	local close, group, nearest = 0, 0, math.huge
	for _, m in ipairs(nearby) do
		local mx, my, mz = places.global_of(m.position)
		local d2 = mx and (mx - cx)^2 + (my - cy)^2
		if d2 and d2 <= IN_GROUP^2 and math.abs(mz - cz) <= places.SAME_FLOOR and not people.owner(m) then
			local hp = m:health()
			if hp and hp.fraction == 0 then continue end
			local clear = nav.sight(at, m.position)
			-- A group can close the last few meters while we open the
			-- corpse. Count the farther members only across open ground.
			if clear == true or (d2 <= STANDS_CLOSE^2 and clear ~= false) then
				group = group + 1
				nearest = math.min(nearest, d2, (m:distance() or math.huge)^2)
				if d2 <= STANDS_CLOSE^2 then close = close + 1 end
				if recovery.guard(m) and (retreat.repeated(parts.engine, m.name)
					or ((c.deaths or 0) > 0 and parts.targets.dangerous(m.name))) then return m.name end
			end
		end
	end
	if (close >= 1 and group >= GROUP) or (close >= PAIR and (parts.arms.disarmed() or not parts.healing.can_heal())) then
		if not can_finish(c, body, nearest) then return nil, group end
	else
		c.clear_since, c.nearest = nil, nil
	end
end

-- An old walk, open or pickup can finish after another death. Only
-- advance the recovery it belongs to. A body can stay in the scene
-- after the last item has been taken from it.
function recovery.advance(c, id)
	if c ~= state.corpse then return end
	local next_body = table.remove(c.earlier)
	if next_body then
		if id then table.insert(c.handled, id) end
		next_body.deaths = c.deaths
		pending(next_body, c.earlier, c.handled)
		run.note("corpse: back for an earlier one (%d left)", 1 + #c.earlier)
	end
	save(next_body)
end

function recovery.message(e)
	local c = state.corpse
	if not c or not c.notice or (e.kind ~= "default" and e.kind ~= "system") then return end
	local text = tostring(e.text or "")
	if text == "You have retained all your items. You do not need to recover your corpse!"
		or text == "You do not need to recover your corpse!" then
		run.note("corpse: nothing was left in it")
		recovery.advance(c)
	end
end

-- Whose corpse it is, a property of it.
local VICTIM = 18
-- How far the corpse is looked for, and how far from where the character fell it may lie, meters.
local SEEN, DRIFT = 60, 12

-- A nearby corpse of the same name could be one of the other deaths,
-- including one a floor above this one. Match the saved place in 3D.
function recovery.find(c)
	if c ~= state.corpse then return end
	local x, y, z = places.global_of(c.at)
	if not x then return end
	local want, best, distance = string.lower(c.name), nil, math.huge
	local function candidate(id)
		if c.id then return id == c.id end
		if table.find(c.handled, id) then return false end
		for _, other in ipairs(c.earlier) do
			if other.id == id then return false end
		end
		return true
	end
	for _, o in ipairs(game.world:find({ class = "Corpse", within = SEEN })) do
		local victim = o:iid(VICTIM) or 0
		if (victim == game.player.id or (victim == 0 and string.lower(o.name or "") == want))
			and candidate(o.id) then
			local bx, by, bz = places.global_of(o.position)
			if bx and math.abs(bz - z) <= places.SAME_FLOOR then
				local d = (bx - x)^2 + (by - y)^2 + (bz - z)^2
				if o.id == c.id then return o end
				if d <= DRIFT^2 and d < distance then best, distance = o, d end
			end
		end
	end
	return best
end

-- Once opened, remember which body this is through another death or login.
function recovery.opened(c, id)
	if c.id ~= id and state.corpse == c then
		c.id = id
		save(c)
	end
end

return recovery
