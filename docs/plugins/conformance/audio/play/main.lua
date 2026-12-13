-- A plugin plays one of the game's sounds by its id and a WAV file of its package by its path, each
-- once, at the volume it gives, 1 when it gives none. A call answers nothing.
print("host sound", host.has("audio.play"))
on("session.login", function()
	print("game", audio.play(0x0A000001) == nil)
	print("quieter", audio.play(0x0A000001, 0.5) == nil)
	print("file", audio.play("chime.wav", 0.25) == nil)
	print("silent", audio.play("chime.wav", 0) == nil)
end)
