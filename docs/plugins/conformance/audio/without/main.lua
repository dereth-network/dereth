-- A host without sound does not offer audio.play: a plugin reads that it is not there, and a call is
-- an error naming it, which plays nothing.
print("host sound", host.has("audio.play"))
on("session.login", function()
	local ok, err = pcall(audio.play, 0x0A000001)
	print("call", ok, string.find(tostring(err), "audio.play", 1, true) ~= nil)
end)
