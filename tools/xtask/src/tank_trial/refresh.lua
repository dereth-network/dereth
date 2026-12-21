-- Check the actual buffs at every dungeon entry independently of Tank's counters.
local suit, block = { $SPELLS }, $BLOCK
local silent = #suit > 0
local arrivals, inside, dispelled = 0, false, false
-- Keep a timeline before the portal, including casts that share a family
-- with gear. A spell can be on the player even if Tank missed the cast.
local previous = {}
local spot
local function observe()
	local effects = {}
	for _, e in ipairs(game.player.enchantments or {}) do
		if e.beneficial ~= false then
			local key = tostring(e.spell) .. "/" .. tostring(e.caster)
			local left = e.remaining or math.huge
			if not previous[key] or left > previous[key] + 2 then
				print(string.format("%.1f effect %s, spell/caster %s, family %s, %.1f s left",
					os.clock(), e.name or "unknown", key, tostring(e.category), left))
			end
			effects[key] = left
		end
	end
	previous = effects
end

-- Record unexpected losses inside separately from the planned dispel
-- and from any incomplete set at the entrance.
local removed, scheduled = {}, false
on("character.enchantment_removed", function(e)
	if not silent or not inside or not table.find(suit, e.spell) then return end
	table.insert(removed, e.spell)
	if scheduled then return end
	scheduled = true
	local p = game.player.position
	task.after(250, function()
		local lost = removed
		if $REPEAT and p and arrivals == 1 and #lost >= 2 then spot = p end
		removed, scheduled = {}, false
		local harmful = {}
		for _, effect in ipairs(game.player.enchantments or {}) do
			if effect.beneficial == false then table.insert(harmful, effect.name or tostring(effect.spell)) end
		end
		if p then
			print(string.format("%.1f lost %d of %d near %08X [%.1f %.1f %.1f], negative effects [%s]",
				os.clock(), #lost, #suit, p.cell, p.x, p.y, p.z, table.concat(harmful, ", ")))
		end
	end)
end)

local function arrival(n)
	local have = {}
	for _, e in ipairs(game.player.enchantments or {}) do
		if not e.remaining or e.remaining > 0 then have[e.spell] = true end
	end
	local missing = {}
	for _, spell in ipairs(suit) do
		if not have[spell] then table.insert(missing, tostring(spell)) end
	end
	files.save_data("arrival-" .. n .. ".txt", #missing == 0 and "complete" or "missing " .. table.concat(missing, ", "))
end

task.every(250, function()
	if dispelled and not silent then return end
	local p = game.player.position
	if not p then return end
	local was_inside = inside
	inside = bit32.rshift(p.cell, 16) == block
	if silent and not inside then observe() end
	if not inside then return end
	if silent and not was_inside then
		arrivals = arrivals + 1
		arrival(arrivals)
	end
	-- Fire again only when the fully buffed character passes the original
	-- trigger on the second visit. Leave subsequent laps alone.
	if spot and arrivals == 2 and math.abs(spot.z - p.z) < 3 and (spot.x - p.x)^2 + (spot.y - p.y)^2 < 2.5^2 then
		spot = nil
		print(string.format("%.1f requested a second dispel in the same spot", os.clock()))
		chat.command("@dispel")
	elseif not dispelled then
		local sample = status.read("network.dereth.tank", "patrol")
		if sample and sample.block == block and sample.at >= 5 then
			dispelled = true
			print(string.format("%.1f requested the trial dispel", os.clock()))
			chat.command("@dispel")
		end
	end
end)
