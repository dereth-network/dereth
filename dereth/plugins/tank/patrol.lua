-- A patrol of the connected rooms in one indoor landblock. Only reciprocal openings are
-- traversed, so every branch has a way back. The movement engine still handles doors and walls.
local P = { traps = require("traps") }

function P.block(p)
	if p and p.ns == nil and p.cell and p.cell % 65536 >= 256 then
		return math.floor(p.cell / 65536)
	end
end

-- A portal's name as its destination's: "Portal to Drudge Hideout" and "Drudge Hideout Portal" both
-- name "Drudge Hideout", as the Navigator reads them.
function P.destination_name(portal)
	return string.match(portal, "^[Pp]ortal [Tt]o (.+)$") or string.match(portal, "^(.+) [Pp]ortal$") or portal
end

-- Read only entrances to this block. A newly learned portal can name
-- an unknown dungeon while the character stands in it.
local entrances
function P.clear_location()
	entrances = nil
end

function P.location()
	local here = game.player.position
	local block = P.block(here)
	if not block then return end
	if not entrances or entrances.block ~= block or os.clock() >= entrances.refresh then
		entrances = { block = block, refresh = os.clock() + 30 }
		local counts, best = {}, 0
		local list = host.has("nav.journey") and nav.known_portals({ landblock = block, limit = 128 }) or {}
		for _, e in ipairs(list) do
			if not e.retired and e.name and P.block(e.to) == block and P.block(e.from) ~= block then
				local name = P.destination_name(e.name)
				local count = (counts[name] or 0) + 1
				counts[name] = count
				if count > best or (count == best and name < entrances.name) then
					entrances.name, best = name, count
				end
				table.insert(entrances, { name = name, to = e.to })
			end
		end
	end
	if not entrances.name then return string.format("Dungeon 0x%04X", block) end
	for _, e in ipairs(entrances) do
		local p = e.to
		if p.cell == here.cell and p.x and p.y and p.z
			and (here.x - p.x)^2 + (here.y - p.y)^2 + (here.z - p.z)^2 <= 16 then
			return e.name .. " • At the drop"
		end
	end
	return "Inside " .. entrances.name
end

-- A surface portal can stand on an ordinary room floor. Include both the world's
-- known exits and the live objects, which can appear after the map was read.
local function portals(block)
	local out = {}
	local function add(p)
		if P.block(p) == block and p.x and p.y and p.z then table.insert(out, p) end
	end
	for _, o in ipairs(game.world:find({ class = "Portal" })) do add(o.position) end
	if host.has("nav.journey") then
		for _, e in ipairs(nav.known_portals({ landblock = block, limit = 256 })) do
			if not e.retired then add(e.from) end
		end
	end
	return out
end

-- Keep a body width clear of the trigger. A room directly above the portal
-- is safe. Allow the character to walk away from a nearby landing.
local function crosses(exits, a, b, radius)
	if not a or not b or not a.x or not b.x then return false end
	if #exits == 0 then return false end
	local x, y, z = b.x - a.x, b.y - a.y, (b.z or 0) - (a.z or 0)
	local length = x*x + y*y + z*z
	for _, p in ipairs(exits) do
		local dx, dy, dz = p.x - a.x, p.y - a.y, p.z - (a.z or 0)
		local t = length == 0 and 0 or math.min(1, (dx*x + dy*y + dz*z) / length)
		if t > 0 or length == 0 then
			local u, v, w = dx - t*x, dy - t*y, dz - t*z
			if u*u + v*v + w*w < (radius or 4)^2 and math.abs(w) < 3 then return true end
		end
	end
	return false
end

P.crosses = crosses

-- A fight can take us several rooms from the next waypoint. From
-- there, let the patrol bring us back before chasing farther away.
function P.diverts(r, here, target, radius)
	if not r or not r.rooms or r.modified or not r.at or not r.dungeon
		or P.block(here) ~= r.dungeon or P.block(target) ~= r.dungeon then return false end
	local point = r.points[r.at]
	local goal = point and point.position
	if not goal or not goal.x or not here.x or not target.x then return false end
	local d = (here.x - goal.x)^2 + (here.y - goal.y)^2
	return d > radius^2 and (target.x - goal.x)^2 + (target.y - goal.y)^2 >= d
