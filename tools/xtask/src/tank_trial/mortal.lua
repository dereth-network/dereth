-- Only the disposable hunter (or, with $COMPANION, the buffbot's character) loads this script,
-- before the actual trial.
-- The administrator's modify commands act on the last appraised object.
-- `tier` 1 is a new character; 2 and 3 are stronger in vitals, attributes and skills.
local function train(style, summon, tier, life, companion)
	-- War Magic, Melee Defense, Mana Conversion and Summoning together
	-- cost 28 credits. Wait for the experience grant before spending any.
	local credits = companion and 32 or summon and 28 or 24
	for _ = 1, 50 do
		if (game.player.skill_credits or 0) >= credits then break end
		task.sleep(100)
	end
	if (game.player.skill_credits or 0) < credits then
		return string.format("need %d trial skill credits, got %d", credits, game.player.skill_credits or 0)
	end
	local selected = {
		auto = { 46, "FinesseWeapons" }, ["1h"] = { 46, "FinesseWeapons" },
		dual = { 49, "DualWield" }, ["2h"] = { 41, "TwoHandedCombat" },
		bow = { 47, "MissileWeapons" }, crossbow = { 47, "MissileWeapons" },
		atlatl = { 47, "MissileWeapons" }, war = { 34, "WarMagic" },
		drain = { 33, "LifeMagic" }, harm = { 33, "LifeMagic" }, void = { 43, "VoidMagic" },
	}
	local heavy = $HEAVY
	if heavy then selected["1h"] = { 44, "HeavyWeapons" } end
	local spells = { WarMagic = true, VoidMagic = true, LifeMagic = true, ManaConversion = true,
		CreatureEnchantment = true, ItemEnchantment = true }
	local skills
	if companion then
		-- The buffbot casts creature, item and life buffs on others.
		skills = { { 31, "CreatureEnchantment" }, { 32, "ItemEnchantment" }, { 33, "LifeMagic" },
			{ 16, "ManaConversion" } }
	else
		skills = { selected[style], { 6, "MeleeDefense" } }
		if life and selected[style][1] ~= 33 then table.insert(skills, { 33, "LifeMagic" }) end
		if life or spells[selected[style][2]] then table.insert(skills, { 16, "ManaConversion" }) end
		if style == "dual" then table.insert(skills, { 46, "FinesseWeapons" }) end
		if summon then table.insert(skills, { 54, "Summoning" }) end
	end
	local scale = ({ 1, 1.8, 2.6 })[tier] or 1
	local function more(n) return math.floor(n * scale) end
	local commands = {
		"@modifyvital Health " .. more(112), "@modifyvital Stamina " .. more(72), "@modifyvital Mana " .. more(112),
		"@modifyattr Strength " .. more(55), "@modifyattr Endurance " .. more(35),
	}
	local expected = {}
	for _, entry in ipairs(skills) do
		local id, name = entry[1], entry[2]
		local skill
		for _, sk in ipairs(game.player.skills) do
			if sk.id == id then skill = sk end
		end
		if not skill then return "missing skill " .. name end
		if skill.training == "untrained" then
			local trained, why = pawait(character.train_skill(id))
			if not trained then
				return string.format("could not train %s with %d skill credits (%s). Check --xp",
					name, game.player.skill_credits or 0, tostring(why))
			end
		end
		local bonus = more(name == "Summoning" and 230 or spells[name] and 155 or name == "MeleeDefense" and 110 or 95)
		expected[id] = { name = name, minimum = (skill.base or 0) + bonus }
		table.insert(commands, "@modifyskill " .. name .. " " .. bonus)
		task.checkpoint()
	end
	local ok = pawait(act.appraise(game.player.id))
	if not ok then return "could not appraise the trial character" end
	for _, line in ipairs(commands) do
		chat.command(line)
		-- Stay within the chat allowance, three lines in three seconds.
		task.sleep(1100)
	end
	for _ = 1, 20 do
		for _, sk in ipairs(game.player.skills) do
			local goal = expected[sk.id]
			if goal and sk.training ~= "untrained" and
				((goal.minimum and (sk.base or 0) >= goal.minimum) or (goal.target and sk.base == goal.target)) then
				expected[sk.id] = nil
			end
		end
		if not next(expected) then
			if not heavy then return "ready" end
			-- Apply the difference after Strength and training have changed
			-- the base skills, before equipment or a companion can buff them.
			for _, sk in ipairs(game.player.skills) do
				if heavy[sk.id] then
					local name = sk.id == 44 and "HeavyWeapons" or "MeleeDefense"
					expected[sk.id] = { name = name, target = heavy[sk.id] }
					chat.command("@modifyskill " .. name .. " " .. (heavy[sk.id] - sk.base))
					task.sleep(1100)
				end
			end
			heavy = nil
		end
		task.sleep(200)
	end
	for _, goal in pairs(expected) do return "missing skill increase for " .. goal.name end
	return "could not verify the hunter's skills"
end

local function suit_up()
	local priority_key, locations = 0x0D00000D, 0x0D00000E
	for _, wcid in ipairs({ $ARMOR }) do
		local piece
		for _, item in ipairs(game.inventory.items()) do
			if item.wcid == wcid then piece = item break end
		end
		if not piece then return "missing armor " .. wcid end
		-- Starter clothing can block a helmet or boots even though the
		-- inventory slot is free. Follow the client's wear check.
		local priority, slots = piece:int(priority_key) or 0, piece:int(locations) or 0
		for _, worn in ipairs(game.world:find({ wielder = game.player.id })) do
			if bit32.band(priority, worn:int(priority_key) or 0) ~= 0 or bit32.band(slots, worn.slot or 0) ~= 0 then
				local ok, why = pawait(items.unwield(worn.id))
				if not ok then return "removing " .. worn.name .. ": " .. tostring(why) end
			end
		end
		local ok, why = pawait(items.wield(piece.id))
		if not ok then return "putting on " .. piece.name .. ": " .. tostring(why) end
		if piece.wielder ~= game.player.id then return "could not verify " .. piece.name end
	end
	return "ready"
end

local function prepare()
	local info = session.info()
	if $COMPANION then
		if info.world ~= "Conformance" or info.account ~= "bufftrial"
			or (game.player.name or ""):gsub("^%+", "") ~= "Bufftester" then
			return "wrong world or character"
		end
		return train("companion", false, 3, false, true)
	end
	if info.world ~= "Conformance" or info.account ~= "tanktrial"
		or (game.player.name or ""):gsub("^%+", "") ~= "Tanktester" then
		return "wrong world or character"
	end
	if $MORTAL then
		local result = train("$STYLE", $SUMMON, $TIER, $LIFE)
		if result ~= "ready" then return result end
		-- Fresh characters can start with arrows. The strongest kit
		-- keeps them to test the choice between grades of ammunition.
		if $EMPTY_BOW then
			for _, item in ipairs(game.inventory.items()) do
				if item.wcid == 300 or item.wcid == 31717 then
					local ok, why = pawait(items.drop(item.id))
					if not ok then return "leaving starter arrows: " .. tostring(why) end
				end
			end
		end
		result = suit_up()
		if result ~= "ready" then return result end
	end
	if not $TOWN then return "ready" end
	-- Jonathan takes the exit token and enables recalls. Moving the
	-- hunter to town with an administrator command leaves them disabled.
	local town = { cell = 0xA9B40019, x = 83, y = 11.8, z = 94.005 }
	local arrived, why = pawait(nav.path_to(town, { hand_backs = true, recalls = false }))
	if not arrived then return "going to the Holtburg Life Stone: " .. tostring(why) end
	for _ = 1, 60 do
		task.sleep(200)
		local p = game.player.position
		if p and p.cell == 0xA9B40019 then
			local stone = game.world:first({ name = "Life Stone", within = 4 })
			if stone then
				local ok, why = pawait(act.use(stone.id))
				if not ok then return "using the Holtburg Life Stone: " .. tostring(why) end
				for _ = 1, 24 do
					for _, r in ipairs(nav.recalls()) do
						if r.recall == "lifestone" and r.to.cell == p.cell then return "ready" end
					end
					task.sleep(200)
				end
				return "the hunter did not learn its lifestone recall in Holtburg"
			end
		end
	end
	return "no Life Stone at the Holtburg landing"
end

commands.add("trial-prepare", "Set up the temporary hunter", function()
	task.spawn(function()
		local ok, result = pcall(prepare)
		files.save_data("result.txt", ok and result or tostring(result))
	end)
end)
