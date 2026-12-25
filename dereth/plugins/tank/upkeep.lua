-- What is kept up between fights: worn items' mana, healing kits and ammunition made, salvage, and
-- the pack in order.

local parts = require("parts")
local run = require("run")
local domains = require("domains")
local arms = require("arms")
local looting = require("looting")
local S = require("settings")
local recharge = require("recharge")
local pack = require("pack")
local craft = require("craft")

local upkeep = {}
parts.upkeep = upkeep

local state = {
	-- When each was last looked at.
	worn_checked = nil,
	kits_checked = nil,
	pack_looked = nil,
}

-- How often each is looked at with nothing to fight, seconds.
local WORN_AGAIN, KITS_AGAIN, PACK_AGAIN = 30, 5, 5

-- Worn items' mana.
function upkeep.refill_worn()
	if state.worn_checked ~= nil and os.clock() - state.worn_checked < WORN_AGAIN then
		return false
	end
	state.worn_checked = os.clock()
	local ok, line = recharge.refill_worn()
	if line ~= nil then
		run.note("%s", line)
	end
	return ok
end

-- A combine toward a healing kit (AutoCraftItems, IdleCraftCount_HealthKits), with
-- nothing to fight.
function upkeep.make_kits()
	if state.kits_checked ~= nil and os.clock() - state.kits_checked < KITS_AGAIN then
		return false
	end
	state.kits_checked = os.clock()
	if craft.kits_wanted(true) <= 0 then
		return false
	end
	run.set_state("Crafting")
	local did, line = craft.kit_step(true)
	if line ~= nil then
		run.note("%s", line)
	end
	return did
end

-- Heads or shafts come into the pack since the last look, with a missile weapon in hand:
-- ammunition made from them, as when the macro arms. Answers whether ammunition is readied.
function upkeep.make_ammo()
	if not craft.arrived then
		return false
	end
	craft.arrived = false
	if not arms.missile() or not S.get("CraftAmmo") then
		return false
	end
	local weapon = arms.wielded()
	if weapon == nil or weapon.class ~= "MissileWeapon" or arms.is_grenade(weapon) then
		return false
	end
	run.set_state("Crafting")
	return arms.ready_ammo()
end

-- Salvage what the loot profile's Salvage rules took (VTank's auto-salvager). Answers true when it
-- did something.
function upkeep.salvage()
	run.set_state("Salvaging")
	local line = pack.salvage_step()
	if line ~= nil then
		run.log_as("SalvageList", "%s", line)
		run.count("salvaged")
	end
	return line ~= nil
end

-- The pack kept, one step at a time, while there is nothing to do:
-- salvage bags combined by the profile's ranges (CombineSalvage), stacks merged (AutoStack), the
-- main pack crammed into the side packs (AutoCram). Answers true when it did something.
function upkeep.tidy_pack()
	if state.pack_looked ~= nil and os.clock() - state.pack_looked < PACK_AGAIN then
		return false
	end
	local line, kind = nil, "Misc"
	if S.get("EnableLooting") and looting.profile() ~= nil then
		line, kind = pack.combine_step(looting.profile()), "SalvageList"
	end
	if line == nil and S.get("AutoStack") then
		line, kind = pack.stack_step(), "Misc"
	end
	if line == nil and S.get("AutoCram") then
		line, kind = pack.cram_step(), "Misc"
	end
	if line == nil then
		state.pack_looked = os.clock()
		return false
	end
	run.set_state("Packing")
	run.log_as(kind, "%s", line)
	return true
end

-- Step: what is left to salvage, once the fight at hand is over.
function upkeep.salvage_due(now)
	return now.salvage_due and upkeep.salvage()
end

-- Step: nothing in range: worn items refilled, then the pack kept (salvage combined, stacks merged,
-- the main pack crammed), then kits and ammunition made.
function upkeep.idle()
	for _, keep_up in ipairs({ upkeep.refill_worn, upkeep.tidy_pack, upkeep.make_kits, upkeep.make_ammo }) do
		if domains.can("craft") and keep_up() then return true end
	end
	return false
end

return upkeep
