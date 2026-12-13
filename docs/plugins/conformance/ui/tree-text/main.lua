-- A window as text: its JSON's escapes, a node's id and kind, and what a missing node or window raises.
local win = ui.window({
	id = "main",
	title = 'Text "quoted"',
	ui.label({ id = "esc", text = "a\\b\n\tc\1é" }),
	ui.list({ id = "l", columns = { "A", "B", "C", "D", "E" }, rows = { { 0.1, 1e-5, 1.5e16, 2 ^ 53 + 2, math.huge } } }),
	ui.meter({ id = "m", value = 3, max = 4 }),
})
print("id", win:get("esc").id, "kind", win:get("esc").kind)
local function refused(f, words)
	local ok, err = pcall(f)
	return not ok and string.find(tostring(err), words, 1, true) ~= nil
end
print("no node read", refused(function()
	return win:get("nope").text
end, 'no node "nope"'))
print("no node set", refused(function()
	win:get("nope").text = "x"
end, 'no node "nope"'))
print("no window", refused(function()
	return ui.get("gone.x").text
end, 'no window "gone"'))
