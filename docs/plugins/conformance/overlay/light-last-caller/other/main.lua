-- Another plugin: it sets a floor under the world's light as the world is entered.
on("session.login", function()
	game.light_floor(0x3A3A3A)
end)
