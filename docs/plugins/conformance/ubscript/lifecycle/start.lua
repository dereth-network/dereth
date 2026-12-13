-- A script written for UtilityBelt's scripting in a package that names it (`ubscript = true`),
-- active before the world: it starts at the character list, logs a character in, hears the
-- client's state change, and hears its own end when it is unloaded. It tells what it saw in the
-- chat, which outlives the script.
local helper = require("helper")
local function tell(...)
	local parts = {}
	for i = 1, select("#", ...) do
		parts[i] = tostring((select(i, ...)))
	end
	require("acclient").Client.AddChatText(table.concat(parts, " "))
end
while #game.Characters == 0 do
	sleep(100)
end
tell("state", game.State, #game.Characters, game.Characters[2].Name, game.Character == nil)
game.OnStateChanged.Add(function(e)
	tell("now", e.NewState)
end)
game.OnScriptEnd.Add(function()
	tell("end", helper.name())
end)
local res = await(game.Actions.Login(game.Characters[2].Id))
tell("login", res.Success, game.State, game.Character.Weenie.Name)
