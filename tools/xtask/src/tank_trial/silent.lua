-- The trial companion never sends chat. A full visit, a visit
-- interrupted partway through and a request for just the missing spells.
local suit = { $SPELLS }
local fight = require("dereth.combat")
local enabled, busy, orders = false, false, 0

commands.add("buffbot", "Start the trial companion", function()
	enabled = true
end)

local function serve()
	local hunter = game.world:first({ class = "Player", within = 12, sort = "distance" }, function(p)
		return string.gsub(p.name or "", "^%+", "") == "Tanktester"
	end)
	if not hunter then
		print("Request arrived without a visible hunter within 12 m")
		return
	end
	local id = hunter.id
	orders = orders + 1
	local first, last = 1, #suit
	if orders == 2 then last = math.floor(#suit / 2)
	elseif orders == 3 then first = math.floor(#suit / 2) + 1 end
	local delivered = 0
	for i = first, last do
		local spell = suit[i]
		for attempt = 1, 5 do
			if not fight.ready_magic({ purpose = "support" }) then break end
			local ok, why = pawait(magic.cast(spell, id))
			if ok then
				delivered = delivered + 1
				break
			end
			print("cast " .. spell .. ": " .. tostring(why))
			-- A player leaving portal space can be seen before the server accepts a target.
			if not string.find(tostring(why), "0x042C", 1, true) or attempt == 5 then break end
			task.sleep(math.min(attempt, 2) * 1000)
		end
	end
	print(string.format("order %d: %d of %d cast", orders, delivered, last - first + 1))
	files.save_data("order-" .. orders .. ".txt", tostring(delivered))
end

on("chat.line", function(e)
	if enabled and not busy and e.kind == "tell" and string.find(e.text or "", 'tells you, "buffs"', 1, true) then
		busy = true
		task.spawn(function()
			serve()
			busy = false
		end)
	end
end)