end

function P.crosses_portal(r, a, b)
	if not r or not r.dungeon or P.block(a) ~= r.dungeon or P.block(b) ~= r.dungeon then return false end
	r.portals = r.portals or portals(r.dungeon)
	return crosses(r.portals, a, b)
end

function P.crosses_trap(r, a, b)
	if not r or not r.traps or r.modified or P.block(a) ~= r.dungeon or P.block(b) ~= r.dungeon then return false end
	return crosses(r.traps, a, b)
end

function P.hazard(r, a, b)
	if not r or not r.dungeon or not a or not b then return end
	if P.crosses_portal(r, a, b) then return "portal" end
	if P.crosses_trap(r, a, b) then return "trap" end
	if nav.walkable and host.has("nav.path") and P.block(a) == r.dungeon and P.block(b) == r.dungeon
		and a.x and b.x then
		if (a.x - b.x)^2 + (a.y - b.y)^2 >= 48^2 then return "unknown" end
		local step = nav.walkable(a, b)
		if not step then return "unknown" end
		if step.busy then return "busy" end
		if step.why == "drop" then return "drop" end
	end
end

-- Pick a point inside the largest floor triangle, away from the edges. Ramps may have no flat
-- floor. They connect rooms but do not get a destination of their own.
local function room(c)
	local area, point = 0, nil
	for _, polygon in ipairs(c.floor or {}) do
		local a = polygon[1]
		for i = 2, #polygon - 1 do
			local b, d = polygon[i], polygon[i + 1]
			local size = math.abs((b.x - a.x) * (d.y - a.y) - (d.x - a.x) * (b.y - a.y))
			if size > area and c.bounds then
				area = size
				point = { cell = c.id, x = (a.x + b.x + d.x) / 3, y = (a.y + b.y + d.y) / 3,
					z = c.bounds.min.z }
			end
		end
	end
	local links = {}
	for _, edge in ipairs(c.portals or {}) do
		if not edge.outside and edge.to and P.block({ cell = edge.to }) == math.floor(c.id / 65536) then
			links[edge.to] = true
		end
	end
	return { point = point, links = links }
end

-- Find the closest unexplored room in doorway steps. Once every reachable room has been
-- visited, the same search closes the circuit by the shortest way back to the start.
local function path(cells, from, visited, home, covered)
	local queue, parent = { from }, { [from] = from }
	local i = 1
	while i <= #queue do
		local id = queue[i]
		if (home and id == home) or (not home and not visited[id] and not (covered and covered[id])) then
			local reverse = {}
			while id ~= from do
				table.insert(reverse, id)
				id = parent[id]
			end
			return reverse
		end
		for _, to in ipairs(cells[id].exits) do
			if not parent[to] then
				parent[to] = id
				table.insert(queue, to)
			end
		end
		i = i + 1
		if i % 32 == 0 and task.checkpoint then task.checkpoint() end
	end
end

-- The character can be several rooms off course after a chase. If the
-- planner's shortcut crosses a hazard, approach through the intervening
-- rooms before deciding that a doorway beside the character is blocked.
function P.via(r, here, destination, reach)
	local rooms = r.rooms
	if not here or not rooms or not rooms[here.cell] or not rooms[destination] then return end
	local leg = path(rooms, here.cell, nil, destination)
	if not leg then return end
	for i = #leg, 2, -1 do
		local p = rooms[leg[i]].point
		if p and (p.x - here.x)^2 + (p.y - here.y)^2 > reach^2 then return p end
	end
end

-- Keep an alternate branch when the map already has one. If a
-- hazard severs the only hall, look for verified space along its side.
local function bypasses(cells, bridges, exits, active)
	local function unsafe(a, b) return crosses(exits, a, b) end
	for _, bridge in ipairs(bridges) do
		local id, l, r = bridge.id, bridge.left, bridge.right
		local node, left, right = cells[id], cells[l], cells[r]
		if #node.exits == 0 and left.point and right.point and not left.bent and not right.bent
			and not path(cells, l, nil, r) then
			local enter, a, b, leave = P.traps.bypass(bridge.spot, left.point, right.point, unsafe, active)
			if enter then
				node.original, node.point, node.bent = node.point, a, true
				node.exits = { l, r }
				table.insert(left.exits, id)
				table.insert(right.exits, id)
				node.via = { [l] = {enter}, [r] = {b, leave} }
				left.via, right.via = left.via or {}, right.via or {}
				left.via[id], right.via[id] = {enter}, {leave, b}
			end
		end
	end
