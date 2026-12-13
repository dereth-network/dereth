-- A batch of world drawing: lines, rings and filled triangles handed over whole, each call replacing
-- the batch before. Points in the player's landblock ({ x, y, z }), on the map or in a cell; widths
-- and heights in metres; colours with their opacity. A batch the host cannot take is refused and
-- leaves the one before.
local function tri(color)
	return { points = { { x = 90, y = 100, z = 0 }, { x = 92, y = 100, z = 0 }, { x = 90, y = 102, z = 0 } }, color = color }
end
commands.add("draw", "draw the batch", function()
	local me = game.player.position
	draw.batch({
		lines = { { from = { x = 90, y = 100, z = 0 }, to = { x = 100, y = 100, z = 0 }, width = 0.5, height = 1, color = 0x80FFD700 } },
		rings = { { at = { ns = me.ns, ew = me.ew + 0.1 }, radius = 3, height = 2, color = "#FF0000" } },
		triangles = { tri("#4000FF00"), tri("#4000FF00") },
	})
	print("drawn")
	local ok = pcall(draw.batch, { circles = {} })
	print("a batch with circles", ok)
	local many = {}
	for i = 1, 8193 do
		many[i] = tri()
	end
	print("more triangles than a batch holds", (pcall(draw.batch, { triangles = many })))
end)
commands.add("top", "replace it with one triangle over everything", function()
	draw.batch({ triangles = { tri() }, on_top = true })
end)
