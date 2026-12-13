-- The events a plugin may listen for: those the API names, and the messages the table names.
local function listens(name)
	return (pcall(on, name, function() end))
end
local ok, err = pcall(on, "no.such", function() end)
print("unknown event", ok, string.find(tostring(err), 'there is no event "no.such" in this version of the API', 1, true) ~= nil)
ok, err = pcall(on, "messages.No_SuchMessage", function() end)
print("unknown message", ok, string.find(tostring(err), "No_SuchMessage", 1, true) ~= nil)
print("a known event", listens("chat.line"))
print("a named message", listens("messages.Item_SetAppraiseInfo"))
print("by its type", listens("messages.0x02CD"))
print("any", listens("messages.any"), listens("messages.raw.received"), listens("messages.raw.sent"))
