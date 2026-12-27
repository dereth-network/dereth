-- The macro: one loop that, a few times a second, picks the most pressing thing to do and does a
-- step of it. In order: wait out portal space and death; stop or recall when told to; heal when
-- health is low; fight the best monster in range; loot the corpses of what it killed; rest when
-- stamina or mana is low and nothing is near; otherwise walk the route.
--
-- Every step is short (one swing, one heal, one corpse, one leg of the route), so a monster that
-- comes near while walking, or health that drops while fighting, is answered at the next step. A
-- leg of the route is stopped as soon as something more pressing appears.

local S = require("settings")
local patrol = require("patrol")
local monsters = require("monsters")
local spells = require("spells")
local buffs = require("buffs")
local recharge = require("recharge")
local vendors = require("vendor")
local pack = require("pack")
local fellows = require("fellows")
local pets = require("pets")
local bb = require("buffbot")
local craft = require("craft")
local gear = require("gear")
local feedback = require("feedback")
local recovery = require("recovery")
local fight = require("dereth.combat")
local route_files = require("routes")
local lootlib = require("dereth.loot")

local E = {}
E.retreat = require("retreat")
E.trips = require("trips")
fellows.E = E
pets.E = E
gear.E = E
bb.E = E
craft.note = function(...)
	E.note(...)
end

