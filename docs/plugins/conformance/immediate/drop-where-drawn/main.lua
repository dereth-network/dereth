-- A game object let go over a plugin's window reaches the plugin only where the window is drawn
-- at least at the visible minimum. Window 2 takes the pointer over the whole screen but draws
-- nothing to be seen (its texture is wholly transparent), and window 3, in front of it, is drawn
-- at an alpha of 1/255, too faint to see; both stand in front of window 1, which is drawn opaque.
-- Let go over window 2 alone, or over window 3, the drop is the host's: the plugin hears nothing,
-- and a move it makes then has no gesture behind it, which this world refuses. Let go over window
-- 1, through window 2, the plugin hears the drop, and its move is the player's.

-- One quad from (x, y), w by h, white at vertex alpha `alpha` (0 to 255), its vertices at `at`.
local function quad(data, at, x, y, w, h, alpha)
	for i, c in ipairs({ { x, y }, { x + w, y }, { x + w, y + h }, { x, y + h } }) do
		local v = at + (i - 1) * 20
		buffer.writef32(data, v, c[1])
		buffer.writef32(data, v + 4, c[2])
		buffer.writef32(data, v + 8, 0)
		buffer.writef32(data, v + 12, 0)
		buffer.writeu32(data, v + 16, alpha * 0x1000000 + 0xFFFFFF)
	end
end
local data = buffer.create(3 * 80 + 6 * 4)
quad(data, 0, 100, 100, 200, 100, 255)
quad(data, 80, 0, 0, 4000, 4000, 255)
quad(data, 160, 600, 300, 200, 200, 1)
for i, v in ipairs({ 0, 1, 2, 0, 2, 3 }) do
	buffer.writeu32(data, 240 + (i - 1) * 4, v)
end
-- Texture 7 is one opaque white pixel; texture 8 one wholly transparent.
local white = buffer.create(4)
buffer.writeu32(white, 0, 0xFFFFFFFF)
ui.immediate.texture(7, 1, 1, white)
ui.immediate.texture(8, 1, 1)
local function window(id, rect, at, texture)
	local x, y, w, h = rect[1], rect[2], rect[3], rect[4]
	return {
		id = id, rect = rect, captures = { pointer = true },
		lists = { {
			vertices = { at = at, len = 80 }, indices = { at = 240, len = 24 },
			commands = { { clip = { x, y, x + w, y + h }, texture = texture, first = 0, count = 6 } },
		} },
	}
end
ui.immediate.frame({ windows = {
	window(1, { 100, 100, 200, 100 }, 0, 7),
	window(2, { 0, 0, 4000, 4000 }, 80, 8),
	window(3, { 600, 300, 200, 200 }, 160, 7),
} }, data)
local function move(how)
	task.spawn(function()
		print(how, pawait(items.move(0x80000060, 0x50000001)))
	end)
end
-- The drops the plugin should not hear, in order.
local unseen = { "transparent", "faint" }
local carried, drops = nil, 0
on("frame.facts", function(e)
	local now = e.drag and e.drag.object
	if now ~= carried then
		carried = now
		print("carrying", now)
		if not now then
			drops = drops + 1
			local over = unseen[drops]
			if over then
				print(over, "activation", permissions.activation())
				move(over .. " move")
			end
		end
	end
end)
on("ui.dropped", function(e)
	print("dropped", e.window, e.object, e.x, e.y, permissions.activation() > 29)
	move("seen move")
end)
