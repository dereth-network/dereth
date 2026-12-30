-- Tells a creature something by its id. A tell to an object the client does not know, to the
-- character itself or of no words is refused and takes nothing of the chat allowance; a tell that
-- begins as a command does is told as it is.
local TOWN_CRIER = 0x80000051
local function try(what, ...)
	local ok, err = pcall(social.tell, ...)
	print(what, ok, ok and "" or string.match(tostring(err), "three chat lines") or "refused")
end
on("session.login", function()
	try("unknown", 0x80000999, "hello")
	try("itself", game.player.id, "hello")
	try("empty", TOWN_CRIER, "")
	try("blank", TOWN_CRIER, " \t ")
	try("two lines", TOWN_CRIER, "one\ntwo")
	try("too long", TOWN_CRIER, string.rep("x", 401))
	try("no text", TOWN_CRIER)
	try("no object", nil, "hello")
	-- The three the allowance has, one of them said; the fourth is over it.
	try("first", TOWN_CRIER, "level 1")
	chat.say("good day")
	try("second", TOWN_CRIER, " /quit ")
	try("over", TOWN_CRIER, "too many")
	task.after(3100, function()
		try("later", TOWN_CRIER, "again")
	end)
end)
