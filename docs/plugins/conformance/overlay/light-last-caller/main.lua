-- One floor for every plugin: the last one set stands, whichever plugin set it, and the plugin
-- whose floor was replaced stopping leaves it.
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
		game.light_floor(0x383838)
		task.after(300, function()
			show("mine")
		end)
	end)
	task.after(1500, function()
		show("the other gone")
	end)
end)
