-- items.move's slot counts a container's places from 1: slot 1 is the first place, sent as the
-- message's place 0, and no slot is the first place too; a slot of 0 fails at the call.
local PACK, STONE, GEM, RING = 0x80000031, 0x80000021, 0x80000022, 0x80000023
on("session.login", function()
	print("slot 0", (pcall(items.move, STONE, PACK, 0)))
	task.spawn(function()
		print("slot 1", pawait(items.move(STONE, PACK, 1)))
		print("slot 2", pawait(items.move(GEM, PACK, 2)))
		print("no slot", pawait(items.move(RING, PACK)))
	end)
end)