end

local function circuit(cells, start, active, previous)
	local block = P.block(start)
	local visible, traps = portals(block), P.traps.points(block)
	local exits = table.clone(visible)
	for _, spot in ipairs(traps) do table.insert(exits, spot) end
	-- Some portals land the character on the return portal. Walk out once,
	-- then close the loop in the next room so it never runs back onto it.
	if crosses(exits, start, start) then
		local next_room
		for _, id in ipairs(cells[start.cell].exits) do
			local at = cells[id].point
			if at and not crosses(exits, start, at) and not crosses(exits, at, at)
				and (not next_room or #cells[id].exits > #cells[next_room].exits) then
				next_room = id
			end
		end
		if not next_room then return nil, "No safe way past the entrance hazard." end
		start = cells[next_room].point
	elseif start.x and start.y and crosses(exits, start, cells[start.cell].point) then
		-- In Arwic Mines the landing is clear, but the room center
		-- would send the character back out. Use the actual landing.
		cells[start.cell].point = start
	end
	local bridges = {}
	for _, spot in ipairs(traps) do
		local node = cells[spot.cell]
		if node and node.point and #node.exits == 2 and node.exits[1] ~= node.exits[2]
			and crosses({spot}, node.point, node.point) and spot.cell ~= start.cell then
			table.insert(bridges, { id = spot.cell, spot = spot, left = node.exits[1], right = node.exits[2] })
		end
	end
	local lost = {}
	-- Cut both directions of an unsafe edge. The planner depends on every
	-- chosen passage being usable on the way back too.
	if #exits > 0 then
		for id, node in pairs(cells) do
			local a = node.point or (id == start.cell and start)
			for i = #node.exits, 1, -1 do
				local next_id = node.exits[i]
				local b = cells[next_id].point or (next_id == start.cell and start)
				if crosses(exits, a, b) or crosses(exits, b, a) then
					if #traps > 0 and (crosses(traps, a, b) or crosses(traps, b, a)) then
						table.insert(lost, { id, next_id })
					end
					table.remove(node.exits, i)
				end
			end
			task.checkpoint()
		end
	end
	if #bridges > 0 then bypasses(cells, bridges, exits, active) end
	-- Take a side room before leaving its junction so a loop need not be walked twice.
	local function first(a, b)
		local dead_a, dead_b = #cells[a].exits == 1, #cells[b].exits == 1
		if dead_a ~= dead_b then return dead_a end
		return a < b
	end
	for _, node in pairs(cells) do
		table.sort(node.exits, first)
		if task.checkpoint then task.checkpoint() end
	end
	local points, visited, covered = {}, {}, {}
	local total, reached = 0, 0
	local current = start.cell
	local function visit(id)
		local at = cells[id].point
		local via = cells[current].via and cells[current].via[id]
		if via then
			for _, turn in ipairs(via) do
				table.insert(points, { kind = "point", position = turn, tight = true, extra = true })
			end
		end
		if at and not visited[id] then
			total = total + 1
			if previous and previous[id] then
				covered[id] = true
				reached = reached + 1
			end
		end
		visited[id], current = true, id
		if at and (via or #points == 0 or points[#points].position.cell ~= id) then
			table.insert(points, { kind = "point", position = at, tight = cells[id].bent })
		end
	end
	visit(current)
	-- After a detour, head for ground still to cover. Finish the loop
	-- through the older branches so later laps still cover the dungeon.
	local defer = previous
	while true do
		local leg = path(cells, current, visited, nil, defer)
		if not leg and defer then
			defer = nil
			leg = path(cells, current, visited)
		end
		local returning = leg == nil
		if returning then leg = path(cells, current, visited, start.cell) end
		for i = #leg, 1, -1 do visit(leg[i]) end
		if returning then break end
		if task.checkpoint then task.checkpoint() end
		if not active() then return nil, "Scan canceled." end
	end
	if #points > 1 and points[1].position.cell == points[#points].position.cell then
		table.remove(points)
	end
	if #points < 2 then return nil, "No connected patrol found." end
	local blocked
	for _, edge in ipairs(lost) do
		if visited[edge[1]] and not visited[edge[2]] then blocked = true break end
	end
	return { kind = "circular", points = points, dungeon = block, rooms = cells, portals = visible, traps = traps,
		trap_blocked = blocked,
		covered = covered, visited = reached, total = total }
end

-- A junction can appear several times in one lap. Count a room only
-- once, when the walk actually reaches it. Route edits invalidate the map.
function P.reached(r, index)
	if not r.covered or r.modified then return end
	local p = r.points[index]
	local id = p and not p.extra and p.position and p.position.cell
	if id and not r.covered[id] then
		r.covered[id] = true
		r.visited = r.visited + 1
	end
end

-- Prefer the movement planner's ground and connections. A visibility portal
-- can be a ceiling, a window, a drop or an exit from the building.
function P.from_rooms(start, layout, active, previous)
	local cells, ids = {}, {}
	local block = P.block(start)
	for i, r in ipairs(layout.rooms) do
		local cell = r.cells[1]
		if cell and P.block({ cell = cell }) == block then
			ids[r.id] = cell
			local middle = r.middle
			if middle and middle.cell ~= cell then middle = nil end
			cells[cell] = { point = middle, exits = {} }
		end
		if i % 32 == 0 then task.checkpoint() end
	end
	if not cells[start.cell] then return nil, "No room at this location." end
	for i, way in ipairs(layout.ways) do
		local a, b = ids[way.a], ids[way.b]
		if a and b and not way.blocked and not way.one_way and not way.drop and not way.outside then
			table.insert(cells[a].exits, b)
			table.insert(cells[b].exits, a)
		end
		if i % 32 == 0 then task.checkpoint() end
	end
	return circuit(cells, start, active, previous)
end

function P.plan(start, active, progress, previous)
	if host.has("nav.path") then
		local ok, layout = pawait(nav.rooms(start))
		if not active() then return nil, "Scan canceled." end
		if ok and #layout.rooms > 0 then
			progress(#layout.rooms)
			return P.from_rooms(start, layout, active, previous)
		end
	end
	if not host.has("game.data") then return nil, "No dungeon data." end
	return P.build(start, game.data.cell, active, progress, previous)
end

-- Pending cells go to the back of the queue. Each frame can ask for several adjoining rooms,
-- but only once for each one. A failed scan leaves the previous route intact.
function P.build(start, read, active, progress, previous)
	local block = P.block(start)
	if not block then return nil, "Enter a dungeon first." end
	local cells, queue, queued = {}, { start.cell }, { [start.cell] = true }
	local index, count, last = 1, 0, os.clock()
	while index <= #queue do
		if not active() then return nil, "Scan canceled." end
		if os.clock() - last > 15 then return nil, "Dungeon data timed out. Try mapping again." end
		local pending = {}
		for _ = 1, 8 do
			if index > #queue then break end
			local id = queue[index]
			local c, why = read(id)
			index = index + 1
			if why == "pending" then
				table.insert(pending, id)
			elseif c then
				last, count = os.clock(), count + 1
				local node = room(c)
				cells[id] = node
				for to in pairs(node.links) do
					if not queued[to] then
						queued[to] = true
						table.insert(queue, to)
					end
				end
			end
			if task.checkpoint then task.checkpoint() end
		end
		for _, id in ipairs(pending) do table.insert(queue, id) end
		progress(count)
		if index <= #queue then task.sleep(0) end
	end
	if not cells[start.cell] then return nil, "No dungeon data for this cell." end
	for id, node in pairs(cells) do
		node.exits = {}
		for to in pairs(node.links) do
			if cells[to] and cells[to].links[id] then table.insert(node.exits, to) end
		end
		if task.checkpoint then task.checkpoint() end
	end

	for _, node in pairs(cells) do node.links = nil end
	return circuit(cells, start, active, previous)
end

-- After repeated failed attempts, close the passage from the character's current room
-- toward the blocked point in both directions. Inside the destination room, skip only
-- its point. Plan on a copy, so cancellation can never damage the active route.
function P.avoid(r, here, destination, active)
	local rooms = r.rooms
	if not here or not rooms or not rooms[here.cell] or not rooms[destination] then return nil end
	local from = here.cell
	local leg = path(rooms, from, nil, destination)
	if not leg then return nil end
	local to = leg[#leg]
	local cells = {}
	for id, node in pairs(rooms) do
		local exits = {}
		for _, next_id in ipairs(node.exits) do
			if not ((id == from and next_id == to) or (id == to and next_id == from)) then
				table.insert(exits, next_id)
			end
		end
		local copy = { point = node.original or node.point, exits = exits }
		if id == from and not to then copy.point = nil end
		cells[id] = copy
		if task.checkpoint then task.checkpoint() end
	end
	local patrol = circuit(cells, here, active, r.covered)
	if patrol then
		-- The unsafe edge has already gone from this copy. Keep the
		-- warning when closing a bend strands the patrol near the entrance.
		local bend = rooms[from].bent or (to and rooms[to].bent)
		if r.trap_blocked or (bend and patrol.total < r.total) then patrol.trap_blocked = true end
		patrol.reversed = r.reversed
		patrol.detours = (r.detours or 0) + 1
	end
	return patrol
end

-- Nearby room centers and the links between them are a schematic, not
-- the shape of the floor. Keep each report small even in a maze. Thin
-- connectors can carry the search but have no point to draw.
function P.nearby(r, here)
	if not r.rooms or r.modified or not r.dungeon or P.block(here) ~= r.dungeon or not here.z then return end
	local function near(p)
		return p and p.z and math.abs(p.z - here.z) <= 4
			and (p.x - here.x)^2 + (p.y - here.y)^2 <= 60^2
	end
	local function coords(p)
		return math.floor(p.x * 10 + 0.5), math.floor(p.y * 10 + 0.5), math.floor(p.z * 10 + 0.5)
	end
	local passages, triggers, shown, traps = {}, {}, {}, {}
	for _, p in ipairs(r.traps or {}) do
		if near(p) and math.abs(p.z - here.z) < 3 then
			table.insert(traps, { coords(p) })
			if #traps == 12 then break end
		end
	end
	-- A portal seen in the room can also be in the travel atlas. Its
	-- height may differ slightly. They share one mark on the flat map.
	for _, p in ipairs(r.portals or {}) do
		if near(p) then
			local x, y, z = coords(p)
			local key = x .. "," .. y
			if not shown[key] then
				table.insert(triggers, { x, y, z })
				shown[key] = true
				if #triggers == 12 then break end
			end
		end
	end
	local queue, queued, done = { here.cell }, { [here.cell] = true }, {}
	local i, examined = 1, 0
	while i <= #queue and i <= 32 do
		local id = queue[i]
		done[id] = true
		local node = r.rooms[id]
		local previous
		for _, to in ipairs(node and node.exits or {}) do
			examined = examined + 1
			if examined > 96 then return passages, triggers, traps end
			if not queued[to] then
				queued[to] = true
				table.insert(queue, to)
			end
			if not done[to] and previous ~= to and near(node.point) and near(r.rooms[to].point) then
				local a, via = node.point, node.via and node.via[to]
				for k = 1, (via and #via or 0) + 1 do
					local b = via and via[k] or r.rooms[to].point
					local x, y, z = coords(a)
					table.insert(passages, { x, y, z, coords(b) })
					if #passages == 24 then return passages, triggers, traps end
					a = b
				end
			end
			previous = to
		end
		i = i + 1
	end
	return passages, triggers, traps
end

-- Keep the preview within the status board's 1 KiB value limit, independent of the
-- dungeon's size. Coordinates are in tenths of a meter within this landblock.
function P.preview(r)
	if not r or #r.points == 0 then return nil end
	local points, count = {}, #r.points
	local index, step = r.at or 1, r.reversed and -1 or 1
	for _ = 1, math.min(13, count + 1) do
		local p = r.points[index] and r.points[index].position
		if not p or P.block(p) ~= r.dungeon then return nil end
		table.insert(points, { math.floor(p.x * 10 + 0.5), math.floor(p.y * 10 + 0.5), math.floor(p.z * 10 + 0.5) })
		index = (index - 1 + step) % count + 1
	end
	return { block = r.dungeon, at = r.at or 1, count = count, points = points }
end

return P
