-- A record the host is still reading answers nil and pending until it has it, asked every frame;
-- one the data does not hold answers plain nil throughout.
local asks = 0
local function told(...)
	return select("#", ...) .. " " .. tostring((select(1, ...))) .. " " .. tostring((select(2, ...)))
end
local function each()
	asks = asks + 1
	print(asks, told(game.data.landblock(0xFFFF)), told(game.data.landblock(0xFFFE)))
	if asks == 5 then
		off("frame.facts", each)
	end
end
on("frame.facts", each)
