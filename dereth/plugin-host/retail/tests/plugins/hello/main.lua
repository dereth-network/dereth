-- Says hello when it loads, and answers /hello in the chat.
print("hello from Dereth")

commands.add("hello", "says hello back", function()
	chat.print("Hello from Dereth, inside the retail client.")
end)
