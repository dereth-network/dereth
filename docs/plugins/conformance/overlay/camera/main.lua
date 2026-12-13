-- A plugin whose manifest names ui.camera works the game's camera as its own keys do: a turn goes on
-- until it is let go, a second press of a control held already changes nothing, and the default view
-- acts on the press alone. A control the camera has not is an error.
print("host camera", host.has("ui.camera"))
on("session.login", function()
	ui.camera("turn_left", true)
	ui.camera("turn_left", true)
	ui.camera("closer", true)
	print("no such control", (pcall(ui.camera, "spin", true)))
	task.after(1000, function()
		ui.camera("turn_left", false)
		ui.camera("default", true)
		ui.camera("default", false)
	end)
end)
