-- Observe a real fall in stock, a purchase and another attack in
-- the dungeon. This observer neither requests a trade nor reads Tank.
local wcid, supply, target = $STOCK
local function count()
	local n = 0
	for _, item in ipairs(game.inventory.items()) do
		if item.wcid == wcid then n = n + (item.stack or 1) end
	end
	return n
end

local function watch(block)
	local start, low, bought, merchant, done
	local function report(text)
		print(text)
		files.save_data("refill.txt", text)
	end
	local function inside()
		local p = game.player.position
		return p and bit32.rshift(p.cell, 16) == block
	end
	-- The server can fill a cart and close it in less than one
	-- inventory sample. Listen for both actions before checking stock.
	local ordered, before
	on("commerce.vendor_opened", function(e)
		if not low or inside() or bought then return end
		local shop = game.world:get(e.id)
		merchant, before, ordered = shop and shop.name, count(), false
		if merchant then report(string.format("shopping with %d %s at %s", before, supply, merchant)) end
	end)
	messages.on("Vendor_Buy", function(m)
		if m.dir == "sent" and merchant and not bought and not inside() then ordered = true end
	end)
	task.every(500, function()
		if done or bought then return end
		if inside() then
			if not start or low then return end
			local n = count()
			if n > 0 and n <= target * 0.2 and n < start then
				low = n
				report(string.format("down to %d %s inside the dungeon", low, supply))
			end
		elseif ordered then
			local n = count()
			if n >= target and n > before then
				bought = n
				report(string.format("received %d %s at %s", n - before, supply, merchant))
			end
		end
	end)
	return function(attack)
		if done or not inside() or vendor.info() then return end
		if not start then
			start = count()
			report(string.format("attacking with %d %s", start, supply))
		elseif bought then
			done = true
			report(string.format("resumed: started with %d %s, low at %d, %d to %d at %s, %s back in the dungeon",
				start, supply, low, before, bought, merchant, attack))
		end
	end
end

return { watch = watch }
