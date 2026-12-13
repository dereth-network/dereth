-- A path given packed, as parallel lists of numbers, is the same path as the one given as a list
-- of places: a glow from the character along a way north on the ground, and dashes through places
-- of a cell at their own heights, drawn as they are.
on("session.login", function()
	draw.path({ points = { { ns = 42.15, ew = 33.8 }, { ns = 42.25, ew = 33.8 }, { ns = 42.3, ew = 33.8 } } })
	draw.path({ points = { ns = { 42.15, 42.25, 42.3 }, ew = { 33.8, 33.8, 33.8 } } })
	local dashes = { look = "dashes", from_player = false, reach = 12, color = "#FFD700" }
	local function with(points)
		local t = { points = points }
		for k, v in pairs(dashes) do
			t[k] = v
		end
		return t
	end
	draw.path(with({
		{ cell = 0xA9B40021, x = 20, y = 100, z = 1 },
		{ cell = 0xA9B40021, x = 30, y = 100, z = 2 },
		{ cell = 0xA9B40021, x = 30, y = 110, z = 1 },
	}))
	draw.path(with({ cell = { 0xA9B40021, 0xA9B40021, 0xA9B40021 }, x = { 20, 30, 30 }, y = { 100, 100, 110 }, z = { 1, 2, 1 } }))
end)
