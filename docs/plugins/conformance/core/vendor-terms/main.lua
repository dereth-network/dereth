-- A vendor's terms: its rates, the item it takes as payment and what the character holds of it,
-- what it buys, and a stock row's amount; a purchase spends the currency, and the vendor's list sent
-- again is a change, not another opening.
local function held(name)
	local n = 0
	for _, it in ipairs(game.inventory.items()) do
		if it.name == name then
			n = n + (it.stack or 1)
		end
	end
	return n
end
local function row(name)
	for _, r in ipairs(vendor.info().stock) do
		if r.name == name then
			return r
		end
	end
end
on("commerce.vendor_opened", function(e)
	print("opened", e.id)
end)
on("commerce.vendor_changed", function(e)
	local v = vendor.info()
	print("changed", e.id, row("Bread").amount, v.currency.server_count, v.money, held("Trade Note"))
end)
commands.add("go", "buy from the vendor", function()
	task.spawn(function()
		print("open", pawait(act.use(0x80000040)))
		local v = vendor.info()
		print("vendor", v.name, v.sell_rate, v.buy_rate)
		print("currency", v.currency.name, v.currency.wcid, v.currency.server_count, v.money)
		print("buys", v.buys.types == 0x20, v.buys.min_value, v.buys.max_value, v.buys.magic)
		local bread, taper = row("Bread"), row("Prismatic Taper")
		print("bread", bread.price, bread.amount, bread.unlimited, bread.value, bread.type)
		print("taper", taper.amount, taper.unlimited, taper.max_stack)
		print("buy", pawait(vendor.buy({ { id = 0x80000041, count = 1 } })))
	end)
end)
