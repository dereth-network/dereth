-- A plugin whose manifest does not name ui.camera may not work the camera: the call is an error, and
-- the camera is left alone.
on("session.login", function()
	local ok, err = pcall(ui.camera, "turn_left", true)
	print("unnamed", ok, string.find(tostring(err), "ui.camera", 1, true) ~= nil)
end)
