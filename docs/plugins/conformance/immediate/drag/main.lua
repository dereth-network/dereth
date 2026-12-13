-- Game objects dragged between the host's windows and the plugin's own: an object the player
-- carries is a frame fact, and let go over the plugin's window it is the plugin's to act on; a drag
-- the plugin starts from a press on its window is carried as the player's, and the plugin hears
-- how it ended. Starting one without a press is refused.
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
-- Texture 7 is one opaque white pixel, so the window is drawn wherever its quad is.
local white = buffer.create(4)
buffer.writeu32(white, 0, 0xFFFFFFFF)
ui.immediate.texture(7, 1, 1, white)
ui.immediate.frame({ windows = { {
	id = 1, rect = { 100, 100, 200, 100 }, captures = { pointer = true },
	lists = { {
		vertices = { at = 0, len = 80 }, indices = { at = 80, len = 24 },
		commands = { { clip = { 100, 100, 300, 200 }, texture = 7, first = 0, count = 6 } },
	} },
} } }, quad(100, 100, 200, 100))
print("unpressed", (pcall(ui.drag, 0x80000061)))
local carried
on("frame.facts", function(e)
	local now = e.drag and e.drag.object
	if now ~= carried then
		carried = now
		print("carrying", now)
	end
end)
on("ui.dropped", function(e)
	print("dropped", e.window, e.object, e.x, e.y)
end)
on("ui.immediate.input", function(e)
	if e.kind == "down" then
		ui.drag(0x80000061)
		print("drag", 0x80000061)
	end
end)
on("ui.drag_ended", function(e)
	print("ended", e.object, e.outcome)
end)
