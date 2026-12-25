-- Remember the ground just crossed, so a hurt fighter has somewhere to go
-- without exploring another room or changing the patrol.
local S = require("settings")
local patrol = require("patrol")
local feedback = require("feedback")
local R = {}

local trail, cooldown, opened, group_check = {}, 0, nil, 0
local last_rest, last_fight = -math.huge, -math.huge
local escaped_at, chased, cleared_at = -math.huge, false, -math.huge
local withdrawn

function R.resume()
	withdrawn = nil
end

function R.clear()
	trail, cooldown, opened, group_check = {}, 0, nil, 0
	last_rest, last_fight = -math.huge, -math.huge
	R.resume()
	escaped_at, chased, cleared_at = -math.huge, false, -math.huge
end

-- An open door can still block sight while it swings. Wait for the
-- next attack decision, when we know the target and actual range.
function R.opened_door()
	opened = os.clock()
end

function R.before_shot(E, reach, set_state, distance)
	local now = os.clock()
	local recent = opened and now - opened < 3
	opened = nil
	-- A blind corner can put a group in striking distance during the
	-- opening cast. After that, give each volley a chance to land.
	if not recent and now < group_check then return false end
	if not recent and distance > (E.target().ranged and 3 or 7) then
		if distance > 20 or ((E.target().ranged or E.target().checked_group) and not E.target().watch) then return false end
		E.target().checked_group = true
		return R.try(E, reach, set_state, "rush")
	end
	group_check = now + 1
	return R.try(E, reach, set_state, "pull")
end

local function enabled(E)
	return E.running() and not E.paused() and S.get("RetreatWhenHurt") and S.get("EnableNav")
		and host.has("nav.path") and nav.walkable ~= nil
end

