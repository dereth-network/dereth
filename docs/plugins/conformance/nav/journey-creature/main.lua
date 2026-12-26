-- A journey past a creature that lets nobody by: it stops there, saying which creature.
local GUARD = 0x80000050
local BEYOND = { ns = 42.2, ew = 33.758333 }

commands.add("go", "travel past the creature", function()
	task.spawn(function()
		local p = nav.path_to(BEYOND)
		local ok, why = pawait(p)
		local creature = p.creature or {}
		print("stopped", ok, why, creature.object == GUARD, creature.name, p.door)
	end)
end)
