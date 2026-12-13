-- Dereth's own window over the retail client: who is playing, the time ticking, and a button that
-- says hello in the chat. /dereth opens it, as does its button on the plugin bar.

local presses = 0

local function character()
	local ok, name = pcall(function()
		return game.player.name
	end)
	if ok and name ~= nil and name ~= "" then
		return name
	end
	return "not in the world yet"
end

local function pressed_text()
	if presses == 1 then
		return "Pressed once"
	end
	return "Pressed " .. presses .. " times"
end

local win = ui.window{ id = "main", title = "Dereth", width = 30,
	ui.label{ id = "who", text = "Character: " .. character() },
	ui.label{ id = "time", text = "Time: " .. os.date("%H:%M:%S") },
	ui.separator{},
	ui.row{
		ui.button{ id = "hello", text = "Say hello" },
		ui.label{ id = "presses", text = pressed_text() },
	},
}

local function update()
	win:get("who").text = "Character: " .. character()
	win:get("time").text = "Time: " .. os.date("%H:%M:%S")
end

on("ui.clicked", function(e)
	if e.window == "main" and e.id == "hello" then
		presses = presses + 1
		win:get("presses").text = pressed_text()
		chat.print("Hello from Dereth's window, inside the retail client.")
	end
end)

commands.add("dereth", "opens Dereth's window", function()
	win:show()
	update()
end)

task.every(250, update)
