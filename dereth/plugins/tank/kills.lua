-- A creature and its corpse have different ids. A disappearing creature
-- can also have walked out of sight, and several can have the same name.
local K = {}
local recent, counted = {}, {}
local WINDOW = 20

function K.reset()
	recent, counted = {}, {}
end

-- Record attack attempts, including spells, but never a target merely approached.
function K.attack(tally, target, label)
	local now = os.clock()
	for id, a in pairs(recent) do
		if now - a.at > WINDOW then recent[id] = nil end
	end
	for id, at in pairs(counted) do
		if now - at > WINDOW then counted[id] = nil end
	end
	tally.swings, tally.last_attack = tally.swings + 1, label
	recent[target.id] = { name = target.name, at = now, place = target.position }
end

function K.continue_attack(target)
	local a = recent[target.id]
	if a then a.at, a.place = os.clock(), target.position end
end

function K.removed(id)
	if recent[id] then recent[id].gone = os.clock() end
end

function K.appeared(id)
	if recent[id] and recent[id].gone then recent[id] = nil end
end

-- Trust a victim id. For an unnamed victim within four meters, favor a
-- creature that just disappeared or reached zero health over a survivor
-- beside the corpse. Include height to keep separate floors apart.
function K.match(o, global_of)
	if counted[o.id] then return end
	local victim, killer = o:iid(18) or 0, o:iid(19) or 0
	if killer ~= 0 and killer ~= game.player.id then return end
	local x, y, z = global_of(o.position)
	local now = os.clock()
	local best, closest, confirmed
	for id, a in pairs(recent) do
		if now - a.at <= WINDOW and (victim == 0 or id == victim)
			and a.name and o.name == "Corpse of " .. a.name then
			local body = not a.gone and game.world:get(id)
			local u, v, w = global_of(body and body.position or a.place)
			local d = x and u and ((u-x)^2 + (v-y)^2 + (w-z)^2)
			if victim == id then d = 0 end
			if d and d <= 16 then
				local hp = body and body:health()
				local dead = (a.gone and now - a.gone <= 2) or (hp and hp.fraction == 0) or false
				if not best or (dead and not confirmed) or (dead == confirmed
					and (d < closest or (d == closest and a.at > recent[best].at))) then
					best, closest, confirmed = id, d, dead
				end
			end
		end
	end
	if not best then return end
	local hit = recent[best]
	counted[o.id], recent[best] = now, nil
	return best, hit, victim == best
end

return K
