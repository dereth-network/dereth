-- The fellowship page: opened after the player's command, closed with none, and listed open in
-- between.
commands.add("go", "open the fellowship page", function()
	print("listed", retail_ui.pages().fellowship)
	print("open", retail_ui.open("fellowship"))
	task.spawn(function()
		task.sleep(100)
		print("after open", retail_ui.pages().fellowship)
		print("close", retail_ui.close("fellowship"))
		task.sleep(100)
		print("after close", retail_ui.pages().fellowship)
	end)
end)
