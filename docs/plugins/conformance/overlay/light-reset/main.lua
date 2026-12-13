-- The floor under the world's light goes when the plugin that set it stops.
local function hex(v)
	return string.format("0x%06X", v)
end
local function show(what)
	local l = game.light()
	print(what, hex(l.ambient), hex(l.floor))
end
on("session.login", function()
	task.after(500, function()
		show("the other's")
	end)
	task.after(1500, function()
		show("the other gone")
	end)
end)