-- How near a melee attack is made from, in metres.
local MELEE = 2.0
-- How far above or below the character a monster may be and still count as on its floor, in
-- metres.
local FLOOR = 4.0
-- Corpses this near are opened where the character stands, and of those the one it turns least
-- to face is looted first (VTank's corpse choice); further ones are walked to, nearest first.
local NEAR_CORPSE = 3.0

E.running = false
E.state = "Stopped"
E.route = nil
E.profile = nil
E.target = nil -- the monster being fought: { id, name }
E.why_stopped = nil

-- The run's tallies, and its log.
E.tally = {}
local function reset_tally()
	E.tally = {
		kills = 0, deaths = 0, looted = 0, kept = 0, stuck = 0, skipped = 0, waypoints = 0, retreats = 0,
		heals = 0, recharges = 0, rests = 0, given_up = 0, swings = 0, buffs = 0, debuffs = 0, started = os.clock(), started_at = os.time(),
	}
	feedback.reset(E.tally)
end
reset_tally()
E.log = {}

-- Log lines not yet kept with the character.
E.unsaved = {}

-- Keep the run's log with the character (the last 1,000 lines), so it can be read after the
-- client has closed. Done now and then, not each line: a store write carries the whole table.
-- The log as kept with the character, read once a character (reading it back each time cost a
-- frame 14 ms live: a thousand lines).
local kept_log = nil
function E.forget_kept_log()
	E.trips.reset()
	E.log, E.unsaved, kept_log = {}, {}, nil
	E.vendor_reason, E.supply = nil, nil
end

function E.save_log()
	if #E.unsaved == 0 then
		return
	end
	local ok = pcall(function()
		local kept = kept_log or store.character.tank_log or {}
		for _, line in ipairs(E.unsaved) do
			table.insert(kept, line)
		end
		local drop = #kept - 1000
		if drop > 0 then
			local trimmed = {}
			for i = drop + 1, #kept do
				table.insert(trimmed, kept[i])
			end
			kept = trimmed
		end
		store.character.tank_log = kept
		kept_log = kept
	end)
	if ok then
		E.unsaved = {}
	end
end

-- The log's types, VTank's (its /vt log): each line is of one, and a type the player turns off
-- (the LogOff setting) is not logged.
E.LOG_TYPES = { "ActiveRule", "SalvageList", "SpellCast", "RuleInfo", "Timers", "CastInfo", "DebuffChoice",
	"Loot", "CharProps", "Misc" }

-- The log's type of that name, without case, or nil.
function E.log_type(name)
	for _, t in ipairs(E.LOG_TYPES) do
		if string.lower(t) == string.lower(tostring(name or "")) then
			return t
		end
	end
	return nil
end

-- Whether lines of `kind` are logged.
function E.logging(kind)
	return not S.listed("LogOff", kind)
end

-- A line of type `kind` in the macro's log, unless the type is off.
local write
function E.logk(kind, fmt, ...)
	if E.logging(kind) then
		write(fmt, ...)
	end
end

-- A line in the macro's log (of type Misc): kept for the window and `/tank log`, and printed to
-- the console.
function E.note(fmt, ...)
	E.logk("Misc", fmt, ...)
end

function write(fmt, ...)
	-- A missing name (an item not yet described, a rule with none) prints as "?", not an error.
	local args = table.pack(...)
	for i = 1, args.n do
		if args[i] == nil then
			args[i] = "?"
		end
	end
	local ok, text = pcall(string.format, fmt, table.unpack(args, 1, args.n))
	if not ok then
		text = fmt
	end
	local line = string.format("%7.1f %s", os.clock() - (E.tally.started or 0), text)
	table.insert(E.log, line)
	while #E.log > 300 do
		table.remove(E.log, 1)
	end
	print(line)
	table.insert(E.unsaved, line)
	if E.on_note then
		E.on_note(line)
	end
end
buffs.note = function(fmt, ...)
	E.logk("SpellCast", fmt, ...)
end

local function set_state(s)
	if E.state ~= s then
		E.state = s
		if E.on_state then
			E.on_state(s)
		end
	end
end
E.set_state = set_state

-- Vitals as shares of their maximum (nil where the host cannot tell).
local function share(vital)
	local v = game.player[vital]
	if v == nil or v.max == nil or v.max == 0 then
		return nil
	end
	return v.current / v.max
end
E.share = share

function E.vitals_text()
	local function pct(v)
		local s = share(v)
		return s and string.format("%d%%", math.floor(s * 100 + 0.5)) or "?"
	end
	return string.format("H %s S %s M %s", pct("health"), pct("stamina"), pct("mana"))
end

---------------------------------------------------------------------------------------------------
-- Monsters

-- Monsters left alone for a while (could not be reached, or would not die), by id: when.
local ignored = {}
E.detours = {}
local kills = require("kills")

-- How many times each monster has been left alone, so one that keeps failing is left longer.
local strikes = {}
-- A named victim stays dead until removal. A match by location can
-- instead be a living neighbor standing over the corpse.
local dead_ids = {}
function E.attacker_seen(id)
	if dead_ids[id] ~= true then dead_ids[id] = nil end
end
-- The monsters taken for ghosts (there to the client, not to the server), by id, and the casts
-- at each that never began.
local ghosts = {}
local ghost_casts = {}

local function is_ignored(id)
	local t = ignored[id]
	return t ~= nil and os.clock() < t
end

-- Leave a monster alone: for the blacklist time, doubled each time it is left again (at most ten
-- minutes), so an unreachable one does not hold the macro.
local function blacklist(id, name, why)
	strikes[id] = (strikes[id] or 0) + 1
	local secs = math.min(S.get("BlacklistMonsterTimeoutSeconds") * 2 ^ (strikes[id] - 1), 600)
	ignored[id] = os.clock() + secs
	E.tally.given_up = E.tally.given_up + 1
	E.logk("Timers", "leaving %s alone for %d s (%s)", name or "a monster", math.floor(secs), why)
	if E.target ~= nil and E.target.id == id then
		E.target = nil
	end
end

-- A ghost: a monster the client shows that the server no longer has. It is left alone until the
-- client lets it go (a plugin cannot make the client forget an object, as VTank's deletion does).
local function ghost(id, name, why)
	if ghosts[id] then
		return
	end
	ghosts[id] = true
	ignored[id] = math.huge
	E.tally.given_up = E.tally.given_up + 1
	E.logk("Timers", "%s is a ghost (%s): left alone until it goes", name or "a monster", why)
	if E.target ~= nil and E.target.id == id then
		E.target = nil
	end
end

-- VTank's /vt deletemonster: the monster `o` taken for a ghost.
function E.ghost(o)
	ghost(o.id, o.name, "marked by you")
end

-- Whether a failed cast's reason says the target is not there: the client would not send it at
-- that target, or the server found no such target.
local function no_such_target(why)
	local w = tostring(why)
	return string.find(w, "refused by the client", 1, true) ~= nil or string.find(w, "0x0403", 1, true) ~= nil
end

-- A cast at `o` ended: one that never began because `o` is not there counts toward it being a
-- ghost (DeleteGhostMonsters, GhostMonsterSpellAttemptCount casts running); one that began clears
-- the count.
local function cast_at(o, ok, why)
	if ok then
		ghost_casts[o.id] = nil
		return
	end
	if not no_such_target(why) then
		return
	end
	ghost_casts[o.id] = (ghost_casts[o.id] or 0) + 1
	if S.get("DeleteGhostMonsters") and ghost_casts[o.id] >= S.get("GhostMonsterSpellAttemptCount") then
		ghost(o.id, o.name, string.format("%d casts at it never began", ghost_casts[o.id]))
	end
end

-- Lines of sight, the client's own (its `nav.path` capability): whether a straight line to a
-- monster is clear of walls, the ground and closed doors, what a bolt or an arrow would hit first.
-- Without the capability, every monster counts as in sight.

-- Lines of sight looked along lately, by monster id: { clear, at }.
local sights = {}
-- How long a line of sight is taken as still holding, seconds.
local SIGHT_KEPT = 1

-- Whether the character sees `o` along a straight line; with `fresh`, looked at again now. True
-- where the host cannot tell.
local function in_sight(o, fresh)
	if not host.has("nav.path") then
		return true
	end
	local c = sights[o.id]
	if c ~= nil and not fresh and os.clock() - c.at < SIGHT_KEPT then
		return c.clear
	end
	local clear = nav.sight(o)
	if clear == nil then
		-- The host cannot tell this frame (its sight lines for the frame are spent, or the
		-- world is not built). A wall that is not seen is still a wall: ask again later.
		return false
	end
	sights[o.id] = { clear = clear, at = os.clock() }
	return clear
end
E.in_sight = in_sight

-- A clear line of sight need not be a safe charge. The host can check straight
-- walks of up to 48 meters against the loaded ground.
local function crosses_drop(position)
	if not nav.walkable or not host.has("nav.path") or (E.metres_to(position) or math.huge) >= 48 then
		return false
	end
	local walk = nav.walkable(game.player.position, position)
	if walk and walk.busy then
		-- Out of sight lines this frame: not known yet.
		return nil
	end
	return walk and walk.why == "drop"
end

local function avoid_drop(o)
	if patrol.crosses_trap(E.route, game.player.position, o.position) then
		blacklist(o.id, o.name, "a buff loss spot in the way")
		return true
	end
	if patrol.crosses_portal(E.route, game.player.position, o.position) then
		blacklist(o.id, o.name, "a portal in the way")
		return true
	end
	if S.get("AvoidDrops") then
		local drop = crosses_drop(o.position)
		if drop == nil then
			-- Wait for the answer rather than charge.
			return true
		end
		if drop then
			blacklist(o.id, o.name, "a drop in the way")
			return true
		end
	end
	return false
end

-- Degrees the character turns to face `o` (0 to 180).
local function turn_to(o)
	local ax, ay = E.global_of(game.player.position)
	local bx, by = E.global_of(o.position)
	local h = game.player.heading
	if ax == nil or bx == nil or h == nil then
		return 0
	end
	local bearing = math.deg(math.atan2(bx - ax, by - ay))
	return math.abs(((bearing - h + 540) % 360) - 180)
end
E.turn_to = turn_to

-- Whether monster `a` (`da` metres off) is fought before `b` (`db` off), of one priority, by
-- TargetSelectMethod: 1 the nearer; 2 the one the character turns less to face; 3 by turning
-- within TargetSelectAngleRange and by distance beyond it, the near ones first.
local function before(a, da, b, db)
	local method = S.get("TargetSelectMethod")
	if method == 2 then
		return turn_to(a) < turn_to(b)
	elseif method == 3 then
		local near = S.metres("TargetSelectAngleRange")
		local an, bn = da <= near, db <= near
		if an ~= bn then
			return an
		end
		if an then
			return turn_to(a) < turn_to(b)
		end
	end
	return da < db
end

-- The distance within which a monster is fought where it stands (rather than run at).
local function attack_distance()
	return math.max(S.metres("AttackDistance"), MELEE + 1)
end

-- How near a monster must be to be engaged: the attack distance, or with navigation on the
-- approach distance (a monster that near is run toward).
local function engage_distance()
	local d = attack_distance()
	if S.get("EnableNav") then
		d = math.max(d, S.metres("ApproachDistance"))
	end
	return d
end

-- What fighting each kind of monster has cost the character this session, by name: the damage
-- taken over the fights that killed one, and the deaths it dealt. A kind that killed the
-- character twice, or keeps taking most of its health a fight, is not pulled again; it is still
-- fought when it attacks. (Fields of E: the file is at its limit of locals.)
E.danger = {}
function E.danger_of(name)
	local d = E.danger[name]
	if not d then
		d = { kills = 0, taken = 0, deaths = 0 }
		E.danger[name] = d
	end
	return d
end
function E.dangerous(name)
	local d = name and E.danger[name]
	if not d then return false end
	if d.deaths >= 2 then return true end
	if d.kills < 3 then return false end
	local h = game.player.health
	local max = h and h.max or 0
	if max <= 0 then return false end
	return d.taken / d.kills / max > (E.can_heal ~= nil and E.can_heal() and 0.9 or 0.6)
end
function E.damage_taken_total()
	return (E.tally.damage_taken or 0) + (E.tally.spell_damage_taken or 0)
end

-- Ignore other floors, dead or unreachable creatures and negative monster rules. A nearby
-- threat gets one more chance after a failed approach.
local function eligible(o, d, min, me)
	if d == nil or d < min or ghosts[o.id] then return nil end
	local dead = dead_ids[o.id]
	if dead then
		if dead == true or os.clock() < dead then return nil end
		dead_ids[o.id] = nil
	end
	-- One hitting the character from within reach is fought whatever its strikes: resting beside
	-- it would only let it finish the fight.
	if is_ignored(o.id) and (d > MELEE + 1 or (strikes[o.id] or 0) >= 2 and not feedback.threat(o.id)) then
		return nil
	end
	-- A patrol can pass a monster several rooms before it reaches the
	-- door to it. Reconsider it from closer up or once the shot clears.
	local skip = E.detours[o.id]
	if skip then
		local lock = S.get("TargetLock") and game.selection()
		if skip.route == E.route and not E.route_done and S.get("TargetSelectMethod") == 4
			and os.clock() < skip.until_at and d > MELEE + 1 and d > skip.distance - 5
			and not (lock and lock.id == o.id) and not feedback.threat(o.id) and not in_sight(o) then
			return nil
		end
		E.detours[o.id] = nil
	end
	local p = o.position
	if me and p and me.z and p.z and me.cell and p.cell
		and bit32.rshift(p.cell, 16) == bit32.rshift(me.cell, 16) and math.abs(p.z - me.z) > FLOOR then
		return nil
	end
	local priority = monsters.match(o, E.meta_state).priority or 1
	if priority < 0 or o:iid(44) then return nil end
	-- One of a name that just struck the character, close enough to have been the one, is fought.
	if E.dangerous(o.name) and not feedback.threat(o.id)
		and not (feedback.struck_by(o.name) and d <= MELEE + 1) then return nil end
	local hp = o:health()
	local fraction = hp and hp.fraction
	if fraction == 0 then return nil end
	return priority, fraction
end

feedback.listen(E, engage_distance)

-- Keep fighting at hand and finish wounded monsters. With those equal,
-- prefer a known attacker over an unengaged monster that is a little closer.
local function urgency(o, f, d)
	local id = o.id
	if f and f <= 0.5 and d <= math.max(MELEE + 1, S.metres("AttackDistance"))
		and feedback.finish(E.target, o) then return 8 end
	local close = d <= MELEE + 1
	-- Once engaged in melee, keep the same priority as an incoming hit.
	local engaged = close and E.target and E.target.id == id and E.target.engaged
	return (close and 4 or 0) + (f and f > 0 and f <= 0.3 and 2 or 0)
		+ ((engaged or feedback.threat(id)) and 1 or 0)
end

-- During a normal combat decision, collect attack and approach candidates in one pass.
-- Short interrupt checks can stop at the first eligible monster without tracing any rays.
function E.choose_target(range, any, reach, defending)
	range = range or engage_distance()
	local min = S.metres("AttackMinimumDistance")
	local selected = S.get("TargetLock") and game.selection() or nil
	local smart = S.get("TargetSelectMethod") == 4
	-- Finish the checked turns before chasing a distant monster across
	-- the trigger. A close attacker still interrupts the walk.
	local r = smart and E.route
	if r and r.at and r.points[r.at] and r.points[r.at].tight and not r.modified and S.get("EnableNav")
		and not E.trip and not E.btrip and not E.corpse and not E.route_done then defending = true end
	local health = smart and game.player.health
	local hurt = health and health.max and health.current and health.current > 0
		and health.current < health.max * S.share("Recharge-Norm-HitP") and S.get("RestWhenIdle")
		and not E.corpse and not E.btrip and not E.trip
	local best, distant, saving_mana
	local heavy = smart and not any and feedback.heaviest()
	local peered = fellows.in_peer_fellow()
	local me = game.player.position
	local function better(a, b)
		if not b then return true end
		if a.priority ~= b.priority then return a.priority > b.priority end
		if a.seen ~= b.seen then return a.seen end
		if a.lock ~= b.lock then return a.lock end
		if a.urgent ~= b.urgent then return a.urgent > b.urgent end
		if a.heavy ~= b.heavy then return a.heavy end
		if a.focus ~= b.focus then return a.focus end
		if a.vuln ~= b.vuln then return a.vuln end
		return before(a.object, a.distance, b.object, b.distance)
	end
	for i, o in ipairs(game.world:find({ monster = true, within = range, sort = "distance" })) do
		if not any and i % 96 == 0 and coroutine.isyieldable() then
			-- Reserve some sight queries for doors and movement each frame.
			task.sleep(0)
		elseif task.checkpoint and i % 8 == 0 then
			task.checkpoint()
		end
		local d = o:distance()
		local far = reach and d and d > reach
		if far and best and (not smart or best.seen) then break end
		local priority, fraction = eligible(o, d, min, me)
		-- Finish fights and answer threats. Save a new chase for
		-- when we're back on course and have the mana to patrol.
		if priority and smart and not defending and d > MELEE + 1
			and not (selected and selected.id == o.id) and not feedback.threat(o.id)
			and not (E.target and E.target.id == o.id and E.target.engaged) then
			local radius = attack_distance()
			if d > radius and saving_mana == nil then saving_mana = E.recovering_mana() end
			-- Crossing the patrol radius on the way to this monster must
			-- not send us back to start the same approach again.
			local pursuing = E.target and E.target.id == o.id and E.target.pursuing == E.route
			if (d > radius and saving_mana) or (priority <= 1 and not pursuing and E.route and E.route.rooms
				and not E.route_done and S.get("EnableNav") and not E.hunt_due and not E.trip and not E.btrip
				and not E.corpse and patrol.diverts(E.route, me, o.position, radius)) then priority = nil end
		end
		-- A monster on the other side of a wall should not lure a
		-- wounded character out of cover before it can recover.
		if priority and hurt and not (selected and selected.id == o.id)
			and not in_sight(o) and not feedback.threat(o.id) then priority = nil end
		if priority and defending then
			local threat = d <= MELEE + 1 or feedback.threat(o.id)
				or (smart and E.corpse and recovery.guard(E, o))
			if not threat or not in_sight(o) then priority = nil end
		end
		if priority then
			if any then return o end
			local candidate = {
				object = o, distance = d, priority = priority, seen = in_sight(o),
				lock = selected ~= nil and o.id == selected.id,
				urgent = smart and urgency(o, fraction, d) or 0, heavy = o.id == heavy,
				focus = E.target ~= nil and E.target.id == o.id,
				vuln = peered and E.vulned_by_any(o) or false,
			}
			if far then
				if better(candidate, distant) then distant = candidate end
			elseif better(candidate, best) then
				best = candidate
			end
		end
	end
	-- A visible approach beats a detour around a wall at equal priority.
	if distant and (not best or (smart and not best.seen and distant.seen and distant.priority >= best.priority)) then
		best = distant
	end
	if not best then return nil end
	local reason = best.lock and "player lock" or not best.seen and "approaching"
		or best.urgent == 8 and "one more hit"
		or best.heavy and "heavy hits"
		or best.urgent >= 4 and "melee threat" or best.urgent >= 2 and "wounded"
		or best.urgent == 1 and "attacked you"
		or best.focus and "finishing target" or best.vuln and "fellow vulnerability"
		or S.get("TargetSelectMethod") == 2 and "least turn" or "in range"
	return best.object, reason, best.distance
end

-- Interrupt checks only need to know whether one eligible monster exists.
local function monster_near(range)
	return S.get("EnableCombat") and E.choose_target(range, true) ~= nil
end

-- A monster close enough to fight now: what interrupts looting.
local function monster_close()
	return monster_near(attack_distance())
end

---------------------------------------------------------------------------------------------------
-- Equipment

local is_ammo = craft.is_ammo

-- A grenade: a thrown weapon the Consumables list names (VTank's alchemical grenades, which it
-- uses from its Consumables). A look through the pack reads the list once and gives it to each
-- item as `listed` (from `S.lookup`).
local function is_grenade(it, listed)
	if it.class ~= "MissileWeapon" or is_ammo(it) then
		return false
	end
	return (listed or S.lookup("Consumables"))[string.lower(it.name or "")] == true
end

-- Keep a named or held weapon. Otherwise compare the melee weapons,
-- then the launchers if none of the melee weapons can be wielded.
function E.arm()
	if not S.get("EnableCombat") or not E.can("combat") then return end
	local style = gear.style()
	if style ~= "auto" then
		local weapon = gear.equip(E, style)
		if weapon and E.missile then E.ready_ammo() end
		return weapon
	end
	local me = game.player.id
	local weapon = nil
	-- The weapon named in the settings, taken up in place of any other.
	local want = S.get("Weapon")
	if want ~= "" then
		local choices, held = {}, {}
		for _, it in ipairs(game.world:find({ inventory = true, name_contains = want })) do
			if string.lower(it.name or "") == string.lower(want) and gear.primary(it) then
				table.insert(choices, it)
				if it.wielder == me then held[it.id] = 1 end
			end
		end
		local named = gear.rank(choices, function(it) return held[it.id] end)[1]
		if not E.active_run() then return end
		if named == nil then
			E.note("no %s in the pack", want)
		elseif named.wielder ~= me then
			local ok, why = gear.take_up(named, E)
			E.note(ok and "wielding %s" or "could not wield %s: %s", named.name, tostring(why))
		end
	end
	for _, it in ipairs(game.world:find({ wielder = me })) do
		if gear.primary(it) then
			weapon = it
		end
	end
	if weapon == nil then
		local listed = S.lookup("Consumables")
		for _, class in ipairs({ "MeleeWeapon", "MissileWeapon" }) do
			if weapon then break end
			local choices = {}
			for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
				if i % 16 == 0 then task.checkpoint() end
				if not E.active_run() then return end
				if gear.primary(it) and not is_grenade(it, listed) then
					table.insert(choices, it)
				end
			end
			for _, it in ipairs(gear.rank(choices)) do
				if not E.active_run() or gear.style() ~= style then return end
				local ok, why = pawait(items.wield(it.id))
				if ok then
					weapon = it
					E.note("wielding %s", it.name)
					break
				else
					E.note("could not wield %s: %s", it.name, tostring(why))
				end
			end
		end
	end
	if weapon ~= nil and weapon.class == "MissileWeapon" then
		E.ready_ammo()
	end
	E.missile = weapon ~= nil and weapon.class == "MissileWeapon"
	return weapon
end

-- Ammunition readied for a missile weapon, when none is: taking up a caster puts it away. With
-- CraftAmmo, ammunition is made first when the pack holds none for the launcher, or holds the heads
-- and shafts for better and no monster is near; then the best of the launcher's kind is readied.
function E.ready_ammo()
	local me = game.player.id
	local named = S.get("Ammo") or ""
	local launcher, equipped = nil, nil
	local listed = S.lookup("Consumables")
	for _, it in ipairs(game.world:find({ wielder = me, class = "MissileWeapon" })) do
		if is_ammo(it) and craft.allowed_ammo(it, named) then
			equipped = it
		end
		if not is_ammo(it) and not is_grenade(it, listed) then
			launcher = it
		end
	end
	if launcher ~= nil then
		local kind = craft.launcher_kind(launcher)
		if equipped and craft.ammo_kind(equipped) == kind then return true end
		if E.can("craft") then
			local _, line = craft.make_ammo(kind, named, craft.loose(kind, named)[1], monster_near())
			if line ~= nil then
				E.note("%s", line)
			end
		end
		for _, it in ipairs(craft.loose(kind, named)) do
			local ok = pawait(items.wield(it.id))
			if ok then
				E.note("readying %s", it.name)
				return true
			end
		end
		return false
	end
	if equipped then return true end
	for _, it in ipairs(game.world:find({ inventory = true, class = "MissileWeapon" })) do
		if is_ammo(it) and it.wielder ~= me and craft.allowed_ammo(it, named) then
			local ok = pawait(items.wield(it.id))
			if ok then
				E.note("readying %s", it.name)
				return true
			end
		end
	end
	return false
end

---------------------------------------------------------------------------------------------------
-- Steps. Each answers after doing one short piece of work.

-- A check for an approaching monster can need a whole crowd's rules. Timer callbacks
-- cannot yield. Run at most one check at a time in a task and never let a late answer
-- stop the next leg.
local function watch_action(ms, interrupt, stop)
	local active, checking = true, nil
	local timer = task.every(ms, function()
		if checking and coroutine.status(checking) ~= "dead" then return end
		checking = task.spawn(function()
			if interrupt() and active then (stop or nav.stop)() end
		end)
	end)
	return function()
		active = false
		task.cancel(timer)
	end
end

-- Walk to `where` (an object or a place) within `range`, stopping early when `interrupt()` says
-- something more pressing has come up. A `leg` of the route is run with the forward key, steered
-- (`nav.move_along`), where the host can, so the next waypoint's leg takes the run over; `leg`
-- may be a list of places, run through as one movement, with `on_point(i)` hearing each reached.
-- Answers ok, why.
local function walk(where, range, interrupt, leg, on_point)
	local p
	if leg and host.has("nav.journey") then
		p = nav.move_along(type(leg) == "table" and leg or { where }, { range = range, on_point = on_point })
	else
		p = nav.move_to(where, range)
	end
	local cancel = interrupt and watch_action(300, interrupt)
	local ok, why = pawait(p)
	if cancel then cancel() end
	return ok, why
end
E.walk = walk

-- Wait up to `secs` seconds for `cond()`; answers whether it came true.
local function wait_for(cond, secs)
	local until_t = os.clock() + secs
	while os.clock() < until_t do
		if cond() then
			return true
		end
		task.sleep(200)
	end
	return cond()
end

-- How far from its landblock's corner a place inside a dungeon lies at most, metres: a dungeon's
-- rooms spread a few hundred metres; a place further is on the land.
local DUNGEON_REACH = 1000

-- A place a route names by map coordinates, taken inside the dungeon the character stands in: the
-- character's own cell (which names the dungeon to the client's planner) and the place's offset in
-- the landblock, as a dungeon's own places are given. Map coordinates alone name the land above
-- it, and a journey there would leave the dungeon. Anything else is as it was.
local function in_dungeon(where)
	local me = game.player.position
	if type(where) ~= "table" or where.ns == nil or where.ew == nil or me == nil or me.ns ~= nil
		or me.cell == nil or bit32.band(me.cell, 0xFFFF) < 0x100 then
		return where
	end
	local bx = bit32.rshift(me.cell, 24)
	local by = bit32.band(bit32.rshift(me.cell, 16), 0xFF)
	local x = (where.ew + 101.9) * 240 - bx * 192
	local y = (where.ns + 101.9) * 240 - by * 192
	if math.abs(x) > DUNGEON_REACH or math.abs(y) > DUNGEON_REACH then
		return where
	end
	return { cell = me.cell, x = x, y = y, z = where.z or 0 }
end
E.in_dungeon = in_dungeon

-- The highest drop off a ledge a journey steps down when only that drop leads on, metres: what the
-- body steps down without falling. And how many it steps down on one journey.
local STEP_DOWN, STEP_DOWNS = 1.5, 3

-- The drop a journey's failure names (`only_by_drop`): its height, where to stand at the ledge's
-- edge and where the body lands, each a cell and offset; or nil.
local function drop_of(r)
	local n = "([%-%d.]+)"
	local h, c1, x1, y1, z1, c2, x2, y2, z2 = string.match(tostring(r),
		"^only_by_drop: a drop of ([%d.]+) m, off the ledge at (%x+) %(" .. n .. ", " .. n .. ", " .. n
		.. "%) to (%x+) %(" .. n .. ", " .. n .. ", " .. n .. "%)")
	if h == nil then
		return nil
	end
	local place = function(c, x, y, z)
		return { cell = tonumber(c, 16), x = tonumber(x), y = tonumber(y), z = tonumber(z) }
	end
	return tonumber(h), place(c1, x1, y1, z1), place(c2, x2, y2, z2)
end

-- A journey to `where` (a place, an object, or what `nav.path_to` takes), with its legs noted.
-- Answers ok, why. Without the host's journeys, or with them switched off, answers false. Where
-- only a drop off a ledge leads on (the client's journeys leave a drop to the player), one the body
-- steps down without falling is taken: walked to, stepped off, and the journey made again.
-- Whether a portal's refusal is the server's few seconds after the last teleport, which passes.
function E.too_recent(why)
	local s = string.lower(tostring(why or ""))
	return string.find(s, "0x04a7", 1, true) ~= nil or string.find(s, "teleported too recently", 1, true) ~= nil
end

local function travel(where, why, active, arrived)
	active = active or E.active_run
	if not active() then return false, "stopped" end
	if not S.get("NavJourneys") or not host.has("nav.journey") then
		return false, "no journeys"
	end
	if type(where) == "table" and rawget(where, "entrance") then
		return E.enter_portal(where.entrance, active)
	end
	E.tally.journey_starts = (E.tally.journey_starts or 0) + 1
	E.note("travelling %s", why)
	local recalling = false
	local opts = {
		-- The server keeps the body busy until recall lands. Stopping
		-- the planner cannot make a potion work during that animation.
		on_leg = function(e) recalling = e.kind == "recall" end,
		on_planned = function(e)
			local kinds = {}
			for i, leg in ipairs(e.legs) do
				kinds[i] = leg.kind == "portal" and ("portal " .. tostring(leg.name))
					or leg.kind == "recall" and ("recall " .. tostring(leg.recall))
					or leg.kind == "hand_back" and ("hand back to " .. tostring(leg.name))
					or leg.kind
			end
			E.note("journey%s: %s (%d s)", e.reason and (" again (" .. e.reason .. ")") or "",
				table.concat(kinds, ", "), math.floor(e.seconds or 0))
		end,
		on_learned = function(e)
			E.note("learned: %s %s", e.kind, tostring(e.name or e.recall))
		end,
		-- Leaving the Training Academy is for good: only with LeaveAcademy; otherwise such a
		-- journey fails at once, saying the player must agree.
		hand_backs = S.get("LeaveAcademy") == true,
	}
	-- An attack still under way (a repeating swing at the last monster) keeps the character busy:
	-- the journey's first use, a recall gem say, would be refused. Stop it first.
	if combat.fighting() then
		feedback.stop()
		task.sleep(500)
		if not active() then return false, "stopped" end
	end
	-- A walk across several landblocks can keep the hunting loop in
	-- pawait for minutes. Yield the walk for urgent healing, then let
	-- the planner resume from the current position. A standalone /tank go
	-- never starts using the character's supplies.
	local healing = E.active_run()
	local check_after = 0
	local function journey()
		while active() do
			-- A name the world cannot resolve can be refused before it
			-- returns an action. Leave the controls ready for another try.
			recalling = false
			local sent, path = pcall(nav.path_to, in_dungeon(where), opts)
			if not sent then
				local reason = tostring(path):match("^[^\r\n]*")
				return false, (reason:gsub("^runtime error: ", ""))
			end
			if not arrived and not healing then return pawait(path) end
			local hurt, hunt = false, E.hunt
			local cancel = watch_action(200, function()
				if arrived and arrived() then return true end
				if not healing or recalling or os.clock() < check_after or not E.running or E.paused then return false end
				local h = share("health")
				if h and h > 0 and h < S.share("Recharge-Norm-HitP") and not session.info().portal_space then
					-- Rechecking a depleted pack can require a full inventory scan.
					check_after = os.clock() + 1
					hurt = E.need_heal() and not recalling
					return hurt
				end
				return false
			end)
			local ok, result = pawait(path)
			cancel()
			if not active() then break end
			if arrived and arrived() then return true, { near = true } end
			if ok or not hurt or not E.active_run() or E.hunt ~= hunt then return ok, result end
			local before, state = E.tally.heals, E.state
			if E.need_heal() then E.heal_now() end
			if not active() or not E.active_run() or E.hunt ~= hunt then break end
			set_state(state)
			check_after = os.clock() + (E.tally.heals > before and 2 or 8)
		end
		return false, "stopped"
	end
	local ok, r = journey()
	if not active() then return false, "stopped" end
	-- A portal on the way refused for a teleport just before: the journey again once it passes.
	local waits = 0
	while not ok and E.too_recent(r) and waits < 2 do
		waits = waits + 1
		E.note("journey: teleported too recently; again in 4 s")
		task.sleep(4000)
		if not active() then return false, "stopped" end
		ok, r = journey()
		if not active() then return false, "stopped" end
	end
	-- No journey into the hunt's dungeon: in by the entrance it was first entered by, and the
	-- rest walked from where that sets the character down.
	local block = type(where) == "table" and rawget(where, "cell") and patrol.block(where) or nil
	local via = E.hunt_entrance
	if not (via and via.block == block) and block then via = E.entrances[block] end
	if not ok and r ~= "stopped" and via and block == via.block and not via.entrance.refused
		and patrol.block(game.player.position) ~= block and not E.entering then
		E.note("journey failed: %s; going in by %s", tostring(r), via.entrance.name)
		E.entering = true
		local inside, why = E.enter_portal(via.entrance, active)
		E.entering = nil
		if not active() then return false, "stopped" end
		if inside then
			ok, r = journey()
			if not active() then return false, "stopped" end
		else
			r = why
		end
	end
	local downs = 0
	while not ok and downs < STEP_DOWNS do
		local h, stand, land = drop_of(r)
		if h == nil or h > STEP_DOWN then
			break
		end
		downs = downs + 1
		E.note("journey: only a drop of %.1f m off a ledge leads on; stepping down it", h)
		local there, err = pawait(nav.path_to(stand, { portals = false, recalls = false, show = false }))
		if not active() or err == "stopped" then return false, "stopped" end
		if there then
			local _, step_err = pawait(nav.move_to(land, 1))
			if not active() or step_err == "stopped" then return false, "stopped" end
		end
		ok, r = journey()
		if not active() then return false, "stopped" end
	end
	if ok then
		E.tally.journeys = (E.tally.journeys or 0) + 1
		if r.near then
			E.note("in range before reaching the saved spot")
		else
			E.note("arrived %.1f m from it (%d portals, %d recalls)", r.distance or 0, r.portals or 0, r.recalls or 0)
		end
	elseif r == "stopped" then
		E.note("journey stopped")
	else
		E.note("journey failed: %s", tostring(r))
	end
	return ok, r
end
E.travel = travel

-- Doors (VTank's OpenDoors). Before a leg of the route is walked, a closed door standing across it
-- (within DoorOpenRange of the way) is opened: used, and waited for until it stands open
-- (ethereal), as the client's own journeys open the doors on their way. A door that does not open
-- is locked: its lock is looked at (an appraisal, from within DoorIDRange) and picked with a lockpick
-- the Consumables allow when the character's lockpicking and the pick's bonus beat the lock's
-- resistance by DoorLockpickDiffExcessThreshold (VTank's lockpicks for doors), then the door is used
-- again. One it cannot pick is left as it is: the leg is walked as before (its stuck recovery may
-- find a way round, or the waypoint is skipped), and the route says once that a locked door blocks
-- it. A walk to a monster or a corpse along the client's route opens the doors that route passes
-- the same way.

-- How long a used door is waited for, seconds; and how many times a lock is picked at.
local DOOR_WAIT, PICK_TRIES = 3, 3
-- The properties an appraisal tells: a lock's resistance to picking, a lockpick's bonus.
local RESIST_LOCKPICK, LOCKPICK_MOD = 173, 88
-- The doors found locked this run, by id.
local locked_doors = {}

function E.forget_doors()
	locked_doors = {}
end

-- The nearest closed door across the leg from the character to `to`, or nil.
local function door_across(to)
	local ax, ay, az = E.global_of(game.player.position)
	local bx, by, bz = E.global_of(to)
	if ax == nil or bx == nil then
		return nil
	end
	local dx, dy = bx - ax, by - ay
	local len2 = dx * dx + dy * dy
	if len2 < 0.25 then
		return nil
	end
	if not S.get("OpenDoors") then
		return nil
	end
	local reach = S.metres("DoorOpenRange")
	local best, best_t = nil, nil
	for _, d in ipairs(game.world:find({ class = "Door", within = math.sqrt(len2) + reach + 2 })) do
		if d.open == false and not locked_doors[d.id] then
			local x, y, z = E.global_of(d.position)
			if x ~= nil then
				local t = ((x - ax) * dx + (y - ay) * dy) / len2
				-- Stacked rooms share door coordinates. Check the height along
				-- the route so a ramp can still reach a door at its far end.
				local height = az + t * ((to.z and bz or az) - az)
				if t > 0 and t < 1 and math.abs(z - height) <= 2 then
					local off = math.sqrt((x - (ax + t * dx)) ^ 2 + (y - (ay + t * dy)) ^ 2)
					if off <= reach and (best_t == nil or t < best_t) then
						best, best_t = d, t
					end
				end
			end
		end
	end
	return best
end

-- Use `door` and wait for it to stand open. Answers whether it did, and the use's failure.
local function use_door(door)
	local ok, why = pawait(act.use(door.id))
	local opened = ok and wait_for(function()
		local d = game.world:get(door.id)
		return d == nil or d.open == true
	end, DOOR_WAIT)
	return opened, ok and nil or why
end

-- The character's lockpicking skill, or nil when it has none trained.
local function lockpicking()
	for _, sk in ipairs(game.player.skills or {}) do
		if sk.name == "Lockpick" then
			return sk.training ~= "untrained" and sk.current or nil
		end
	end
	return nil
end

-- The lockpick to pick with: of those the Consumables allow, the one of the highest bonus (each
-- appraised once), and its bonus. Or nil.
local pick_bonus = {}
local function lockpick()
	local best, best_b = nil, nil
	local allowed = recharge.consumables()
	for _, it in ipairs(game.inventory.items()) do
		if it.class == "Lockpick" and allowed(it.name) and (it.uses == nil or it.uses > 0) then
			local b = pick_bonus[it.id]
			if b == nil then
				local ok, a = pawait(act.appraise(it.id))
				b = ok and a and a.ints and a.ints[LOCKPICK_MOD] or 0
				pick_bonus[it.id] = b
			end
			if best == nil or b > best_b then
				best, best_b = it, b
			end
		end
	end
	return best, best_b or 0
end

-- Pick the lock of `door` and open it, when the character can (VTank's
-- DoorLockpickDiffExcessThreshold): its lock looked at from within DoorIDRange, then picked at a
-- few times, the door used after each. Answers whether it opened, and why not.
local function pick_lock(door)
	local skill = lockpicking()
	if skill == nil then
		return false, "no lockpicking skill"
	end
	local pick, bonus = lockpick()
	if pick == nil then
		return false, "no lockpick"
	end
	local d = door:distance()
	if d ~= nil and d > S.metres("DoorIDRange") then
		walk(door, S.metres("DoorIDRange"))
	end
	local ok, a = pawait(act.appraise(door.id))
	local resist = ok and a and a.ints and a.ints[RESIST_LOCKPICK] or nil
	if resist ~= nil and skill + bonus < resist + S.get("DoorLockpickDiffExcessThreshold") then
		return false, string.format("its lock (%d) is beyond picking (%d)", resist, skill + bonus)
	end
	for i = 1, PICK_TRIES do
		local picked, why = pawait(act.use_on(pick.id, door.id))
		if not picked then
			E.note("picking %s with %s: %s", tostring(door.name), pick.name, tostring(why))
		end
		if use_door(door) then
			E.tally.picked = (E.tally.picked or 0) + 1
			E.note("picked the lock of %s (%d tries)", tostring(door.name), i)
			return true
		end
	end
	return false, string.format("its lock did not give in %d tries", PICK_TRIES)
end

-- Use `door` and wait for it to stand open, picking its lock when it is locked and the character
-- can. Answers true once it stands open; one that does not is taken for locked (false, and why).
local function open_door(door)
	local opened, why = use_door(door)
	if not opened then
		opened, why = pick_lock(door)
	end
	if opened then
		E.tally.doors = (E.tally.doors or 0) + 1
		E.retreat.opened_door()
		return true
	end
	locked_doors[door.id] = true
	return false, why
end

-- Open the closed door across the leg to `to`, if there is one; answers when it stands open, or
-- once it is taken for locked.
local function open_door_across(to)
	local door = door_across(to)
	if door == nil then
		return
	end
	E.note("route: opening %s", tostring(door.name))
	local opened, why = open_door(door)
	if opened then
		E.note("route: %s is open", tostring(door.name))
		return
	end
	E.note("route: a locked door (%s) blocks the way to waypoint %d%s", tostring(door.name), E.route and E.route.at or 0,
		why and (" (" .. tostring(why) .. ")") or "")
	return "locked"
end

-- Walking routes, the client's own (its `nav.path` capability): the way to walk to a monster or a
-- corpse round walls, through doors and across a dungeon's rooms. Without the capability, every
-- walk goes straight.

-- The walking routes to monsters and corpses, by id: { points, doors, at, gx, gy, next }, `next`
-- the corner walked to next and `gx`, `gy` where the object stood when it was planned.
local routes = {}
-- A route is planned again once its object has moved this far from where it stood, metres, or
-- once it is this old, seconds.
local REROUTE_METRES, REROUTE_SECONDS = 3, 10
-- How near a corner of a route counts as reaching it, metres.
local CORNER = 1

-- The route to `o`, planned again when it has moved or the route is old. Answers it, or nil and
-- why there is none (`no_route` when no way walks there).
local function route_to(o)
	local r = routes[o.id]
	local gx, gy = E.global_of(o.position)
	if r ~= nil and os.clock() - r.at < REROUTE_SECONDS
		and (gx == nil or r.gx == nil or math.sqrt((gx - r.gx) ^ 2 + (gy - r.gy) ^ 2) <= REROUTE_METRES) then
		return r
	end
	local ok, got = pawait(nav.path(o))
	if not ok then
		routes[o.id] = nil
		return nil, got
	end
	r = { points = got.points or {}, doors = got.doors or {}, length = got.length, at = os.clock(), gx = gx, gy = gy, next = 2 }
	routes[o.id] = r
	-- A route that bends or passes a door is told; a straight one is a plain walk.
	if #r.points > 2 or #r.doors > 0 then
		E.note("route to %s: %d corners, %.0f m%s", tostring(o.name), #r.points, got.length or 0,
			#r.doors > 0 and string.format(", %d doors", #r.doors) or "")
	end
	return r
end

-- People never fought: a melee charge stops against them as against a wall.
local PEOPLE = { Npc = true, Vendor = true, Player = true }
-- How near the straight line to a monster someone stands in its way, metres: the two bodies'
-- widths.
local BODY = 1.0

-- Who stands in the way of a melee attack on `o`: a person (a townsperson, a vendor, a player)
-- within a body's width of the straight line from the character to it, on its floor, or nil.
-- From beyond the server's own reach a melee attack is a charge straight at the monster, and a
-- body across the line stops the charge short: the server charges on into it, and no blow is
-- struck until the attack gives up. Lines of sight see through people.
local function in_the_way(o)
	local ax, ay, az = E.global_of(game.player.position)
	local bx, by = E.global_of(o.position)
	if ax == nil or bx == nil then
		return nil
	end
	local dx, dy = bx - ax, by - ay
	local len2 = dx * dx + dy * dy
	if len2 < 0.25 then
		return nil
	end
	for i, p in ipairs(game.world:find({ within = math.sqrt(len2) + BODY })) do
		if i % 16 == 0 then task.checkpoint() end
		if PEOPLE[p.class] and p.id ~= game.player.id and p.id ~= o.id then
			local x, y, z = E.global_of(p.position)
			if x ~= nil and math.abs(z - az) <= FLOOR then
				local t = ((x - ax) * dx + (y - ay) * dy) / len2
				if t > 0 and t < 1 and math.sqrt((x - (ax + t * dx)) ^ 2 + (y - (ay + t * dy)) ^ 2) <= BODY then
					return p
				end
			end
		end
	end
	return nil
end
E.in_the_way = in_the_way

-- A stop or a kill can arrive while checking the crowd along a charge.
function E.fighting(o)
	return E.active_run() and E.target and E.target.id == o.id and game.world:get(o.id)
		and S.get("EnableCombat") and E.can("combat")
end

-- Whether `o` is within `reach`, and with `sight` in a straight line of sight too, with nobody
-- standing in the way of a charge at it from beyond melee distance.
local function close_to(o, reach, sight)
	local d = o:distance()
	return d ~= nil and d <= reach
		and (not sight or (in_sight(o, true) and (d <= MELEE or in_the_way(o) == nil)))
end

-- Along the client's own walking route to `where` (an object or a place), round walls and through
-- doors, followed whole by its travel (a journey that only walks: no portal, no recall), until
-- `arrived()` says the character is there, `interrupt()` says something more pressing has come
-- up, or, for an object, it has moved off the route's end. Answers true once arrived; otherwise
-- false and why: `walking` when the journey ended short of it or it moved, `stopped` when
-- interrupted, else the journey's failure.
local function route_walk(where, arrived, interrupt)
	local gx, gy = nil, nil
	if type(where) == "table" and where.id ~= nil and where.position ~= nil then
		gx, gy = E.global_of(where.position)
	end
	local stopped = nil
	local p = nav.path_to(in_dungeon(where), { portals = false, recalls = false, show = false })
	local cancel = watch_action(250, function()
		if stopped ~= nil then
			return
		end
		if arrived() then
			stopped = "arrived"
		elseif interrupt ~= nil and interrupt() then
			stopped = "stopped"
		elseif gx ~= nil and where.position ~= nil then
			local x, y = E.global_of(where.position)
			if x ~= nil and math.sqrt((x - gx) ^ 2 + (y - gy) ^ 2) > REROUTE_METRES then
				stopped = "walking"
			end
		end
		return stopped ~= nil
	end)
	local ok, why = pawait(p)
	cancel()
	if arrived() then
		return true
	end
	if stopped ~= nil and stopped ~= "arrived" then
		return false, stopped
	end
	if ok then
		return false, "walking"
	end
	return false, why
end
E.route_walk = route_walk

-- Whether walks may follow the client's journeys: it can plan them, NavJourneys is on and
-- NavStraightLegs (VTank's straight walks) is off.
local function journeys_walk()
	return not S.get("NavStraightLegs") and S.get("NavJourneys") and host.has("nav.path")
		and host.has("nav.journey")
end

-- Whether a straight walk to `where` (an object or a place) goes, as VTank walks: the client
-- cannot plan, NavStraightLegs asks for it or NavJourneys is off, or nothing stands in the way of
-- the straight line there.
local function straight_to(where)
	if not journeys_walk() then
		return true
	end
	local object = type(where) == "table" and where.id ~= nil
	return nav.sight(object and where or in_dungeon(where)) ~= false
end
E.straight_to = straight_to

-- One step toward `o`. Behind a wall (no straight line of sight), or with `sight` and someone in
-- the way of a charge at it, and no closed door on the way, along the client's whole route to it,
-- followed by its travel, until `o` is within `reach` (and in sight with nobody in the way, with
-- `sight`) or `interrupt()` says something more pressing has come up. Otherwise
-- (in sight, a door to open on the way, or no journeys) along the client's route to it a corner a
-- step: the doors the next leg passes opened, then on to the route's next corner (straight at `o`
-- past the last), stopping early as above. Answers true once `o` is within reach (and in sight);
-- otherwise false and why the step ended: `walking` when a corner was reached or the walk ended
-- short, else the walk's or the route's failure.
local function approach(o, reach, interrupt, sight)
	if close_to(o, reach, sight) then
		return true
	end
	if sight and not E.fighting(o) then return false, "stopped" end
	if not host.has("nav.path") then
		return walk(o, reach, interrupt)
	end
	local r, why = route_to(o)
	if r == nil then
		return false, why
	end
	if sight and E.route and not E.route_done and S.get("TargetSelectMethod") == 4
		and (r.length or 0) > engage_distance() and not feedback.threat(o.id) then
		local lock = S.get("TargetLock") and game.selection()
		local d = o:distance()
		if d and d > MELEE + 1 and not (lock and lock.id == o.id) and not in_sight(o, true) then
			E.detours[o.id] = { route = E.route, until_at = os.clock() + 20, distance = d }
			routes[o.id] = nil
			if E.target and E.target.id == o.id then E.target = nil end
			E.note("staying on patrol: %.0f m around the wall to %s", r.length, o.name)
			return false, "stopped"
		end
	end
	-- Round what stands in the way, with no closed door on the way (the Tank opens those itself,
	-- picking their locks): the whole route, followed by the client's travel, which goes round the
	-- people standing on it too.
	local person = sight and journeys_walk() and in_the_way(o) ~= nil
	if sight and not E.fighting(o) then return false, "stopped" end
	if #r.doors == 0 and ((#r.points > 2 and not straight_to(o)) or person) then
		-- A walk of a few metres is a few seconds: one pressing into a door it took for open, or
		-- a ledge, for longer than its length allows at a crawl is stuck, and given up.
		local started, limit, late = os.clock(), math.max(20, r.length or 0), false
		local ok, why2 = route_walk(o, function()
			return close_to(o, reach, sight)
		end, function()
			late = os.clock() - started > limit
			return late or (interrupt ~= nil and interrupt())
		end)
		if late and not ok then
			routes[o.id] = nil
			return false, "stuck"
		end
		if ok or why2 == "walking" or why2 == "stopped" then
			if not ok then
				routes[o.id] = nil
			end
			return ok, why2
		end
		-- No walking journey there: a corner a step, below.
		E.note("route to %s: %s; a corner at a time", tostring(o.name), tostring(why2))
	end
	local i = r.next
	for _, d in ipairs(r.doors) do
		-- A door walked to (to use a key on it) is the walk's end, not a door on the way.
		local door = d.at == i - 1 and d.object ~= o.id and game.world:get(d.object) or nil
		if door ~= nil and door.open == false and S.get("OpenDoors") then
			E.note("opening %s on the way to %s", tostring(door.name), tostring(o.name))
			if not open_door(door) then
				routes[o.id] = nil
				return false, "a locked door"
			end
			-- Opening the door can clear a shot before we cross the threshold.
			if close_to(o, reach, sight) then return true end
			if interrupt and interrupt() then return false, "stopped" end
		end
	end
	local stop = function()
		return close_to(o, reach, sight) or (interrupt ~= nil and interrupt())
	end
	local last = i >= #r.points
	-- The last leg, when `o` is to be in sight: on toward it until it is, as near as melee
	-- distance. Below the edge of a ramp the line to it is cut though the walk there is straight.
	local near = sight and math.min(reach, MELEE) or reach
	if last and sight and reach > MELEE and (o:distance() or 0) > reach and in_sight(o, true) then
		near = reach
	end
	local ok, why2 = walk(last and o or r.points[i], last and near or CORNER, stop)
	if ok and not last then
		r.next = i + 1
		return false, "walking"
	end
	if close_to(o, reach, sight) then
		return true
	end
	if ok then
		-- At it, but no clear line yet: planned again from here.
		routes[o.id] = nil
		return false, "walking"
	end
	if why2 == "stuck" or why2 == "timeout" then
		routes[o.id] = nil
	end
	return false, why2
end
E.approach = approach

-- One fighting step on `target`: into combat, close in if needed, one attack.
-- The weapon wielded now (a melee or missile weapon, or a caster), or nil.
local function wielded_weapon()
	local me = game.player.id
	for _, it in ipairs(game.world:find({ wielder = me })) do
		if gear.primary(it) then
			return it
		end
	end
	return nil
end
E.wielded_weapon = wielded_weapon

-- Take up the weapon named for a monster, if it is not already held. Answers false when it could
-- not be taken up.
local function take_up(name, id)
	if name == nil or name == "" then
		return true
	end
	local now = wielded_weapon()
	if now ~= nil and (not id or now.id == id) and string.lower(now.name or "") == string.lower(name) then
		return true
	end
	local want = nil
	for _, it in ipairs(game.world:find({ inventory = true, name_contains = name })) do
		if (not id or it.id == id) and string.lower(it.name or "") == string.lower(name) and it.wielder ~= game.player.id then
			want = it
		end
	end
	if want == nil then
		return false
	end
	local ok, why = gear.take_up(want, E)
	if not E.active_run() then return false end
	E.note(ok and "taking up %s" or "could not take up %s: %s", want.name, tostring(why))
	E.missile = ok and want.class == "MissileWeapon" or false
	-- A thrown weapon is its own ammunition.
	if E.missile and not is_grenade(want) then
		E.ready_ammo()
	end
	return ok
end
E.take_up = take_up

-- Spells are cast in magic stance. Into it for a spell: the caster (CasterWeapon, else the first
-- in the pack) taken up, and the weapon put away remembered so the next fight takes it up again.
-- With no caster to take up, spells wait a minute before it is tried again.
local magic_blocked_until = 0
function E.ready_magic()
	if os.clock() < magic_blocked_until then
		return false
	end
	local name = S.get("CasterWeapon")
	if game.player.combat_mode ~= 8 then gear.remember_worn() end
	local ok, put = fight.ready_magic({ caster = name ~= "" and name or nil })
	if ok then
		if put ~= nil then
			E.put_away = put
		end
		return true
	end
	E.note("not in magic stance: %s", tostring(put))
	magic_blocked_until = os.clock() + 60
	return false
end
recharge.ready = E.ready_magic
recharge.blocked = function() return os.clock() < magic_blocked_until end

-- The debuffs cast on each monster, by id: spell family -> { at, lasts, dot } when it landed
-- (`lasts`, its spell's duration, where the client knows it; `dot`, one that does its damage over
-- time), or { retry } after one that failed.
local debuffed = {}

-- The server's answer to a cast the character has too little mana for.
local function no_mana(why)
	return string.find(tostring(why), "0x0401", 1, true) ~= nil
end

-- Until when the caster waits for mana (after a cast it had too little for).
local mana_wait = 0

-- Even above the recharge threshold a spell can cost more than the
-- remaining mana. At full mana let the server apply mana conversion.
local function restore_mana(spell)
	local m = game.player.mana
	local short = spell and m and m.current and m.max and m.current < m.max and (spell.mana or 0) > m.current
	if os.clock() < mana_wait or (not short and not recharge.low("mana", "Recharge-Norm-Mana")) then return false end
	local ok, line = recharge.step("mana", "magic", false)
	if not E.active_run() then return true end
	if line == nil then
		return false
	end
	E.note("%s", line)
	if ok then
		E.tally.recharges = (E.tally.recharges or 0) + 1
	elseif no_mana(line) then
		mana_wait = os.clock() + 3
	end
	return true
end

-- Whether a debuff landed as `on` wants casting again: it is not on, or it runs out within
-- DebuffPrecastSeconds (by its spell's duration; where the client does not know that, it is cast
-- again DebuffRecastSeconds after it landed). A damage-over-time spell runs its course first: it is
-- cast again once it has ended, as VTank's DebuffPrecastSeconds does not apply to those. One that
-- failed waits a little.
local function debuff_due(on)
	if on == nil then
		return true
	end
	local now = os.clock()
	if on.retry ~= nil then
		return now >= on.retry
	end
	if on.lasts ~= nil then
		return now >= on.at + on.lasts - (on.dot and 0 or S.get("DebuffPrecastSeconds"))
	end
	return now - on.at > S.get("DebuffRecastSeconds")
end

-- The damage types the character has an attack spell of, for the Random damage type.
local function known_types()
	local out = {}
	for _, t in ipairs(spells.AUTO_ORDER) do
		if spells.attack(t, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")) ~= nil then
			table.insert(out, t)
		end
	end
	return out
end

-- The damage types chosen at random, by monster id.
local random_types = {}

-- The damage a monster is fought with: its row's damage type or mode; for `random` (VTank's Random
-- damage type) a type chosen at random once a monster, of those the character has an attack spell
-- of; and for `auto` by a character with neither War Magic nor Void Magic trained, the drains (as
-- VTank chooses Drain Auto then), where it knows one.
local function damage_of(o, row)
	local d = row.damage or "auto"
	if d == "auto" then
		local style = gear.style()
		if style == "void" then return "nether" end
		if style == "drain" or style == "harm" then return style end
		if style == "war" then
			local best, level, affordable = "war", -1, false
			local max, excess = S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")
			local mana = game.player.mana
			for _, element in ipairs(spells.AUTO_ORDER) do
				if element ~= "nether" then
					local s = spells.within_mana(spells.attack(element, max, excess), excess)
					if s then
						local fits = not mana or not mana.current or (s.mana or 0) <= mana.current
						if (fits and not affordable) or (fits == affordable and (s.level or 0) > level) then
							best, level, affordable = element, s.level or 0, fits
						end
					end
				end
			end
			return best
		end
	end
	if d == "random" then
		local t = random_types[o.id]
		if t == nil then
			local known = known_types()
			t = #known > 0 and known[math.random(#known)] or "auto"
			random_types[o.id] = t
			E.logk("CastInfo", "%s: %s, at random", tostring(o.name), t)
		end
		return t
	end
	if d == "auto" and #(game.player.skills or {}) > 0 and not spells.trained("War Magic")
		and not spells.trained("Void Magic") then
		for _, f in pairs(spells.DRAINS) do
			if spells.best(f, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")) ~= nil then
				return "drain"
			end
		end
	end
	return d
end

-- VTank's /vt testpet: why no pet would be summoned now, or the device and element that would be,
-- and for which monster.
function E.test_pet()
	return pets.test(E.meta_state, damage_of)
end

-- The debuff families a monster's row asks for, in a fixed order: its debuffs, the vulnerability
-- of its damage type, and its extra vulnerability (VTank's Ex. Vuln: an element, or `auto` for the
-- vulnerability of its damage type).
local function wanted_debuffs(row, o)
	local wanted, seen = {}, {}
	local function add(f)
		if f ~= nil and not seen[f] then
			seen[f] = true
			table.insert(wanted, f)
		end
	end
	local damage = o ~= nil and damage_of(o, row) or row.damage
	if spells.MODES[damage] then
		damage = "auto"
	end
	local _, kind = spells.attack(damage, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt"))
	for name, want in pairs(row.debuffs or {}) do
		if want then
			if name == "vuln" then
				add(spells.VULNS[kind or "fire"])
			elseif spells.DEBUFFS[name] ~= nil then
				add(spells.DEBUFFS[name])
			end
		end
	end
	if o and E.target and E.target.id == o.id and feedback.resisting(E.target)
		and (row.debuffs or {}).yield == nil then
		add(spells.DEBUFFS.yield)
	end
	local ex = row.exvuln
	if ex ~= nil and ex ~= "" and ex ~= "none" then
		add(spells.VULNS[ex == "auto" and (kind or "fire") or ex])
	end
	table.sort(wanted)
	return wanted
end

-- The first debuff `o`'s row wants that is due on it, as the spell to cast, or nil.
local function due_debuff(o, row)
	local on = debuffed[o.id] or {}
	for _, fam in ipairs(wanted_debuffs(row, o)) do
		local s = spells.best(fam, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt"))
		-- A debuff a fellow of the Tank's own has put on it is not cast again (VI2's fellows do not
		-- double a vulnerability).
		if s ~= nil and debuff_due(on[fam]) and not fellows.peer_debuffed(o.id, fam) then
			return spells.within_mana(s, S.get("SpellDiffExcessThreshold-Hunt")), fam
		end
	end
	return nil
end

-- The debuffs the macro has on monsters it still sees, for its fellows: each { monster, family,
-- left } (seconds).
function E.debuff_list()
	local out = {}
	local now = os.clock()
	for id, on in pairs(debuffed) do
		local o = game.world:get(id)
		if o ~= nil then
			for fam, d in pairs(on) do
				if d.at ~= nil then
					local left = d.lasts ~= nil and (d.at + d.lasts - now) or (S.get("DebuffRecastSeconds") - (now - d.at))
					if left > 0 then
						table.insert(out, { monster = id, family = fam, left = math.floor(left) })
					end
				end
			end
		end
	end
	return out
end

-- One debuff on `o` that its row wants and it has not got (or will soon lose). Answers true when
-- it cast (or tried to).
local function debuff_step(o, row)
	local s, fam = due_debuff(o, row)
	if s == nil then
		return false
	end
	local on = debuffed[o.id] or {}
	debuffed[o.id] = on
	if restore_mana(s) then return true end
	local ok, why = pawait(magic.cast(s.id, o.id))
	recharge.other_cast()
	cast_at(o, ok, why)
	if ok then
		local dot = spells.DOTS[fam] == true
		on[fam] = { at = os.clock(), lasts = dot and spells.dot_seconds(s.id) or spells.duration(s.id), dot = dot }
		E.tally.debuffs = (E.tally.debuffs or 0) + 1
		E.logk("DebuffChoice", "%s on %s", s.name, o.name)
	elseif spells.missing_component(s, why) then
		E.note("missing components for %s", s.name)
	elseif no_mana(why) then
		mana_wait = os.clock() + 3
	else
		E.logk("CastInfo", "%s on %s: %s", s.name, o.name, tostring(why))
		-- Not retried at once: a resisted or fizzled debuff waits a little.
		on[fam] = { retry = os.clock() + 5 }
	end
	return true
end

-- With DebuffEachFirst 2 (Priority) or 3 (All): another monster in reach that its row wants
-- debuffed and is not yet, of the target's priority or of any; nearest first. Answers it and its
-- row, or nil.
local function debuff_first(target, row)
	local method = S.get("DebuffEachFirst")
	if method ~= 2 and method ~= 3 then
		return nil
	end
	local priority = row.priority or 1
	for _, o in ipairs(game.world:find({ monster = true, within = attack_distance(), sort = "distance" })) do
		if o.id ~= target.id and not is_ignored(o.id) then
			local r = monsters.match(o, E.meta_state)
			local p = r.priority or 1
			if p >= 0 and (method == 3 or p == priority) and due_debuff(o, r) ~= nil then
				return o, r
			end
		end
	end
	return nil
end

-- One cast of the debuffs a monster's row asks for: a debuff another monster is to have first
-- (DebuffEachFirst), else the first debuff not yet on it. Answers true when it cast (or tried to).
local function debuff_cast(target, row)
	local other, other_row = debuff_first(target, row)
	if other ~= nil and debuff_step(other, other_row) then
		return true
	end
	return debuff_step(target, row)
end

-- Whether a ring is to be cast now (VTank's R column): for a row that attacks too, when
-- MinimumRingTargets monsters or more are within RingDistance; for one that does not, when any
-- monster of a row marked for rings is.
local function ring_wanted(row)
	if not row.ring then
		return false
	end
	local n, marked = 0, 0
	for _, o in ipairs(game.world:find({ monster = true, within = S.metres("RingDistance") })) do
		if not is_ignored(o.id) and not ghosts[o.id] then
			local r = monsters.match(o, E.meta_state)
			if (r.priority or 1) >= 0 then
				n = n + 1
				if r.ring then
					marked = marked + 1
				end
			end
		end
	end
	if row.attack ~= false then
		return n >= S.get("MinimumRingTargets")
	end
	return marked > 0
end

-- The bearing from the character to `o`, degrees clockwise from north.
local function bearing_to(o)
	local ax, ay = E.global_of(game.player.position)
	local bx, by = E.global_of(o.position)
	if ax == nil or bx == nil then
		return game.player.heading or 0
	end
	return math.deg(math.atan2(bx - ax, by - ay)) % 360
end

-- VTank's DoJiggle ("spell dodge mode"): after a cast or a shot at a monster out of melee reach, a
-- short side-step, left and right in turn, so the bolts aimed where the character stood miss.
local JIGGLE_MS = 300
local jiggle_side = "strafe_right"
local function jiggle(target)
	if not S.get("DoJiggle") or not E.can("nav") then
		return
	end
	local d = target:distance()
	if d ~= nil and d <= MELEE + 1 then
		return
	end
	jiggle_side = jiggle_side == "strafe_left" and "strafe_right" or "strafe_left"
	pawait(nav.motion(jiggle_side, JIGGLE_MS))
end

-- A drain can succeed against a monster with no mana or stamina left.
-- Keep doing damage between transfers and stop asking an empty target.
local function drain_spell(o, max, excess)
	local current = E.target and E.target.id == o.id and E.target or {}
	local h = o:health()
	local left = h and h.fraction
	local harm = spells.best("Harm Other", max, excess)
	if harm and left and left <= 0.35 then return harm, "finish" end
	local health = spells.best(spells.DRAINS.health, max, excess)
	local hurt = (share("health") or 1) < S.share("Recharge-Norm-HitP")
	if not (hurt and health) and (current.transfers or 0) < 2 then
		local dry = current.dry or {}
		-- While taking hits, spend casts on damage and health instead of
		-- topping off. A vital below its combat mark still needs a transfer.
		local mark_set = feedback.pressure() > 0 and "Recharge-Norm-" or "Recharge-NoTarg-"
		for _, v in ipairs({ "mana", "stamina" }) do
			local mark = mark_set .. (v == "mana" and "Mana" or "Stam")
			if (dry[v] or 0) < 2 and (share(v) or 1) < S.share(mark) then
				local s = spells.best(spells.DRAINS[v], max, excess)
				if s then return s, v end
			end
		end
	end
	-- Some worlds limit the transfer to the caster's missing health.
	local drained = current.drains or 0
	if harm and (not health or (drained > 0 and (share("health") or 0) >= 0.95)
		or (drained >= 3 and (not left or left == current.before_drain))) then
		return harm, "finish"
	end
	return health, "drain"
end

-- The attack spell for monster `o` of `row`, fought with `damage` (a damage type or a mode):
-- the drains, the harm spells, Tusker Fists (answered with "fists": cast untargeted, aimed by
-- facing), or the type's streak (the row's S column), arc (UseArcs, at ArcRange or more) or bolt.
local function preferred_spell(o, row, damage)
	local max, excess = S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")
	if damage == "drain" then
		return drain_spell(o, max, excess)
	elseif damage == "harm" then
		for _, f in ipairs(spells.HARMS) do
			local s = spells.best(f, max, excess)
			if s ~= nil then
				return s
			end
		end
		return nil
	elseif damage == "fists" then
		return spells.best(spells.FISTS, max, excess), "fists"
	end
	local kind = nil
	if row.streak then
		kind = "streak"
	elseif S.get("UseArcs") and (o:distance() or 0) >= S.metres("ArcRange") then
		kind = "arc"
	end
	return (spells.attack(damage, max, excess, kind))
end

local function attack_spell(o, row, damage)
	local s, how = preferred_spell(o, row, damage)
	return spells.within_mana(s, S.get("SpellDiffExcessThreshold-Hunt")), how
end

-- How far off its heading the character turns to cast at a monster before a breakable turn looks
-- again, degrees.
local TURN_BREAK = 20

-- One cast of the spells a monster's row asks for: its debuffs (and those DebuffEachFirst wants
-- on other monsters first), a ring when the crowd for one is about, else the row's attack spell.
-- With BreakableTurn, a cast at a monster well off to the side turns to it first and looks again:
-- another monster to be fought first is fought instead. Answers true when it cast (or tried to).
local function cast_step(target, row)
	-- Too little mana for the last cast: wait a moment for it rather than casting into nothing.
	if os.clock() < mana_wait then
		task.sleep(500)
		return true
	end
	if debuff_cast(target, row) then
		return true
	end
	local damage = damage_of(target, row)
	local max, excess = S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")
	if ring_wanted(row) then
		local ring = spells.ring(spells.MODES[damage] and "auto" or damage, max, excess)
		if ring ~= nil then
			if restore_mana(ring) then return true end
			kills.attack(E.tally, target, ring.name)
			local ok, why = pawait(magic.cast(ring.id))
			recharge.other_cast()
			if ok then
				E.logk("SpellCast", "ring: %s", ring.name)
				jiggle(target)
			elseif spells.missing_component(ring, why) then
				E.note("missing components for %s", ring.name)
			elseif no_mana(why) then
				mana_wait = os.clock() + 3
			else
				E.logk("CastInfo", "ring: %s: %s", ring.name, tostring(why))
				task.sleep(500)
			end
			return true
		end
	end
	-- Debuff only, unless the row casts streaks or rings (a ring row with none in reach of a
	-- ring is fought with the attack spell).
	if row.attack == false and not row.streak and not row.ring then
		return false
	end
	local s, how = attack_spell(target, row, damage)
	if s == nil then
		if gear.magic[gear.style()] and (row.damage or "auto") == "auto" then
			E.pause("no usable attack spell for " .. gear.style())
		else
			E.note("no attack spell known for %s", tostring(row.damage))
		end
		return false
	end
	if restore_mana(s) then return true end
	local volley
	if not how and damage ~= "harm" and damage ~= "drain" then
		volley = feedback.volley(E.target, target)
	end
	if volley and volley.count >= math.max(3, S.get("BlacklistMonsterAttemptCount")) then
		-- Give the last bolt time to arrive and refresh an old appraisal
		-- on worlds where only the selected creature gets live updates.
		if not volley.check then
			act.appraise(target.id)
			local flight = math.min(2, 0.5 + (target:distance() or 0) / 30)
			volley.check = math.max(volley.first + 3, os.clock() + flight)
		end
		if os.clock() < volley.check then task.sleep(150) return true end
		local focus = E.target
		E.note("bolts have not landed on %s", target.name)
		local info = magic.spell(s.id)
		local reach = info and info.range and info.range > 0 and info.range or engage_distance()
		if not volley.moved and E.retreat.try(E, math.min(reach, engage_distance()), set_state, "shot") then
			volley.count, volley.check, volley.moved = 0, nil, true
		elseif E.target == focus then
			blacklist(target.id, target.name, "no clear shot")
		end
		return true
	end
	if S.get("BreakableTurn") and turn_to(target) > TURN_BREAK then
		pawait(nav.face(bearing_to(target)))
		local again = E.choose_target(attack_distance())
		if again ~= nil and again.id ~= target.id then
			E.note("turned to %s; %s comes first", tostring(target.name), tostring(again.name))
			E.target = nil
			return true
		end
	end
	if how == "fists" then
		-- The fists go down a straight path ahead: aimed by facing the monster.
		pawait(nav.face(bearing_to(target)))
	end
	local transfer = how == "mana" or how == "stamina"
	local before = transfer and share(how)
	if how == "drain" and E.target and E.target.id == target.id then
		local health = target:health()
		E.target.before_drain = health and health.fraction
	elseif how == "finish" and E.target and E.target.id == target.id then
		E.target.reason = "finishing with Harm"
	end
	kills.attack(E.tally, target, s.name)
	E.attack_mana = s.mana
	if E.target and E.target.id == target.id then
		E.target.ranged, E.target.impact, E.target.cast_at = true, nil, os.clock()
		E.target.watch = how ~= "fists" and (target:distance() or 0) > 3 and E.retreat.watch(E, true) or nil
		E.target.missile, E.target.accuracy, E.target.aim = nil, nil, nil
	end
	local ok, why = pawait(magic.cast(s.id, how ~= "fists" and target.id or nil))
	recharge.other_cast()
	if not E.active_run() then return true end
	cast_at(target, ok, why)
	if not ok and spells.missing_component(s, why) then
		local reason = "missing components for " .. s.name
		local next_spell = attack_spell(target, row, damage_of(target, row))
		if next_spell then
			E.note("%s, using %s", reason, next_spell.name)
		else
			E.no_supplies(row, reason, s)
		end
	elseif not ok and no_mana(why) then
		-- Not the monster's doing: it is not given up for this.
		mana_wait = os.clock() + 3
	elseif not ok and (why == "refused (0x001D)" or why == "failed (0x001D)" or why == "failed (0x0402)") then
		-- A busy caster or a fizzle says nothing about this monster.
		task.sleep(750)
	elseif not ok and why ~= "stopped" then
		E.logk("CastInfo", "%s on %s: %s", s.name, target.name, tostring(why))
		if E.target ~= nil then
			E.target.failed = (E.target.failed or 0) + 1
			-- A cast gets a try more than a swing: a fizzle is not the monster's doing.
			if E.target.failed >= S.get("BlacklistMonsterAttemptCount") + 1 then
				blacklist(target.id, target.name, "spells keep failing")
			end
		end
		task.sleep(500)
	elseif ok then
		E.logk("SpellCast", "%s at %s", s.name, target.name)
		if E.target and E.target.id == target.id then
			E.target.failed, E.target.engaged = 0, true
			if volley and E.target.volley == volley then
				if volley.count == 0 then volley.first = os.clock() end
				volley.count, volley.last = volley.count + 1, os.clock()
			end
			if how == "drain" then E.target.drains = (E.target.drains or 0) + 1 end
			E.target.transfers = transfer and (E.target.transfers or 0) + 1 or 0
			if transfer then
				local after = share(how)
				local dry = E.target.dry or {}
				dry[how] = before and after and after > before and 0 or (dry[how] or 0) + 1
				E.target.dry = dry
			end
		end
		jiggle(target)
	end
	return true
end

-- The game's properties a weapon's appraisal tells: its damage type and its imbued effects.
local DAMAGE_TYPE, IMBUED = 45, 179
-- The damage type bits, and the rending imbue of each type.
local DAMAGE_BITS = { slash = 0x1, pierce = 0x2, blunt = 0x4, cold = 0x8, fire = 0x10, acid = 0x20, lightning = 0x40, nether = 0x400 }
local REND_BITS = { slash = 0x8, pierce = 0x10, blunt = 0x20, acid = 0x40, cold = 0x80, lightning = 0x100, fire = 0x200, nether = 0x4000 }
-- The imbues that pay on a monster already made vulnerable: critical strike, crippling blow and
-- armor rending.
local STRIKES = 0x1 + 0x2 + 0x4

-- Whether monster `o` has a vulnerability on it that the macro cast and that has not run out.
local function vulned(o)
	local on = o ~= nil and debuffed[o.id] or nil
	if on == nil then
		return false
	end
	for _, fam in pairs(spells.VULNS) do
		local v = on[fam]
		if v ~= nil and v.at ~= nil and (v.lasts == nil or os.clock() < v.at + v.lasts) then
			return true
		end
	end
	return false
end

-- Whether `o` is made vulnerable, by the macro (a vulnerability or Imperil) or by a fellow of its own.
function E.vulned_by_any(o)
	if vulned(o) or fellows.peer_vulned(o.id) then
		return true
	end
	local imp = debuffed[o.id] and debuffed[o.id][spells.DEBUFFS.imperil]
	return imp ~= nil and imp.at ~= nil and (imp.lasts == nil or os.clock() < imp.at + imp.lasts)
end

-- VTank's automatic weapon choice, for a row whose weapon is `auto`: of the weapons the Weapons
-- setting names (else every melee and missile weapon in the pack), the one that strikes with the
-- row's damage type; of those, a rending weapon of that type first, but on a monster made
-- vulnerable already, a critical-strike, crippling-blow or armor-rending one first.
function E.choose_weapon(o, row)
	local named = S.lookup("Weapons")
	local listed = S.lookup("Consumables")
	local style = gear.style()
	local choices = {}
	for _, class in ipairs({ "MeleeWeapon", "MissileWeapon" }) do
		for i, it in ipairs(game.world:find({ inventory = true, class = class })) do
			if i % 16 == 0 then task.checkpoint() end
			if (next(named) == nil or named[string.lower(it.name or "")])
				and gear.primary(it) and not is_grenade(it, listed)
				and (gear.magic[style] or gear.matches(it, style)) then
				table.insert(choices, it)
			end
		end
	end
	local vul = vulned(o)
	local damage, rend = DAMAGE_BITS[row.damage], REND_BITS[row.damage]
	return gear.rank(choices, function(it)
		local kind, imbued = it:int(DAMAGE_TYPE) or it:int(0x0D000021) or 0, it:int(IMBUED) or 0
		local score = 0
		if damage and bit32.band(kind, damage) ~= 0 then score = score + 2 end
		if rend and bit32.band(imbued, rend) ~= 0 then score = score + (vul and 1 or 3) end
		if bit32.band(imbued, STRIKES) ~= 0 then score = score + (vul and 4 or 1) end
		return score
	end)[1]
end

-- A row can name a weapon, request an automatic choice, or leave the
-- choice to the character. Keep the particular item through a spell.
local function weapon_for(target, row)
	local name = row.weapon
	if name and string.lower(name) == "auto" then
		local current = E.target
		local c = current.choice
		local vul, style = vulned(target), gear.style()
		if c and c.vul == vul and c.damage == row.damage and c.style == style and c.weapons == S.get("Weapons")
			and c.consumables == S.get("Consumables") and os.clock() < c.until_at then
			local it = game.world:get(c.id)
			if it and it.wielder == game.player.id and gear.primary(it) then return it.name, it.id end
		end
		local w = E.choose_weapon(target, row)
		if w then
			current.choice = { id = w.id, vul = vul, style = style, damage = row.damage,
				weapons = S.get("Weapons"), consumables = S.get("Consumables"), until_at = os.clock() + 5 }
			return w.name, w.id
		end
		name = ""
	end
	if not name or name == "" then
		name = S.get("Weapon")
		if name == "" and E.put_away then return E.put_away.name, E.put_away.id end
	end
	return name
end

-- Whether the pack holds a caster of that name.
local function caster_named(name)
	if name == nil or name == "" then
		return false
	end
	for _, it in ipairs(game.world:find({ inventory = true, class = "WandStaffOrb", name_contains = name })) do
		if string.lower(it.name or "") == string.lower(name) then
			return true
		end
	end
	return false
end

-- The shields and offhand weapons found missing, so each is said once.
local offhand_missing = {}

-- The grenade to throw for `row`: one the Consumables list names, of the row's damage type where
-- one is (by the element its name gives), else any.
local GRENADE_WORDS = {
	fire = { "fire", "flame" }, cold = { "frost" }, acid = { "acid" }, lightning = { "lightning" },
	blunt = { "shock" }, pierce = { "force" }, slash = { "blade" },
}
local function grenade_for(row)
	local any = nil
	local listed = S.lookup("Consumables")
	for _, it in ipairs(game.inventory.items()) do
		if is_grenade(it, listed) then
			local n = string.lower(it.name or "")
			for _, word in ipairs(GRENADE_WORDS[row.damage] or {}) do
				if string.find(n, word, 1, true) then
					return it
				end
			end
			any = any or it
		end
	end
	return any
end

-- Throw `grenade` at `target`: taken up in place of the weapon (the shield or offhand weapon kept),
-- the weapon remembered to be taken up again, then a missile attack.
local function throw_grenade(grenade, target)
	local now = wielded_weapon()
	if now ~= nil and now.id ~= grenade.id and not is_grenade(now) and E.put_away == nil then
		E.put_away = now
	end
	E.note("throwing %s at %s", grenade.name, target.name)
	if not take_up(grenade.name, grenade.id) then
		return
	end
	if (game.player.combat_mode or 1) <= 1 then
		local ok, why = pawait(combat.set_mode("combat"))
		if not ok then
			E.note("could not enter combat mode: %s", tostring(why))
			return
		end
	end
	kills.attack(E.tally, target, grenade.name)
	E.tally.grenades = (E.tally.grenades or 0) + 1
	local ok, why = pawait(combat.attack(target, { power = S.share("AttackPower") }))
	if not ok and why ~= "stopped" then
		E.note("throw at %s: %s", target.name, tostring(why))
	end
end

-- The weapon's attacks (an appraisal's attack type), by its id; looked up once.
local ATTACK_TYPE = 47
local attack_types = {}
local function attacks_of(weapon)
	local t = attack_types[weapon.id]
	if t == nil then
		t = weapon:int(ATTACK_TYPE)
		if t == nil then
			local ok, a = pawait(act.appraise(weapon.id))
			t = ok and a and a.ints and a.ints[ATTACK_TYPE] or 0
		end
		attack_types[weapon.id] = t
	end
	return t
end

-- The power bar's mark below which a weapon of both thrusts and slashes thrusts.
local THRUST_BELOW = 0.33
-- The attack type's thrusts and slashes (single, double and triple strikes).
local THRUSTS = 0x2 + 0x80 + 0x100
local SLASHES = 0x4 + 0x20 + 0x40
-- The band of the power bar Recklessness works in.
local RECKLESS_LOW, RECKLESS_HIGH = 0.2, 0.8

-- The power of a swing at a monster of `row`: AttackPower, or TiredAttackPower when stamina is
-- under Recharge-Norm-Stam. With AutoAttackPower, a melee weapon that both thrusts and slashes is
-- swung on the side of the thrust mark that strikes with the row's damage type (pierce or slash);
-- with UseRecklessness and Recklessness trained, the power stays in Recklessness's band.
function E.swing_power(weapon, row)
	local stamina = share("stamina") or 1
	local power = stamina > S.share("Recharge-Norm-Stam") and S.share("AttackPower") or S.share("TiredAttackPower")
	if S.get("AutoAttackPower") and weapon ~= nil and weapon.class == "MeleeWeapon" then
		local t = attacks_of(weapon)
		if bit32.band(t, THRUSTS) ~= 0 and bit32.band(t, SLASHES) ~= 0 then
			if row.damage == "pierce" then
				power = math.min(power, THRUST_BELOW - 0.01)
			elseif row.damage == "slash" then
				power = math.max(power, THRUST_BELOW)
			end
		end
	end
	-- A launcher spends the bar on accuracy. Once this target dodges a
	-- shot, draw fully for the rest of this exchange if stamina permits.
	if weapon and weapon.class == "MissileWeapon" and E.target and E.target.evaded
		and S.get("AutoAttackPower") and S.get("TargetSelectMethod") == 4
		and stamina > S.share("Recharge-Norm-Stam") then
		power = 1
	end
	if S.get("UseRecklessness") then
		for _, sk in ipairs(game.player.skills or {}) do
			if sk.name == "Recklessness" and sk.training ~= "untrained" then
				power = math.min(math.max(power, RECKLESS_LOW), RECKLESS_HIGH)
			end
		end
	end
	return power
end

-- With automatic targeting and no prescribed weapon, an empty launcher or a depleted
-- caster can switch to a melee weapon from the combat list.
function E.no_supplies(row, reason, spell, empty)
	local function automatic()
		local name = string.lower(row.weapon or "")
		return S.get("CombatStyle") == "auto"
			and (name == "" or name == "auto") and S.get("Weapon") == ""
			and (not spell or S.get("CasterWeapon") == "")
	end
	if automatic() then
		-- The last shot can empty a stack before the style cache expires.
		-- Give the next attack a supplied launcher before resorting to melee.
		if empty then
			local style = gear.auto_style(true)
			if style and not gear.matches(empty, style) then return end
		end
		local preferred = gear.style()
		local named = S.lookup("Weapons")
		local choices = {}
		for i, it in ipairs(game.world:find({ inventory = true, class = "MeleeWeapon" })) do
			if i % 16 == 0 then task.checkpoint() end
			if gear.primary(it) and it.name and (next(named) == nil or named[string.lower(it.name)]) then
				table.insert(choices, it)
			end
		end
		for _, it in ipairs(gear.rank(choices)) do
			if not E.active_run() or not automatic() or gear.style() ~= preferred then return end
			if take_up(it.name, it.id) then
				if not automatic() then return end
				if gear.ranged(preferred) then gear.backup(E, preferred, it) end
				if not E.active_run() then return end
				E.put_away, E.target = nil, nil
				E.note("%s, using %s", reason, it.name)
				return
			end
		end
	end
	if not E.active_run() or E.restock(reason, spell) then return end
	if E.active_run() then E.pause(reason) end
end

local loop, dead_at

function E.active_run()
	return E.running and not E.paused and not dead_at and loop == coroutine.running()
end

-- A ranged fighter need not run into melee to start a fight. Check the next spell at
-- current skill or the launcher's arc. Keep the configured approach boundary.
function E.firing_range(target, row, d, weapon, reach)
	if not weapon or not S.get("UseRangedReach") or not S.get("EnableNav") then return reach end
	local limit = engage_distance()
	if weapon.class == "WandStaffOrb" then
		local spell = due_debuff(target, row) or attack_spell(target, row, damage_of(target, row))
		local info = spell and magic.spell(spell.id)
		if info and info.range and info.range > 0 then return math.min(limit, info.range) end
	elseif weapon.class == "MissileWeapon" and not is_grenade(weapon) then
		local speed = weapon:float(0x0A00000D) or weapon:float(26)
		if not speed and d > reach and not weapon.appraised and host.has("nav.path") then
			local now = os.clock()
			local check = E.launcher_check
			if not check or check.id ~= weapon.id or now - check.at > 60 then
				E.launcher_check = { id = weapon.id, at = now }
				act.appraise(weapon.id)
				return nil
			elseif now - check.at < 0.5 then
				return nil
			end
		end
		if d <= 100 and speed and speed > 1 and speed <= 200 and host.has("nav.path") then
			local shot = nav.shot(game.player.position, target, { speed = speed })
			if shot and (shot.reach == false or shot.clear == false) then
				-- Take a shorter leg, then test the arc from the new position.
				return math.max(MELEE, math.min(reach, d * 0.7))
			end
		end
		return math.max(reach, math.min(75, limit))
	end
	return reach
end

-- A server charge can wait many seconds for a target. Check vitals and
-- range during that wait, just as on a walking leg.
local function urgent(target)
	if not E.running or E.paused or not E.target or E.target.id ~= target.id then return true end
	if not S.get("EnableCombat") or not E.can("combat") or E.need_heal() then return true end
	if not game.world:get(target.id) then return true end
	local d = target:distance()
	if not d or d > engage_distance() then return true end
	-- Use the same ordering as the next decision, including player locks.
	-- Canceling for a monster we would not choose can starve the attack.
	if d > MELEE + 1 and monster_near(MELEE + 1) then
		local other, _, distance = E.choose_target(nil, false, attack_distance())
		if other and other.id ~= target.id and distance <= MELEE + 1 then return true end
	end
	return false
end

local function fight_step(target, reason, defending)
	-- A long search may have yielded while a stop, a pause or a kill arrived.
	task.checkpoint()
	if not E.active_run() or game.world:get(target.id) == nil
		or not S.get("EnableCombat") or not E.can("combat") then
		return
	end
	local distance = target:distance()
	if not distance or distance > engage_distance()
		or not eligible(target, distance, S.metres("AttackMinimumDistance"), game.player.position) then
		return
	end
	set_state("Fighting")
	if E.target == nil or E.target.id ~= target.id then
		feedback.stop_repeat()
		E.target = { id = target.id, name = target.name, since = os.clock(), taken_at = E.damage_taken_total() }
		E.note("target %s (%.1f m)", target.name, target:distance() or -1)
		-- Ask about the chosen monster, without delaying the attack or
		-- spending the appraisal allowance on the rest of the room.
		if S.get("TargetSelectMethod") == 4 then monsters.maxhp(target) end
	end
	E.target.reason = reason
	local row = monsters.match(target, E.meta_state)
	if os.clock() - E.target.since > S.get("GiveUpSeconds") then
		feedback.stop()
		blacklist(target.id, target.name, string.format("not killed in %d s", S.get("GiveUpSeconds")))
		return
	end
	-- The health tracker: a target whose health has not changed in GhostDeleteHPTrackerSeconds
	-- of fighting it is a ghost.
	if S.get("DeleteGhostMonstersByHPTracker") then
		local h = target:health()
		local f = h and h.fraction
		if E.target.hp_at == nil or f ~= E.target.hp then
			E.target.hp, E.target.hp_at = f, os.clock()
		elseif os.clock() - E.target.hp_at > S.get("GhostDeleteHPTrackerSeconds") then
			feedback.stop()
			ghost(target.id, target.name,
				string.format("its health has not changed in %d s of fighting", S.get("GhostDeleteHPTrackerSeconds")))
			return
		end
	end
	local d = target:distance() or 0
	-- Within the attack distance, and in a straight line of sight, the attack is made at once: a
	-- melee attack's last steps are the server's (it moves the character into reach). Further
	-- off, in approach distance, or with a wall between (what a bolt or an arrow would hit), the
	-- character walks to the monster first, along the client's route round walls and through
	-- doors, a corner a step. One no route reaches is left alone a while. A wall or a ledge
	-- counts within melee distance too: the server's charge at a monster a step away across one
	-- goes the long way round and gives up ("You charged too far!"). Walked right up to it once
	-- and still out of sight, the monster is attacked: the charge decides. Someone standing across
	-- the line beyond melee distance (a townsperson the charge would run into) is walked round
	-- first, as a wall is.
	local style = gear.style()
	if (style == "drain" or row.damage == "drain") and not target:health() and not target.appraised then
		-- Ask once for the starting health before choosing a percentage drain.
		-- A server that does not disclose it must not hold the fight up.
		if not E.target.health_checked then
			E.target.health_checked = os.clock()
			monsters.maxhp(target)
		end
		if os.clock() - E.target.health_checked < 0.3 then task.sleep(100) return end
	end
	local preset = style ~= "auto" and (row.weapon or "") == ""
	local weapon_name, weapon_id
	if not preset then
		weapon_name, weapon_id = weapon_for(target, row)
		if not E.fighting(target) then return end
	end
	local held = wielded_weapon()
	-- When combat starts mid-patrol, measure reach with the chosen
	-- caster or launcher before walking any closer.
	if preset and gear.ranged(style) and (not held or not gear.matches(held, style)) then
		if d > 7 and d <= 20 and not E.target.ranged then E.target.watch = E.retreat.watch(E) end
		held = gear.equip(E, style)
		if not held or not E.fighting(target) or gear.style() ~= style then return end
		d = target:distance()
		if not d or d > engage_distance() then return end
	end
	local reach = math.max(S.metres("AttackDistance"), MELEE)
	if held and ((preset and gear.matches(held, style)) or (not preset and (not weapon_id or held.id == weapon_id)
		and (not weapon_name or weapon_name == "" or string.lower(weapon_name) == string.lower(held.name or "")))) then
		reach = E.firing_range(target, row, d, held, reach)
		if not reach then task.sleep(150) return end
	end
	local close = d <= MELEE + 1
	if E.target.charge_failed and not close then reach = MELEE + 1 end
	local walk_first = d > reach or (not in_sight(target) and not (close and E.target.walked_up))
		or (d > MELEE and in_the_way(target) ~= nil)
	task.checkpoint()
	if not E.fighting(target) then return end
	if walk_first then
		if defending then return "out of reach" end
		E.target.reason = "approaching"
		if avoid_drop(target) then return end
		if close then
			E.target.walked_up = true
		end
		E.target.pursuing = E.route
		local ok, why = approach(target, math.max(reach - 1, MELEE), function()
			return urgent(target)
		end, true)
		-- Interrupted (the server moved the character, say) is tried again at the next step.
		if not ok and why ~= "walking" and why ~= "stopped" and why ~= "target_gone" and why ~= "interrupted" then
			if why == "stuck" then
				E.retreat.unstick(E)
			end
			blacklist(target.id, target.name, "cannot reach it: " .. tostring(why))
		end
		return
	end
	if E.retreat.before_shot(E, reach, set_state, d) then return end
	if d > attack_distance() then E.target.reason = "clear shot" end
	-- VTank's SwitchWandsToDebuff: a monster the row fights with a weapon is debuffed with a
	-- caster first (CasterWeapon, else the first in the pack); the weapon is taken up again after.
	if S.get("SwitchWandsToDebuff") and (held == nil or held.class ~= "WandStaffOrb") and not caster_named(weapon_name)
		and (due_debuff(target, row) ~= nil or debuff_first(target, row) ~= nil) then
		if E.ready_magic() then
			debuff_cast(target, row)
			return
		end
	end
	if preset and (not held or not gear.matches(held, style)) then
		if not gear.equip(E, style) then return end
	elseif weapon_name ~= nil and weapon_name ~= "" and not take_up(weapon_name, weapon_id) then
		E.note("no %s to fight %s with", weapon_name, target.name)
	end
	local weapon = wielded_weapon()
	if (not weapon or weapon.class == "MeleeWeapon") and avoid_drop(target) then return end
	if weapon ~= nil and weapon.class == "MeleeWeapon" then
		if not gear.offhand(E, weapon, row, offhand_missing) then return end
	end
	-- Check before changing stance. With an empty launcher the server can refuse to
	-- enter missile combat, leaving no opportunity to ready a weapon after the change.
	if weapon and weapon.class == "MissileWeapon" and not is_grenade(weapon) and not E.ready_ammo() then
		E.no_supplies(row, "out of ammunition", nil, weapon)
		return
	end
	if game.player.combat_mode == nil or game.player.combat_mode <= 1 then
		local ok, why = pawait(combat.set_mode("combat"))
		if not ok then
			E.note("could not enter combat mode: %s", tostring(why))
			task.sleep(1000)
			return
		end
	end
	if weapon ~= nil and weapon.class == "WandStaffOrb" then
		cast_step(target, row)
		return
	end
	-- A row marked for rings, fought with a weapon: a grenade from the Consumables list, thrown
	-- when the crowd a ring would be cast for is about.
	if ring_wanted(row) then
		local g = grenade_for(row)
		if g ~= nil then
			throw_grenade(g, target)
			return
		end
	end
	if row.attack == false then
		-- Debuff only, and no caster held: nothing to do to it with this weapon.
		blacklist(target.id, target.name, "set to debuff only, and no caster is held")
		return
	end
	if not E.running or E.paused or loop ~= coroutine.running() or not E.target or E.target.id ~= target.id then
		return
	end
	local power = E.swing_power(weapon, row)
	local id = weapon and weapon.id
	local height, by_armor = monsters.aim(target)
	E.target.aim = by_armor and (height .. " by armor") or height
	E.target.missile = weapon and weapon.class == "MissileWeapon"
	E.target.accuracy = E.target.missile and math.round(power * 100) or nil
	if feedback.continuing(target.id, id, power, height) then
		kills.continue_attack(target)
		task.sleep(100)
		return
	end
	feedback.stop_repeat()
	kills.attack(E.tally, target, weapon and weapon.name or "Unarmed")
	E.target.ranged, E.target.impact = E.target.missile, nil
	local request = combat.attack(target, { power = power, height = height })
	local focus, began = E.target, os.clock()
	focus.engaged = true
	local cancel = watch_action(250, function()
		if urgent(target) then return true end
		if not E.missile and os.clock() - began >= 3 and S.get("EnableNav") and E.can("nav")
			and (target:distance() or 0) > MELEE + 1 then
			focus.charge_failed = true
			return true
		end
		return false
	end, feedback.stop)
	local ok, why = pawait(request)
	cancel()
	if not E.running or E.paused or loop ~= coroutine.running() then return end
	if not ok and why == "refused (0x001D)" then
		-- The character is busy. This says nothing about the target's reachability.
		-- Give the current action time to finish and recheck vitals before trying again.
		task.sleep(750)
		return
	end
	if not ok and why ~= "stopped" then
		E.note("attack on %s: %s", target.name, tostring(why))
	end
	if not E.target or E.target.id ~= target.id then return end
	if not ok and why ~= "stopped" then
		-- The client sends an attack only from the ready position: a character still moving (a
		-- leg of the route just stopped, a turn) has it dropped. It stops and settles first; only
		-- a run of these leaves the monster alone.
		if why == "refused by the client" then
			nav.stop()
			E.target.unready = (E.target.unready or 0) + 1
			if E.target.unready >= 8 then
				blacklist(target.id, target.name, "the client will not attack it")
			end
			task.sleep(700)
			return
		end
		-- A monster the attacks keep failing on (out of reach, behind a wall) is left alone a while.
		E.target.failed = (E.target.failed or 0) + 1
		-- An attack that times out never reached the monster (the server could not walk to it):
		-- it is out of reach from here. Other failures get BlacklistMonsterAttemptCount tries.
		if why == "timeout" or E.target.failed >= S.get("BlacklistMonsterAttemptCount") then
			blacklist(target.id, target.name, why == "timeout" and "out of reach" or "attacks keep failing")
		end
		task.sleep(500)
	elseif ok then
		-- With repeating attacks off a successful swing also ends with ActionCancelled.
		-- Only an actual refusal, disappearance or health change tells us to move on.
		E.target.failed, E.target.unready = 0, 0
		feedback.started(target.id, id, power, height, why)
		if E.missile then
			jiggle(target)
		end
	end
end

-- Answer direct attacks during errands. A melee charge at a known
-- attacker can cover a few steps, never a long chase or a detour.
function E.defense_range()
	local weapon = wielded_weapon()
	local ranged = weapon and (weapon.class == "WandStaffOrb" or weapon.class == "MissileWeapon")
	if ranged and E.corpse and E.corpse.killer and not E.btrip and not E.trip
		and S.get("TargetSelectMethod") == 4 and S.get("UseRangedReach") then return engage_distance() end
	return ranged and attack_distance() or math.min(8, attack_distance())
end

function E.defend_trip(allowed, buffs)
	if allowed then
		local target, reason = E.choose_target(E.defense_range(), false, nil, true)
		if target then
			if buffs and E.can("nav") then bb.step(true) end
			if fight_step(target, reason, true) ~= "out of reach" then return true end
		end
	end
	feedback.stop_repeat()
	E.target = nil
	return false
end

-- VTank's /vt equipitemsfor: one step toward wielding what the monster list says to fight
-- `name` with (the row of that name, else the default row; a row that is an expression is not
-- looked at): to peace mode first, then the weapon. Answers what it did.
function E.equip_step_for(name)
	local row = monsters.find(name) or monsters.rows()[1]
	local want, id = row and row.weapon or ""
	if want ~= nil and string.lower(want) == "auto" then
		local w = E.choose_weapon(nil, row)
		want, id = w and w.name or "", w and w.id
	end
	if want == nil or want == "" then
		want = S.get("Weapon")
	end
	if want == nil or want == "" then
		return "no weapon is named for " .. name
	end
	local now = wielded_weapon()
	if now ~= nil and (not id or id == now.id) and string.lower(now.name or "") == string.lower(want) then
		return want .. " is wielded"
	end
	if (game.player.combat_mode or 1) > 1 then
		feedback.stop()
		local ok, why = pawait(combat.set_mode("peace"))
		return ok and "to peace mode" or ("to peace mode: " .. tostring(why))
	end
	local item = nil
	for _, it in ipairs(game.world:find({ inventory = true, name_contains = want })) do
		if (not id or id == it.id) and string.lower(it.name or "") == string.lower(want) and it.wielder ~= game.player.id then
			item = it
		end
	end
	if item == nil then
		return "no " .. want .. " in the pack"
	end
	local ok, why = pawait(items.wield(item.id))
	return ok and ("wielding " .. item.name) or ("could not wield " .. item.name .. ": " .. tostring(why))
end

-- Kill bookkeeping: a monster that was being fought and has gone is a kill once its corpse
-- appears. Called on object removal.
function E.object_removed(id)
	feedback.removed(id)
	E.detours[id], routes[id] = nil, nil
	monsters.removed(id)
	ghosts[id], dead_ids[id], ignored[id], sights[id], strikes[id] = nil, nil, nil, nil, nil
	kills.removed(id)
	if E.target ~= nil and E.target.id == id then E.target = nil end
end

-- Corpses of the macro's kills, waiting to be looted: id -> { name, at, opens, next_try, items },
-- `opens` the tries at opening it, `items` the tries at taking each of its items, by id.
local corpses = {}
-- Corpses done with: id -> true (looted, or left), or the clock time until which one that would
-- not open is left alone.
local looted = {}

function E.object_created(id)
	kills.appeared(id)
	local o = game.world:get(id)
	if o and o.class == "Portal" and E.route and E.route.dungeon then E.route.portals = nil end
	if o == nil or o.class ~= "Corpse" then
		return
	end
	if corpses[id] or looted[id] then return end
	local mid, a, identified = kills.match(o, E.global_of)
	if not mid then return end
	if E.target and E.target.id == mid and E.target.taken_at and a.name then
		local d = E.danger_of(a.name)
		local was = E.dangerous(a.name)
		d.kills, d.taken = d.kills + 1, d.taken + math.max(0, E.damage_taken_total() - E.target.taken_at)
		if not was and E.dangerous(a.name) then
			E.note("leaving %s alone unless attacked: %d health a kill", a.name, math.floor(d.taken / d.kills))
		end
	end
	if not a.gone then
		dead_ids[mid] = identified or os.clock() + 3
		if E.target and E.target.id == mid then E.target = nil end
	end
	E.tally.kills = E.tally.kills + 1
	E.note("killed %s (%d so far)", a.name, E.tally.kills)
	corpses[id] = { name = o.name, at = os.clock(), opens = 0, items = {} }
end

-- Whether a corpse is done with, or left alone for now.
local function corpse_done(id)
	local l = looted[id]
	return l == true or (type(l) == "number" and os.clock() < l)
end

-- Other corpses (not of the macro's own kills) and what each one's appraisal tells: who killed it
-- ("Killed by …" in its description) and whether it generated a rare. Asked for once a while, by id.
local LONG_DESC = 16
local corpse_asked = {}

-- A corpse's killer and whether it generated a rare, from its appraisal; nil before one.
local function corpse_facts(o)
	if not o.appraised then
		return nil
	end
	local d = o:str(LONG_DESC) or ""
	return { killer = string.match(d, "Killed by (.-)%."), rare = string.find(d, "generated a rare", 1, true) ~= nil }
end
E.corpse_facts = corpse_facts

-- A character's name as a comparison takes it: without case, and without the plus sign the game
-- puts before an administrator's name.
local function plain(name)
	return string.lower((string.gsub(tostring(name or ""), "^%+", "")))
end
E.plain_name = plain

-- Whether a name is the character's own, or a fellow's.
local function is_me(name)
	return plain(name) == plain(game.player.name)
end
local function is_fellow(name)
	local f = game.player.fellowship
	for _, m in ipairs(f and f.members or {}) do
		if plain(m.name) == plain(name) and not is_me(m.name) then
			return true
		end
	end
	return false
end

-- Whether corpse `o` is one to loot (`own`: of one of the macro's kills): with
-- LootOnlyRareCorpses only one that generated a rare; another's by who killed it, the
-- character's own, a fellow's with LootFellowCorpses, anyone else's with LootAllCorpses (VTank's
-- options, as its advanced options describe them).
local function corpse_wanted(o, own)
	local f = corpse_facts(o)
	if S.get("LootOnlyRareCorpses") and not (f ~= nil and f.rare) then
		return false
	end
	if own then
		return true
	end
	if f == nil or f.killer == nil then
		return false
	end
	if is_me(f.killer) then
		return true
	elseif is_fellow(f.killer) then
		return S.get("LootFellowCorpses") == true
	end
	return S.get("LootAllCorpses") == true
end

-- The corpses in reach whose appraisals the choice needs (others' with LootAllCorpses or
-- LootFellowCorpses; every one with LootOnlyRareCorpses) asked for, each once every ten seconds
-- at most. Called from the loop, as it can wait.
local function ask_corpses()
	local others = S.get("LootAllCorpses") or S.get("LootFellowCorpses")
	if not others and not S.get("LootOnlyRareCorpses") then
		return
	end
	for _, o in ipairs(game.world:find({ class = "Corpse", within = S.metres("CorpseApproachRange-Max") })) do
		local own = corpses[o.id] ~= nil
		if not o.appraised and looted[o.id] == nil and (own or others)
			and (corpse_asked[o.id] == nil or os.clock() - corpse_asked[o.id] > 10) then
			corpse_asked[o.id] = os.clock()
			act.appraise(o.id)
		end
	end
end

-- The corpse to loot next, within CorpseApproachRange-Max: of those near enough to open where the
-- character stands, the one it turns least to face; else the nearest (VTank's corpse choice).
-- A kill's corpse is remembered CorpseCacheTimeoutMinutes; another's corpse is taken in as the
-- loot options say.
local function next_corpse()
	local keep = S.get("CorpseCacheTimeoutMinutes") * 60
	local reach = S.metres("CorpseApproachRange-Max")
	if S.get("LootAllCorpses") or S.get("LootFellowCorpses") then
		for _, o in ipairs(game.world:find({ class = "Corpse", within = reach })) do
			if corpses[o.id] == nil and looted[o.id] == nil and corpse_wanted(o, false) then
				corpses[o.id] = { name = o.name or "", at = os.clock(), opens = 0, items = {}, other = true }
				E.logk("Loot", "%s: %s", o.name or "a corpse", "another's kill, to loot")
			end
		end
	end
	local near, near_turn, far, far_d = nil, nil, nil, nil
	for id, c in pairs(corpses) do
		local o = game.world:get(id)
		if o == nil or looted[id] == true or os.clock() - c.at > keep then
			corpses[id] = nil
		elseif not corpse_done(id) and (c.next_try == nil or os.clock() >= c.next_try) and corpse_wanted(o, true) then
			local d = o:distance()
			if d ~= nil and d <= reach then
				if d <= NEAR_CORPSE then
					local t = turn_to(o)
					if near == nil or t < near_turn then
						near, near_turn = o, t
					end
				elseif far == nil or d < far_d then
					far, far_d = o, d
				end
			end
		end
	end
	return near or far
end

local function pack_full()
	local free = game.inventory.free_slots
	return free ~= nil and free < S.get("MinFreeSlots")
end

-- Whether a rule the profile matched takes the item from the corpse. Every rule's action does, as
-- this plugin reads VTank's loot actions (VTank's own handling of Sell, Read and User rules is not
-- published): Keep and Keep # rules keep it; a Salvage rule takes it to be salvaged; a Sell rule
-- takes it to sell at a vendor; a Read rule takes it to read; a User rule takes it for the player.
local TAKES = { keep = true, keep_up_to = true, salvage = true, sell = true, read = true, user1 = true,
	user2 = true, user3 = true, user4 = true, user5 = true }
function E.takes(hit)
	return hit ~= nil and TAKES[hit.action] == true
end

-- How many items the pack holds that the profile's rule `rule` matches (stacks counted whole).
local function held_by_rule(rule)
	local n = 0
	for _, it in ipairs(game.inventory.items()) do
		if it.wielder == nil then
			local hit = E.profile:classify(it)
			if hit ~= nil and hit.name == rule then
				n = n + (it.stack or 1)
			end
		end
	end
	return n
end

-- A scroll's spell: the spell its properties name, else the first its appraisal lists.
local SPELL = 28
local function scroll_spell(item)
	local id = item:did(SPELL)
	if id == nil or id == 0 then
		local a = item:appraisal()
		id = a and a.spells and a.spells[1] or nil
	end
	return id
end

-- Whether the character can learn a scroll: it does not know the spell, and its buffed skill in
-- the spell's school is no more than 15 under the spell's difficulty (VTank's rule).
local function learnable(item)
	if item.class ~= "Scroll" then
		return false
	end
	local id = scroll_spell(item)
	local sp = id and magic.spell(id)
	if sp == nil or sp.known or sp.difficulty == nil then
		return false
	end
	local skill = spells.skill(sp.school)
	return skill ~= nil and skill >= sp.difficulty - 15, sp
end

-- Take a scroll the character can learn and read it.
local function read_scroll(item)
	local _, sp = learnable(item)
	local took, why = pawait(items.move(item.id))
	if not took then
		E.logk("Loot", "could not take %s to read it: %s", item.name, tostring(why))
		return
	end
	local ok, why2 = pawait(act.use(item.id))
	E.tally.scrolls = (E.tally.scrolls or 0) + 1
	E.logk("Loot", ok and "read %s (%s)" or "could not read %s (%s): %s", item.name, sp and sp.name or "?", tostring(why2))
end

local take_from
local far_step

-- Loot one corpse by the profile: walk to it, open it, take what the profile keeps (a keep-up-to
-- rule's items until the pack holds its count), then read the unknown scrolls the character can
-- learn (ReadUnknownScrolls) that the profile does not keep. A corpse that does not open is tried
-- again after CorpseOpenTimeoutSeconds, BlacklistCorpseOpenAttemptCount times; an item that will
-- not come is tried again, CorpseLootItemMaxAttempts times.
local function loot_step(corpse)
	set_state("Looting")
	local c = corpses[corpse.id]
	local ok, why = approach(corpse, math.max(S.metres("CorpseApproachRange-Min"), 1), monster_close)
	if not ok then
		if why ~= "stopped" and why ~= "walking" then
			E.logk("Loot", "cannot reach %s: %s", corpse.name or "the corpse", tostring(why))
			if why == "stuck" then
				E.retreat.unstick(E)
			end
			looted[corpse.id] = true
		end
		return
	end
	if game.inventory.open_container ~= corpse.id then
		ok, why = pawait(act.use(corpse.id))
		local opened = ok and wait_for(function()
			return game.inventory.open_container == corpse.id
		end, 2)
		if not opened then
			c.opens = c.opens + 1
			if c.opens >= S.get("BlacklistCorpseOpenAttemptCount") then
				looted[corpse.id] = os.clock() + S.get("BlacklistCorpseOpenTimeoutSeconds")
				E.logk("Loot", "%s would not open (%d tries): left for %d s", corpse.name or "the corpse", c.opens,
					S.get("BlacklistCorpseOpenTimeoutSeconds"))
			else
				c.next_try = os.clock() + S.get("CorpseOpenTimeoutSeconds")
				E.logk("Loot", "%s did not open (%s): tried again in %d s", corpse.name or "the corpse",
					ok and "no contents" or tostring(why), S.get("CorpseOpenTimeoutSeconds"))
			end
			return
		end
	end
	if not c.counted then
		c.counted = true
		E.tally.looted = E.tally.looted + 1
	end
	if take_from(corpse, c) then
		c.next_try = os.clock() + 1
	else
		looted[corpse.id] = true
	end
end

-- Take from open container `corpse` what the profile's rules take (`c` its record: the tries at
-- each item), then read the unknown scrolls the character can learn and what Read rules took.
-- Answers whether an item would not come and is to be tried again.
function take_from(corpse, c)
	-- The contents arrive with the opening: waited for until they stop coming (a moment with no
	-- more), CorpseItemAppearanceTimeoutSeconds at most.
	local count, steady = -1, os.clock()
	wait_for(function()
		local n = #game.world:find({ container = corpse.id })
		if n ~= count then
			count, steady = n, os.clock()
		end
		return os.clock() - steady >= 0.6
	end, S.get("CorpseItemAppearanceTimeoutSeconds"))
	local contents = game.world:find({ container = corpse.id })
	-- The character's own corpse: its weapons and casters first, then what it wore, so a fight
	-- that finds it there is fought armed.
	if c.everything then
		local rank = { MeleeWeapon = 0, MissileWeapon = 0, WandStaffOrb = 0, Armor = 1, Clothing = 1 }
		local order = {}
		for i, item in ipairs(contents) do order[item] = i end
		table.sort(contents, function(a, b)
			local ra, rb = rank[a.class] or 2, rank[b.class] or 2
			if ra ~= rb then return ra < rb end
			return order[a] < order[b]
		end)
	end
	-- Their appraisals, all asked for at once and waited for together, CorpseItemIDTimeoutSeconds
	-- at most.
	local asked = {}
	for _, item in ipairs(contents) do
		if not item.appraised and not c.everything and E.profile ~= nil
			and (E.profile:needs_appraisal(item) or (item.class == "Scroll" and S.get("ReadUnknownScrolls"))) then
			act.appraise(item.id)
			table.insert(asked, item)
		end
	end
	if #asked > 0 then
		wait_for(function()
			for _, item in ipairs(asked) do
				if not item.appraised then
					return false
				end
			end
			return true
		end, S.get("CorpseItemIDTimeoutSeconds"))
	end
	local kept, again, to_read, to_use = 0, false, {}, {}
	-- The corpse of a character of the player's own name is never salvaged from (VTank's guard
	-- [log 0.3.1.37]).
	local own_body = corpse.name == "Corpse of " .. tostring(game.player.name)
	for _, item in ipairs(contents) do
		-- Hit while taking things back: the rest waits for the fight (`c.stop`).
		if c.stop and c.stop() then
			again = true
			break
		end
		-- The character's own corpse gives back everything.
		local hit = c.everything and { keep = true, action = "keep", name = "the character's own" }
			or (E.profile ~= nil and E.profile:classify(item) or nil)
		if not E.takes(hit) and recharge.wants_stone(item) then
			hit = { keep = true, action = "keep", name = "mana stone" }
		end
		-- A keep-up-to rule keeps its items until the pack holds its count.
		if hit ~= nil and hit.action == "keep_up_to" and hit.count ~= nil then
			local held = held_by_rule(hit.name)
			if held >= hit.count then
				E.logk("RuleInfo", "left %s: %d held of %s's %d", item.name, held, hit.name, hit.count)
				hit = nil
			end
		end
		local take = E.takes(hit)
		if not take and S.get("ReadUnknownScrolls") and learnable(item) then
			table.insert(to_read, item)
		elseif not take then
			local line = recharge.drain_into_stone(item)
			if line ~= nil then
				E.note("%s", line)
			end
		end
		if take then
			if not c.everything and pack_full() then
				E.logk("Loot", "no room for %s", item.name)
			else
				local id, name, stack = item.id, item.name, item.stack
				local from_corpse = not c.everything and not own_body and corpse.class == "Corpse"
				local took, why2 = pawait(items.move(id))
				if took then
					if from_corpse then vendors.picked_up(id, name, stack) end
					kept = kept + 1
					E.tally.kept = E.tally.kept + 1
					E.logk("Loot", "%s %s (%s)", hit.action == "salvage" and "took to salvage" or hit.action == "sell"
						and "took to sell" or hit.action == "read" and "took to read" or "kept", item.name, hit.name)
					if hit.action == "salvage" and not own_body then
						-- Its appraisal says whether it was tinkered or inscribed, which are kept.
						if not item.appraised then
							pawait(act.appraise(item.id))
						end
						if pack.salvageable(item) then
							pack.take(item)
						else
							E.logk("SalvageList", "%s is tinkered or inscribed: kept, not salvaged", item.name)
						end
					elseif hit.action == "read" then
						table.insert(to_use, item)
					end
					if E.on_loot then
						E.on_loot(item.name, hit.name)
					end
				else
					local tries = (c.items[item.id] or 0) + 1
					c.items[item.id] = tries
					if tries < S.get("CorpseLootItemMaxAttempts") then
						again = true
						E.logk("Loot", "could not take %s (try %d): %s", item.name, tries, tostring(why2))
					else
						E.logk("Loot", "left %s after %d tries: %s", item.name, tries, tostring(why2))
					end
				end
			end
		end
	end
	E.logk("Loot", "looted %s: kept %d of %d", corpse.name or "corpse", kept, #contents)
	-- The scrolls once the corpse is done, as VTank reads them; and what Read rules took, read.
	for _, item in ipairs(to_read) do
		read_scroll(item)
	end
	for _, item in ipairs(to_use) do
		local ok, why3 = pawait(act.use(item.id))
		E.logk("Loot", ok and "read %s" or "could not read %s: %s", item.name, tostring(why3))
	end
	return again
end

-- VTank's "Loot this Container": the container open now (a chest, a corpse the player opened)
-- taken from by the loot profile, as a corpse the macro loots is. Answers whether it was looted, and
-- why not.
function E.loot_container()
	local id = game.inventory.open_container
	local o = id and game.world:get(id)
	if o == nil then
		return false, "no container is open"
	end
	if E.profile == nil then
		return false, "no loot profile is loaded"
	end
	take_from(o, { items = {} })
	return true
end

-- The stance VTank's recharge lists are chosen by.
local function stance()
	return game.player.combat_mode == 8 and "magic" or "other"
end

local function can_heal(save_items)
	local h = share("health")
	return recharge.can("health", stance(), h ~= nil and h < 0.15, save_items)
end
E.can_heal = can_heal

function E.need_heal()
	local low = recharge.low("health", "Recharge-Norm-HitP")
	local hit = not low and feedback.pressure()
	if hit and hit > 0 and S.get("Recharge-Norm-HitP") > 0 then
		-- A cast or kit can take more than one swing. Allow two more
		-- blows or bursts and a small margin. If we keep getting hit
		-- without landing spells, use the idle mark once before retrying.
		local h = game.player.health
		local recover = feedback.resisting(E.target) and (not E.last_heal or os.clock() - E.last_heal > 6)
		low = h and h.current and h.max and h.current < h.max * S.share("Recharge-NoTarg-HitP")
			and (recover or h.current < 2.25 * hit)
		-- Against a heavy hitter a series of small potions can use the
		-- entire interval between shots. Once back above the normal heal
		-- mark with room for another hit, give a direct counterattack time.
		local last = E.heal_marks[#E.heal_marks]
		if low and last and os.clock() - last.at < 3 and hit >= h.max * 0.2
			and h.current > hit * 1.1 and not E.disarmed and S.get("EnableCombat") and E.can("combat") then
			if (E.btrip or E.trip or E.corpse) and hit >= h.max * 0.3
				and E.choose_target(E.defense_range(), true, nil, true) then return false end
			-- On patrol, only risk the shot against the attacker in front of
			-- us, at the regular health mark with a margin for another blow.
			local focus = E.target
			if focus and focus.ranged and focus.impact and h.current > hit * 1.4
				and feedback.struck_by(focus.name) and not feedback.resisting(focus) then
				local target = E.choose_target(attack_distance(), false)
				if target and feedback.finish(focus, target, true)
					and (target:distance() or math.huge) <= MELEE + 1 and in_sight(target) then
					return false
				end
			end
		end
	end
	-- Drinking as fast as the blows take it back away: the fight is what ends the blows, so it is
	-- fought on (down to a third of health) rather than every turn spent on another potion.
	if low and E.losing_ground() and (share("health") or 0) > 0.3 and not E.disarmed and monster_close() then
		local h = game.player.health
		local _, burst = feedback.damage()
		if h and h.current and h.current > burst * 1.4 then return false end
	end
	return low and E.can("heal") and can_heal()
end

-- The heals of the last while ({ at, before } each): whether the last three, drunk within 15 s
-- of each other and the last in the last half minute, brought health up by
-- at most five percentage points after the next few blows.
E.heal_marks = {}
function E.losing_ground()
	local m = E.heal_marks
	if #m < 3 then return false end
	local first, last = m[#m - 2], m[#m]
	return last.at - first.at <= 15 and os.clock() - last.at <= 30
		and (share("health") or 1) <= first.before + 0.05
end

recharge.active = E.active_run

recharge.stamina_reserve = function()
	local s = E.stock
	if s and s.reserve and next(s.reserve) and vendors.current(s) and S.get("EnableNav")
		and not E.trip and not E.btrip and not E.corpse and not E.hunt_due and not pack_full()
		and not E.missing("vendor") and not E.missing("nav") then return s.reserve end
end

-- Heal up to `to` (a share) by VTank's list for health: a few tries at most, so a failed heal does
-- not empty the kit.
local function heal_step(to, save_items)
	if not recharge.active() then return end
	set_state("Healing")
	-- A kit is not used while a swing is under way.
	if combat.fighting() then
		feedback.stop()
		task.sleep(300)
	end
	local tries = 0
	while not dead_at and E.active_run() and (share("health") or 1) < to and tries < 3 do
		tries = tries + 1
		local before = share("health") or 0
		local ok, line, missing = recharge.step("health", stance(), before < 0.15, save_items)
		if dead_at or not E.active_run() then return end
		if line == nil then
			break
		end
		if ok then
			E.tally.heals = E.tally.heals + 1
			table.insert(E.heal_marks, { at = os.clock(), before = before })
			if #E.heal_marks > 8 then table.remove(E.heal_marks, 1) end
			E.note("healed %d%% -> %d%% (%s)", math.floor(before * 100), math.floor((share("health") or 0) * 100), line)
		else
			E.note("heal failed: %s", line)
			local busy = string.find(line, "0x001D", 1, true) ~= nil
			if busy then
				-- "You're too busy": a swing or a motion is still under way. Stop it and try
				-- again at once rather than go back to the fight unhealed.
				feedback.stop()
				task.sleep(400)
			elseif not missing then
				task.sleep(500)
			end
			if busy then continue end
		end
		-- In combat reassess the danger after each heal. Between fights
		-- finish topping off before pulling another monster.
		if monster_close() or os.clock() - (E.hurt_at or -6) < 6 then break end
	end
	E.last_heal = os.clock()
end

function E.heal_now()
	heal_step(math.max(S.share("Recharge-Norm-HitP") + 0.1, S.share("Recharge-NoTarg-HitP")))
end

-- An exhausted defender can lose the ability to evade the next hit.
-- Leave critical health first, including while an appraisal is pending.
local function stamina_first()
	return E.tally.defended_at and os.clock() - E.tally.defended_at < 6
		and (share("stamina") or 1) <= 0.05 and (share("health") or 0) >= 0.30
		and (game.player.health.current or 0) > feedback.pressure() * 1.25
end

local function restore(vital, mark, save_items, still_needed)
	if not recharge.low(vital, mark) then return false end
	local health = share("health")
	local way = recharge.choose(vital, stance(), false, save_items)
	-- An appraisal can outlive the run or the need for that potion.
	if not recharge.active() then return true end
	if not way or not recharge.low(vital, mark) or (still_needed and not still_needed(way)) then return false end
	if health and (share("health") or 0) < health and recharge.low("health", "Recharge-Norm-HitP") then return true end
	set_state("Recharging")
	local ok, line = recharge.apply(vital, way)
	-- This dose may have reached the refill point since the last pack scan.
	if ok and way.kind == "food" and E.stock then E.stock.checked = -5 end
	if not line then return true end
	E.note("%s", line)
	if ok then
		E.tally.recharges = (E.tally.recharges or 0) + 1
	else
		task.sleep(1000)
	end
	return true
end

-- Worn items' mana, looked at every half minute with nothing to fight.
local worn_checked = nil
local function refill_step()
	if worn_checked ~= nil and os.clock() - worn_checked < 30 then
		return false
	end
	worn_checked = os.clock()
	local ok, line = recharge.refill_worn()
	if line ~= nil then
		E.note("%s", line)
	end
	return ok
end

-- A combine toward a healing kit (AutoCraftItems, IdleCraftCount_HealthKits), looked at every
-- five seconds with nothing to fight.
local kits_checked = nil
local function kit_step()
	if kits_checked ~= nil and os.clock() - kits_checked < 5 then
		return false
	end
	kits_checked = os.clock()
	if craft.kits_wanted(true) <= 0 then
		return false
	end
	set_state("Crafting")
	local did, line = craft.kit_step(true)
	if line ~= nil then
		E.note("%s", line)
	end
	return did
end

-- Heads or shafts come into the pack since the last look, with a missile weapon in hand:
-- ammunition made from them, as when the macro arms. Answers whether ammunition is readied.
local function ammo_step()
	if not craft.arrived then
		return false
	end
	craft.arrived = false
	if not E.missile or not S.get("CraftAmmo") then
		return false
	end
	local weapon = wielded_weapon()
	if weapon == nil or weapon.class ~= "MissileWeapon" or is_grenade(weapon) then
		return false
	end
	set_state("Crafting")
	return E.ready_ammo()
end

-- Mana comes back while running. Leave enough for three ordinary
-- attacks and the combat mark. Once a rest starts it still tops up to
-- the full idle mark, so a short fight won't cause another stop.
function E.mana_for_patrol()
	local m, level = game.player.mana, share("mana")
	return level and level >= math.max(S.share("Recharge-Norm-Mana"), S.share("Recharge-NoTarg-Mana") * 0.75)
		and m.current >= (E.attack_mana or 0) * 3
end

-- Weapon users can recover mana on the move. A caster still needs a reserve for the next room.
function E.weapon_hunt()
	local style = gear.style()
	local hand = style == "auto" and wielded_weapon()
	return not gear.magic[style] and (style ~= "auto" or E.put_away ~= nil or (hand and hand.class ~= "WandStaffOrb"))
end

function E.recovering_mana()
	if not E.route or E.route_done or E.trip or E.btrip or E.corpse or E.hunt_due or E.buff_only
		or not S.get("EnableNav") or not S.get("RestWhenIdle") or S.get("Consumables") ~= ""
		or (share("mana") or 1) >= S.share("Recharge-NoTarg-Mana") then return false end
	return (E.state == "Resting" or not E.mana_for_patrol()) and not E.weapon_hunt()
end

-- With no monster near: stamina or mana under the top-off marks, to be waited back up.
local function needs_rest(stamina_only)
	if not S.get("RestWhenIdle") then
		return false
	end
	local s, m = share("stamina"), share("mana")
	return (s ~= nil and s < S.share("Recharge-NoTarg-Stam"))
		or (not stamina_only and m ~= nil and m < S.share("Recharge-NoTarg-Mana"))
end

local function last_threat()
	return math.max(E.hurt_at or -6, E.tally.defended_at or -6)
end

-- Sitting speeds up health and stamina recovery but costs defense.
-- Count even ignored monsters beyond the edge of a short pull range.
-- `anywhere`: away from the hunt (in town after a death), where no route is needed to sit.
function E.can_sit(health_mark, resting_for, anywhere)
	if not nav.sit or not host.has("nav.sit") or not S.get("SitWhenSafe")
		or not S.get("RestWhenIdle") or E.missing("nav") or dead_at then return false, "Resting standing up" end
	if not anywhere and (not S.get("EnableNav") or not E.route or E.route_done
		or E.trip or E.btrip or E.corpse or E.hunt_due) then return false, "Resting standing up" end
	if (game.player.combat_mode or 1) > 1 then return false, "Leaving combat" end
	if os.clock() - last_threat() < 6 then return false, "Waiting for a quiet moment" end
	local h = share("health")
	if not h then return false, "Standing at low health" end
	-- Badly hurt, sitting is still the fastest way back, but only with nothing about at all:
	-- a longer quiet and a wider look.
	local low = h < 0.5
	if low and os.clock() - last_threat() < 10 then return false, "Waiting for a quiet moment" end
	if h >= (health_mark or 0) and (share("stamina") or 1) >= S.share("Recharge-NoTarg-Stam") then
		return false, "Recovering mana"
	end
	-- Sitting changes nothing a monster notices; it costs defense against the first blow, and a
	-- blow stands the character up. So only a monster that could come at it soon keeps it on its
	-- feet: one close by, or one nearer that can see it. One that has stood off in another
	-- room, or across a hall without coming, is no reason to recover at a walk.
	local nearby = game.world:find({ monster = true, within = 25, limit = 8, sort = "distance" })
	for i, o in ipairs(nearby) do
		local owner = o:iid(44)
		if i == 8 or not owner or owner ~= game.player.id then
			local hp = o:health()
			local alive = not hp or hp.fraction ~= 0
			-- Half a minute in its sight without it coming: it is not coming.
			local waited = (resting_for or 0) > 30
			if alive and ((o:distance() or 0) <= 10 or (not waited and nav.sight(o) ~= false)) then
				return false, "Standing near a monster"
			end
		end
	end
	return true, "Sitting to recover"
end

-- Recover before another pull. Even an attack dodged from outside
-- melee range interrupts the rest.
local function rest_step(mana_needed, stamina_only, health_mark, anywhere, seconds)
	local started, health = os.clock(), share("health")
	local trip, visit = E.trip, E.btrip
	-- A rest can outlast the remaining protection. Once well enough
	-- to travel, take a due supply or buff trip and finish resting there.
	local next_check = started
	local function errand()
		if anywhere or trip or visit or mana_needed or os.clock() < next_check then return false end
		next_check = os.clock() + 2
		if (share("health") or 0) < S.share("Recharge-Norm-HitP")
			or (share("stamina") or 0) < S.share("Recharge-Norm-Stam") then return false end
		-- At a break before a distant pull, take a due refill before
		-- sitting. The trip itself gives stamina time to come back.
		if health_mark == 0 then return E.refill_before_pull() and E.restock() end
		-- In an empty room the fresh count can arrive after the vital
		-- update, while an idle rest is already in progress.
		if E.supply_due() and not monster_near() and E.restock() then return true end
		if not health_mark or not E.active_run() or E.trip or E.btrip or E.corpse or E.buff_only or E.trip_only or E.btrip_only
			or not S.get("EnableNav") or E.missing("nav") or os.clock() - last_threat() < 6 then return false end
		local why = bb.due()
		if why and not monster_near() then
			bb.start(why)
			return E.btrip ~= nil
		end
		return false
	end
	if errand() or not E.active_run() then return end
	local low_mana = not stamina_only and not E.weapon_hunt() and not E.mana_for_patrol()
	if not anywhere and (low_mana or (health_mark or 0) - (health or 1) >= 0.05)
		and E.retreat.before_rest(E, last_threat(), set_state) then return end
	set_state("Resting")
	E.rest_detail, E.target = nil, nil
	E.tally.rests = E.tally.rests + 1
	E.note("resting at %s", E.vitals_text())
	nav.stop()
	if (game.player.combat_mode or 1) > 1 and E.can("combat") then
		pawait(combat.set_mode("peace"))
	end
	local seat, tried
	-- Rest only brings health back without a kit or a potion, and slowly: take the time it needs.
	local longest = (health_mark or 0) > 0 and not can_heal() and 600 or 120
	if seconds then longest = math.min(seconds, longest) end
	while E.active_run() and not dead_at and os.clock() - started < longest do
		-- A hit can arrive from outside the search radius, even while
		-- changing stance. Reassess before waiting for stamina or mana.
		if health and (share("health") or 0) < health and recharge.low("health", "Recharge-Norm-HitP") then break end
		if last_threat() >= started or (not mana_needed and not S.get("RestWhenIdle")) then break end
		if monster_near(health_mark and attack_distance() or nil) then break end
		if E.trip ~= trip or E.btrip ~= visit or errand() then break end
		local s, m = share("stamina") or 1, share("mana") or 1
		local mana = game.player.mana
		local enough = not mana_needed or not mana or mana.current >= math.min(mana_needed, mana.max)
		if enough and (share("health") or 1) >= (health_mark or 0)
			and s >= S.share("Recharge-NoTarg-Stam") and (stamina_only or m >= S.share("Recharge-NoTarg-Mana")) then
			break
		end
		-- Once the player takes over, leave the rest of this stop to them.
		if seat and seat.state ~= "pending" then
			seat = nil
			E.rest_detail = "Sitting interrupted"
		end
		if seat or not tried then
			local safe, detail = E.can_sit(health_mark, os.clock() - started, anywhere)
			E.rest_detail = detail
			if safe and not tried then
				seat, tried = nav.sit(), true
				E.note("sitting to recover")
			elseif not safe and seat then
				nav.stop(seat)
				seat = nil
			end
		end
		task.sleep(seat and 200 or 1000)
	end
	if seat then nav.stop(seat) end
	E.rest_detail = nil
	E.note("rested to %s", E.vitals_text())
end

-- Before the walk back from the buffbot: hurt with nothing to heal with, rested where it stands
-- (beside the bot, away from the fight). Answers whether it rested.
function E.rest_before_return()
	local h, mark = share("health"), S.share("Recharge-NoTarg-HitP")
	if not (h and h > 0 and h < mark) or can_heal() or not S.get("RestWhenIdle") or monster_near() then return false end
	rest_step(nil, true, mark, true)
	return true
end

-- Check on the road as well as at waypoints, so an empty supply
-- can interrupt even a long leg. Don't leave combat or a recovery.
function E.supply_due(exhausted)
	if S.get("BuyList") == "" or not S.get("AutoRestock") or not S.get("VendorBuy") then
		E.stock, E.supply = nil, nil
		return
	end
	if not E.running or E.paused or E.trip or E.btrip or E.corpse or E.buff_only or E.trip_only or E.btrip_only
		or not S.get("EnableNav") or E.disarmed or pack_full() or (not exhausted and os.clock() - last_threat() < 6)
		or E.missing("nav") or E.missing("vendor") then return end
	return vendors.restock(E, exhausted)
end

-- Before a distant pull, spend only a verified dose from a standing
-- order. An appraisal can take long enough for a threat to close in.
function E.ordered_stamina()
	if S.get("RestockAt") <= 0 or not E.route or E.route_done or not E.can("heal") then return false end
	E.supply_due()
	local reserve = recharge.stamina_reserve()
	if not reserve or not E.active_run() then return false end
	return restore("stamina", "Recharge-NoTarg-Stam", true, function(way)
		return way.kind == "food" and reserve[string.lower(way.item.name or "")]
			and recharge.stamina_reserve() == reserve and os.clock() - last_threat() >= 6 and not monster_close()
	end)
end

-- A busy patrol may never run out of distant targets. Between
-- fights, give a due order priority over starting another chase.
function E.refill_before_pull()
	if not E.supply_due() or monster_close() then return false end
	local target = E.choose_target()
	if not target then return true end
	local lock = S.get("TargetLock") and game.selection()
	return not (lock and lock.id == target.id) and not feedback.threat(target.id)
		and not (E.target and E.target.id == target.id and E.target.engaged)
end

-- With no attack left, waiting for the fight to end can never start
-- the supply run. Only an empty order that could restore this attack
-- justifies breaking off, including a fight on the way to that shop.
function E.restock(reason, spell)
	local trip = E.trip
	if trip and (not trip.stock or trip.stage == "returning") then return false end
	local low = not trip and E.supply_due(reason ~= nil)
	local stock = trip and trip.stock or E.stock
	if not E.active_run() or trip ~= E.trip or not (trip or low) or not stock or not vendors.current(stock) then return false end
	if not trip and (E.btrip or E.corpse) then return false end
	local need
	if reason then
		local weapon = wielded_weapon()
		need = {}
		for key in pairs(stock.empty or {}) do
			if trip or not stock.tried[key] then
				local kind
				if spell then
					if key:match("taper$") then kind = "taper"
					elseif spells.SCARABS[key] and spells.SCARABS[key] == spell.level then kind = "scarab" end
				elseif craft.ammo_order(weapon, key) then
					kind = "ammunition"
				end
				if kind then need[key] = kind end
			end
		end
		if not next(need) then return false end
	end
	if not trip then
		local line = E.vendor_trip(low, stock)
		trip = E.trip
		if not trip then return false end
		vendors.begin_restock(stock)
		E.note("%s: %s", low, line)
	end
	if need then
		feedback.stop()
		E.target, trip.empty, trip.exhausted = nil, need, reason
		E.note("%s, going for supplies", reason)
	end
	return true
end

-- One leg of the route: on to the current waypoint, stopping for anything more pressing.
local function interrupt_nav()
	if dead_at or E.btrip or E.trip or (E.hunt_due and E.hunt) then return true end
	if E.route and E.route.dungeon and patrol.block(game.player.position) ~= E.route.dungeon then
		E.stop(E.left_dungeon())
		return true
	end
	-- An entrance has come into view since the current walk was planned.
	-- Stop once so the next leg checks it from the character's new position.
	if E.route and E.route.dungeon and (not E.route.portals or E.route.remap and not E.route.modified) then return true end
	if not E.running or E.paused then
		return true
	end
	if (not E.disarmed and monster_near()) or bb.due() or E.supply_due() or E.retreat.in_path(E) then
		return true
	end
	if S.get("EnableLooting") and E.profile ~= nil and not pack_full() and next_corpse() ~= nil then
		return true
	end
	local h = share("health")
	-- Reassess a fresh wound on a long leg even if the character can
	-- still fight. The next leg is allowed to proceed at the same health.
	if E.hurt_at and E.hurt_at > (E.leg_started or 0)
		and S.get("RestWhenIdle") and S.get("EnableCombat") and h
		and (h < (S.share("Recharge-Norm-HitP") + S.share("Recharge-NoTarg-HitP")) / 2
			or (not E.weapon_hunt() and not E.mana_for_patrol())) then return true end
	return h ~= nil and h < S.share("Recharge-Norm-HitP") and (can_heal()
		or (S.get("RestWhenIdle") and S.get("EnableCombat") and E.can("combat")))
end

-- The object a waypoint names: by its id when the client still knows it, else the nearest one of
-- its name (or of `class` when it has no name) within `within` metres of the character.
local function waypoint_object(p, class, within)
	if p.id ~= nil and p.id ~= 0 then
		local o = game.world:get(p.id)
		if o ~= nil then
			return o
		end
	end
	local filter = { within = within, sort = "distance" }
	if p.name ~= nil and p.name ~= "" then
		filter.name = p.name
	else
		filter.class = class
	end
	return game.world:first(filter)
end

-- Whether the character is in portal space (between a teleport's start and its arrival).
local function teleporting()
	local info = session.info()
	return info ~= nil and info.portal_space == true
end

-- The way into each dungeon the character went into from beside a portal, by landblock: the
-- portal it stood at as portal space began. A portal used by hand or walked into may be one no
-- journey has learned, and a journey back into the dungeon then goes in by it.
E.entrances = {}
task.every(500, function()
	if teleporting() then
		E.entry_teleport = true
		return
	end
	local p = game.player.position
	if not p then return end
	if E.entry_teleport then
		E.entry_teleport = nil
		local before, block = E.entry_stood, patrol.block(p)
		if block and before and before.portal and patrol.block(before.at) ~= block then
			E.entrances[block] = { entrance = before.portal, block = block }
		end
	end
	local near = game.world:find({ class = "Portal", within = 6, sort = "distance", limit = 1 })[1]
	E.entry_stood = { at = p, portal = near and near.position
		and { id = near.id, name = near.name, from = near.position } or nil }
end)

-- Why a run left the mapped dungeon, where a way back into it failed.
function E.left_dungeon()
	local why = E.return_failed
	E.return_failed = nil
	if not why then return "left the mapped dungeon" end
	if string.find(why, "no_path", 1, true) then
		return "could not get back into the dungeon: no portal known leads in (walk in through its portal once so the client learns where it goes)"
	end
	return "could not get back into the dungeon: " .. why
end

-- On a first visit the client knows the portal's position but not its landing.
-- A different object with the same id after a town visit must never be used.
function E.enter_portal(entrance, active)
	if entrance.refused then return false, entrance.refused end
	local function arrival()
		return teleporting() or (game.player.position and (E.metres_to(entrance.from) or 0) > 20)
	end
	if (E.return_distance(entrance.from) or math.huge) > 5 then
		local ok, why = travel(entrance.from, "to " .. entrance.name, active)
		if not active() then return false, "stopped" end
		if not ok and not teleporting() then return false, why end
	end
	if not arrival() then
		local function nearby()
			local o = game.world:get(entrance.id)
			return o and o.class == "Portal" and o.name == entrance.name
				and (o:distance() or math.huge) <= 6 and (E.return_distance(entrance.from) or math.huge) <= 6
		end
		if not nearby() then return false, "entrance out of reach" end
		E.note("using nearby portal %s", entrance.name)
		local ok, why = pawait(act.use(entrance.id))
		if not active() then return false, "stopped" end
		-- Just come through another portal: the server refuses the next for a few seconds.
		local tries = 1
		while not ok and not arrival() and E.too_recent(why) and tries < 3 do
			tries = tries + 1
			E.note("portal %s: teleported too recently; trying again in 4 s", entrance.name)
			-- A collision can still take us through while waiting for
			-- the refusal of our explicit use. Check the world again.
			wait_for(function() return not active() or arrival() end, 4)
			if not active() then return false, "stopped" end
			if arrival() then break end
			if not nearby() then return false, "entrance out of reach" end
			ok, why = pawait(act.use(entrance.id))
			if not active() then return false, "stopped" end
		end
		if not ok and not arrival() then
			if E.too_recent(why) then return false, tostring(why) end
			entrance.refused = tostring(why)
			return false, entrance.refused
		end
		if not wait_for(function() return not active() or arrival() end, 8) then
			return false, "portal did not take the character"
		end
	end
	local landed = wait_for(function()
		return not active() or (not teleporting() and game.player.position ~= nil)
	end, 60)
	if not active() then return false, "stopped" end
	if not landed then return false, "waiting for portal" end
	E.tally.portals = (E.tally.portals or 0) + 1
	return true
end

-- How many times an NPC Talk waypoint's NPC is used, waiting a while each time for its tell.
local NPC_TALK_TRIES, NPC_TALK_WAIT = 12, 5
-- How long a checkpoint waits for the server to place the character on it, and how long between
-- steps forward while it does not.
local CHECKPOINT_WAIT, CHECKPOINT_INCH = 20, 3

-- A checkpoint (VTank's): the character stands at the waypoint until the server tells it is
-- there, its own word on where the character stands (`Movement_PositionEvent`, which runs a
-- little behind the client's); while the server places it elsewhere, it steps forward now and
-- then. On a host without the message stream it waits a moment. Answers whether the server put
-- it there.
local function checkpoint(r, p)
	if not host.has("messages") then
		task.sleep(1000)
		return false
	end
	local wx, wy = E.global_of(p.position)
	local reach = math.max(S.metres("NavCloseStopRange"), 2)
	local there = false
	local function heard(m)
		local f = m.fields
		if m.dir ~= "received" or f == nil or f.id ~= game.player.id or f.position == nil then
			return
		end
		local o = f.position.origin
		local x, y = E.global_of({ cell = o and o.objcell_id, x = o and o.origin and o.origin.x,
			y = o and o.origin and o.origin.y })
		if x ~= nil and wx ~= nil and math.sqrt((x - wx) ^ 2 + (y - wy) ^ 2) <= reach then
			there = true
		end
	end
	messages.on("Movement_PositionEvent", heard)
	local started, steps = os.clock(), 0
	while E.running and not there and os.clock() - started < CHECKPOINT_WAIT do
		if os.clock() - started >= CHECKPOINT_INCH * (steps + 1) then
			steps = steps + 1
			pawait(nav.motion("forward", 250, { walk = true }))
		end
		task.sleep(200)
	end
	messages.off("Movement_PositionEvent", heard)
	E.note(there and "route: the server has the character at checkpoint %d" or "route: checkpoint %d not confirmed in %d s; going on",
		r.at, CHECKPOINT_WAIT)
	return there
end

-- An NPC Talk waypoint (VTank's): the NPC is used, again and again, until it tells the character
-- something (NPC_TALK_TRIES uses at most, then the route goes on, said).
local function npc_talk(r, npc)
	local name = npc.name or ""
	local told = false
	-- A tell names its teller as a link (`<Tell:…>Name<\Tell> tells you`), or plainly.
	local function heard(e)
		local text = e.text or ""
		if e.kind == "tell" and (string.find(text, name .. "<\\Tell> tells you", 1, true) ~= nil
			or string.sub(text, 1, #name + 10) == name .. " tells you") then
			told = true
		end
	end
	on("chat.line", heard)
	local tries = 0
	while E.running and not told and tries < NPC_TALK_TRIES do
		tries = tries + 1
		local ok, why = pawait(act.use(npc.id))
		if not ok then
			E.note("route: %s: %s", name, tostring(why))
		end
		wait_for(function()
			return told
		end, NPC_TALK_WAIT)
	end
	off("chat.line", heard)
	E.note(told and "route: %s told the character something (%d uses)" or "route: %s told nothing in %d uses; going on",
		name, tries)
end

-- What a waypoint asks once the character has reached it: a chat line typed, a jump, a portal
-- used and passed through (or an NPC of that name used), an NPC used until it speaks, a vendor
-- opened, a checkpoint confirmed. Answers whether the waypoint is done (false: try it again next
-- step).
local portal_tries = 0
local function at_waypoint(r, p)
	if p.kind == "chat" and p.text then
		-- A VTank command is answered as the meta's are; anything else is typed.
		if not (E.command ~= nil and E.command(p.text)) then
			chat.command(p.text)
		end
	elseif p.kind == "jump" then
		local ok, why = pawait(nav.jump({ heading = p.heading, walk = p.shift == true, ms = math.min(p.ms or 0, 1000), direction = p.direction }))
		if ok then
			E.tally.jumps = (E.tally.jumps or 0) + 1
			E.note("route: jumped at waypoint %d (heading %d, %d ms%s)", r.at, math.floor(p.heading or 0), math.floor(p.ms or 0), p.shift and ", walking" or "")
			-- The leap carries the character; a moment to land before the next leg.
			task.sleep(800)
		else
			E.note("route: jump at waypoint %d: %s", r.at, tostring(why))
		end
	elseif p.kind == "portal" then
		local portal = waypoint_object(p, "Portal", 15)
		if portal == nil then
			E.note("route: no portal %s near waypoint %d; going on", tostring(p.name or p.id), r.at)
			return true
		end
		-- VTank's Use Portal/NPC: what it names is an NPC (or anything but a portal), used once.
		if portal.class ~= "Portal" then
			local ok, why = pawait(act.use(portal.id))
			E.note(ok and "route: used %s" or "route: %s: %s", tostring(portal.name), tostring(why))
			task.sleep(1500)
			return true
		end
		portal_tries = portal_tries + 1
		E.note("route: using %s", tostring(portal.name))
		local ok, why = pawait(act.use(portal.id))
		if ok and wait_for(teleporting, 8) then
			wait_for(function()
				return not teleporting()
			end, 60)
			E.tally.portals = (E.tally.portals or 0) + 1
			portal_tries = 0
			E.note("route: through %s", tostring(portal.name))
			return true
		end
		if portal_tries >= 3 then
			E.note("route: %s did not take the character (%s); going on", tostring(portal.name), tostring(why or "no teleport"))
			portal_tries = 0
			return true
		end
		task.sleep(1000)
		return false
	elseif p.kind == "use_npc" then
		local npc = waypoint_object(p, "Npc", 15)
		if npc == nil then
			E.note("route: no %s near waypoint %d; going on", tostring(p.name), r.at)
		else
			npc_talk(r, npc)
		end
	elseif p.kind == "checkpoint" then
		checkpoint(r, p)
	elseif p.kind == "vendor" then
		local shop = waypoint_object(p, "Vendor", 15)
		if shop == nil or shop.class ~= "Vendor" or (p.name and p.name ~= "" and shop.name ~= p.name) then
			E.note("route: no vendor %s near waypoint %d; going on", tostring(p.name), r.at)
		else
			local id = shop.id
			local ok, why = pawait(act.use(id))
			if ok and wait_for(function()
				local open = vendor.info()
				return open and open.id == id
			end, 5) then
				E.note("route: %s's wares are open", tostring(shop.name))
				vendors.from_waypoint(p)
				if (S.get("VendorSell") or S.get("VendorBuy")) and E.can("vendor") then
					-- The macro trades by profile, then closes the wares.
					vendors.trade(E, E.note, nil, id)
					local open = vendor.info()
					if open and open.id == id and E.active_run() then pawait(vendor.close()) end
				else
					-- Another plugin may trade; the route goes on once the window closes, or
					-- after a minute.
					wait_for(function()
						return vendor.info() == nil
					end, 60)
				end
			else
				E.note("route: %s did not open: %s", tostring(shop.name), tostring(why))
			end
		end
	end
	return true
end

-- Following a character: a follow route (VTank's, which follows another player; its MiniRemote's
-- FC follows the selected one). The follower closes to within NavCloseStopRange (VTank's
-- "Follow/Nav Min"; 2 m at least) of its leader and holds there, between its fights, loots and
-- heals: by the client's own follow, which turns as it runs and keeps the leader's pace, or with
-- FollowAroundCorners along the leader's own way, the places it passed. A leader the client does
-- not see is walked to where its own Tank on this machine last said it was (a fellow on the
-- machine's bus, see fellows.lua).

-- Where a fellow of the Tank's own on this machine last said it was.
E.heard_place = fellows.heard_place

-- The places the leader passed, oldest first, as global metres { x, y, place }: what the follower
-- walks around corners.
local crumbs = {}
-- How far apart the places kept are, metres, and the most kept.
local CRUMB, MAX_CRUMBS = 1.5, 400

function E.forget_crumbs()
	crumbs = {}
end

-- The leader a follow route names: by its object id while the client knows it (and it bears the
-- name), else the nearest of its name.
function E.follow_target(r)
	local o = r.target_id ~= nil and r.target_id ~= 0 and game.world:get(r.target_id) or nil
	if o ~= nil and r.target ~= nil and r.target ~= "" and not E.same_name(o.name, r.target) then
		o = nil
	end
	if o == nil and r.target ~= nil and r.target ~= "" then
		o = E.character_named(r.target)
	end
	if o ~= nil and o.id == game.player.id then
		return nil
	end
	return o
end

-- Whether two names are one character's.
function E.same_name(a, b)
	return E.plain_name(a) == E.plain_name(b)
end

-- The nearest character (or other object) of that name, or nil.
function E.character_named(name)
	local plain = E.plain_name(name)
	if plain == "" then
		return nil
	end
	for _, o in ipairs(game.world:find({ name_contains = plain, sort = "distance" })) do
		if E.plain_name(o.name) == plain and o.id ~= game.player.id then
			return o
		end
	end
	return nil
end

-- Where the leader is, a few times a second, kept as its way while the follower follows it round
-- corners.
task.every(250, function()
	local r = E.route
	if not E.running or r == nil or r.kind ~= "follow" or not S.get("FollowAroundCorners") then
		return
	end
	local o = E.follow_target(r)
	local x, y = nil, nil
	if o ~= nil then
		x, y = E.global_of(o.position)
	end
	if x == nil then
		return
	end
	local last = crumbs[#crumbs]
	if last == nil or math.sqrt((x - last.x) ^ 2 + (y - last.y) ^ 2) >= CRUMB then
		table.insert(crumbs, { x = x, y = y, place = o.position })
		if #crumbs > MAX_CRUMBS then
			table.remove(crumbs, 1)
		end
	end
end)

-- Follow the leader `o` by the client's own follow, held within `reach`: it turns as it runs and
-- keeps the leader's pace, where a walk to the leader would stop to turn whenever the leader is
-- off to the side. It is stopped for anything more pressing (a fight, a corpse, a heal), when the
-- route is changed or cleared or navigation turned off, and once the follower is caught up with a
-- leader who has stood still a moment (a leader on the move is never let go of), so the macro's
-- other work has its turn; the next step takes it up again. Answers ok, why.
local function follow_leader(o, reach, r)
	local p = nav.follow(o.id, reach)
	-- How many looks in a row have found the leader where it was, and where that was.
	local still, lx, ly = 0, nil, nil
	local cancel = watch_action(300, function()
		local x, y = E.global_of(o.position)
		if x ~= nil and lx ~= nil and math.sqrt((x - lx) ^ 2 + (y - ly) ^ 2) < 0.2 then
			still = still + 1
		else
			still = 0
		end
		lx, ly = x, y
		local d = o:distance()
		local caught_up = d ~= nil and d <= reach and still >= 5
		return E.route ~= r or not S.get("EnableNav") or caught_up or interrupt_nav()
	end)
	local ok, why = pawait(p)
	cancel()
	return ok, why
end

-- One step of following: to the leader, or along its way, stopping for anything more pressing.
local function follow_step(r)
	set_state("Following")
	local reach = math.max(S.metres("NavCloseStopRange"), 2)
	local o = E.follow_target(r)
	if o == nil then
		-- Out of the client's sight: where its own Tank last said it was.
		local heard = E.heard_place ~= nil and E.heard_place(r.target) or nil
		local d = heard and E.metres_to(heard)
		if d ~= nil and d > reach + 3 then
			if d > 150 and travel(heard, "after " .. tostring(r.target)) then
				return
			end
			walk(heard, reach, interrupt_nav)
			return
		end
		task.sleep(500)
		return
	end
	local d = o:distance()
	if d == nil or d <= reach then
		-- Caught up: the way behind is walked no more.
		crumbs = {}
		task.sleep(250)
		return
	end
	if S.get("FollowAroundCorners") then
		-- The places reached are dropped; the next is walked to, the leader's own way.
		local mx, my = E.global_of(game.player.position)
		while crumbs[1] ~= nil and mx ~= nil and math.sqrt((crumbs[1].x - mx) ^ 2 + (crumbs[1].y - my) ^ 2) <= CRUMB do
			table.remove(crumbs, 1)
		end
		local next_place = crumbs[1]
		if next_place ~= nil then
			local ok, why = walk(next_place.place, CRUMB / 2, interrupt_nav)
			if not ok and why ~= "stopped" then
				-- A place the follower cannot reach is passed over.
				table.remove(crumbs, 1)
				E.logk("Timers", "following %s: %s", tostring(o.name), tostring(why))
			end
			return
		end
	end
	local ok, why = follow_leader(o, reach, r)
	if not ok and why ~= "stopped" then
		E.logk("Timers", "following %s: %s", tostring(o.name), tostring(why))
		task.sleep(500)
	end
end

-- How near a waypoint out of sight the character comes, on the last leg of the client's route to
-- it, before the route on to the next waypoint out of sight is asked for, metres: far enough for
-- the answer to come before it arrives, near enough that the route from there passes it.
local AHEAD_METRES = 8

-- The waypoint route `r` runs to after waypoint `at`, as its step will take it, or nil past the
-- end of a route run once.
local function after(r, at)
	local step = r.step or (r.reversed and -1 or 1)
	local nexti = at + step
	if nexti <= #r.points and nexti >= 1 then
		return nexti
	elseif r.kind == "circular" then
		return step > 0 and 1 or #r.points
	elseif r.kind == "linear" then
		return math.max(1, math.min(#r.points, at - step))
	end
	return nil
end

-- Waypoint `at` of route `r`, at `where` and out of sight: walked through the corners of the
-- client's walking route there as one movement, within `reach` of each, until `interrupt()` says
-- something more pressing has come up. On the last leg the route on to the next waypoint, where
-- that is out of sight too, is asked for, so the walk there runs on from this one without a stop;
-- `ahead` is such a route asked for on the way here, taken where it is one straight leg or its
-- first corner is in sight. A route with a closed door on it, or one the client cannot plan whole,
-- is walked as the client's journey instead. Answers as `walk` does, or as `route_walk` for a
-- journey.
local function round_to_waypoint(r, at, where, reach, interrupt, ahead, hazard)
	local ok, path = false, nil
	if not hazard and ahead ~= nil and ahead.at == at then
		ok, path = pawait(ahead.path)
		ok = ok and (#path.points == 2 or (#path.points > 2 and nav.sight(path.points[2]) ~= false))
	end
	if not ok then
		ok, path = pawait(nav.path(in_dungeon(where)))
	end
	if r.dungeon then
		-- The straight line after a chase may cross a ledge or a portal even
		-- though the actual walk through the intervening rooms is safe.
		if hazard and hazard ~= "unknown" and (not ok or path.complete == false or #path.points <= 2) then
			return false, hazard
		end
		if ok then
			local a = game.player.position
			for i = 2, #path.points do
				local b = in_dungeon(path.points[i])
				local danger = patrol.hazard(r, a, b)
				if danger and danger ~= "unknown" then return false, danger end
				a = b
				if i % 12 == 0 then task.sleep(0) end
			end
			if E.route ~= r or at ~= r.at or not E.active_run() then return false, "stopped" end
		end
	end
	if not ok or #path.doors > 0 or path.complete == false or not host.has("nav.journey") then
		return route_walk(where, function()
			local d = E.metres_to(where)
			return d ~= nil and d <= reach
		end, interrupt)
	end
	local corners = {}
	for i = 2, #path.points do
		table.insert(corners, path.points[i])
	end
	if #corners == 0 then
		return true
	end
	if r.dungeon then
		-- A complete path covers rooms beyond the character's sight. Check
		-- each leg again at the corner once its collision has loaded.
		return walk(where, reach, interrupt, corners, function(k)
			local next_corner = corners[k + 1]
			if next_corner then
				local danger = patrol.hazard(r, game.player.position, in_dungeon(next_corner))
				if danger and danger ~= "unknown" then nav.stop() end
			end
		end)
	end
	local nexti = after(r, at)
	local q = nexti ~= nil and r.points[nexti] or nil
	if q == nil or q.kind ~= "point" or q.position == nil
		or nav.sight(in_dungeon(q.position), in_dungeon(where)) ~= false then
		return walk(where, reach, interrupt, corners)
	end
	local last_leg = #corners == 1
	local watch = task.every(50, function()
		local d = E.metres_to(where)
		if last_leg and r.ahead == nil and d ~= nil and d <= AHEAD_METRES then
			r.ahead = { at = nexti, path = nav.path(in_dungeon(q.position)) }
		end
	end)
	local walked, why = walk(where, reach, interrupt, corners, function(k)
		last_leg = k >= #corners - 1
	end)
	task.cancel(watch)
	return walked, why
end

local stuck_route, stuck_at, stuck_count = nil, nil, 0
local function reroute(r, at, guarded)
	local function active()
		return E.running and not E.paused and loop == coroutine.running() and E.route == r and r.at == at
			and patrol.block(game.player.position) == r.dungeon
	end
	if not active() then return end
	nav.stop()
	local next_route = r.rooms and patrol.avoid(r, game.player.position, r.points[at].position.cell, active)
	if not active() then return end
	if next_route then
		if guarded then
			E.note("patrol: avoiding %s near waypoint %d", guarded, at)
		else
			E.note("patrol: avoiding blocked passage to waypoint %d", at)
		end
		E.route_name, E.route_edited = string.format("Patrol %04X", r.dungeon), true
		E.set_route(next_route, E.route_name)
		next_route.at = 1
		return true
	elseif not guarded then
		-- No way round from here: skip the waypoint and go on with the patrol, as a route outside
		-- does. Only after several in a row with nothing reached between does it stay put.
		local nexti = after(r, at)
		E.reroute_fails = (E.reroute_fails or 0) + 1
		if nexti and nexti ~= at and E.reroute_fails <= 5 then
			E.note("patrol: no way round to waypoint %d; skipping it", at)
			r.at = nexti
			return
		end
		E.route_done = true
		E.note("patrol: no other way through, staying here")
	end
end

-- The most waypoints run as one movement.
local STRETCH = 64
-- Whether the step just made reached a plain waypoint with another place to run on to: the next
-- is made at the next frame, while the run is still held for it.
local rolling = false
local function nav_step()
	local r = E.route
	if r.kind == "follow" then
		follow_step(r)
		return
	end
	if r.remap and r.rooms and not r.modified and patrol.block(game.player.position) == r.dungeon then
		if not E.hunt_scan then E.begin_mapping(game.player.position, r.dungeon, r) end
		return
	end
	if r.wait_until then
		if r.lap_kills == E.tally.kills and os.clock() < r.wait_until and not r.modified then
			set_state("Waiting for enemies")
			task.sleep(250)
			return
		end
		r.wait_until, r.wait_reason = nil, nil
	end
	set_state("Navigating")
	E.leg_started = os.clock()
	E.retreat.resume()
	if r.at == nil then
		r.at = E.nearest_point() or 1
		E.note("route: starting at waypoint %d of %d%s", r.at, #r.points, r.reversed and ", reversed" or "")
	end
	-- Run too far off its route, the macro turns navigation off (VTank's NavFarStopRange).
	local far = E.route_distance(S.metres("NavFarStopRange"))
	if far ~= nil and far > S.metres("NavFarStopRange") then
		S.set("EnableNav", false, false)
		E.note("route: %d m from the route, further than NavFarStopRange: navigation off", math.floor(far))
		return
	end
	local at = r.at
	local p = r.points[at]
	local done = false
	-- The route set again (a meta entering its state anew) or started over (a death, a vendor
	-- trip's end) while this step waited: the next step takes it up from its nearest waypoint.
	local function started_over()
		return not E.running or E.paused or loop ~= coroutine.running() or E.route ~= r or r.at ~= at
	end
	if p.kind == "pause" then
		task.sleep(p.ms or 0)
		done = true
	elseif p.kind == "recall" then
		E.note("route: recalling (spell %d)", p.spell or 0)
		pawait(magic.cast(p.spell))
		done = true
	elseif p.position ~= nil then
		local guard = E.retreat.in_path(E)
		if guard then
			if not r.guard or r.guard.id ~= guard.id or r.guard.at ~= at then
				r.guard = { id = guard.id, at = at }
				E.note("patrol: keeping clear of %s near waypoint %d", guard.name, at)
				if E.retreat.escape(E, set_state, true) or started_over() then return end
				if r.rooms and (guard:distance() or 0) >= 10 and p.position.cell ~= game.player.position.cell then
					if reroute(r, at, guard.name) or started_over() then return end
				end
			end
			set_state("Keeping clear")
			task.sleep(500)
			return
		end
		r.guard = nil
		local hazard = patrol.hazard(r, game.player.position, p.position)
		if hazard == "busy" then return end
		if hazard == "unknown" and not journeys_walk() then hazard = nil end
		if hazard and not journeys_walk() then
			E.tally.skipped = E.tally.skipped + 1
			reroute(r, at)
			return
		end
		-- The route on to this waypoint, asked for on the way to the last: taken here, or let go.
		local ahead = r.ahead
		r.ahead = nil
		local locked = open_door_across(p.position)
		if started_over() then return end
		-- A mapped dungeon has other ways round a door that will not open: take one at once
		-- rather than walk into the door until the stuck recovery gives up.
		if locked and r.dungeon and r.rooms then
			E.tally.skipped = E.tally.skipped + 1
			reroute(r, at)
			return
		end
		local reach = p.tight and 0.7 or math.max(S.metres("NavCloseStopRange"), 2)
		local ok, why
		local straight = not hazard and straight_to(p.position)
		if straight and p.tight then
			-- Stop on each checked corner. Running through with the normal
			-- waypoint tolerance could clip the trigger on a turn.
			ok, why = walk(p.position, reach, interrupt_nav, true)
			if ok then
				-- A completed move holds forward briefly for the next leg.
				nav.stop()
				task.sleep(0)
			end
		elseif straight and p.kind == "point" and host.has("nav.journey") then
			-- In a straight line of sight: the plain waypoints from here on, as far as the next
			-- with something to do, the route's end or its turn, are run through as one movement.
			-- It is broken off where the next leg is out of sight or has a closed door across it
			-- (to be walked as below), or the route changed.
			local step = r.step or (r.reversed and -1 or 1)
			local indices, places = { at }, { p.position }
			while #indices < STRETCH do
				local q = r.points[indices[#indices] + step]
				if q == nil or q.tight or q.kind ~= "point" or q.position == nil then
					break
				end
				table.insert(indices, indices[#indices] + step)
				table.insert(places, q.position)
			end
			if #indices > 1 then
				E.note("route: running through waypoints %d to %d", indices[1], indices[#indices])
			end
			local cut = false
			ok, why = walk(p.position, reach, interrupt_nav, places, function(k)
				if cut or k >= #places then
					return
				end
				E.tally.waypoints = E.tally.waypoints + 1
				patrol.reached(r, indices[k])
				stuck_at, stuck_count = nil, 0
				r.at = indices[k + 1]
				at = r.at
				if E.route ~= r or door_across(places[k + 1]) ~= nil or not straight_to(places[k + 1])
					or E.retreat.in_path(E) or patrol.hazard(r, game.player.position, places[k + 1]) then
					cut = true
					nav.stop()
				end
			end)
			if cut or started_over() then
				return
			end
			if ok then
				at = indices[#indices]
				r.at = at
				p = r.points[at]
			end
		elseif straight then
			-- In a straight line of sight (VTank's leg): walked straight at it.
			ok, why = walk(p.position, reach, interrupt_nav, true)
		else
			-- Round a corner or behind a wall: along the client's route there from the start,
			-- round the corner and through the doors on the way.
			if r.planned_note ~= at then
				r.planned_note = at
				if hazard and hazard ~= "unknown" then
					E.note("patrol: looking for a way around a %s to waypoint %d", hazard, at)
				else
					E.note("route: waypoint %d is out of sight; walking the client's route to it", at)
				end
			end
			ok, why = round_to_waypoint(r, at, p.position, reach, interrupt_nav, ahead, hazard)
			if started_over() then
				return
			end
			if not ok and why == "busy" then
				return
			elseif not ok and (why == "portal" or why == "drop" or why == "trap") then
				local via = patrol.via(r, game.player.position, p.position.cell, CORNER)
				if started_over() then return end
				local danger = via and patrol.hazard(r, game.player.position, via)
				if danger == "busy" then return end
				if not via or (danger and danger ~= "unknown") or not straight_to(via) then
					E.tally.skipped = E.tally.skipped + 1
					reroute(r, at)
					return
				end
				-- Keep the original waypoint until the character actually reaches it.
				open_door_across(via)
				if started_over() then return end
				ok, why = walk(via, CORNER, interrupt_nav, true)
				if ok then
					stuck_at, stuck_count = nil, 0
					return
				end
			elseif not ok and hazard and why == "walking" then
				-- Check what is still in the way from the new position.
				return
			elseif not ok and why == "walking" then
				-- Short of it: what is left is walked straight, as a leg is.
				ok, why = walk(p.position, reach, interrupt_nav, true)
			elseif not ok and r.dungeon and r.rooms and string.find(tostring(why), "^door_shut") then
				E.note("route: waypoint %d is behind a door that will not open; going round", at)
				E.tally.skipped = E.tally.skipped + 1
				reroute(r, at)
				return
			elseif not ok and not hazard and why ~= "stopped" then
				E.note("route: no walking route to waypoint %d (%s); straight at it", at, tostring(why))
				ok, why = walk(p.position, reach, interrupt_nav, true)
			end
		end
		if started_over() then
			return
		end
		if ok then
			stuck_at, stuck_count, E.reroute_fails = nil, 0, 0
			if p.kind ~= "point" then
				-- What is done at it is done standing.
				nav.stop()
				task.sleep(0)
			end
			done = at_waypoint(r, p)
		elseif why == "stuck" or why == "timeout" or string.find(tostring(why), "^door_shut") then
			-- A door the leg could not open is a way to find round, as being stuck is.
			if stuck_route ~= r or stuck_at ~= at then
				stuck_route, stuck_at, stuck_count = r, at, 0
			end
			stuck_count = stuck_count + 1
			if stuck_count > S.get("StuckTries") then
				E.tally.skipped = E.tally.skipped + 1
				if r.dungeon then
					stuck_route, stuck_at, stuck_count = nil, nil, 0
					reroute(r, at)
					return
				end
				E.note("route: skipping waypoint %d (stuck %d times)", at, stuck_count - 1)
				stuck_at, stuck_count = nil, 0
				done = true
			elseif r.dungeon then
				-- The scan covers this dungeon only. Stay here for the retry.
				E.retreat.unstick(E)
			else
				-- A journey finds a way round what stopped the straight walk; backing off is the
				-- fallback.
				E.tally.stuck = E.tally.stuck + 1
				local found = travel(p.position, string.format("round to waypoint %d", at))
				if found then
					done = true
					stuck_at, stuck_count = nil, 0
				else
					E.retreat.unstick(E)
				end
			end
		elseif why ~= "stopped" then
			E.note("route: waypoint %d: %s", at, tostring(why))
			task.sleep(1000)
		end
	else
		done = true
	end
	if started_over() then
		return
	end
	if done then
		E.tally.waypoints = E.tally.waypoints + 1
		patrol.reached(r, r.at)
		-- The way the route is run: from first to last, or reversed (VTank's reverse route, which
		-- runs the points the other way without changing their order).
		local step = r.step or (r.reversed and -1 or 1)
		local nexti = r.at + step
		if nexti > #r.points or nexti < 1 then
			if r.kind == "circular" then
				if r.trap_blocked and not r.modified then
					-- When a trigger cuts the patrol short, leave time for
					-- respawns after a whole lap with nothing to fight.
					if r.lap_kills == E.tally.kills then
						r.wait_until = os.clock() + 45
						r.wait_reason = "Buff loss blocks part of patrol. /tank traps"
						nav.stop()
						if not r.warned then
							E.note("patrol: %s", r.wait_reason)
							r.warned = true
						end
					end
					r.lap_kills = E.tally.kills
				end
				nexti = step > 0 and 1 or #r.points
			elseif r.kind == "linear" then
				step = -step
				nexti = math.max(1, math.min(#r.points, r.at + step))
			else
				E.note("route: finished")
				E.route_done = true
				return
			end
		end
		r.step = step
		r.at = nexti
		local ahead = r.points[nexti]
		rolling = not r.wait_until and p.kind == "point" and ahead.position ~= nil
			and ahead.kind ~= "pause" and ahead.kind ~= "recall"
	end
end

---------------------------------------------------------------------------------------------------
-- The vendor trip: to the vendor, trading there by profile, and back (see vendor.lua).

-- The trip under way: { stage = "going" | "trading" | "returning", vendor, back, tries, full }:
-- `back` the place it left, `full` when a full pack sent it.
E.trip = nil

-- How near the vendor the character walks before using it, metres; how far it looks for the
-- vendor, metres; and how near it is to be walked to and used (the server's own approach walking
-- the character the last of the way), metres.
local VENDOR_REACH, VENDOR_SEEN, VENDOR_USE = 3, 60, 30

-- The vendor's object, when the client knows it (by its id, else the nearest of its name).
local function vendor_object(v)
	local shop = v.id and game.world:get(v.id)
	if shop and shop.class == "Vendor" and shop.name == v.name then return shop end
	if v.place and (E.return_distance(v.place) or math.huge) > VENDOR_SEEN then return nil end
	return game.world:first({ class = "Vendor", name = v.name, within = VENDOR_SEEN, sort = "distance" })
end

-- Metres from the character to `place`, or nil.
local function metres_to(place)
	local ax, ay = E.global_of(game.player.position)
	local bx, by = E.global_of(place)
	if ax == nil or bx == nil then
		return nil
	end
	return math.sqrt((bx - ax) ^ 2 + (by - ay) ^ 2)
end
E.metres_to = metres_to

-- A point outdoors and a dungeon can share coordinates. Return to the same
-- side of the portal and the same floor where the trip started.
function E.return_distance(place)
	local here = game.player.position
	if not here or not place or patrol.block(here) ~= patrol.block(place) then return nil end
	local d = metres_to(place)
	if not d or not patrol.block(place) then return d end
	local dz = (here.z or 0) - (place.z or 0)
	if math.abs(dz) > 3 then return nil end
	return math.sqrt(d * d + dz * dz)
end

-- Start the vendor trip, `why` for the log: to the vendor the macro was given, else to the
-- current route's first vendor waypoint's. Answers the line to tell.
function E.vendor_trip(why, stock)
	if E.trip ~= nil then
		return "the vendor trip is under way"
	end
	local t = vendors.plan(E, stock)
	if not t then
		return "no vendor: select one and set it on the Vendor page (/tank vendor set)"
	end
	local p = game.player.position
	t.back = p and { cell = p.cell, x = p.x, y = p.y, z = p.z } or nil
	local v = t.vendor
	t.route, E.trip, E.vendor_reason = E.route, t, nil
	E.trips.shop(t, stock and "restocking" or "on the way")
	if t.unassigned then
		E.vendor_reason = "no supply shop for " .. t.unassigned
		E.trips.shop(t, E.vendor_reason, true)
		E.note("vendor: %s", E.vendor_reason)
	end
	-- A command can arrive partway through the other trip's walk home.
	if E.btrip then E.trip.back = E.btrip.back end
	E.tally.trips = (E.tally.trips or 0) + 1
	local seen = vendor_object(v)
	local d = seen and seen:distance() or (v.place and metres_to(v.place))
	E.note("vendor trip to %s (%s)%s", v.name, why, d and d < 5000 and string.format(", %d m away", math.floor(d)) or "")
	return "going to " .. v.name
end

-- Keep the current leg after a return or while the buffbot still
-- has the same journey home to make.
local function end_trip(why, onward)
	local t = E.trip
	E.trip = nil
	if t ~= nil and t.full then
		E.full_trip_done = true
	end
	local back = t and t.back and E.return_distance(t.back)
	if E.route and (not t or t.route ~= E.route or (not onward and (not back or back > 10))) then
		E.route.at = nil
	end
	if t then E.trips.shop(t, why, why == E.vendor_reason) end
	E.note("vendor trip: %s", why)
	if E.trip_only then
		E.stop("the vendor trip is done")
	end
end

-- To `place` by a journey, else (without journeys) on foot. Answers ok, why.
local function go_to(place, why)
	local ok, r = travel(place, why)
	if ok or r ~= "no journeys" then
		return ok, r
	end
	return walk(place, VENDOR_REACH)
end

-- One step of the trip. Bound both path and interaction failures. A merchant
-- can disappear between arrival and use, including when the shop is indoors.
local function trip_step()
	local t = E.trip
	set_state("Vendor trip")
	local function active()
		return E.trip == t and E.active_run() and not dead_at
	end
	local function report(why)
		E.trips.shop(t, why, true)
		E.vendor_reason = t.vendor.name .. ": " .. why
		E.note("vendor trip: %s", E.vendor_reason)
	end
	local function advance()
		if not vendors.next_stop(t) then return false end
		E.trips.shop(t, "on the way")
		E.note("vendor: next stop %d/%d: %s", t.at, #t.stops, t.vendor.name)
		return true
	end
	local function back(why)
		if why then report(why) end
		t.stage, t.tries, t.action = "returning", 0, nil
		if t.empty then
			local exhausted = t.exhausted
			t.empty, t.exhausted = nil, nil
			E.pause(string.format("%s, refill failed at %s", exhausted, t.vendor.name))
		end
	end
	-- A missing shop should not strand an archer without ammunition.
	-- Keep surplus in cash and skip ahead only with the shop closed.
	local function unavailable(why)
		if vendor.info() or not vendors.unchanged(t) then
			back(why)
			return
		end
		report(why)
		t.short = true
		if not advance() then back() end
	end
	local function retry(why)
		t.tries = t.tries + 1
		if t.tries >= 3 then
			unavailable(why)
		else
			E.trips.shop(t, why .. " (try " .. t.tries .. "/3)", true)
			E.note("vendor: %s: %s (try %d/3)", t.vendor.name, why, t.tries)
			task.sleep(500)
		end
	end
	if t.stage ~= "returning" and not vendors.unchanged(t) then
		back("the settings changed")
		return
	end
	if t.stage == "going" then
		local shop = vendor_object(t.vendor)
		local d = shop and shop:distance()
		local stand_d = t.vendor.stand and E.return_distance(t.vendor.stand)
		if d and (d <= VENDOR_USE or (stand_d and stand_d <= 10) or t.progress) then
			-- Walk from the saved spot, even when it was across the square.
			-- A server can walk the character the last few meters to a counter.
			if not t.distance or d < t.distance - 0.5 then t.distance, t.progress = d, os.clock() end
			local ok, why = approach(shop, VENDOR_REACH)
			if not active() then return end
			if why == "stuck" then
				E.tally.stuck = E.tally.stuck + 1
				E.note("stuck: asking %s to trade from here", shop.name)
			end
			if ok or (why ~= "walking" and why ~= "stopped") then
				t.stage = "trading"
			elseif os.clock() - t.progress > 15 then
				t.progress = os.clock()
				retry("no progress toward the counter")
			end
			return
		end
		local where = t.vendor.stand or t.vendor.place
		if not where then
			unavailable("not in sight and no location saved")
			return
		end
		local ok, why = go_to(where, "to " .. t.vendor.name)
		if not active() then return end
		local arrived = vendor_object(t.vendor)
		if not ok or not arrived or not arrived:distance() then
			retry(ok and "not at the saved location" or tostring(why))
		else
			t.progress = os.clock()
		end
	elseif t.stage == "trading" then
		local shop = vendor_object(t.vendor)
		if not shop then
			t.stage = "going"
			retry("the merchant disappeared")
			return
		end
		if not E.can("vendor") then
			back("this world does not allow trading")
			return
		end
		local id = shop.id
		if not vendor.info() then
			t.action = "opening"
			local ok, why = pawait(act.use(id))
			if not active() then return end
			if not (ok and wait_for(function() return not active() or vendor.info() ~= nil end, 5)) then
				retry("shop did not open (" .. tostring(why or "timeout") .. ")")
				return
			end
		end
		if not active() then return end
		local open = vendor.info()
		if not open or open.id ~= id then
			back("a different shop opened")
			return
		end
		local receipt
		if vendors.unchanged(t) then receipt = vendors.trade(E, E.note, t, id) end
		if not active() then return end
		if receipt and #receipt.bought > 0 then
			spells.restock()
			if t.empty then
				-- Any compatible stack will do. A caster may need
				-- both a taper and a scarab before the trip home.
				local filled = {}
				for key, kind in pairs(t.empty) do
					if (receipt.held[key] or 0) > 0 then filled[kind] = true end
				end
				for key, kind in pairs(t.empty) do if filled[kind] then t.empty[key] = nil end end
				if not next(t.empty) then t.empty, t.exhausted = nil, nil end
			end
		end
		open = vendor.info()
		if open and open.id ~= id then
			back("the shop changed")
			return
		end
		if open then
			t.action = "closing"
			local closed, why = pawait(vendor.close())
			if not active() then return end
			if not closed then
				back("could not close the shop (" .. tostring(why) .. ")")
				return
			end
		end
		if not vendors.unchanged(t) then
			back("the settings changed")
			return
		end
		if advance() then return end
		if t.empty then back() return end
		-- Combine errands in town and make just one journey back.
		if E.btrip and not E.trip_only then
			end_trip("on to the buffbot", true)
			return
		end
		local why = not E.trip_only and bb.due(S.get("BuffbotMinutes") * 60) or nil
		if why then
			end_trip("on to the buffbot", true)
			bb.start(why, t.back)
			return
		end
		back()
	else
		local d = t.back and E.return_distance(t.back)
		if not t.back or (d and d <= 10) then
			end_trip("back from " .. t.vendor.name)
			return
		end
		local ok, why = E.return_trip(t, t.vendor.name, VENDOR_REACH)
		if not active() then return end
		d = E.return_distance(t.back)
		if ok and (t.rejoin or d and d <= 10) then
			end_trip(t.rejoin or ("back from " .. t.vendor.name), t.rejoin ~= nil)
		else
			t.tries = t.tries + 1
			if t.tries >= 3 then
				E.vendor_reason = "could not get back (" .. tostring(ok and "too far away" or why) .. ")"
				end_trip(E.vendor_reason)
			end
		end
	end
end

---------------------------------------------------------------------------------------------------
-- The loop

-- What the plugin bar shows for the Tank: running, paused (stopped by a meta, or a domain it may
-- not automate) or idle.
local shown = nil
function E.show_status()
	local s = E.go and "running" or "idle"
	if E.running then
		s = "running"
		if E.paused or next(E.paused_domains) ~= nil then
			s = "paused"
		end
	end
	if s ~= shown and ui.status ~= nil then
		shown = s
		ui.status(s)
	end
	if E.publish_running ~= nil then
		E.publish_running()
	end
end

function E.stop(why)
	if not E.running then
		return
	end
	E.trips.interrupted(E, why == "left the world" and "logged out" or "stopped")
	bb.interrupted()
	E.running, E.hunt_due = false, false
	E.tally.ended_at = os.time()
	if E.hunt_scan then E.hunt_scan, E.scan_status = nil, nil end
	E.paused, E.why_paused, E.target = false, nil, nil
	E.trip, E.trip_only = nil, false
	E.btrip, E.btrip_only, E.backup = nil, false, nil
	E.show_status()
	E.why_stopped = why
	if E.on_stop then
		E.on_stop()
	end
	set_state("Stopped")
	feedback.stop()
	nav.stop()
	E.note("stopped: %s", why)
	E.note("tally: %s", E.tally_text())
	E.save_log()
	-- The weapon put away for spells is taken up again, so the character is left as it was found.
	local weapon = E.put_away
	E.put_away = nil
	if weapon ~= nil and why ~= "left the world" then
		task.spawn(function()
			local ok, err = fight.take_up(game.world:get(weapon.id) or weapon.name)
			E.note(ok and "took up %s again" or "could not take up %s again: %s", weapon.name, tostring(err))
			if ok and E.missile then
				E.ready_ammo()
			end
		end)
	end
end

-- Pause the run (VTank's Run Macro turned off): the macro does nothing until it is resumed, and
-- keeps what the run knows (its tally, the route's place, the monsters left alone, the corpses to
-- loot, a force buff under way), as VTank's switch works as a pause.
function E.pause(why)
	if not E.running or E.paused then
		return
	end
	E.trips.interrupted(E, "paused")
	E.paused, E.why_paused = true, why
	E.retreat.clear()
	feedback.stop()
	nav.stop()
	set_state("Paused")
	E.note("paused: %s", why)
	E.show_status()
end

-- Resume a paused run where it left off; answers false when there was none to resume.
function E.resume(why)
	if not E.running or not E.paused then
		return false
	end
	E.paused, E.why_paused, E.backup = false, nil, nil
	spells.restock()
	recharge.forget()
	magic_blocked_until = 0
	E.note("resumed: %s", why)
	E.show_status()
	if E.on_resume then
		E.on_resume()
	end
	return true
end

-- Include town trips, recalls and pauses in the cost of the hunt.
function E.xp_hour(t)
	local elapsed = (t.ended_at or os.time()) - t.started_at
	if t.xp and elapsed >= 60 then return math.floor(t.xp * 3600 / elapsed + 0.5) end
end

function E.tally_text()
	local t = E.tally
	local rate = E.xp_hour(t)
	local earned = t.xp and string.format(", %d XP", t.xp) or ""
	if rate then earned = earned .. string.format(" (%d XP/h)", rate) end
	return string.format(
		"%d kills, %d deaths, %d corpses recovered, %d corpses looted, %d items kept, %d stuck recoveries, %d waypoints skipped, %d waypoints, %d heals, %d recharges, %d rests, %d given up, %d attacks, %d debuffs, %d buffs; %d vendor trips, %d sold; %d buffbot trips, %d buffs from it; %d pyreals; %s; %d free slots; %.1f min",
		t.kills, t.deaths, t.recovered or 0, t.looted, t.kept, t.stuck, t.skipped, t.waypoints, t.heals, t.recharges or 0, t.rests,
		t.given_up, t.swings, t.debuffs or 0, t.buffs or 0, t.trips or 0, t.sold or 0, t.buff_trips or 0, t.buffbot_buffs or 0,
		vendors.coins(), E.vitals_text(), game.inventory.free_slots or -1, ((t.ended_at or os.time()) - t.started_at) / 60) .. earned
end

-- Stopped for good (too many deaths, a corpse given up, a buffbot visit that cannot finish): said in
-- chat and kept for the next login, the run stopped, and with LogOutOnGiveUp the character logged
-- out, rather than left standing.
function E.give_up_for_good(why)
	E.note("stopped for good: %s", why)
	chat.print("[Tank] Stopped: " .. why .. (S.get("LogOutOnGiveUp") and ". Logging out." or "."))
	pcall(function() store.character.tank_last_stop = { why = why, at = os.time() } end)
	E.stop(why)
	if S.get("LogOutOnGiveUp") and session.logout then
		task.spawn(function()
			local ok, err = pawait(session.logout())
			if not ok then E.note("could not log out: %s", tostring(err)) end
		end)
	end
end

-- What to do when the pack is full, or the run has died too often: stop, or recall then stop;
-- `for_good`, stopped for good (`E.give_up_for_good`).
local function give_in(why, for_good)
	local spell = S.get("RecallSpell")
	if spell ~= nil and spell > 0 then
		set_state("Recalling")
		E.note("%s: recalling (spell %d)", why, spell)
		feedback.stop()
		nav.stop()
		pawait(combat.set_mode("peace"))
		local ok, err = pawait(magic.cast(spell))
		if not ok then
			E.note("recall failed: %s", tostring(err))
		end
	end
	if for_good then
		E.give_up_for_good(why)
	else
		E.stop(why)
	end
end

-- A place in metres from the world's corner, from a position (cell and offset) or map
-- coordinates. Inside one landblock this holds indoors too, which is how routes name dungeon
-- places.
local function global_of(p)
	if p == nil then
		return nil
	end
	if p.cell ~= nil and p.x ~= nil then
		local bx = bit32.rshift(p.cell, 24)
		local by = bit32.band(bit32.rshift(p.cell, 16), 0xFF)
		return bx * 192 + p.x, by * 192 + p.y, p.z or 0
	end
	if p.ns ~= nil and p.ew ~= nil then
		return (p.ew + 101.9) * 240, (p.ns + 101.9) * 240, p.z or 0
	end
	return nil
end
E.global_of = global_of

-- For a range check, finding any point within range suffices. Most hunts
-- need only the current leg, even on a circuit of hundreds of rooms.
local function route_distance(within)
	local mx, my = global_of(game.player.position)
	if mx == nil or E.route == nil then
		return nil
	end
	local route = E.route
	if within and route.at then
		local p = route.points[route.at]
		local d = p and p.position and metres_to(p.position)
		if d and d <= within then return d end
	end
	local best = nil
	for _, p in ipairs(route.points) do
		local x, y = global_of(p.position)
		if x ~= nil then
			local d = (x - mx) ^ 2 + (y - my) ^ 2
			if within and within >= 0 and d <= within * within then return math.sqrt(d) end
			if best == nil or d < best then
				best = d
			end
		end
	end
	return best and math.sqrt(best)
end
E.route_distance = route_distance

-- The index of the route's waypoint nearest the character (indoors too).
function E.nearest_point()
	local mx, my, mz = global_of(game.player.position)
	if mx == nil or E.route == nil then
		return nil
	end
	local best, best_d = nil, nil
	for i, p in ipairs(E.route.points) do
		local x, y, z = global_of(p.position)
		if x ~= nil then
			local d = (x - mx) ^ 2 + (y - my) ^ 2 + (z - mz) ^ 2
			if best_d == nil or d < best_d then
				best, best_d = i, d
			end
		end
	end
	return best
end

local function in_portal_space()
	local info = session.info()
	return info ~= nil and info.portal_space == true
end

-- In a mapped dungeon the patrol can walk the last leg while fighting.
-- Stop the journey before leading newly spawned monsters back to
-- the old waypoint. Keep exact returns for edited routes and standalone errands.
function E.return_trip(t, name, reach)
	local r = t.route
	local interrupt
	if r and r.rooms and not r.modified and r == E.route and r.dungeon and patrol.block(t.back) == r.dungeon
		and not E.trip_only and not E.btrip_only then
		interrupt = function()
			if t.rejoin then return true end
			if not E.running or E.paused or E.corpse or E.hunt_due or E.route ~= r or r.modified or E.route_done
				or t.stage ~= "returning" or (E.btrip ~= t and E.trip ~= t) or not S.get("EnableNav")
				or patrol.block(game.player.position) ~= r.dungeon or in_portal_space() then return false end
			if r.traps and #r.traps > 0 then
				t.rejoin, r.remap = "resuming patrol away from traps", true
				return true
			end
			if S.get("EnableCombat") and not E.disarmed and E.can("combat")
				and E.choose_target(E.defense_range(), true, nil, true) then
				t.rejoin = "resuming patrol near enemies"
				return true
			end
			return false
		end
	end
	if interrupt and interrupt() then return true end
	local ok, why = travel(t.back, "back from " .. name, nil, interrupt)
	if not ok and why == "no journeys" then
		ok, why = walk(t.back, reach, interrupt)
	end
	return ok or t.rejoin ~= nil, why
end

function E.begin_mapping(here, block, replacing)
	local scan = { owner = loop, hunt = E.hunt, traps = replacing and replacing.traps }
	E.destination_error = nil
	E.hunt_scan = scan
	E.scan_status = "Mapping dungeon"
	-- The fighting loop keeps reacting while a cold data store reads the rooms.
	-- An old scan cannot replace a new route, even after stopping and restarting.
	local function active()
		return E.hunt_scan == scan and E.running and scan.owner == loop
			and E.route == replacing and E.hunt == scan.hunt and S.get("EnableNav")
			and (not replacing and S.get("AutoPatrol")
				or replacing and not replacing.modified and replacing.traps == scan.traps)
			and patrol.block(game.player.position) == block
	end
	task.spawn(function()
		task.sleep(0)
		local ok, route, why = pcall(patrol.plan, here, active, function(n)
			if active() then
				E.scan_status = string.format("Mapping dungeon • %d cells", n)
				E.on_state()
			end
		end, replacing and replacing.covered)
		if E.hunt_scan ~= scan then return end
		local ready = active()
		E.hunt_scan, E.scan_status = nil, nil
		E.on_state()
		if not ready then return end
		if replacing then replacing.remap = nil end
		if ok and route then
			E.route_name, E.route_edited = string.format("Patrol %04X", block), true
			E.set_route(route, E.route_name)
		else
			if replacing then E.route_done = true end
			E.destination_error = (why or "Dungeon data unavailable.") .. " Hunting here."
			E.note("patrol: %s", E.destination_error)
			if not ok then E.note("Dungeon scan: %s", tostring(route)) end
		end
	end)
end

-- The portal in sight whose name names `want` (a dungeon's name, lowercase), or the only portal
-- in sight; or nil. The objects about a landing arrive a moment after it.
function E.portal_named(want)
	local found
	wait_for(function()
		local all = game.world:find({ class = "Portal", within = 60, sort = "distance", limit = 16 })
		for _, o in ipairs(all) do
			local name = string.lower(o.name or "")
			if o.position and (name == want or string.find(name, want, 1, true)) then
				found = o
				return true
			end
		end
		if #all == 1 and all[1].position then found = all[1] end
		return false
	end, 5)
	return found
end

function E.reached_hunt()
	local want = E.hunt and rawget(E.hunt, "portal_named")
	if want then
		local o = E.portal_named(want)
		if o then
			-- Through it next: the hunt is in the dungeon it leads to.
			E.note("at %s; going in by %s", tostring(E.hunt_name), tostring(o.name))
			E.hunt = { entrance = { id = o.id, name = o.name, from = o.position } }
			E.hunt_due = true
			return
		end
		E.note("no portal to %s in sight; hunting here", want)
	end
	E.note("hunting at %s", tostring(E.hunt_name))
	local here = game.player.position
	local block = patrol.block(here)
	-- Hunting from where the entrance set the character down. The entrance is kept: a portal
	-- used by hand is not one the client's journeys learn, so a journey back into the dungeon
	-- (from the buffbot, a vendor or a death) may know no other way in.
	if here and E.hunt and E.hunt.entrance then
		E.hunt_entrance = block and { entrance = E.hunt.entrance, block = block } or nil
		E.hunt = here
	end
	if block and not E.route and S.get("EnableNav") and S.get("AutoPatrol") then
		E.begin_mapping(here, block)
	end
end

-- Back to the route from afar (further than JourneyToRouteMetres, which a walk does not go): by a
-- journey to the hunting place when there is one (`/tank hunt`; a dungeon's entrance, say, which
-- the route's map coordinates cannot name from outside it), once, else to the route's nearest
-- waypoint; and to the hunting place at once when `/tank hunt` is typed while the macro runs.
-- Three journeys that fail in a row stop the macro. Answers true when it did something.
local far_fails, hunt_tried = 0, false
-- Away from where it fights: out of its corpse's landblock, or far from its route.
function E.away_from_fight()
	local function blk(p) return p and p.cell and bit32.rshift(p.cell, 16) or nil end
	local me = blk(game.player.position)
	if E.corpse then return me ~= nil and me ~= blk(E.corpse.at) end
	if not (S.get("EnableNav") and E.route and not E.route_done) then return false end
	local d = route_distance(S.get("JourneyToRouteMetres"))
	return d ~= nil and d > S.get("JourneyToRouteMetres")
end

function far_step()
	if not E.can("nav") then
		return false
	end
	local d = (S.get("EnableNav") and E.route ~= nil and not E.route_done) and route_distance(S.get("JourneyToRouteMetres")) or nil
	local far = d ~= nil and d > S.get("JourneyToRouteMetres")
	local hunt_now = E.hunt_due and E.hunt ~= nil
	if not hunt_now and not far then
		far_fails, hunt_tried = 0, false
		return false
	end
	set_state("Travelling")
	-- Told to hunt somewhere: there. Far from the route: to the hunting place, else (none, or still
	-- far once there) to the route's nearest waypoint.
	local where, why
	local to_hunt = hunt_now or (E.hunt ~= nil and not hunt_tried)
	if to_hunt then
		where, why = E.hunt, "to " .. tostring(E.hunt_name)
	else
		local p = E.route.points[E.nearest_point() or 1]
		where, why = p and p.position, "back to the route"
	end
	local ok, r = false, "no place to go"
	local here = game.player.position
	local block = hunt_now and patrol.block(here)
	if block and block == patrol.block(where) and (where.drop or (not where.x and here.cell == where.cell)) then
		-- Map from the character's actual room, even while the room data
		-- loads. Keep the original destination for the next trip back.
		ok = true
	elseif where ~= nil then
		ok, r = travel(where, why)
	end
	if not E.running or loop ~= coroutine.running() or E.paused or (hunt_now and where ~= E.hunt) then return true end
	if ok then
		E.hunt_due = false
		if hunt_now then E.reached_hunt() end
		far_fails = 0
		hunt_tried = hunt_tried or to_hunt
		if E.route ~= nil then
			E.route.at = nil
		end
		return true
	end
	far_fails = far_fails + 1
	if far_fails >= 3 then
		if hunt_now then
			E.stop("could not travel to " .. tostring(E.hunt_name) .. ": " .. tostring(r))
		else
			E.stop(string.format("the route is %d m away and no journey reaches it (%s)", math.floor(d or -1), tostring(r)))
		end
	end
	return true
end

local metres3

-- Deaths this close together stop the run: the place, the gear or the settings are wrong for
-- the character, and going back again would only die again. (Fields of E: the file is at its
-- limit of locals.)
E.DEATHS_TOO_OFTEN, E.DEATH_WINDOW, E.recent_deaths = 3, 20 * 60, {}

function E.died()
	E.backup = nil
	E.retreat.clear()
	E.heal_marks, E.last_heal = {}, nil
	local attacker = E.tally.last_attacker
	local guard = feedback.struck_by(attacker) and attacker or nil
	feedback.clear_threats()
	E.tally.deaths = E.tally.deaths + 1
	table.insert(E.recent_deaths, os.time())
	if guard then
		local d = E.danger_of(guard)
		if d.fatal and os.time() - d.fatal < E.DEATH_WINDOW then
			d.unsafe_until = d.fatal + E.DEATH_WINDOW
			E.danger_until = math.max(E.danger_until or 0, d.unsafe_until)
		end
		d.fatal = os.time()
	end
	local killer = guard or (E.target and E.target.name)
	if killer then
		local d = E.danger_of(killer)
		d.deaths = d.deaths + 1
		if d.deaths == 2 then E.note("leaving %s alone unless attacked: it killed the character twice", killer) end
	end
	local p = game.player.position
	E.note("died (%d so far)%s", E.tally.deaths,
		p and string.format(" at %08X (%.1f, %.1f, %.1f)", p.cell or 0, p.x or 0, p.y or 0, p.z or 0) or "")
	dead_at = os.clock()
	E.target = nil
	feedback.stop()
	nav.stop()
	if E.route ~= nil then
		E.route.at = nil
	end
	E.trips.interrupted(E, "died")
	bb.died()
	-- The corpse is where the character fell: gone back to once it is alive again (RecoverCorpse),
	-- unless the game says nothing was left in it.
	if S.get("RecoverCorpse") and p ~= nil then
		recovery.died(E, p, is_ammo, guard)
	end
end

-- What the character wore when it died, back in the pack from its corpse: worn again.
function E.wear_again(ids)
	if ids == nil or #ids == 0 then return end
	local me, held = game.player.id, {}
	for _, it in ipairs(game.world:find({ inventory = true })) do held[it.id] = true end
	for _, id in ipairs(ids) do
		if not E.active_run() then return end
		local it = game.world:get(id)
		if it ~= nil and held[id] and it.wielder ~= me then
			local ok, why = pawait(items.wield(id))
			if not E.active_run() then return end
			E.note(ok and "corpse: wearing %s again" or "corpse: could not wear %s again: %s", tostring(it.name), tostring(why))
		end
	end
end

-- The corpse kept with the character, at login.
function E.load_corpse()
	recovery.load(E)
end

function E.corpse_line(e)
	recovery.message(E, e)
end

-- Meters from the character to `place`, height counted (a dungeon's floors), or nil.
function metres3(place)
	local ax, ay, az = E.global_of(game.player.position)
	local bx, by, bz = E.global_of(place)
	if ax == nil or bx == nil then
		return nil
	end
	return math.sqrt((bx - ax) ^ 2 + (by - ay) ^ 2 + ((bz or 0) - (az or 0)) ^ 2)
end

-- One step of the recovery: to the corpse, then everything in it taken.
local function recover_step()
	local c = E.corpse
	set_state("Recovering the corpse")
	if os.time() - (c.died or os.time()) > recovery.TIMEOUT then
		E.note("corpse: given up after %d min", math.floor(recovery.TIMEOUT / 60))
		recovery.advance(E, c)
		E.corpse_lost = E.corpse_lost or string.format("gave up the corpse after %d min", math.floor(recovery.TIMEOUT / 60))
		return
	end
	local o = recovery.find(E, c)
	-- The body can already be in sight when a group moves over it.
	-- Check while walking, before the character is in melee range.
	local function defend_recovery()
		if dead_at or not E.running or E.paused or c ~= E.corpse then return true end
		local guard, crowd = recovery.risk(E, c, o)
		if guard or crowd then return true end
		return not E.disarmed and S.get("EnableCombat")
			and E.can("combat") and E.choose_target(E.defense_range(), true, nil, true) ~= nil
	end
	local function unsafe()
		local guard, crowd, blocked = recovery.risk(E, c, o)
		if not guard and not crowd then
			c.crowd_since, c.crowd_said = nil, nil
			return false
		end
		c.crowd_since = c.crowd_since or os.clock()
		if os.clock() - c.crowd_since > 180 then
			give_in(guard and (guard .. " still blocks recovery")
				or blocked and string.format("%d monsters still block recovery", crowd)
				or string.format("the corpse lies among %d monsters", crowd), true)
			return true
		end
		if not c.crowd_said then
			if guard then
				E.note("corpse: waiting for %s to move away", guard)
			elseif blocked then
				E.note("corpse: %d monsters block the way; waiting for them to move", crowd)
			else
				E.note("corpse: %d monsters stand over it; waiting for them to thin", crowd)
			end
			c.crowd_said = true
		end
		if not E.retreat.escape(E, set_state, true) then
			set_state("Waiting by the corpse")
			task.sleep(1000)
		end
		return true
	end
	if unsafe() then return end
	if o == nil then
		-- Where the character fell, in three dimensions: in a dungeon a corpse a floor below is not
		-- seen from above.
		local d = metres3(c.at)
		if d ~= nil and d <= 3 then
			-- At the place, and no corpse of its name: looked for a moment, then given up.
			c.missing = (c.missing or 0) + 1
			if c.missing >= 10 then
				E.note("corpse: not where the character fell")
				recovery.advance(E, c)
				E.corpse_lost = E.corpse_lost or "the corpse was not where the character fell"
			else
				task.sleep(1000)
			end
			return
		end
		local me = game.player.position
		local block = function(p)
			return p and p.cell and bit32.rshift(p.cell, 16) or nil
		end
		local ok, why
		if block(me) ~= nil and block(me) == block(c.at) then
			-- In the corpse's landblock (its dungeon): walked to, a corner at a time, stopping for
			-- each monster that comes near, as the hunt walks: the monsters that killed the
			-- character are likely still there.
			ok, why = route_walk(c.at, function()
				local dd = metres3(c.at)
				return recovery.find(E, c) ~= nil or (dd ~= nil and dd <= 3)
			end, defend_recovery)
			if not ok and (why == "walking" or why == "stopped") then
				return
			end
		else
			-- Elsewhere: a journey (through portals, by recalls), stopped once the character is in
			-- the corpse's landblock, from where it walks on as above.
			local watch = task.every(250, function()
				if block(game.player.position) == block(c.at) then
					nav.stop()
				end
			end)
			ok, why = travel(c.at, "back to the corpse")
			task.cancel(watch)
			if not ok and type(why) == "string" and string.find(why, "needs the player", 1, true) then
				-- The way back leaves the Training Academy, and the player has not agreed: no
				-- try will do better.
				E.note("corpse: the way back %s (LeaveAcademy lets it); given up", why)
				recovery.advance(E, c)
				E.corpse_lost = E.corpse_lost or "gave up the corpse: the way back leaves the Training Academy"
				return
			end
			if not ok and why == "no journeys" then
				ok, why = walk(c.at, 3, defend_recovery)
			end
			if not ok and block(game.player.position) == block(c.at) then
				return
			end
		end
		if not ok then
			c.tries = c.tries + 1
			if c.tries >= 3 then
				E.note("corpse: could not get to it (%s)", tostring(why))
				recovery.advance(E, c)
			end
		end
		return
	end
	local ok, why = approach(o, math.max(S.metres("CorpseApproachRange-Min"), 1), defend_recovery)
	if not ok then
		if why ~= "walking" and why ~= "stopped" then
			if why == "stuck" then E.retreat.unstick(E) end
			if not E.active_run() or E.corpse ~= c then return end
			c.tries = c.tries + 1
			if c.tries >= 3 then
				E.note("corpse: could not reach it (%s)", tostring(why))
				recovery.advance(E, c)
			end
		end
		return
	end
	-- The walk can finish before its next check for approaching guards.
	if not E.active_run() or E.corpse ~= c or unsafe() then return end
	-- Hit while taking things back, once the weapons are out of it: fight first, then the rest.
	local began = os.clock()
	if game.inventory.open_container ~= o.id then
		ok, why = pawait(act.use(o.id))
		if not (ok and wait_for(function()
			return game.inventory.open_container == o.id
		end, 3)) then
			c.tries = c.tries + 1
			E.note("corpse: did not open (%s)", tostring(why))
			if c.tries >= 3 then
				recovery.advance(E, c)
			end
			return
		end
	end
	if dead_at or E.corpse ~= c or not E.active_run() then return end
	recovery.opened(E, c, o.id)
	local again = take_from(o, { items = c.items, everything = true, stop = function()
		if dead_at or E.corpse ~= c or not E.active_run() then return true end
		local attacked = (E.hurt_at or -math.huge) > began
		if not attacked then
			local guard, crowd = recovery.risk(E, c, o)
			if not guard and not crowd then return false end
		end
		for _, item in ipairs(game.world:find({ container = o.id })) do
			if item.class == "MeleeWeapon" or item.class == "MissileWeapon" or item.class == "WandStaffOrb" then
				return false
			end
		end
		E.disarmed, c.spare, c.checked_weapon = nil, nil, nil
		if attacked then E.note("corpse: attacked while looting it; fighting first") end
		return true
	end })
	if dead_at or E.corpse ~= c or not E.active_run() then return end
	local left = #game.world:find({ container = o.id })
	if left > 0 then
		-- Keep the saved location for another run if the character has
		-- no room or the server keeps refusing to return an item.
		if not again or game.inventory.free_slots == 0 then
			c.items = {}
			local why = game.inventory.free_slots == 0 and "pack full" or "pickup failed"
			E.stop(string.format("corpse: %s, %d left inside", why, left))
		end
		return
	end
	E.tally.recovered = (E.tally.recovered or 0) + 1
	E.note("corpse: recovered")
	recovery.advance(E, c, o.id)
	E.wear_again(c.worn)
	if E.disarmed and E.corpse and E.active_run() and not dead_at then E.arm() end
end

-- One decision and one step.
-- What the macro does without a click of the player's needs, per domain, a world that allows the
-- domain without a gesture. A domain the world does not allow so is paused, and said once why; it
-- resumes on its own once allowed. (Within the 30 s after the player's own /tank start the
-- player's gesture covers every domain the world allows at all.)
local paused = {}
E.paused_domains = paused
local policy_seen, policy_at = nil, -100

local function rule_of(domain)
	if os.clock() - policy_at > 5 then
		local ok, info = pcall(policy.info)
		policy_seen = ok and info or nil
		policy_at = os.clock()
	end
	return policy_seen and policy_seen.rules and policy_seen.rules[domain] or "allow"
end

-- Why the macro may not do `domain` unattended, or nil when it may.
function E.missing(domain)
	local rule = rule_of(domain)
	if rule == "deny" then
		return string.format("this world does not allow %s automation", domain)
	end
	if rule ~= "allow" then
		return string.format("this world allows %s only with a click of yours", domain)
	end
	return nil
end

function E.can(domain)
	if (permissions.activation() or 0) > 0.5 then
		return true
	end
	local why = E.missing(domain)
	if why == nil then
		if paused[domain] then
			paused[domain] = nil
			E.note("%s resumes: allowed now", domain)
			E.show_status()
		end
		return true
	end
	if not paused[domain] then
		paused[domain] = true
		E.note("%s paused: %s", domain, why)
		E.show_status()
	end
	return false
end

-- The domains the settings use, and what each lacks, said at the start.
function E.check_domains()
	local want = { "heal", "buff" }
	if S.get("EnableCombat") then
		table.insert(want, "combat")
	end
	if S.get("EnableNav") then
		table.insert(want, "nav")
	end
	if S.get("EnableLooting") then
		table.insert(want, "loot")
	end
	if S.get("RandomHelperBuffs") then
		table.insert(want, "support")
	end
	local lacking = {}
	for _, d in ipairs(want) do
		local why = E.missing(d)
		if why ~= nil then
			table.insert(lacking, d .. ": " .. why)
		end
	end
	if #lacking > 0 then
		E.note("unattended, these wait (your /tank start covers 30 s): %s", table.concat(lacking, "; "))
	end
end

-- The longest the character moves backward for one fast-cast buff, milliseconds: let go when the
-- cast ends.
local FAST_CAST_MS = 5000

-- Mana Conversion takes less than a spell's mana: the share of it each of the last buffs took.
local paid = {}

local function converts_mana()
	for _, sk in ipairs(game.player.skills or {}) do
		if sk.name == "Mana Conversion" then
			return sk.training ~= "untrained"
		end
	end
	return false
end

-- The share of a spell's mana to allow for: the largest the last buffs took, or all of it until
-- a few have been seen.
local function mana_share()
	if #paid < 3 then return 1 end
	local most = 0.25
	for _, s in ipairs(paid) do
		most = math.max(most, s)
	end
	return math.min(most, 1)
end

-- One buff step for `wanted` (a buff `buffs.needed` answered): into magic stance, the mana cycle
-- when there is too little for it, then the cast. Answers true when it did something.
local function buff_step(wanted, on_route)
	if wanted == nil or not E.can("buff") or not (game.player.combat_mode == 8 or E.can("combat")) then
		return false
	end
	-- Too little mana for the buff: the mana cycle first. Stamina to Mana while there is the
	-- stamina for it, else Revitalize (stamina back for mana) while there is the mana for that.
	local mana = game.player.mana
	local share_paid = mana_share()
	local need = math.ceil((wanted.spell.mana or 0) * share_paid) + 5
	-- A new character may only have the spell's base cost. At full mana let
	-- the server decide what the spell costs after mana conversion.
	if mana and mana.max then need = math.min(need, mana.max) end
	if on_route and mana and mana.current < need then return false end
	if not E.ready_magic() or not E.active_run() then return false end
	set_state("Buffing")
	-- Refill while there is still the mana to do it: a Revitalize and a Stamina to Mana are
	-- held back from the buffs.
	local keep = need
	if not on_route and mana and mana.max then
		local refill = math.ceil((recharge.cost("stamina") + recharge.cost("mana")) * share_paid)
		keep = math.min(need + refill, mana.max)
	end
	if mana ~= nil and mana.current ~= nil and mana.current < keep then
		local tried = false
		local stam = share("stamina") or 0
		local order = stam < 0.4 and { "stamina", "mana" } or { "mana" }
		for _, vital in ipairs(order) do
			local ok, line = recharge.step(vital, "magic", false)
			if line ~= nil then
				tried = true
				E.note("%s (for %s, %d mana wanted)", line, wanted.spell.name, need)
				if ok then
					E.tally.recharges = (E.tally.recharges or 0) + 1
					return true
				end
			end
		end
		-- Neither: a rest gets it back.
		if mana.current < need then
			rest_step(need)
			return true
		end
		-- A fizzle is tried again before the buff spends what is left.
		if tried then return true end
	end
	-- Fast-cast buffs (VTank's): the character moves backward while it casts, which casts sooner.
	local backing = S.get("FastCastBuffs") and E.can("nav") and nav.motion("backward", FAST_CAST_MS) or nil
	local before = game.player.mana and game.player.mana.current
	local ok, line = buffs.cast(wanted)
	local after = game.player.mana and game.player.mana.current
	local base = wanted.spell.mana or 0
	if ok and base > 0 and before and after and after < before and converts_mana() then
		table.insert(paid, (before - after) / base)
		if #paid > 10 then table.remove(paid, 1) end
	elseif not ok and string.find(line, "too little mana", 1, true) then
		paid = {}
	end
	recharge.other_cast()
	if backing ~= nil then
		nav.stop()
	end
	if ok then
		E.tally.buffs = (E.tally.buffs or 0) + 1
	end
	E.logk("SpellCast", "buff: %s", line)
	return true
end

-- The harmful vulnerability of level 7 or more on the character (an element's vulnerability or
-- Imperil), or nil: what VTank dispels.
local function heavy_vuln()
	for _, e in ipairs(game.player.enchantments or {}) do
		local name = e.name or ""
		if e.beneficial == false and (string.find(name, "Vulnerability", 1, true) or string.find(name, "Imperil", 1, true)) then
			local _, level = spells.family(name)
			if level == nil then
				local sp = magic.spell(e.spell)
				level = sp and sp.level
			end
			if (level or 0) >= 7 then
				return e
			end
		end
	end
	return nil
end

-- The dispel items: Gems of Stillness, the dispel potions and gems, Runes of Dispel, Black Potions,
-- by what their names hold.
local DISPEL_WORDS = { "stillness", "dispel", "black potion" }

-- The dispel item in the pack the Consumables list allows, or nil.
local function dispel_item()
	local allowed = recharge.consumables()
	for _, it in ipairs(game.inventory.items()) do
		local n = string.lower(it.name or "")
		if it.wielder == nil and allowed(it.name) then
			for _, w in ipairs(DISPEL_WORDS) do
				if string.find(n, w, 1, true) then
					return it
				end
			end
		end
	end
	return nil
end

-- When a dispel was last tried, so one that does not take is not tried again at once.
local dispel_at = nil
local DISPEL_AGAIN = 3

-- VTank's UseDispelItems and CastDispelSelf: with a vulnerability of level 7 or more on the
-- character, a dispel item is used, else Eradicate Life Magic Self cast. Answers true when it
-- tried one.
local function dispel_step()
	if not S.get("UseDispelItems") and not S.get("CastDispelSelf") then
		return false
	end
	if dispel_at ~= nil and os.clock() - dispel_at < DISPEL_AGAIN then
		return false
	end
	local v = heavy_vuln()
	if v == nil then
		return false
	end
	if S.get("UseDispelItems") then
		local it = dispel_item()
		if it ~= nil then
			dispel_at = os.clock()
			set_state("Dispelling")
			local ok, why = pawait(act.use(it.id))
			E.note(ok and "dispelling %s with %s" or "dispelling %s with %s: %s", tostring(v.name), it.name, tostring(why))
			return true
		end
	end
	if S.get("CastDispelSelf") then
		local s = spells.best(spells.DISPEL)
		if s ~= nil and E.ready_magic() then
			dispel_at = os.clock()
			set_state("Dispelling")
			local ok, why = pawait(magic.cast(s.id, nil, { purpose = "heal" }))
			E.note(ok and "dispelling %s with %s" or "dispelling %s with %s: %s", tostring(v.name), s.name, tostring(why))
			return true
		end
	end
	return false
end

-- VTank's RandomHelperBuffs: every RandomHelperIntervalSeconds, with nothing to fight, a
-- protection at random on a player at random within reach, remembering nothing of it.
local HELPER_PROTECTIONS = {
	"Blade Protection Other", "Piercing Protection Other", "Bludgeoning Protection Other", "Fire Protection Other",
	"Cold Protection Other", "Acid Protection Other", "Lightning Protection Other",
}
spells.want(HELPER_PROTECTIONS)
local HELPER_REACH = 20
local helped_at = nil
local function helper_step()
	if not S.get("RandomHelperBuffs") or not E.can("support") then
		return false
	end
	if helped_at ~= nil and os.clock() - helped_at < S.get("RandomHelperIntervalSeconds") then
		return false
	end
	helped_at = os.clock()
	local players = {}
	for _, o in ipairs(game.world:find({ class = "Player", within = HELPER_REACH })) do
		if o.id ~= game.player.id then
			table.insert(players, o)
		end
	end
	local known = {}
	for _, f in ipairs(HELPER_PROTECTIONS) do
		local s = spells.best(f, S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Buff"))
		if s ~= nil then
			table.insert(known, s)
		end
	end
	if #players == 0 or #known == 0 or not E.ready_magic() then
		return false
	end
	local who, s = players[math.random(#players)], known[math.random(#known)]
	set_state("Buffing")
	local ok, why = pawait(magic.cast(s.id, who.id))
	E.logk("SpellCast", ok and "helper buff: %s on %s" or "helper buff: %s on %s: %s", s.name, who.name, tostring(why))
	return true
end

-- Salvage what the loot profile's Salvage rules took (VTank's auto-salvager). Answers true when it
-- did something.
local function salvage_step()
	set_state("Salvaging")
	local line = pack.salvage_step()
	if line ~= nil then
		E.logk("SalvageList", "%s", line)
		E.tally.salvaged = (E.tally.salvaged or 0) + 1
	end
	return line ~= nil
end

-- The pack kept, one step at a time, looked at every five seconds while there is nothing to do:
-- salvage bags combined by the profile's ranges (CombineSalvage), stacks merged (AutoStack), the
-- main pack crammed into the side packs (AutoCram). Answers true when it did something.
local pack_looked = nil
local function pack_step()
	if pack_looked ~= nil and os.clock() - pack_looked < 5 then
		return false
	end
	local line, kind = nil, "Misc"
	if S.get("EnableLooting") and E.profile ~= nil then
		line, kind = pack.combine_step(E.profile), "SalvageList"
	end
	if line == nil and S.get("AutoStack") then
		line, kind = pack.stack_step(), "Misc"
	end
	if line == nil and S.get("AutoCram") then
		line, kind = pack.cram_step(), "Misc"
	end
	if line == nil then
		pack_looked = os.clock()
		return false
	end
	set_state("Packing")
	E.logk(kind, "%s", line)
	return true
end

-- One use of a buff item from the Consumables that a buff wants (`idle`: the idle top-off's
-- margin). Answers true when it used one.
local function buff_item_step(idle)
	if not S.get("EnableBuffing") or not E.can("buff") or not E.can("nav") then
		return false
	end
	local margin = idle and S.get("IdleBuffTopoffTimeSeconds") or S.get("RebuffTimeRemainingSeconds")
	local item, spell = buffs.next_consumable(margin)
	if item == nil then
		return false
	end
	set_state("Buffing")
	local ok, why = pawait(act.use(item.id))
	buffs.used_consumable(item, ok)
	E.logk("SpellCast", ok and "buff: used %s (%s)" or "buff: could not use %s (%s): %s", item.name, spell.name, tostring(why))
	if ok then
		E.tally.buffs = (E.tally.buffs or 0) + 1
	end
	return true
end

local function tick()
	-- The meta is checked whenever the macro decides what to do, as well as on its timer (VTank
	-- checks it so).
	if E.before_tick ~= nil then
		E.before_tick()
	end
	-- Paused (by the player, or a meta's /vt stop): the meta runs on, the macro does nothing.
	if E.paused then
		set_state("Paused")
		task.sleep(500)
		return
	end
	local dead = dead_at ~= nil and (os.clock() - dead_at < 8 or (share("health") or 1) <= 0)
	if in_portal_space() or dead then
		set_state(dead_at ~= nil and "Dead" or "Portal")
		task.sleep(500)
		return
	end
	-- A corpse given up leaves the character without what it fell with: the run stops for good.
	if E.corpse_lost then
		local why = E.corpse_lost
		E.corpse_lost = nil
		give_in(why, true)
		return
	end
	local mapped = E.route and E.route.dungeon
	local outside = mapped and patrol.block(game.player.position) ~= mapped
	if dead_at ~= nil then
		dead_at = nil
		if S.get("StopMacroOnDeath") then
			E.stop("died")
			return
		end
		if S.get("StopAfterDeaths") > 0 and E.tally.deaths >= S.get("StopAfterDeaths") then
			give_in(string.format("died %d times", E.tally.deaths), true)
			return
		end
		local deaths = E.recent_deaths
		while deaths[1] and os.time() - deaths[1] > E.DEATH_WINDOW do
			table.remove(deaths, 1)
		end
		if #deaths >= E.DEATHS_TOO_OFTEN then
			E.recent_deaths = {}
			give_in(string.format("died %d times in %d minutes", E.DEATHS_TOO_OFTEN, E.DEATH_WINDOW // 60), true)
			return
		end
		-- A respawn can put the character outside a mapped hunt. A buffbot visit and
		-- recovery come first. Entering the dungeon for the corpse also counts as returning.
		E.respawn_route = outside and E.route or nil
		if E.hunt and (not mapped or outside) then E.hunt_due = true end
		local d = route_distance()
		if E.corpse ~= nil then
			E.corpse.notice = nil
			E.note("alive again: back for the corpse first")
		else
			-- Far from the route: back to it by a journey (below), or the macro gives up.
			E.note("back from death %d m from the route", d and math.floor(d) or -1)
		end
	end
	if E.respawn_route and not outside then
		if E.route == E.respawn_route then E.hunt_due = false end
		E.respawn_route = nil
	end
	if outside and not E.trip and not E.btrip then
		local to_corpse = E.respawn_route == E.route and E.corpse and E.can("loot")
		if not (E.can("nav") and (to_corpse or E.hunt_due)) then
			E.stop(E.left_dungeon())
			return
		end
	end
	if E.backup then
		gear.check_backup(E)
		if not E.active_run() then return end
	end
	local minutes = S.get("StopAfterMinutes")
	-- Run time by the game's clock (wall time), which a busy frame cannot stretch.
	if minutes > 0 and os.time() - E.tally.started_at > minutes * 60 then
		give_in(string.format("ran %d minutes", minutes))
		return
	end
	if feedback.pressure() > 0 and E.retreat.escape(E, set_state) then
		return
	end
	if feedback.pressure() > 0 and E.retreat.try(E, engage_distance(), set_state) then
		return
	end
	if E.retreat.keep_clear(E, set_state) then
		return
	end
	if stamina_first() and E.can("heal") and restore("stamina", "Recharge-Norm-Stam", false, stamina_first) then
		return
	end
	if E.need_heal() then
		-- Healing can take several turns while a bot is still casting.
		if E.btrip and E.can("nav") then bb.step(true) end
		E.heal_now()
		return
	end
	if not recharge.active() then return end
	-- A heavy vulnerability on the character is dispelled next.
	if E.can("heal") and dispel_step() then
		return
	end
	-- Then a fellow in need is helped (DoHelp).
	if fellows.help_step() then
		return
	end
	-- A force buff under way comes next: the player asked for the buffs now.
	if buffs.forcing() and buff_step(buffs.needed(false)) then
		return
	end
	-- A run started for the vendor trip alone ends with it.
	if E.trip_only and E.trip == nil then
		E.stop("the vendor trip is done")
		return
	end
	-- A run started for a force buff alone ends with it.
	if E.buff_only then
		if not buffs.forcing() then
			E.stop("the force buff is done")
		else
			set_state("Buffing")
			task.sleep(300)
		end
		return
	end
	-- Leave for the corpse with a weapon, even if the preferred
	-- one is on the body. Check again as soon as it is picked up.
	if E.corpse and not E.corpse.checked_weapon and S.get("EnableCombat")
		and E.can("combat") and E.can("loot") then
		gear.recovery_weapon(E)
		if not E.active_run() or dead_at then return end
	end
	-- Disarmed by a death, nothing is fought until the corpse gives the weapon back.
	if E.disarmed and not E.corpse then E.disarmed = nil end
	-- Recheck permission even after the last kill. Activation may expire before the next pull.
	local allowed = S.get("EnableCombat") and E.can("combat") and not E.disarmed
	local nearby = monster_near()
	if not allowed or not nearby then feedback.stop_repeat() end
	if not E.running or E.paused or loop ~= coroutine.running() then return end
	-- A distant monster is a possible next pull. Between fights, use
	-- spare doses from a standing order or recover stamina naturally.
	if allowed and nearby and not E.target
		and S.get("RestWhenIdle") and not E.trip and not E.btrip and not E.corpse and not E.hunt_due
		and (share("stamina") or 1) < S.share("Recharge-NoTarg-Stam")
		and os.clock() - last_threat() >= 6 and not monster_close() then
		if E.ordered_stamina() then return end
		rest_step(nil, true, 0)
		return
	end
	if nearby and E.can("heal") and (restore("mana", "Recharge-Norm-Mana") or restore("stamina", "Recharge-Norm-Stam")) then
		return
	end
	-- Badly hurt with nothing to heal with, at the hunt: resting there is slow and the next monster
	-- finds the character sitting. With a buffbot set, recover beside it instead; a monster farther
	-- off is no reason to stay (the trip fights one at hand first).
	if allowed and S.get("RestWhenIdle") and not E.trip and not E.btrip and not E.corpse and not E.trip_only
		and not monster_close() then
		local h = share("health")
		if h and h > 0 and h < S.share("Recharge-Norm-HitP") and bb.buffbot() ~= nil and not can_heal()
			and not E.away_from_fight() then
			bb.start(string.format("nothing to heal with at %d%% health; recovering there", math.floor(h * 100)))
		end
	end
	if allowed and S.get("RestWhenIdle") and not E.trip and not E.btrip and not E.corpse then
		local h = share("health")
		local normal, idle = S.share("Recharge-Norm-HitP"), S.share("Recharge-NoTarg-HitP")
		local hurt = h and h > 0 and h < math.max(normal, idle)
		local tired = nearby and (share("stamina") or 1) < S.share("Recharge-Norm-Stam")
		if (hurt or tired) and (not nearby or (os.clock() - last_threat() >= 6 and not monster_close())) then
			-- Without healing, wait for the idle mark. With only emergency
			-- supplies left, recover halfway from the combat mark to idle
			-- before walking into another fight.
			local goal = 0
			if hurt then
				if h < normal or not can_heal() then
					goal = math.max(normal, idle)
				elseif h < (normal + idle) / 2 and not E.hunt_due
					and S.get("EnableNav") and E.route and not E.route_done and S.get("Consumables") == "" then
					if E.can("heal") and can_heal(true) then
						heal_step(idle, true)
						return
					end
					goal = (normal + idle) / 2
				end
			end
			if goal > 0 or tired then
				rest_step(nil, true, goal)
				return
			end
		end
	end
	-- A full pack: to the vendor and back (OnFullPack vendor), once; still full after it, or told
	-- to, the macro stops (or recalls and stops).
	local full = pack_full()
	if not full then
		E.full_trip_done = false
	end
	if S.get("EnableLooting") and E.profile ~= nil and full and not E.corpse
		and S.get("OnFullPack") ~= "keep" and E.trip == nil then
		if S.get("OnFullPack") == "vendor" and not E.full_trip_done then
			local line = E.vendor_trip("the pack is full")
			if E.trip == nil then
				give_in("the pack is full, and " .. line)
				return
			end
			E.trip.full = true
		else
			give_in(E.full_trip_done and "the pack is still full after the vendor" or "the pack is full")
			return
		end
	end
	if not full and not E.trip and (not nearby or E.refill_before_pull()) then E.restock() end
	-- Defend the merchant stop without starting a new hunt there.
	if E.trip ~= nil then
		if E.defend_trip(nearby and allowed and not E.trip.empty) then return end
		if E.can("nav") then
			trip_step()
		else
			task.sleep(500)
		end
		return
	end
	-- The buffbot trip: due when a buff it gave runs low or is gone (a death takes them all), or
	-- started by a command; a monster close at hand fought first.
	if E.btrip == nil and not E.trip_only then
		local why = bb.due()
		if why ~= nil then
			bb.start(why)
		end
	end
	if E.btrip ~= nil then
		if E.defend_trip(nearby and allowed, true) then return end
		if E.can("nav") then
			bb.step()
		else
			task.sleep(500)
		end
		return
	end
	-- A run started for the buffbot trip alone ends with it.
	if E.btrip_only then
		E.stop("the buffbot trip is done")
		return
	end
	-- Away from the hunt (back from a death, from the buffbot) and hurt with nothing to heal with:
	-- recovered here, out of the fight's way, before walking back into it.
	if not nearby and E.btrip == nil and E.trip == nil and S.get("RestWhenIdle") and S.get("EnableCombat")
		and not E.paused then
		local h, mark = share("health"), S.share("Recharge-NoTarg-HitP")
		local c = E.corpse
		if h and h > 0 and (h < mark or c and h < S.share("Recharge-Norm-HitP")) and not can_heal() then
			local away, seconds = E.away_from_fight()
			if c then
				-- Leave at least five minutes for the body. On quiet ground
				-- inside its landblock recover only to the combat mark. Take
				-- gear already within reach before resting.
				seconds = recovery.TIMEOUT - (os.time() - (c.died or os.time())) - 300
				if not away and (metres3(c.at) or 0) > 3 then
					away, mark = true, S.share("Recharge-Norm-HitP")
				end
			end
			if away and h < mark and (not seconds or seconds > 0) then
				rest_step(nil, true, mark, true, seconds)
				return
			end
		end
	end
	-- Back to the corpse a death left, and everything in it taken again.
	if E.corpse ~= nil and E.can("nav") and E.can("loot") then
		if E.defend_trip(nearby and allowed) then return end
		recover_step()
		return
	end
	-- Away from the route (back from a death, a vendor's or a buffbot's, a client come back in
	-- town), or told to hunt somewhere new: back by a journey.
	if far_step() then
		return
	end
	ask_corpses()
	-- What the loot profile's Salvage rules took is salvaged before the next corpse is looted, as
	-- VTank does.
	local salvage_due = S.get("EnableLooting") and #pack.waiting() > 0 and E.can("craft")
	if salvage_due and S.get("LootPriorityBoost") and salvage_step() then
		return
	end
	local corpse = S.get("EnableLooting") and E.profile ~= nil and not pack_full() and next_corpse() or nil
	if corpse ~= nil and not E.can("loot") then
		corpse = nil
	end
	if corpse ~= nil and S.get("LootPriorityBoost") then
		loot_step(corpse)
		return
	end
	if S.get("EnableNav") and E.route ~= nil and not E.route_done and S.get("NavPriorityBoost") and E.can("nav") then
		nav_step()
		return
	end
	-- A pet is summoned against the monsters about (SummonPets) before they are fought.
	if allowed and S.get("SummonPets") and E.can("nav") and pets.step(E.meta_state, damage_of) then
		return
	end
	-- Fight at hand before looting. Only approach a distant target when the loot is done.
	local target, reason, distance
	local reach = attack_distance()
	if nearby and allowed then
		target, reason, distance = E.choose_target(nil, false, reach)
		if not E.running or E.paused or loop ~= coroutine.running() then return end
		if target and distance <= reach then
			fight_step(target, reason)
			return
		end
	end
	if salvage_due and salvage_step() then
		return
	end
	if corpse ~= nil then
		loot_step(corpse)
		return
	end
	if target then
		-- Hurt with nothing to heal with: a monster not after the character is not pulled until
		-- it has recovered (the rest breaks for one that comes close or strikes).
		local h, mark = share("health"), S.share("Recharge-NoTarg-HitP")
		if h and h > 0 and h < mark and S.get("RestWhenIdle") and not feedback.threat(target.id)
			and (distance or 0) > reach and not can_heal() then
			rest_step(nil, true, mark)
			return
		end
		fight_step(target, reason)
		return
	end
	feedback.stop_repeat()
	E.target = nil
	-- Compare the rest of a large pack only between fights.
	if allowed and not nearby and E.rearm_at and os.clock() >= E.rearm_at then
		E.rearm_at = nil
		if gear.style() ~= "auto" then E.arm() return end
	end
	-- Something else in hand between fights (a caster a recall took up, say): back to the
	-- style's own weapon before the next monster, not in the middle of it.
	if allowed and not nearby and gear.style() ~= "auto" and E.can("combat")
		and (E.rearm_check or 0) <= os.clock() then
		E.rearm_check = os.clock() + 5
		local held = wielded_weapon()
		if not held or not gear.matches(held, gear.style()) then
			E.arm()
			return
		end
	end
	-- A hunter using a weapon can continue the patrol while mana returns for a
	-- routine buff. Keep enough stamina to fight. Casters need both before moving.
	local moving = S.get("EnableNav") and E.route and not E.route_done and E.can("nav") and not buffs.forcing()
	local weapon_hunt = moving and E.weapon_hunt()
	-- Let the idle rest cover an uneventful patrol stop. Explicit
	-- consumables and the normal in-combat thresholds still apply.
	local save_items = moving and not nearby and S.get("RestWhenIdle")
		and S.get("Consumables") == ""
	local moving_with_mana = weapon_hunt or (save_items and E.mana_for_patrol())
	if not nearby and E.can("heal") and ((not moving_with_mana and restore("mana", "Recharge-NoTarg-Mana", save_items))
		or restore("stamina", "Recharge-NoTarg-Stam", save_items)) then
		return
	end
	-- Buffs: those running out at once, and with nothing in range, a top-off.
	if buff_step(buffs.needed(S.get("IdleBuffTopoff") and not nearby), weapon_hunt) then
		return
	end
	-- Buffs the Consumables' buff items give (beers, foods, gems).
	if buff_item_step(S.get("IdleBuffTopoff") and not nearby) then
		return
	end
	-- Nothing in range: a protection for a player nearby, now and then (RandomHelperBuffs).
	if not nearby and helper_step() then
		return
	end
	-- Nothing in range: top off.
	local h = share("health")
	if h ~= nil and h < S.share("Recharge-NoTarg-HitP") and E.can("heal")
		and (E.last_heal == nil or os.clock() - E.last_heal > 5) and can_heal(save_items) then
		heal_step(S.share("Recharge-NoTarg-HitP"), save_items)
		return
	end
	-- Nothing in range: worn items refilled, the pack kept (salvage combined, stacks merged, the
	-- main pack crammed), and only then a rest.
	if E.can("craft") and refill_step() then
		return
	end
	if E.can("craft") and pack_step() then
		return
	end
	if E.can("craft") and kit_step() then
		return
	end
	if E.can("craft") and ammo_step() then
		return
	end
	if needs_rest(moving_with_mana) then
		rest_step(nil, moving_with_mana)
		return
	end
	if S.get("IdlePeaceMode") and (game.player.combat_mode or 1) > 1 and E.can("combat") then
		pawait(combat.set_mode("peace"))
	end
	if S.get("EnableNav") and E.route ~= nil and not E.route_done and E.can("nav") then
		nav_step()
		return
	end
	set_state(E.hunt_scan and "Mapping" or "Idle")
	task.sleep(500)
end

-- Start a run (`opts.buff_only`: a run for a force buff alone, which ends with it;
-- `opts.trip_only`: a run for the vendor trip alone, which ends with it). A paused run is resumed
-- instead.
function E.start(opts)
	if E.running then
		E.resume("started again")
		return
	end
	E.running = true
	E.corpse_lost = nil
	gear.remember_worn()
	E.retreat.clear()
	if E.route and E.route.dungeon then E.route.portals = nil end
	E.launcher_check = nil
	E.respawn_route = nil
	E.paused = false
	E.buff_only = opts ~= nil and opts.buff_only == true
	E.trip_only = opts ~= nil and opts.trip_only == true
	E.btrip_only = opts ~= nil and opts.btrip_only == true
	-- A run for an errand (a force buff, the vendor trip) neither arms, nor travels to its route.
	local errand = E.buff_only or E.trip_only or E.btrip_only
	E.rearm_at = nil
	E.hunt_due = E.hunt ~= nil and not errand
	far_fails, hunt_tried = 0, false
	if not E.trip_only then
		E.trip = nil
	end
	if not E.btrip_only then
		E.btrip = nil
	end
	E.full_trip_done = false
	E.stock, E.supply, E.backup, E.attack_mana = nil, nil, nil, nil
	E.show_status()
	E.why_stopped = nil
	E.route_done = false
	reset_tally()
	if E.trip then E.tally.trips = 1 else E.vendor_reason = nil end
	spells.restock()
	recharge.forget()
	magic_blocked_until = 0
	E.forget_doors()
	craft.forget()
	pick_bonus = {}
	crumbs = {}
	pets.forget()
	kills.reset()
	E.hurt_at = nil
	E.heal_marks, E.last_heal = {}, nil
	ignored, corpses, looted, strikes, dead_ids, debuffed = {}, {}, {}, {}, {}, {}
	E.detours = {}
	routes, sights, random_types, offhand_missing, dispel_at = {}, {}, {}, {}, nil
	-- A ghost stays one until it goes, run to run.
	ghost_casts = {}
	corpse_asked = {}
	dead_at = nil
	local function max(v)
		local x = game.player[v]
		return x and x.max or 0
	end
	E.note("started%s: level %s, health %d stamina %d mana %d (%s); route %s; loot profile %s",
		E.buff_only and " for a force buff" or E.trip_only and " for the vendor trip" or "", tostring(game.player.level), max("health"), max("stamina"), max("mana"),
		E.vitals_text(), E.route_name or S.get("Route") ~= "" and S.get("Route") or "none",
		S.get("LootProfile") ~= "" and S.get("LootProfile") or "none")
	loop = task.spawn(function()
		-- Starting took this frame's time (the settings, the route, the profile): the spell book
		-- is read from the next.
		task.sleep(0)
		if not E.running or loop ~= coroutine.running() then return end
		buffs.want_settings()
		local read, known = pcall(spells.refresh, true)
		if not read then
			E.note("could not read the spell book: %s", tostring(known))
		elseif known > 0 then
			E.note("%d spells known", known)
		end
		E.check_domains()
		if not errand and E.active_run() then
			local armed, err = pcall(E.arm)
			if not armed then
				E.note("could not arm: %s", tostring(err))
			end
		end
		-- A hunt travels after any due buffbot visit, before following a route.
		-- A route further off than JourneyToRouteMetres is travelled to (its first point); one
		-- further than NavFarStopRange that cannot be is not walked (it would be run at in a
		-- straight line).
		local d = not E.hunt_due and route_distance() or nil
		if d ~= nil and not errand and E.active_run() and d > S.get("JourneyToRouteMetres") then
			local first = E.route.points[1]
			if first ~= nil and first.position ~= nil and travel(first.position, "to the route's first point") then
				E.route.at = 1
				d = route_distance()
			elseif d > S.metres("NavFarStopRange") then
				E.note("the route is %d m away: not walking it", math.floor(d))
				E.route_done = true
			end
		end
		if d ~= nil and not E.route_done and not errand then
			E.note("the route's nearest waypoint is %d m away", math.floor(d))
		end
		-- An error (an overrun of the frame's time too) is noted with where it happened, and the
		-- loop goes on a second later.
		local function where(e)
			return debug ~= nil and debug.traceback(tostring(e), 2) or tostring(e)
		end
		while E.running and loop == coroutine.running() do
			rolling = false
			local ok, err = xpcall(tick, where)
			if not ok then
				E.note("error: %s", tostring(err))
				task.sleep(1000)
			end
			task.sleep(rolling and 0 or 100)
		end
	end)
end

-- A route the macro can walk: one of points, or a follow route naming the player it follows.
-- Answers nil and why for one it cannot.
local function walkable(r)
	if r ~= nil and r.kind == "follow" then
		if (r.target == nil or r.target == "") and (r.target_id or 0) == 0 then
			return nil, "a follow route names no one to follow"
		end
		r.points = r.points or {}
		return r
	end
	if r ~= nil and r.points == nil then
		return nil, "a route of no waypoints"
	end
	return r
end

-- A route in words, for the log: its kind and waypoints, or whom it follows.
local function route_words(r)
	if r.kind == "follow" then
		return "following " .. tostring(r.target ~= "" and r.target or r.target_id)
	end
	return string.format("%s, %d waypoints", tostring(r.kind), #(r.points or {}))
end
E.route_words = route_words

-- The files the settings name, read from the plugin's folders.
-- Use `r` as the route (a meta's embedded route, a route loaded by name; nil for none), from its
-- nearest waypoint.
function E.set_route(r, name)
	local why
	r, why = walkable(r)
	if why ~= nil then
		E.note("route %s: %s", name or "from the meta", why)
		return
	end
	E.route = r
	E.detours = {}
	E.destination_error = nil
	E.route_done = false
	crumbs = {}
	if r ~= nil then
		-- A portal may have appeared while the scan was yielding.
		if r.dungeon then r.portals = nil end
		r.at = nil
		E.note("route %s: %s", name or "from the meta", route_words(r))
	else
		E.note("route cleared")
	end
end

-- A file by name: from the player's data folder (in `dir`, or at its top), else from the
-- plugin's own folder `dir`.
function E.read_file(dir, name)
	return files.data(dir .. "/" .. name) or files.data(name) or files.package(dir .. "/" .. name)
end

function E.load_files()
	-- A route made or changed in the game stays until it is saved or another is chosen.
	local mapped = E.route and E.route.dungeon and E.route_name
	local edited = (E.route_edited or mapped) and E.route or nil
	E.route, E.profile = nil, nil
	local r = S.get("Route")
	if edited ~= nil then
		E.route = edited
	elseif r ~= "" then
		local text = E.read_file("routes", r)
		if text == nil then
			E.note("no route routes/%s", r)
		else
			local ok, route = pcall(route_files.load, text)
			local why = nil
			if ok then
				route, why = walkable(route)
			end
			if not ok then
				E.note("route %s does not read: %s", r, tostring(route))
			elseif why ~= nil then
				E.note("route %s: %s", r, why)
			else
				E.route = route
				if route.dungeon then E.route_name = r end
				E.note("route %s: %s", r, route_words(route))
			end
		end
	end
	if E.on_load_meta then
		E.on_load_meta(S.get("Meta"))
	end
	local l = S.get("LootProfile")
	if l ~= "" then
		local text = E.read_file("profiles", l)
		if text == nil then
			E.note("no loot profile profiles/%s", l)
		else
			local ok, profile = pcall(lootlib.load, text)
			if ok then
				E.profile = profile
				E.note("loot profile %s: %d rules", l, #profile:rules())
			else
				E.note("loot profile %s does not read: %s", l, tostring(profile))
			end
		end
	end
end

return E
