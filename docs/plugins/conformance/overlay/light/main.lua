-- A floor under the world's ambient light: each channel is drawn at least that bright from the
-- next frame, and read back with the light the world has without it. A dimmer floor changes
-- nothing, 0 takes it away, and a value that is not a color is refused.
local function hex(v)
	return string.format("0x%06X", v)
end
local function show(what)
	local l = game.light()
	print(what, hex(l.ambient), hex(l.without_floor), hex(l.floor))
end
print("host light", host.has("world.light"))
print("before the world", game.light())
on("session.login", function()
	show("own")
	game.light_floor(0x383820)
	show("at once")
	print("not a color", (pcall(game.light_floor, 0x1000000)), (pcall(game.light_floor, -1)))
	task.after(500, function()
		show("floored")
		game.light_floor(0x202020)
		task.after(500, function()
			show("dimmer")
			game.light_floor(0)
			task.after(500, function()
				show("none")
			end)
		end)
	end)
end)
