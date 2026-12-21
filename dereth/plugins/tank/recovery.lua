-- A second death can leave gear in two places. Visit the newest body
-- first, then work back through the saved death positions. Keep the
-- current position at the top level for older character stores.
local R = { TIMEOUT = 1800 }
local RETRIES = 3

local function record(c)
	return {
		at = c.at, died = c.died, name = c.name, deaths = c.deaths,
		worn = c.worn, id = c.id, killer = c.killer,
	}
end

local function save(E, c)
	E.corpse = c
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

function R.load(E)
	local c = store.character.tank_corpse
	E.corpse = c and pending(record(c), c.earlier, c.handled) or nil
end

function R.died(E, p, is_ammo, killer)
	local previous = E.corpse
	local again = previous and (previous.deaths or 0) + 1 or 0
	if again >= RETRIES then
		E.note("corpse: given up after dying %d times on the way back", again)
		save(E, nil)
		E.corpse_lost = string.format("gave up the corpse after dying %d times on the way back", again)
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
	save(E, pending({
		at = { cell = p.cell, x = p.x, y = p.y, z = p.z }, died = os.time(),
		name = "Corpse of " .. tostring(game.player.name), deaths = again, worn = worn, killer = killer,
		notice = true,
	}, earlier, handled))
end

-- Combat notices identify a monster by name. Only treat that name as a
-- threat when it is standing over this body and on the same floor.
function R.guard(E, o)
	local c = E.corpse
	if not c or not c.killer or c.killer ~= o.name or E.btrip or E.trip then return false end
	local p = o.position
	local x, y, z = E.global_of(p)
	local cx, cy, cz = E.global_of(c.at)
	return x and cx and math.abs(z - cz) <= 3 and (x - cx)^2 + (y - cy)^2 <= 36
end

-- A group can stop just outside aggro range after the weapon is out.
-- Only finish an already opened body, from arm's reach, after the group
-- stays back for six quiet seconds. A new hit or approach resets the wait.
local function can_finish(E, c, body, nearest)
	if not c.id or c.id ~= body.id or nearest < 8^2 or (E.return_distance(body.position) or math.huge) > 2 then
		c.clear_since, c.nearest = nil, nil
		return false
	end
	local distance, now = math.sqrt(nearest), os.clock()
	if not c.clear_since or distance < c.nearest - 1 then
		c.clear_since, c.nearest = now, distance
	elseif distance > c.nearest then
		c.nearest = distance
	end
	return now - math.max(c.clear_since, E.hurt_at or 0, E.tally.defended_at or 0) >= 6
end

-- Recheck the approach while walking and the area around the body
-- between pickups. A group can follow the character in from a hallway.
function R.risk(E, c, body)
	local on_path = E.retreat.in_path(E, c.at)
	if on_path then return on_path.name end
	local nearby = game.world:find({ monster = true, within = 60, limit = 32, sort = "distance" })
	local blocked = E.retreat.crowd_in_path(E, c.at, nearby)
	if blocked then return nil, blocked, true end
	if not body then return end
	local at = body.position
	local cx, cy, cz = E.global_of(at)
	if not cx then return end
	local close, group, nearest = 0, 0, math.huge
	for _, m in ipairs(nearby) do
		local mx, my, mz = E.global_of(m.position)
		local d2 = mx and (mx - cx)^2 + (my - cy)^2
		if d2 and d2 <= 18^2 and math.abs(mz - cz) <= 3 and not m:iid(44) then
			local hp = m:health()
			if hp and hp.fraction == 0 then continue end
			local clear = nav.sight(at, m.position)
			-- A group can close the last few meters while we open the
			-- corpse. Count the farther members only across open ground.
			if clear == true or (d2 <= 12^2 and clear ~= false) then
				group = group + 1
				nearest = math.min(nearest, d2, (m:distance() or math.huge)^2)
				if d2 <= 12^2 then close = close + 1 end
				if R.guard(E, m) and (E.retreat.repeated(E, m.name)
					or ((c.deaths or 0) > 0 and E.dangerous(m.name))) then return m.name end
			end
		end
	end
	if (close >= 1 and group >= 3) or (close >= 2 and (E.disarmed or not E.can_heal())) then
		if not can_finish(E, c, body, nearest) then return nil, group end
	else
		c.clear_since, c.nearest = nil, nil
	end
end

-- An old walk, open or pickup can finish after another death. Only
-- advance the recovery it belongs to. A body can stay in the scene
-- after the last item has been taken from it.
function R.advance(E, c, id)
	if c ~= E.corpse then return end
	local next_body = table.remove(c.earlier)
	if next_body then
		if id then table.insert(c.handled, id) end
		next_body.deaths = c.deaths
		pending(next_body, c.earlier, c.handled)
		E.note("corpse: back for an earlier one (%d left)", 1 + #c.earlier)
	end
	save(E, next_body)
end

function R.message(E, e)
	local c = E.corpse
	if not c or not c.notice or (e.kind ~= "default" and e.kind ~= "system") then return end
	local text = tostring(e.text or "")
	if text == "You have retained all your items. You do not need to recover your corpse!"
		or text == "You do not need to recover your corpse!" then
		E.note("corpse: nothing was left in it")
		R.advance(E, c)
	end
end

-- A nearby corpse of the same name could be one of the other deaths,
-- including one a floor above this one. Match the saved place in 3D.
function R.find(E, c)
	if c ~= E.corpse then return end
	local x, y, z = E.global_of(c.at)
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
	for _, o in ipairs(game.world:find({ class = "Corpse", within = 60 })) do
		local victim = o:iid(18) or 0
		if (victim == game.player.id or (victim == 0 and string.lower(o.name or "") == want))
			and candidate(o.id) then
			local bx, by, bz = E.global_of(o.position)
			if bx and math.abs(bz - z) <= 3 then
				local d = (bx - x)^2 + (by - y)^2 + (bz - z)^2
				if o.id == c.id then return o end
				if d <= 12^2 and d < distance then best, distance = o, d end
			end
		end
	end
	return best
end

-- Once opened, remember which body this is through another death or login.
function R.opened(E, c, id)
	if c.id ~= id and E.corpse == c then
		c.id = id
		save(E, c)
	end
end

return R
