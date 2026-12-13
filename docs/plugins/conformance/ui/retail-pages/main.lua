-- The game's own pages: a plugin opens one only after the player's click or command, closes one
-- without, and reads which there are and which are open; a page this interface lacks is false, and
-- a name that is no page is an error.
local function state()
	local p = retail_ui.pages()
	return tostring(p.inventory) .. " " .. tostring(p.help)
end
on("session.login", function()
	local ok = pcall(retail_ui.open, "inventory")
	print("unasked open", ok)
	print("pages", state())
	print("no such page", (pcall(retail_ui.close, "bank")))
end)
commands.add("go", "open the inventory", function()
	print("open", retail_ui.open("inventory"), retail_ui.open("help"))
	task.spawn(function()
		task.sleep(100)
		print("after open", state())
		task.sleep(31000)
		print("close", permissions.activation() == 0, retail_ui.close("inventory"))
		task.sleep(100)
		print("after close", state())
	end)
end)
