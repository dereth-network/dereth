-- Hears each chat line the frame shows, with its kind and its type's number; prints a local line
-- of its own. The lines of the world's first frame come with the world itself: it says only that
-- the welcome is among them, then prints the first lines after, each with its place in its frame.
local frames, n = 0, 0
on("chat.line", function(e)
	if e.line == 0 then frames = frames + 1 end
	if frames == 1 then
		if string.find(e.text, "Welcome to Asheron's Call", 1, true) then print("welcome", e.kind, e.type) end
		return
	end
	n = n + 1
	if n <= 8 then print(e.line, e.kind, e.type, e.text) end
end)
chat.print("chat-lines loaded", "system")
