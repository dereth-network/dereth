-- A window with a minimize button rolls up and back at the player's presses and stays rolled up when declared again.
local function declare()
	ui.window{ id = "main", title = "Minimize", minimize = true, ui.label{ text = "hello" } }
end
declare()
on("ui.minimized", function(e)
	print("minimized", e.window)
	declare()
end)
on("ui.restored", function(e) print("restored", e.window) end)
