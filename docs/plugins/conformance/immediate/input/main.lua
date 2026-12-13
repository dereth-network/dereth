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

-- Window 1 takes the pointer and the keys; window 2, over its corner, takes nothing.
local data = quad(100, 100, 200, 100)
-- Texture 7 is one opaque white pixel, so the window is drawn wherever its quad is.
local white = buffer.create(4)
buffer.writeu32(white, 0, 0xFFFFFFFF)
ui.immediate.texture(7, 1, 1, white)
ui.immediate.frame({ windows = {
	window(1, 100, 100, 200, 100, { pointer = true, keyboard = true }),
	window(2, 250, 150, 100, 100, {}),
} }, data)
on("ui.immediate.input", function(e)
	if e.kind ~= "move" and e.kind ~= "left" then
		print(e.kind, e.window, e.x, e.y, e.button, e.key, e.down)
	end
end)
