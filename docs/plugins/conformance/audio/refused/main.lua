-- What a host cannot play is refused, as an error, and plays nothing: a game sound the data does not
-- hold, an id that is no sound, a file the package does not hold, a file that is no WAV of 8- or
-- 16-bit PCM, one longer than ten seconds, a volume outside 0 to 1, and a sound that is neither an
-- id nor a path. A plugin starts at most eight sounds a second: the ninth is refused, and a second
-- later it may play again.
local function try(what, ...)
	print(what, (pcall(audio.play, ...)))
end
on("session.login", function()
	try("not in the data", 0x0A00FFFF)
	try("no sound", 0x06000001)
	try("no such file", "missing.wav")
	try("not a WAV", "notes.txt")
	try("too long", "long.wav")
	try("too loud", "chime.wav", 1.5)
	try("below silence", "chime.wav", -0.1)
	try("a word for a volume", "chime.wav", "loud")
	try("neither", true)
	try("nothing", nil)
	local played = 0
	for _ = 1, 9 do
		if pcall(audio.play, "chime.wav") then
			played = played + 1
		end
	end
	print("of nine at once", played)
	task.after(1100, function()
		try("a second later", "chime.wav")
	end)
end)
