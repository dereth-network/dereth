-- One quad from (x, y), w by h: its four vertices and six indices in one buffer.
local function quad(x, y, w, h)
	local data = buffer.create(4 * 20 + 6 * 4)
	for i, c in ipairs({ { x, y }, { x + w, y }, { x + w, y + h }, { x, y + h } }) do
		local at = (i - 1) * 20
		buffer.writef32(data, at, c[1])
		buffer.writef32(data, at + 4, c[2])
		buffer.writef32(data, at + 8, 0)
		buffer.writef32(data, at + 12, 0)
		buffer.writeu32(data, at + 16, 0xFFFFFFFF)
	end
	for i, v in ipairs({ 0, 1, 2, 0, 2, 3 }) do
		buffer.writeu32(data, 80 + (i - 1) * 4, v)
	end
	return data
end

-- A window of one list holding that quad over texture 7.
local function window(id, x, y, w, h, captures, indices)
	return {
		id = id, rect = { x, y, w, h }, captures = captures, cursor = "hand",
		lists = { {
			vertices = { at = 0, len = 80 }, indices = { at = 80, len = indices or 24 },
			commands = { { clip = { x, y, x + w, y + h }, texture = 7, first = 0, count = 6 } },
		} },
	}
end

on("ui.immediate.screen", function(e)
	print("screen", e.width, e.height, e.scale)
end)
ui.immediate.texture(7, 2, 2)
ui.immediate.region(7, 1, 1, 1, 1, buffer.create(4))
ui.immediate.texture(8, 4, 4)
ui.immediate.release(8)
ui.immediate.frame({ windows = { window(1, 10, 20, 100, 50, { pointer = true }) } }, quad(10, 20, 100, 50))
-- Indices past the frame's bytes: refused whole, and the last frame stays.
print("past its bytes", (pcall(ui.immediate.frame, { windows = { window(2, 0, 0, 5, 5, {}, 400) } }, quad(0, 0, 5, 5))))
print("too wide", (pcall(ui.immediate.texture, 9, 5000, 1)))
print("region outside", (pcall(ui.immediate.region, 7, 1, 1, 2, 2, buffer.create(16))))