-- A place (a cell and offset, or an outdoor route's map coordinates) in world metres.
local function point(E, p)
	local x, y, z = E.global_of(p)
	if x then
		return { x = x, y = y, z = z, block = patrol.block(p), pos = p }
	end
end

-- Watch a distant group while getting the launcher or wand ready.
-- A long opening cast can leave the character surrounded at a corner.
function R.watch(E, casting)
	if not enabled(E) or #trail < 2 or not S.get("UseRangedReach") or E.trip() or E.btrip() or E.corpse() then return end
	local foes = game.world:find({ monster = true, within = 20, limit = 12, sort = "distance" })
	local minimum = casting and 2 or 3
	if #foes < minimum then return end
	local here = point(E, game.player.position)
	if not here then return end
	-- Keep positions behind a corner too. Only count a charge once the
	-- attacker has come into view on this floor.
	local seen = {}
	for _, o in ipairs(foes) do
		local p, hp = point(E, o.position), o:health()
		if p and p.block == here.block and math.abs(p.z - here.z) <= 3 and not o:iid(44)
			and (not hp or hp.fraction ~= 0) then
			table.insert(seen, { id = o.id, d = o:distance() or 0 })
			if #seen >= 6 then break end
		end
	end
	if #seen >= minimum then return { at = os.clock(), here = here.pos, seen = seen, casting = casting } end
end

-- Only a real approach warrants giving up a clear shot. Recheck the
-- target and the player's position if the weapon was ready immediately.
local function rushing(E, focus, target)
	local watch = focus.watch
	focus.watch = nil
	-- A spell gives us the whole cast to observe the group. Do not
	-- pause again between casts, or follow an old volley after moving.
	if watch and watch.casting then
		if os.clock() - watch.at > 6 or (E.return_distance(watch.here) or math.huge) > 0.5 then return false end
	else
		if not watch or os.clock() - watch.at > 1.5 or (E.return_distance(watch.here) or math.huge) > 0.5 then
			watch = R.watch(E)
		end
		if not watch then return false end
		local delay = 0.55 - (os.clock() - watch.at)
		if delay > 0 then task.sleep(math.ceil(delay * 1000)) end
		if not enabled(E) or not E.fighting(target) or focus ~= E.target()
			or (E.return_distance(watch.here) or math.huge) > 0.5 or os.clock() - watch.at > 2 then return nil end
	end
	local here = point(E, game.player.position)
	if not here then return false end
	local closing, count = {}, 0
	for _, old in ipairs(watch.seen) do
		local o = game.world:get(old.id)
		if o and old.d - (o:distance() or math.huge) >= 1.5 then
			local p, hp = point(E, o.position), o:health()
			if p and p.block == here.block and math.abs(p.z - here.z) <= 3
				and (not hp or hp.fraction ~= 0) and not o:iid(44) and nav.sight(o) == true then
				closing[old.id], count = true, count + 1
			end
		end
	end
	return count >= 2 and closing or false
end

function R.sample(E)
	if not E.running() or E.paused() or not S.get("EnableNav") or not host.has("nav.path") or not nav.walkable then
		if #trail > 0 then R.clear() end
		return
	end
	local p = point(E, game.player.position)
	local h = game.player.health
	local info = session.info()
	if not p or (info and info.portal_space) or (h and h.current == 0) then
		R.clear()
		return
	end
	local now = os.clock()
	local battle = math.max(E.hurt_at() or -math.huge, E.tally().defended_at or -math.huge)
	if withdrawn and now - battle > 8 and h and h.current and h.max
		and h.current >= h.max * S.share("Recharge-NoTarg-HitP") then R.resume() end
	if battle > last_fight and now - battle < 1 then
		p.fight, last_fight = battle, battle
	end
	local last = trail[#trail]
	if last then
		local dist = (p.x - last.x)^2 + (p.y - last.y)^2 + (p.z - last.z)^2
		if p.block ~= last.block or dist > 36 or now - last.at > 3 then
			R.clear()
		elseif dist < 1 then
			last.at, last.fight = now, p.fight or last.fight
			return
		end
	end
	p.at = now
	if #trail == 48 then table.remove(trail, 1) end
	table.insert(trail, p)
end

-- Increasing the distance at the far end is not enough. Reject walks
-- through a pursuer or past another monster on the way.
local function safer(a, b, others, reach, closing)
	local dx, dy = b.x - a.x, b.y - a.y
	local dd = dx*dx + dy*dy
	if dd < 25 or dd > 144 or math.abs(a.z - b.z) > 2 then return false end
	local enemy = others[1]
	local after = (b.x - enemy.x)^2 + (b.y - enemy.y)^2
	if after > reach * reach then return false end
	local before = (a.x - enemy.x)^2 + (a.y - enemy.y)^2
	if after < before then
		-- A side passage can give ground to both pursuers while coming
		-- slightly nearer a distant, stationary target across the room.
		if not closing or after < 100 or math.sqrt(before) - math.sqrt(after) > 2 then return false end
	end
	for _, m in ipairs(others) do
		local x, y = m.x - a.x, m.y - a.y
		if closing and closing[m.id] and (x-dx)^2 + (y-dy)^2 <= x*x + y*y then return false end
		local t = math.min(1, (x*dx + y*dy) / dd)
		if t > 0 and (x - t*dx)^2 + (y - t*dy)^2 < 36 then return false end
	end
	return true
end

local function portals(E, within)
	within = within or 18
	local exits = {}
	local function mark(p)
		local x, y, z = E.global_of(p)
		if x then table.insert(exits, { x = x, y = y, z = z }) end
	end
	local r, here = E.route(), game.player.position
	if r and r.traps and not r.modified and here and here.cell and math.floor(here.cell / 65536) == r.dungeon then
		for _, spot in ipairs(r.traps) do mark(spot) end
	end
	for _, o in ipairs(game.world:find({ class = "Portal", within = within })) do mark(o.position) end
	if host.has("nav.journey") then
		local known = nav.known_portals({ within = within, limit = 32 })
		if #known == 32 then return end
		for _, p in ipairs(known) do
			if not p.retired then mark(p.from) end
		end
	end
	return exits
end

-- A long rest where guards just fell can last until they reappear.
-- Keep clear of the places they fought, and of live monsters even on
-- the far side of the proposed resting place.
local function quiet_ground(p, threats, now)
	for _, m in ipairs(threats) do
		if math.abs(m.z - p.z) < 4 and (p.x - m.x)^2 + (p.y - m.y)^2 < 18^2 then return false end
	end
	for _, t in ipairs(trail) do
		if t.fight and now - t.fight < 300 and (t.x - p.x)^2 + (t.y - p.y)^2 < 10^2 then return false end
	end
	return true
end

-- A portal, a drop or another pack may be just behind the character.
-- Retrace a short walk, or let the caller replan.
local function recent_step(E, rest)
	local a = point(E, game.player.position)
	if not a or #trail < 2 or (E.return_distance(trail[#trail].pos) or math.huge) > 5 then return end
	local exits = portals(E, rest and 26 or 12)
	if not exits then return end
	local monsters = game.world:find({ monster = true, within = rest and 40 or 12, limit = 25 })
	if #monsters >= 25 then return end
	local threats = {}
	for _, o in ipairs(monsters) do
		local p, hp = point(E, o.position), o:health()
		if p and (not hp or hp.fraction ~= 0) and not o:iid(44) then table.insert(threats, p) end
	end
	local now, probes = os.clock(), 0
	for i = #trail, 1, -1 do
		local b = trail[i]
		if now - b.at > (rest and 180 or 30) or a.block ~= b.block then break end
		local x, y = b.x - a.x, b.y - a.y
		local d = x*x + y*y
		if d > (rest and 20^2 or 25) then break end
		if d >= (rest and 12^2 or 4) and math.abs(a.z - b.z) <= 1.5
			and not patrol.crosses(exits, a, b) and not patrol.crosses(threats, a, b, 5)
			and (not rest or quiet_ground(b, threats, now)) then
			local step = nav.walkable(a.pos, b.pos)
			if step and step.clear then return b.pos, math.deg(math.atan2(x, y)) % 360 end
			probes = probes + 1
			if probes >= 3 or (step and step.busy) then break end
		end
	end
end

local function step_back(E, to, heading, rest)
	local start, health = os.clock(), game.player.health
	local previous = game.player.position
	local function done()
		local hp, info = game.player.health, session.info()
		-- A teleport or position correction cancels this short, checked walk.
		if (E.return_distance(previous) or math.huge) > 6 then return true end
		previous = game.player.position
		return not E.running() or E.paused() or not S.get("EnableNav") or not E.can("nav")
			or (info and info.portal_space) or os.clock() - start > (rest and 6 or 2)
			or (rest and (not enabled(E) or not S.get("RestWhenIdle") or (E.tally().defended_at or -1) > start))
			or (hp and health and hp.current and health.current and hp.current < health.current)
	end
	pawait(nav.face(heading, { at_once = true }))
	if E.active_run() and not done() then E.walk(to, 0.7, done) end
end

function R.unstick(E)
	if not E.active_run() then return end
	E.count("stuck")
	local to, heading
	if S.get("EnableNav") and E.can("nav") and host.has("nav.path") and nav.walkable then
		to, heading = recent_step(E)
	end
	if not to then
		E.note("stuck: no clear step back")
		return
	end
	E.note("stuck: backing off %.1f m", E.metres_to(to))
	step_back(E, to, heading)
end

-- Sight at the destination can be required for a shot, forbidden for
-- cover, or immaterial when making space against a melee attacker.
local function destination(E, target, reach, sight, pull, closing)
	local a = point(E, game.player.position)
	local enemy = point(E, target.position)
	if not a or not enemy or a.block ~= enemy.block then return end
	enemy.id = target.id
	local others = { enemy }
	local threats = game.world:find({ monster = true, within = 20, limit = 25, sort = "distance" })
	if #threats >= 25 then return end
	local pack = false
	for _, o in ipairs(threats) do
		local p = point(E, o.position)
		if p and p.block == a.block and math.abs(p.z - a.z) < 5 and o.id ~= target.id then
			local hp = o:health()
			if (not hp or hp.fraction ~= 0) and not o:iid(44) then
				p.id = o.id
				table.insert(others, p)
				if pull and not pack and (o:distance() or math.huge) <= 7 then
					pack = nav.sight(o) == true
				end
			end
		end
	end
	if pull and not pack then return end
	local exits = portals(E)
	if not exits then return end
	local attempts, now = 0, os.clock()
	for _, b in ipairs(trail) do
		if b.block == a.block and now - b.at < 40 and safer(a, b, others, reach, closing)
			and not patrol.crosses(exits, a, b) then
			local step = nav.walkable(a.pos, b.pos)
			if step and step.clear and (sight == nil or nav.sight(target, b.pos) == sight) then
				return b.pos, math.deg(math.atan2(b.x - a.x, b.y - a.y)) % 360
			end
			attempts = attempts + 1
			if attempts >= 4 or (step and step.busy) then return end
		end
	end
end

function R.try(E, reach, set_state, mode)
	if not enabled(E) or #trail < 2 or os.clock() < cooldown
		or not S.get("EnableCombat") or E.trip() or E.btrip() or (E.corpse() and mode ~= "pull") or E.buff_only()
		or E.hunt_due() or E.missing("nav") or E.missing("combat") then return false end
	local h = game.player.health
	if not h or not h.max or h.max <= 0 or not h.current then return false end
	-- Losing with nothing left to heal with: getting out is the only way to live. Otherwise a
	-- character this low is better off finishing the fight than turning its back.
	local desperate = not mode and h.current < h.max * 0.4 and E.can_heal ~= nil and not E.can_heal()
	if h.current < h.max * 0.25 and not desperate then return false end
	local pull, shot = mode == "pull", mode == "shot"
	local hit = feedback.pressure()
	if not mode and (hit <= 0 or h.current > h.max * 0.85) then return false end
	local weapon = E.wielded_weapon()
	local ranged = weapon and (weapon.class == "WandStaffOrb" or weapon.class == "MissileWeapon")
	local struggling = desperate
		or (E.last_heal() and os.clock() - E.last_heal() < 4 and h.current < h.max * 0.55)
	if mode and not ranged then return false end
	if not mode and not struggling and (not ranged or hit < h.max * 0.14) then return false end
	local focus = E.target()
	local target = focus and game.world:get(focus.id)
	local hp = target and target:health()
	if not target or (hp and hp.fraction == 0) then
		if mode then return false end
		target = E.choose_target(4, true)
	end
	local d = target and target:distance()
	if not d or (pull and (d > 7 or not S.get("UseRangedReach"))) then return false end
	if h.current > math.max(h.max * 0.5, hit * 2.25) and d <= S.metres("AttackDistance")
		and feedback.finish(focus, target) and nav.sight(target) == true then return false end
	local rush, moving = mode == "rush"
	if rush then
		moving = rushing(E, focus, target)
		if moving == nil then return true end
		if not moving then return false end
		group_check = os.clock() + 1
	end
	local cover = not mode and d > 4
	if cover and (not feedback.threat(target.id) or nav.sight(target) ~= true) then return false end
	if not pull then cooldown = os.clock() + 1 end
	local sight
	if mode and not rush then sight = true elseif cover then sight = false end
	local to, heading = destination(E, target, reach, sight, pull, moving)
	if not to then return false end
	local started = os.clock()
	cooldown = started + ((rush or pull or (ranged and not mode and not cover)) and 4 or 9)
	feedback.stop()
	if focus then
		focus.reason = (rush or pull) and "backing away from a group" or shot and "finding a clear shot"
			or cover and "taking cover" or "making space"
	end
	set_state("Retreating")
	E.count("retreats")
	E.note("falling back %.0f m from %s", E.metres_to(to), target.name)
	-- A shot already in flight or a pet can finish the first pursuer
	-- during the turn. Keep making space while another is still close.
	local function done()
		if not enabled(E) or not S.get("EnableCombat") or E.missing("nav") or E.missing("combat") then return true end
		local health = game.player.health
		if os.clock() - started > (desperate and 6 or 2) then return true end
		if not desperate and health and health.current and health.current < h.max * 0.25 then return true end
		if focus and focus == E.target() and game.world:get(focus.id) then return false end
		return shot or not E.choose_target(12, true)
	end
	pawait(nav.face(heading, { at_once = true }))
	if E.active_run() and not done() then E.walk(to, 0.8, done) end
	-- Discard the steps just retraced so the next retreat can continue
	-- on safe ground, even when we came through a narrow doorway.
	if E.active_run() and (E.metres_to(to) or math.huge) <= 1.5 then
		for i = #trail, 1, -1 do
			if trail[i].pos == to then
				for j = #trail, i + 1, -1 do trail[j] = nil end
				trail[i].at = os.clock()
				break
			end
		end
	end
	return true
end

-- Do not turn into a pursuer, including the first turn the path
-- planner makes when a wall prevents a straight run to the goal.
local function away_from(here, p, threats)
	local dx, dy = p.x - here.x, p.y - here.y
	local length2 = dx*dx + dy*dy
	if length2 < 0.01 then return false end
	for _, m in ipairs(threats) do
		local x, y = m.x - here.x, m.y - here.y
		if x*dx + y*dy > 0 and (x*dy - y*dx)^2 < 4*length2 then return false end
	end
	return true
end

-- Pull back only as far as we can check for portals and other
-- monsters. A room cleared several minutes ago can be full again.
local function corridor(E, here, metres, rest)
	local margin = rest and 18 or 10
	local exits = portals(E, metres + 10)
	if not exits then return end
	local nearby = game.world:find({ monster = true, within = metres + margin, sort = "distance", limit = 32 })
	local others = {}
	for i, o in ipairs(nearby) do
		local d = o:distance() or 0
		if i == 32 then metres = math.min(metres, d - (rest and margin or 9)) end
		if (rest or d > 5) and not o:iid(44) then
			local p, hp = point(E, o.position), o:health()
			if p and p.block == here.block and (not hp or hp.fraction ~= 0) then
				if rest and d <= 5 and math.abs(p.z - here.z) <= 3 then return end
				table.insert(others, p)
			end
		end
	end
	if metres < 8 then return end
	return { exits = exits, others = others, reach = metres }
end

local function clear_leg(area, a, b)
	return not patrol.crosses(area.exits, a, b) and not patrol.crosses(area.others, a, b, 9)
end

local function clear_path(E, here, to, threats, area)
	local step = nav.walkable(here.pos, to)
	if step and step.clear then return true end
	local ok, path = pawait(nav.path(to))
	if not ok or path.complete == false or not E.active_run() then return false end
	local prev, length = here, 0
	for i = 2, #path.points do
		local p = point(E, path.points[i])
		if not p or p.block ~= here.block or not clear_leg(area, prev, p) then return false end
		if length < 5 and (p.x - here.x)^2 + (p.y - here.y)^2 > 0.25
			and not away_from(here, p, threats) then return false end
		length = length + math.sqrt((p.x - prev.x)^2 + (p.y - prev.y)^2 + (p.z - prev.z)^2)
		if length > area.reach * 1.6 then return false end
		prev = p
	end
	return length >= 5
end

-- A group can appear while a journey is already under way. Look
-- ahead in the current direction of travel, ignoring the pursuers.
local function lookout(E, previous)
	return function()
		local a = point(E, game.player.position)
		if not a or a.block ~= previous.block then return true end
		local dx, dy = a.x - previous.x, a.y - previous.y
		previous = a
		local length = math.sqrt(dx*dx + dy*dy)
		if length < 0.2 then return false end
		local b = { x = a.x + dx * 12 / length, y = a.y + dy * 12 / length, z = a.z }
		for _, o in ipairs(game.world:find({ monster = true, within = 14, limit = 16, sort = "distance" })) do
			local p = point(E, o.position)
			if p and p.block == a.block and patrol.crosses({ p }, a, b, 6) and not o:iid(44) then
				local hp = o:health()
				if (not hp or hp.fraction ~= 0) and nav.sight(o) == true then
					E.note("stopping short of %s during the retreat", o.name or "a monster")
					return true
				end
			end
		end
		return false
	end
end

-- A second retreat continues from the waypoint actually reached. The
-- forward patrol still has to return to the interrupted leg after healing.
local function withdrew(E, from, way)
	if not E.active_run() or (E.return_distance(from.pos) or 0) < 5 then return end
	local r = E.route()
	local at, nearest = nil, 8
	if way and r == way.route and r.at == way.goal then
		for j = 1, way.stop do
			local d = E.return_distance(way[j].pos)
			if d and d < nearest then at, nearest = way[j].index, d end
		end
	end
	withdrawn = { route = r, goal = r and r.at, at = at, from = from, arrived = os.clock() }
end

-- Somewhere `metres` back the way the character came, in the block it stands in: back along the
-- patrol, past the waypoints it already cleared, or with no patrol the oldest ground of the trail.
local function back_along(E, metres, threats, rest)
	local here = point(E, game.player.position)
	if not here then return end
	local r = E.route()
	if withdrawn and (withdrawn.route ~= r or withdrawn.goal ~= (r and r.at)
		or withdrawn.from.block ~= here.block) then R.resume() end
	local area = corridor(E, here, metres, rest)
	if not area then return end
	metres = area.reach
	local now = os.clock()
	local function away(p)
		if rest and (math.abs(here.z - p.z) > 1.5 or not quiet_ground(p, area.others, now)) then return false end
		if withdrawn and patrol.crosses({ withdrawn.from }, here, p, 8) then return false end
		return away_from(here, p, threats) and clear_leg(area, here, p)
	end
	if r and r.points and r.at and #r.points > 1 then
		-- A patrol doubles back through dead ends, so ground far back along it can be a step away:
		-- go by the distance from here, over the waypoints within twice `metres` of walking.
		local prev, walked, i = here, 0, withdrawn and withdrawn.at or r.at
		local way = { route = r, goal = r.at }
		local best, far = nil, math.max(metres / 3, rest and 12 or 8)^2
		local step = r.step or (r.reversed and -1 or 1)
		for _ = 1, #r.points - 1 do
			i = i - step
			if i < 1 or i > #r.points then
				if r.kind ~= "circular" then break end
				i = i < 1 and #r.points or 1
			end
			local p = r.points[i] and r.points[i].position and point(E, r.points[i].position)
			if not p or p.block ~= here.block then break end
			walked = walked + math.sqrt((p.x - prev.x)^2 + (p.y - prev.y)^2 + (p.z - prev.z)^2)
			prev = p
			if walked > metres * 2 then break end
			way[#way + 1] = { index = i, pos = p.pos }
			local d = (p.x - here.x)^2 + (p.y - here.y)^2 + (p.z - here.z)^2
			if d >= far and d <= metres * metres and away(p) then
				best, far, way.stop = p, d, #way
				if d >= metres * metres then break end
			end
		end
		if best then return best.pos, way, area end
	end
	if rest then return end
	-- Else the farthest of the ground just crossed, if a run there is worth making.
	local best, far = nil, 64
	for _, p in ipairs(trail) do
		local d = (p.x - here.x)^2 + (p.y - here.y)^2 + (p.z - here.z)^2
		if p.block == here.block and d >= far and d <= metres * metres and away(p) then best, far = p, d end
	end
	return best and best.pos, nil, area
end

-- A fight can follow us all the way to the end of a retreat.
-- The most recent footsteps lead straight back to the pursuers.
-- Continue along the cleared part of the patrol instead.
local function after_chase(E, fought)
	if not withdrawn.at or fought <= withdrawn.arrived or not E.route_walk then return end
	local here = point(E, game.player.position)
	if not here then return end
	local hit = E.hurt_at()
	local to, way, area = back_along(E, 24, {}, true)
	if not to or not way or not clear_path(E, here, to, {}, area) then return end
	if E.hurt_at() ~= hit or (E.tally().defended_at or -1) > fought or not E.can("nav") then return end
	local stop = lookout(E, here)
	return to, function()
		local start = os.clock()
		E.route_walk(to, function() return (E.metres_to(to) or math.huge) < 2 end, function()
			return not enabled(E) or not S.get("RestWhenIdle") or not E.can("nav")
				or E.hurt_at() ~= hit or (E.tally().defended_at or -1) > fought
				or os.clock() - start > 8 or stop()
		end)
		withdrew(E, here, way)
	end
end

function R.before_rest(E, fought, set_state)
	local now = os.clock()
	if not enabled(E) or not S.get("EnableCombat") or E.missing("nav") or not E.route()
		or E.route_done() or E.trip() or E.btrip() or E.corpse() or E.hunt_due() or E.buff_only()
		or fought <= 0 or now - fought > 20 or now - last_rest < 90 then return false end
	local to, walk, heading
	if withdrawn then
		to, walk = after_chase(E, fought)
	else
		to, heading = recent_step(E, true)
	end
	if not to or not E.active_run() then return false end
	last_rest = now
	feedback.stop()
	set_state("Retreating")
	E.count("retreats")
	E.note("moving back to rest %.0f m from the fight", E.metres_to(to))
	if walk then walk() else step_back(E, to, heading, true) end
	return true
end

function R.repeated(E, name)
	local d = E.danger()[name]
	return d and d.unsafe_until and os.time() < d.unsafe_until
end

-- A name rejected for combat can still be in the path of a running
-- patrol. Stop short only for two recent, confirmed deaths to that
-- monster. A walk away or on another floor is still safe.
function R.in_path(E, destination)
	if not E.danger_until() or os.time() >= E.danger_until() or not enabled(E)
		or not S.get("EnableCombat") or E.btrip() or E.trip() then return end
	if not destination then
		local r = E.route()
		local step = r and r.points and r.points[r.at]
		if E.corpse() or not step or step.kind ~= "point" or not step.position then return end
		destination = E.in_dungeon(step.position)
	end
	local a, b = point(E, game.player.position), point(E, destination)
	if not a or not b or a.block ~= b.block then return end
	for _, o in ipairs(game.world:find({ monster = true, within = 16, limit = 24, sort = "distance" })) do
		if R.repeated(E, o.name) and not o:iid(44) then
			local p, hp = point(E, o.position), o:health()
			if p and p.block == a.block and math.abs(p.z - a.z) < 3 and (not hp or hp.fraction ~= 0)
				and patrol.crosses({ p }, a, b, 10) and nav.sight(o) == true then return o end
		end
	end
end

-- A group can leave the body and still be directly between the
-- character and the body. Watch the next stretch, including when the
-- body has not streamed in yet. Ignore guards that are behind a wall.
function R.crowd_in_path(E, destination, foes)
	if #foes < 3 then return end
	local a, b = point(E, game.player.position), point(E, destination)
	if not a or not b or a.block ~= b.block or (a.x - b.x)^2 + (a.y - b.y)^2 < 12^2 then return end
	local count = 0
	for _, o in ipairs(foes) do
		if (o:distance() or math.huge) > 22 then break end
		local p = point(E, o.position)
		if p and p.block == a.block and math.abs(p.z - a.z) < 3 and patrol.crosses({ p }, a, b, 10) then
			local hp = o:health()
			if (not hp or hp.fraction ~= 0) and not o:iid(44) and nav.sight(o) == true then
				count = count + 1
			end
		end
	end
	if count >= 3 then return count end
end

-- Overwhelmed: losing health faster than it can be won back, several monsters on the character,
-- or hurt with nothing left to heal with. Standing to drink potions in a crowd only dies more
-- slowly. Run back the way the patrol came, through rooms already cleared, until the blows stop,
-- and let healing or rest happen there. Answers whether it ran.
function R.escape(E, set_state, blocked)
	if not enabled(E) or not S.get("EnableCombat") or E.trip() or E.btrip() or E.buff_only()
		or E.missing("nav") or E.route_walk == nil then return false end
	local now = os.clock()
	if now - escaped_at < 1 then return false end
	local h = game.player.health
	if not h or not h.max or h.max <= 0 or not h.current or h.current <= 0 then return false end
	local health = h.current / h.max
	if health >= 0.6 and not blocked then return false end
	local taken, burst = feedback.damage()
	-- A single attacker can outpace the best available heal. A recent
	-- dose that lost ground is evidence even below the usual healing floor.
	local last = E.heal_marks()[#E.heal_marks()]
	local falling = last and now - last.at < 5 and health <= last.before and burst >= h.max * 0.15
	local lethal = burst >= h.current and health >= 0.25
	if not chased and now - escaped_at < ((falling or lethal) and 6 or 20) then return false end
	local here, threats = point(E, game.player.position), {}
	if not here then return false end
	for _, o in ipairs(game.world:find({ monster = true, within = 5, limit = 12, sort = "distance" })) do
		local p, hp = point(E, o.position), o:health()
		if p and p.block == here.block and math.abs(p.z - here.z) <= 2
			and (not hp or hp.fraction ~= 0) and not o:iid(44) and nav.sight(o) ~= false then
			table.insert(threats, p)
		end
	end
	local close = #threats
	if close == 0 then return false end
	local heals = E.can_heal == nil or E.can_heal()
	local losing = taken >= h.max * 0.3 and (close >= 2 or lethal or (not heals and health < 0.5))
	local mobbed = close >= 3
	local spent = health < 0.4 and not heals
	if not (blocked or losing or mobbed or spent or falling) then return false end
	local to, way, area = back_along(E, 30, threats)
	if not to or not clear_path(E, here, to, threats, area) then return false end
	local blocked_ahead = lookout(E, here)
	escaped_at = now
	feedback.stop()
	set_state("Escaping")
	E.count("retreats")
	E.note("escaping %.0f m back along the patrol: %d close, %d damage in 6 s, health %d%%",
		E.metres_to(to) or -1, close, taken, math.floor(health * 100))
	local quiet
	local function safe()
		local _, burst = feedback.damage()
		if burst > 0 then
			quiet = nil
			return false
		end
		quiet = quiet or os.clock()
		return os.clock() - quiet > 4
	end
	-- A walk up a winding stair can outlast several hits. If the
	-- pursuers are still landing blows, leave time for a potion.
	local heal = false
	E.route_walk(to, function() return (E.metres_to(to) or math.huge) < 2 end, function()
		local elapsed = os.clock() - now
		if not E.running() or E.paused() or elapsed > 20 then return true end
		local hp = game.player.health
		if heals and hp and hp.current and hp.current < h.current
			and hp.current <= h.max * 0.25 and E.can("heal") then
			heal = true
			return true
		end
		return blocked_ahead() or (elapsed > 5 and safe())
	end)
	local _, burst = feedback.damage()
	chased = not heal and burst > 0
	if heal then escaped_at = os.clock() end
	withdrew(E, here, way)
	return true
end

-- Badly hurt with nothing to heal with, and a monster wandering near that has not come at the
-- character yet: walk away from it, back along the patrol, rather than wait for it or fight it at
-- a fraction of health. Answers whether it walked.
function R.keep_clear(E, set_state)
	if not enabled(E) or not S.get("EnableCombat") or E.trip() or E.btrip() or E.buff_only() or E.corpse()
		or E.missing("nav") or E.route_walk == nil then return false end
	local now = os.clock()
	if now - cleared_at < 15 then return false end
	local h = game.player.health
	if not h or not h.max or h.max <= 0 or not h.current or h.current <= 0 or h.current / h.max >= 0.5 then
		return false
	end
	local taken = feedback.damage()
	if taken > 0 then return false end
	if E.can_heal and E.can_heal() then return false end
	local near, threats, here = nil, {}, point(E, game.player.position)
	if not here then return false end
	for _, o in ipairs(game.world:find({ monster = true, within = 15, limit = 12, sort = "distance" })) do
		local p, hp = point(E, o.position), o:health()
		if p and p.block == here.block and math.abs(p.z - here.z) <= 3
			and (not hp or hp.fraction ~= 0) and not o:iid(44) and nav.sight(o) == true then
			near = near or o
			table.insert(threats, p)
		end
	end
	if not near then return false end
	local to, way, area = back_along(E, 25, threats)
	if not to or not clear_path(E, here, to, threats, area) then return false end
	local blocked_ahead = lookout(E, here)
	cleared_at = now
	feedback.stop()
	set_state("Keeping clear")
	E.count("retreats")
	E.set_target(nil)
	E.note("keeping clear of %s at %d%% health: %.0f m back along the patrol", tostring(near.name),
		math.floor(h.current / h.max * 100), E.metres_to(to) or -1)
	E.route_walk(to, function() return (E.metres_to(to) or math.huge) < 2 end, function()
		local hit = feedback.damage()
		return not E.running() or E.paused() or hit > 0 or os.clock() - now > 15 or blocked_ahead()
	end)
	withdrew(E, here, way)
	return true
end

return R
