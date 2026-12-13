-- A plugin whose manifest does not name audio.play may not play a sound: the call is an error, and
-- nothing plays.
on("session.login", function()
	local ok, err = pcall(audio.play, 0x0A000001)
	print("unnamed", ok, string.find(tostring(err), "audio.play", 1, true) ~= nil)
end)
