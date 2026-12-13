-- A pick in the world is the player's own key, told to every plugin listening: the object under the
-- pointer, with the selection left as it was.
print("host picks", host.has("world.picks"))
on("world.picked", function(e)
	local selected = game.selection()
	print("picked", string.format("0x%08X", e.object), "selected", selected and string.format("0x%08X", selected.id) or "none")
end)
