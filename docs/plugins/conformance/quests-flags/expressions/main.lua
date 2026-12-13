-- VTank's and UtilityBelt's quest-flag expressions over the server's quest flags: what each reads
-- before the list is asked for, while it is out and once it is in; and asked again, while its
-- lines are still coming and once the new list, without one of the flags, is in.
local expr = require("dereth.expr")
local env = expr.env()
local ASKED = {
	"isrefreshingquests[]",
	"testquestflag[pathwardentoken]",
	"testquestflag[PathWardenToken]",
	"testquestflag[nosuchflag]",
	"testquestflag[bare]",
	"getqueststatus[pathwardentoken]",
	"getqueststatus[killtaskmites]",
	"getqueststatus[nosuchflag]",
	"getquestktprogress[killtaskmites]",
	"getquestktrequired[killtaskmites]",
	"getquestktrequired[bare]",
	"getquestktprogress[nosuchflag]",
}
local function show(when)
	local out = {}
	for _, text in ipairs(ASKED) do
		local ok, v = pcall(expr.eval, text, env)
		table.insert(out, ok and expr.str(v) or ("error " .. tostring(v)))
	end
	print(when, table.concat(out, " "))
end
commands.add("before", "", function()
	show("before")
	expr.refresh_quests()
	show("asking")
end)
commands.add("after", "", function()
	show("after")
end)
-- Asked again while the list's lines are still coming: refreshing until its end is in; then a flag
-- the server no longer lists is not known.
commands.add("again", "", function()
	expr.refresh_quests()
end)
commands.add("during", "", function()
	show("during")
end)
commands.add("later", "", function()
	show("later")
end)
