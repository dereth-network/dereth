-- Verify the shop inventory and the actual return independently of Tank.
local origin, x, y = $ORIGIN
local hunting, loot = $HUNT, $LOOT
local original, drops, short, long
local started, done, away = false, false, false
local departure, z, closest, last, walked = nil, nil, math.huge, nil, 0

-- Compare object ids across the hunt and shop. A sale counter alone
-- cannot tell us whether the hunter lost a spare or sold a new weapon.
local function found_weapon()
	local before, found = {}, {}
	for _, item in ipairs(game.inventory.items()) do
		local id = item.id
		if not original then
			before[id] = true
			if item.wcid == 352 then short = id end
			if item.wcid == 351 then long = id end
		elseif not original[id] and (item.class == "MeleeWeapon" or item.class == "MissileWeapon") then
			found[id] = item.name
		end
	end
	if not original and short and long then original = before end
	drops = found
	return next(found) ~= nil
end

local function report(distance)
	local held, present = {}, {}
	for _, item in ipairs(game.inventory.items()) do
		present[item.id] = true
		local id = item.wcid
		if id == 27326 or id == 20630 or id == 352 or id == 351 or id == 20631 or id == 691 or id == 300 or id == 31717 then
			print(string.format("held %s id %d x%d", item.name, id, item.stack or 1))
		end
		held[id] = (held[id] or 0) + (item.stack or 1)
	end
	local money = game.player_int(20) or 0
	local returned = away and distance <= 10
	local result = string.format("short swords %d, long swords %d, tinctures %d, notes %d, cash %d, distance %.1f, open %s",
		held[352] or 0, held[351] or 0, held[27326] or 0, held[20630] or 0, money, distance, tostring(vendor.info() ~= nil))
	-- This character starts with 250 arrows of a different kind but the same name.
	result = result .. string.format(", tapers %d, lead scarabs %d, arrows %d + %d",
		held[20631] or 0, held[691] or 0, held[31717] or 0, held[300] or 0)
	local swords = not held[352] and held[351] == 1
	local sold = 0
	if loot then
		for id, name in pairs(drops) do
			if not present[id] then
				sold = sold + 1
				print(string.format("sold new %s, object %d", name, id))
			end
		end
		swords = present[short] and present[long] and sold > 0
	end
	if returned and vendor.info() == nil and swords and held[27326] == 5
		and held[20631] == 50 and held[691] == 10 and held[31717] == 250 and held[300] == 200
		and held[20630] == 1 and money >= 25000 then result = "ready: " .. result end
	if hunting then
		result = result .. string.format(", left at waypoint %d, reached %d after return", departure, last)
	end
	if loot then result = result .. ", new weapons sold " .. sold end
	files.save_data("result.txt", result)
	done = true
end

-- Only the trial hunter receives a single tincture at setup. Use it
-- after reaching the fifth waypoint so the refill begins in the dungeon.
local function drink(p, waypoint)
	local me = session.info()
	if me.world ~= "Conformance" or me.account ~= "tanktrial"
		or (game.player.name or ""):gsub("^%+", "") ~= "Tanktester" then return end
	for _, item in ipairs(game.inventory.items()) do
		if item.wcid == 27326 then
			x, y, z, departure = p.x, p.y, p.z, waypoint
			local id = item.id
			task.spawn(function()
				local ok, why = pawait(act.use(id))
				local message = ok and "used the last tincture" or "could not use the tincture: " .. tostring(why)
				files.save_data("result.txt", message .. " at waypoint " .. waypoint)
			end)
			return
		end
	end
end

task.every(250, function()
	if done then return end
	local running = status.read("network.dereth.tank", "running")
	local p = game.player.position
	if not p then return end
	local block = bit32.rshift(p.cell, 16)
	if running and block == origin then started = true end
	if not started then return end
	if running and block == 0xCE95 and (not hunting or departure) then away = true end
	if not hunting then
		if running == false and block == origin then report(math.sqrt((p.x - x)^2 + (p.y - y)^2)) end
		return
	end
	if not running or block ~= origin then return end
	local patrol = status.read("network.dereth.tank", "patrol")
	if not patrol or patrol.block ~= origin then return end
	if not departure then
		local ready = not loot or found_weapon()
		if ready and patrol.at >= 5 then drink(p, patrol.at) end
	elseif not away then
		-- The patrol can continue for a while before the coast is clear.
		if loot then found_weapon() end
		x, y, z, departure = p.x, p.y, p.z, patrol.at
	elseif math.abs(z - p.z) < 3 then
		closest = math.min(closest, math.sqrt((p.x - x)^2 + (p.y - y)^2 + (p.z - z)^2))
		-- Passing the entrance is not enough. Require more patrol steps
		-- beyond the interrupted leg after a return to the same spot.
		if closest <= 10 then
			if last and last ~= patrol.at then walked = walked + 1 end
			last = patrol.at
			if walked >= 3 and last > departure then report(closest) end
		end
	end
end)
