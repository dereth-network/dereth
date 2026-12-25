-- A hidden trigger can take several buffs in one step. Learn its position
-- from the character's effects. One incident is a warning. Only a second
-- at the same spot changes the route.
local T = {}
local records, before, pending, last
local LIMIT = 64

function T.reset()
	records, before, pending, last = nil, nil, nil, nil
end

function T.cancel()
	before, pending = nil, nil
end

local function read()
	if records then return records end
	local ok, rows = pcall(function() return store.character.tank_traps end)
	records = {}
	if ok and type(rows) == "table" then
		for i = math.max(1, #rows - LIMIT + 1), #rows do
			local row = rows[i]
			if type(row) == "table" and type(row.cell) == "number" and math.floor(row.cell / 65536) == row.block
				and type(row.count) == "number" and row.count >= 1
				and type(row.x) == "number" and type(row.y) == "number" and type(row.z) == "number" then
				table.insert(records, row)
			end
		end
	end
	return records
end

local function save()
	local ok = pcall(function() store.character.tank_traps = records end)
	if not ok then print("Tank could not save suspected trap locations.") end
end

function T.points(block)
	local out = {}
	for _, row in ipairs(read()) do
		if row.block == block and row.count >= 2 then table.insert(out, row) end
	end
	return out
end

local function update(E, block)
	local r = E.route()
	if r and r.rooms and not r.modified and r.dungeon == block then
		r.traps, r.remap = T.points(block), true
		E.set_route_done(false)
	end
end

function T.command(E, block, arg)
	if not block then return "Enter a dungeon first." end
	if arg == "clear" then
		local rows = read()
		for i = #rows, 1, -1 do
			if rows[i].block == block then table.remove(rows, i) end
		end
		before, pending, last = nil, nil, nil
		save()
		update(E, block)
		return "Cleared trap locations in this dungeon."
	end
	if arg and arg ~= "status" then return "/tank traps [clear]" end
	local avoided, seen = 0, 0
	for _, row in ipairs(read()) do
		if row.block == block then
			if row.count >= 2 then avoided = avoided + 1 else seen = seen + 1 end
		end
	end
	return string.format("Buff loss spots in %04X, %d avoided, %d seen once. /tank traps clear", block, avoided, seen)
end

local function near(a, b)
	return a.block == b.block and math.abs(a.z - b.z) < 3 and (a.x - b.x)^2 + (a.y - b.y)^2 <= 4^2
end

local function record(E, spot, lost)
	local now = os.clock()
	if last and now - last.at < 10 and near(spot, last) then return end
	last = spot
	spot.at = now
	local rows, count = read(), 1
	for i, row in ipairs(rows) do
		if near(spot, row) then
			count = row.count + 1
			table.remove(rows, i)
			break
		end
	end
	table.insert(rows, { block = spot.block, cell = spot.cell, x = spot.x, y = spot.y, z = spot.z, count = count })
	if #rows > LIMIT then table.remove(rows, 1) end
	save()
	if count >= 2 then update(E, spot.block) end
	local message = string.format("%d buffs lost early in %08X at %.1f, %.1f, %.1f. %s",
		lost, spot.cell, spot.x, spot.y, spot.z, count >= 2 and "Marked for patrols." or "Watching for a repeat.")
	E.note("%s", message)
	E.trips.loss(message)
end

local function inside(E)
	if not E.running() or E.paused() or E.corpse() then return end
	local p, h = game.player.position, game.player.health
	if not p or p.ns or not p.cell or p.cell % 65536 < 256 or not p.x or not p.y or not p.z
		or not h or not h.current or h.current <= 0 or session.info().portal_space then return end
	return p, math.floor(p.cell / 65536)
end

local function family(e)
	return e.category and e.category > 0 and e.category or -e.spell
end

-- Remember only timed, beneficial spells well away from natural expiry.
-- Bind each sample to this hunt and this indoor block.
function T.sample(E)
	if pending then return end
	local p, block = inside(E)
	if not p then before = nil return end
	local effects = {}
	for _, e in ipairs(game.player.enchantments or {}) do
		if e.spell and e.beneficial == true and e.remaining and e.remaining > 30 and e.remaining < math.huge then
			effects[e.spell] = family(e)
		end
	end
	before = { run = E.tally(), block = block, effects = effects, at = os.clock() }
end

-- The host sends one removal per spell. Take the first position, then
-- allow a short burst to finish and same-family replacements to arrive.
function T.removed(E, spell)
	local old = before
	if pending or not old or not old.effects[spell] or old.run ~= E.tally() or os.clock() - old.at > 3 then return end
	local p, block = inside(E)
	if not p or old.block ~= block then return end
	local spot = { block = block, cell = p.cell, x = p.x, y = p.y, z = p.z }
	pending = spot
	task.after(300, function()
		if pending ~= spot then return end
		pending, before = nil, nil
		local here, current = inside(E)
		if not here or current ~= block or E.tally() ~= old.run or os.clock() - old.at > 4 then return end
		local missing = {}
		for _, cat in pairs(old.effects) do missing[cat] = true end
		for _, e in ipairs(game.player.enchantments or {}) do
			if e.spell and e.beneficial ~= false then missing[family(e)] = nil end
		end
		local lost = 0
		for _ in pairs(missing) do lost = lost + 1 end
		if lost >= 2 then record(E, spot, lost) end
		T.sample(E)
	end)
end

-- If a narrow entrance opens into a wider hall, a trigger on its
-- centerline need not close the whole hall. Only use a bend when
-- both directions have been checked on the loaded floor.
function T.bypass(spot, a, b, crosses, active)
	if not nav.stand or not nav.walkable or not host.has("nav.path") or not a or not b then return end
	if math.abs(a.z - b.z) > 0.5 or math.abs(a.z - spot.z) > 0.5 then return end
	local dx, dy = b.x - a.x, b.y - a.y
	local length = math.sqrt(dx * dx + dy * dy)
	if length < 12 or length > 48 then return end
	dx, dy = dx / length, dy / length
	local along = (spot.x - a.x) * dx + (spot.y - a.y) * dy
	if along < 6 or length - along < 6 then return end
	local function stand(from, forward, side)
		local p = { cell = from.cell, x = spot.x + forward * dx - side * dy,
			y = spot.y + forward * dy + side * dx, z = a.z }
		local ground = nav.stand(p, { within = 0.6 })
		local at = ground and ground.at
		if at and at.cell and bit32.rshift(at.cell, 16) == spot.block and math.abs(at.z - a.z) <= 0.5 then return at end
	end
	local function clear(p, q)
		if not p or not q or crosses(p, q) or crosses(q, p) then return false end
		if task.checkpoint then task.checkpoint() end
		if not active() then return false end
		local over, back = nav.walkable(p, q), nav.walkable(q, p)
		return over and over.clear and back and back.clear
	end
	-- A small difference in where the loss was observed can put a
	-- turn right on a doorway seam. Test each end separately and
	-- reuse the floor checks when trying the other side of the hall.
	local function approach(from, direction, room)
		local turns = {}
		return function(corner)
			for i, distance in ipairs({ 5.6, 6.4, 7.2, 5.2 }) do
				if not active() then return end
				if distance < room then
					if turns[i] == nil then
						local p = stand(spot, direction * distance, 0)
						turns[i] = clear(from, p) and p or false
					end
					local turn = turns[i]
					if turn then
						-- Allow a meter to stop on the approach. The unadjusted
						-- segment alone can be clear but too tight at a run.
						local past = { x = turn.x - direction * dx, y = turn.y - direction * dy, z = turn.z }
						if not crosses(past, corner) and not crosses(corner, past)
							and clear(turn, corner) then return turn end
					end
				end
			end
		end
	end
	local start, finish = approach(a, -1, along), approach(b, 1, length - along)
	for _, offset in ipairs({ 1.6, 2.95, 1.2 }) do
		for _, side in ipairs({ 4.5, -4.5, 4.25, -4.25 }) do
			if not active() then return end
			local first, last = stand(spot, -offset, side), stand(spot, offset, side)
			if clear(first, last) then
				local enter, leave = start(first), finish(last)
				if enter and leave then return enter, first, last, leave end
			end
			task.sleep(0)
		end
	end
end

return T
