-- Characters by name, and players from other worlds.

local parts = require("parts")

local people = {}
parts.people = people

-- Whether `o` is a player of another world, shown here by the Dereth Network: its name is an
-- address, Name@world, as no other player's is. Nothing runs into one, and no spell reaches one.
function people.visiting(o)
	return o.class == "Player" and string.find(o.name or "", "@", 1, true) ~= nil
end

-- A character's name as a comparison takes it: without case, and without the plus sign the game
-- puts before an administrator's name.
function people.plain_name(name)
	return string.lower((string.gsub(tostring(name or ""), "^%+", "")))
end

-- Whether a name is the character's own, or a fellow's.
function people.is_me(name)
	return people.plain_name(name) == people.plain_name(game.player.name)
end
function people.is_fellow(name)
	local f = game.player.fellowship
	for _, m in ipairs(f and f.members or {}) do
		if people.plain_name(m.name) == people.plain_name(name) and not people.is_me(m.name) then
			return true
		end
	end
	return false
end

-- Whether two names are one character's.
function people.same_name(a, b)
	return people.plain_name(a) == people.plain_name(b)
end

-- The nearest character (or other object) of that name, or nil.
function people.named(name)
	local plain = people.plain_name(name)
	if plain == "" then
		return nil
	end
	for _, o in ipairs(game.world:find({ name_contains = plain, sort = "distance" })) do
		if people.plain_name(o.name) == plain and o.id ~= game.player.id then
			return o
		end
	end
	return nil
end

-- The character whose pet `o` is, by id, or nil for one that is nobody's.
local PET_OWNER = 44
function people.owner(o)
	return o:iid(PET_OWNER)
end

return people
