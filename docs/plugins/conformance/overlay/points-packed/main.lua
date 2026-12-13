-- Lists of places given packed, as parallel lists of numbers: a map marker's places listed and
-- packed are the same marker, on the map and in a cell, and a batch's triangle may be packed. Packed
-- lists of different lengths, with a text among their numbers, with a field a place does not have,
-- missing a list, mixing two forms, or holding more places than a marker may are refused; as many
-- as it may are taken.
local function add(points)
	return pcall(markers.map.add, markers.map, { points = points, line = true })
end
on("session.login", function()
	markers.map:add({ points = { { ns = 42.2, ew = 33.8 }, { ns = 42.3, ew = 33.9 } }, line = true })
	markers.map:add({ points = { ns = { 42.2, 42.3 }, ew = { 33.8, 33.9 } }, line = true })
	markers.map:add({
		points = { { cell = 0x01D90108, x = 10, y = 20, z = 0 }, { cell = 0x01D90108, x = 14, y = 20, z = 0.5 } },
		line = true,
	})
	markers.map:add({
		points = { cell = { 0x01D90108, 0x01D90108 }, x = { 10, 14 }, y = { 20, 20 }, z = { 0, 0.5 } },
		line = true,
	})
	draw.batch({ triangles = { { points = { ns = { 42.2, 42.21, 42.2 }, ew = { 33.8, 33.8, 33.81 } } } } })
	print("lists of different lengths", (add({ ns = { 42.2, 42.3 }, ew = { 33.8 } })))
	print("a text among the numbers", (add({ ns = { 42.2, 42.3 }, ew = { 33.8, "east" } })))
	print("a field a place does not have", (add({ ns = { 42.2 }, ew = { 33.8 }, heading = { 90 } })))
	print("a list missing", (add({ ns = { 42.2, 42.3 } })))
	print("two forms mixed", (add({ ns = { 42.2 }, ew = { 33.8 }, cell = { 0x01D90108 } })))
	-- The longest lists in an entry of their own.
	task.after(100, function()
		local ns, ew = {}, {}
		for i = 1, 4097 do
			ns[i], ew[i] = 42 + i * 1e-5, 33.8
		end
		print("more places than a marker holds", (add({ ns = ns, ew = ew })))
		ns[4097], ew[4097] = nil, nil
		local ok, m = add({ ns = ns, ew = ew })
		print("as many as a marker holds", ok)
		if ok then
			m:remove()
		end
	end)
end)
