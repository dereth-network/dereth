-- Independently observe the hunter's first matching combat request.
-- Never read Tank's settings or counters to decide which action it took.
local wanted, summon = "$STYLE", $SUMMON
local seen, reported = false, false
local armor = { $ARMOR }
local function hands()
	local primary, off, loaded
	for _, it in ipairs(game.world:find({ wielder = game.player.id })) do
		if it.slot == 0x00200000 then off = it
		elseif it.slot == 0x00800000 then loaded = it
		elseif it.class == "MeleeWeapon" or it.class == "MissileWeapon" or it.class == "WandStaffOrb" then
			primary = it
		end
	end
	return primary, off, loaded
end

local refill_block = $REFILL_BLOCK
local refill = refill_block ~= 0 and require("refill").watch(refill_block)
local function record(style, equipment)
	if refill and style and (wanted == "auto" or wanted == style) then refill("attacked with " .. equipment) end
	if not style or seen then return end
	local line = style .. " " .. equipment
	if wanted == "auto" or wanted == style then
		if #armor > 0 then
			local worn = {}
			for _, it in ipairs(game.world:find({ wielder = game.player.id })) do
				if it.wcid then worn[it.wcid] = true end
			end
			for _, id in ipairs(armor) do if not worn[id] then return end end
			line = line .. " wearing all " .. #armor .. " armor pieces"
		end
		if $HEAVY then
			local weapon, defense
			for _, sk in ipairs(game.player.skills) do
				if sk.id == 44 then weapon = sk.current
				elseif sk.id == 6 then defense = sk.current end
			end
			if not weapon or not defense then return end
			line = line .. string.format(" (Heavy Weapons %d, Melee Defense %d)", weapon, defense)
		end
		files.save_data("attack.txt", line)
		seen = true
	elseif not reported then
		print("First other attack: " .. line)
		reported = true
	end
end

messages.on("Combat_TargetedMeleeAttack", function(m)
	if (seen and not refill) or m.dir ~= "sent" then return end
	local main, off = hands()
	if not main or main.class ~= "MeleeWeapon" or ($HEAVY and main.wcid ~= 46094) then return end
	if off and off.class == "MeleeWeapon" and off.id ~= main.id then
		record("dual", main.name .. " + " .. off.name)
	elseif main.slot == 0x02000000 then
		record("2h", main.name)
	else
		record("1h", main.name)
	end
end)

-- Require both halves of the kit, even if the server would let us
-- send a request with a mismatched stack still in the ammunition slot.
local launchers = {
	[306] = "bow", [6927] = "bow", [6966] = "bow",
	[312] = "crossbow", [6999] = "crossbow", [7038] = "crossbow",
	[12463] = "atlatl", [23543] = "atlatl", [23534] = "atlatl",
}
local ammunition = {
	[300] = "bow", [31717] = "bow", [5304] = "bow", [5309] = "bow",
	[305] = "crossbow", [3747] = "crossbow", [5318] = "crossbow",
	[12464] = "atlatl", [24550] = "atlatl",
}
messages.on("Combat_TargetedMissileAttack", function(m)
	if (seen and not refill) or m.dir ~= "sent" then return end
	local main, _, ammo = hands()
	if not main or main.class ~= "MissileWeapon" or not ammo then return end
	local kind = launchers[main.wcid]
	if kind and kind == ammunition[ammo.wcid] then
		record(kind, main.name .. " + " .. ammo.name)
	end
end)

local function school(id)
	if id == 27 or id >= 81 and id <= 85 then return "war" end
	if id >= 5349 and id <= 5354 then return "void" end
	if id == 7 or id == 1173 or id == 1176 then return "harm" end
	if id == 1237 or id == 1239 then return "drain" end
end

messages.on("Magic_CastTargetedSpell", function(m)
	if (seen and not refill) or m.dir ~= "sent" or not m.fields then return end
	local id = m.fields.spell_id
	local target = m.fields.target and game.world:get(m.fields.target)
	if not id or not target or target.class == "Player" then return end
	local main = hands()
	if not main or main.class ~= "WandStaffOrb" then return end
	if refill and target.class ~= "Monster" then return end
	local info = magic.spell(id)
	record(school(id), main.name .. " casting " .. (info and info.name or tostring(id)))
end)

if summon then
	local found = false
	task.every(500, function()
		if found or not game.player.id then return end
		local owned = game.world:first({ where = { { type = "iid", key = 44, op = "==", value = game.player.id } } })
		if owned and (owned.class == "Npc" or owned.class == "Monster") then
			files.save_data("pet.txt", "seen")
			found = true
		end
	end)
end
