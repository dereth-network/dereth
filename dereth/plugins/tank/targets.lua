-- The monsters about: which are left alone, which are in sight, and which is fought next.

local parts = require("parts")
local run = require("run")
local places = require("places")
local people = require("people")
local track = require("track")
local recovery = require("recovery")
local S = require("settings")
local metas = require("metas")
local bb = require("buffbot")
local patrol = require("patrol")
local monsters = require("monsters")
local fellows = require("fellows")
local feedback = require("feedback")

local targets = {}
parts.targets = targets

local state = {
	target = nil, -- the monster being fought: { id, name, … }
	ignored = {}, -- monsters left alone for a while (not reached, or would not die), by id: until when
	strikes = {}, -- how many times each has been left alone, so one that keeps failing is left longer
	-- Those passed over on patrol, by id: { route, until_at, distance }.
	detours = {},
	-- Those the character has nothing to fight with, by id: { holds, look_at }.
	unarmed = {},
	-- A named victim stays dead until removal. A match by location can
	-- instead be a living neighbor standing over the corpse.
	dead_ids = {},
	-- The monsters taken for ghosts (there to the client, not to the server), by id, and the casts
	-- at each that never began.
	ghosts = {},
	ghost_casts = {},
	sights = {}, -- lines of sight looked along lately, by monster id: { clear, at }
	-- What fighting each kind of monster has cost the character this session, by name: the damage
	-- taken over the fights that killed one, and the deaths it dealt. A kind that killed the
	-- character twice, or keeps taking most of its health a fight, is not pulled again; it is still
	-- fought when it attacks.
	danger = {},
	danger_until = nil, -- until when a kind that killed twice lately is kept clear of
}

function targets.current() return state.target end
function targets.danger() return state.danger end
function targets.danger_until() return state.danger_until end
function targets.set_danger_until(v) state.danger_until = v end
function targets.set_current(v) state.target = v end

-- What is kept of the fight with monster `id`, where that is the one being fought; else nil.
function targets.fight_with(id)
	return state.target and state.target.id == id and state.target or nil
end

-- How near a melee attack is made from, in metres.
targets.MELEE = 2.0
-- How near a monster is at hand: one step away from that.
targets.AT_HAND = targets.MELEE + 1
-- How far above or below the character a monster may be and still count as on its floor, in
-- metres.
targets.FLOOR = 4.0

-- What TargetSelectMethod's numbers mean (1 is the nearest).
local LEAST_TURN, TURN_NEAR, BY_THREAT = 2, 3, 4

-- Whether targets are picked by the threat they are, then by how hurt they are.
function targets.by_threat()
	return S.get("TargetSelectMethod") == BY_THREAT
end

function targets.attacker_seen(id)
	if state.dead_ids[id] ~= true then state.dead_ids[id] = nil end
end

-- A new run starts knowing nothing of the monsters, but a ghost stays one until it goes, run to run.
function targets.reset()
	state.ignored = {}
	state.strikes = {}
	state.dead_ids = {}
	state.ghost_casts = {}
	state.sights = {}
	state.detours = {}
	state.unarmed = {}
end

-- How long a monster passed over is left, seconds, and how much closer it comes to count again, meters.
local PASSED_OVER, COME_CLOSER = 20, 5

-- A patrol can pass a monster several rooms before it reaches the door to it: `id`, `distance` meters
-- off, is left for a while, unless it comes closer or into sight.
function targets.pass_over(id, distance)
	state.detours[id] = { route = track.route(), until_at = os.clock() + PASSED_OVER, distance = distance }
end

function targets.forget_detours()
	state.detours = {}
end

-- How long a monster that seemed to fall is taken for dead, seconds.
local SEEMS_DEAD = 3

-- Monster `id` fell: dead for good where its corpse was `identified`, else for a moment.
function targets.fallen(id, identified)
	state.dead_ids[id] = identified or os.clock() + SEEMS_DEAD
end

function targets.is_ghost(id)
	return state.ghosts[id]
end

-- An object gone from the world: what was known of it as a monster is let go.
function targets.forget(id)
	state.detours[id] = nil
	state.unarmed[id] = nil
	state.ghosts[id] = nil
	state.dead_ids[id] = nil
	state.ignored[id] = nil
	state.sights[id] = nil
	state.strikes[id] = nil
	if state.target ~= nil and state.target.id == id then state.target = nil end
end

function targets.is_ignored(id)
	local t = state.ignored[id]
	return t ~= nil and os.clock() < t
end

-- The longest a monster is left alone, seconds.
local LEFT_MOST = 600

-- Leave a monster alone: for the blacklist time, doubled each time it is left again, so an
-- unreachable one does not hold the macro.
function targets.blacklist(id, name, why)
	state.strikes[id] = (state.strikes[id] or 0) + 1
	local secs = math.min(S.get("BlacklistMonsterTimeoutSeconds") * 2 ^ (state.strikes[id] - 1), LEFT_MOST)
	state.ignored[id] = os.clock() + secs
	run.count("given_up")
	run.log_as("Timers", "leaving %s alone for %d s (%s)", name or "a monster", math.floor(secs), why)
	if state.target ~= nil and state.target.id == id then
		state.target = nil
	end
end

-- How often what keeps a monster from being fought is looked at again, seconds.
local LOOK_AGAIN = 1

-- Leave monster `id`, which the character has nothing to fight with, alone, near or far, for as long
-- as `holds(o)` answers true.
function targets.leave_while(id, holds)
	state.unarmed[id] = { holds = holds, look_at = os.clock() + LOOK_AGAIN }
	if state.target ~= nil and state.target.id == id then
		state.target = nil
	end
end

-- Whether `o` is still one the character has nothing to fight with.
local function left_unarmed(o)
	local left = state.unarmed[o.id]
	if not left then return false end
	if os.clock() >= left.look_at then
		if not left.holds(o) then
			state.unarmed[o.id] = nil
			return false
		end
		left.look_at = os.clock() + LOOK_AGAIN
	end
	return true
end

-- A ghost: a monster the client shows that the server no longer has. It is left alone until the
-- client lets it go (a plugin cannot make the client forget an object, as VTank's deletion does).
function targets.ghost(id, name, why)
	if state.ghosts[id] then
		return
	end
	state.ghosts[id] = true
	state.ignored[id] = math.huge
	run.count("given_up")
	run.log_as("Timers", "%s is a ghost (%s): left alone until it goes", name or "a monster", why)
	if state.target ~= nil and state.target.id == id then
		state.target = nil
	end
end

-- VTank's /vt deletemonster: the monster `o` taken for a ghost.
function targets.mark_ghost(o)
	targets.ghost(o.id, o.name, "marked by you")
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
function targets.cast_at(o, ok, why)
	if ok then
		state.ghost_casts[o.id] = nil
		return
	end
	if not no_such_target(why) then
		return
	end
	state.ghost_casts[o.id] = (state.ghost_casts[o.id] or 0) + 1
	if S.get("DeleteGhostMonsters") and state.ghost_casts[o.id] >= S.get("GhostMonsterSpellAttemptCount") then
		targets.ghost(o.id, o.name, string.format("%d casts at it never began", state.ghost_casts[o.id]))
	end
end

-- How long a line of sight is taken as still holding, seconds.
local SIGHT_KEPT = 1

-- Lines of sight are the client's own (its `nav.path` capability): whether a straight line to a
-- monster is clear of walls, the ground and closed doors, what a bolt or an arrow would hit first.
-- Whether the character sees `o` along a straight line; with `fresh`, looked at again now. True
-- where the host cannot tell.
function targets.in_sight(o, fresh)
	if not host.has("nav.path") then
		return true
	end
	local c = state.sights[o.id]
	if c ~= nil and not fresh and os.clock() - c.at < SIGHT_KEPT then
		return c.clear
	end
	local clear = nav.sight(o)
	if clear == nil then
		-- The host cannot tell this frame (its sight lines for the frame are spent, or the
		-- world is not built). A wall that is not seen is still a wall: ask again later.
		return false
	end
	state.sights[o.id] = { clear = clear, at = os.clock() }
	return clear
end

-- Whether monster `a` (`da` metres off) is fought before `b` (`db` off), of one priority, by
-- TargetSelectMethod: 1 the nearer; 2 the one the character turns less to face; 3 by turning
-- within TargetSelectAngleRange and by distance beyond it, the near ones first.
local function fought_before(a, da, b, db)
	local method = S.get("TargetSelectMethod")
	if method == LEAST_TURN then
		return places.turn_to(a) < places.turn_to(b)
	elseif method == TURN_NEAR then
		local near = S.metres("TargetSelectAngleRange")
		local an, bn = da <= near, db <= near
		if an ~= bn then
			return an
		end
		if an then
			return places.turn_to(a) < places.turn_to(b)
		end
	end
	return da < db
end

-- The distance within which a monster is fought where it stands (rather than run at).
function targets.attack_distance()
	return math.max(S.metres("AttackDistance"), targets.AT_HAND)
end

-- How near a monster must be to be engaged: the attack distance, or with navigation on the
-- approach distance (a monster that near is run toward).
function targets.engage_distance()
	local d = targets.attack_distance()
	if S.get("EnableNav") then
		d = math.max(d, S.metres("ApproachDistance"))
	end
	return d
end

function targets.danger_of(name)
	local d = state.danger[name]
	if not d then
		d = { kills = 0, taken = 0, deaths = 0 }
		state.danger[name] = d
	end
	return d
end

-- A kind of monster is too dangerous to begin a fight with once it has killed the character this often;
-- or once this many of it, killed, took on average this share of the character's health each, with
-- something to heal with or without.
targets.KILLED_BY = 2
local KILLS_KNOWN = 3
local TAKEN_HEALING, TAKEN_ALONE = 0.9, 0.6

function targets.dangerous(name)
	local d = name and state.danger[name]
	if not d then return false end
	if d.deaths >= targets.KILLED_BY then return true end
	if d.kills < KILLS_KNOWN then return false end
	local h = game.player.health
	local max = h and h.max or 0
	if max <= 0 then return false end
	return d.taken / d.kills / max > (parts.healing.can_heal ~= nil and parts.healing.can_heal() and TAKEN_HEALING or TAKEN_ALONE)
end

function targets.damage_taken_total()
	return (run.tally().damage_taken or 0) + (run.tally().spell_damage_taken or 0)
end

-- After this many tries a monster left alone is let be even at hand, unless it strikes.
local STRIKES = 2

-- Ignore other floors, dead or unreachable creatures and negative monster rules. A nearby
-- threat gets one more chance after a failed approach.
function targets.eligible(o, d, min, me)
	if d == nil or d < min or state.ghosts[o.id] then return nil end
	local dead = state.dead_ids[o.id]
	if dead then
		if dead == true or os.clock() < dead then return nil end
		state.dead_ids[o.id] = nil
	end
	if left_unarmed(o) then return nil end
	-- One hitting the character from within reach is fought whatever its strikes: resting beside
	-- it would only let it finish the fight.
	if targets.is_ignored(o.id) and (d > targets.AT_HAND or (state.strikes[o.id] or 0) >= STRIKES and not feedback.threat(o.id)) then
		return nil
	end
	-- A patrol can pass a monster several rooms before it reaches the
	-- door to it. Reconsider it from closer up or once the shot clears.
	local skip = state.detours[o.id]
	if skip then
		local lock = S.get("TargetLock") and game.selection()
		if skip.route == track.route() and not track.done() and targets.by_threat()
			and os.clock() < skip.until_at and d > targets.AT_HAND and d > skip.distance - COME_CLOSER
			and not (lock and lock.id == o.id) and not feedback.threat(o.id) and not targets.in_sight(o) then
			return nil
		end
		state.detours[o.id] = nil
	end
	local p = o.position
	if me and p and me.z and p.z and me.cell and p.cell
		and places.landblock(p) == places.landblock(me) and math.abs(p.z - me.z) > targets.FLOOR then
		return nil
	end
	local priority = monsters.match(o, metas.state()).priority or 1
	if priority < 0 or people.owner(o) then return nil end
	-- One of a name that just struck the character, close enough to have been the one, is fought.
	if targets.dangerous(o.name) and not feedback.threat(o.id)
		and not (feedback.struck_by(o.name) and d <= targets.AT_HAND) then return nil end
	local hp = o:health()
	local fraction = hp and hp.fraction
	if fraction == 0 then return nil end
	return priority, fraction
end

-- How urgent a monster is: one the next blow finishes; one at hand; one wounded; one attacking. The last
-- three add up.
local FINISH, THREAT, WOUNDED, ATTACKING = 8, 4, 2, 1
-- The share of its health left at which one blow may finish a monster, and at which it is wounded.
local FINISH_UNDER, WOUNDED_UNDER = 0.5, 0.3

-- Keep fighting at hand and finish wounded monsters. With those equal,
-- prefer a known attacker over an unengaged monster that is a little closer.
local function urgency(o, f, d)
	local id = o.id
	if f and f <= FINISH_UNDER and d <= math.max(targets.AT_HAND, S.metres("AttackDistance"))
		and feedback.finish(state.target, o) then return FINISH end
	local close = d <= targets.AT_HAND
	-- Once engaged in melee, keep the same priority as an incoming hit.
	local engaged = close and state.target and state.target.id == id and state.target.engaged
	return (close and THREAT or 0) + (f and f > 0 and f <= WOUNDED_UNDER and WOUNDED or 0)
		+ ((engaged or feedback.threat(id)) and ATTACKING or 0)
end

-- How many monsters are looked at before the rest wait for the next frame, and between looks at the time.
local A_FRAME, A_LOOK = 96, 8

-- During a normal combat decision, collect attack and approach candidates in one pass.
-- Short interrupt checks can stop at the first eligible monster without tracing any rays.
function targets.choose(range, any, reach, defending)
	range = range or targets.engage_distance()
	local min = S.metres("AttackMinimumDistance")
	local selected = S.get("TargetLock") and game.selection() or nil
	local smart = targets.by_threat()
	-- Finish the checked turns before chasing a distant monster across
	-- the trigger. A close attacker still interrupts the walk.
	local r = smart and track.route()
	if r and r.at and r.points[r.at] and r.points[r.at].tight and not r.modified and S.get("EnableNav")
		and not parts.refill.trip() and not bb.trip() and not recovery.corpse() and not track.done() then defending = true end
	local health = smart and game.player.health
	local hurt = health and health.max and health.current and health.current > 0
		and health.current < health.max * S.share("Recharge-Norm-HitP") and S.get("RestWhenIdle")
		and not recovery.corpse() and not bb.trip() and not parts.refill.trip()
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
		return fought_before(a.object, a.distance, b.object, b.distance)
	end
	for i, o in ipairs(game.world:find({ monster = true, within = range, sort = "distance" })) do
		if not any and i % A_FRAME == 0 and coroutine.isyieldable() then
			-- Reserve some sight queries for doors and movement each frame.
			task.sleep(0)
		elseif task.checkpoint and i % A_LOOK == 0 then
			task.checkpoint()
		end
		local d = o:distance()
		local far = reach and d and d > reach
		if far and best and (not smart or best.seen) then break end
		local priority, fraction = targets.eligible(o, d, min, me)
		-- Finish fights and answer threats. Save a new chase for
		-- when we're back on course and have the mana to patrol.
		if priority and smart and not defending and d > targets.AT_HAND
			and not (selected and selected.id == o.id) and not feedback.threat(o.id)
			and not (state.target and state.target.id == o.id and state.target.engaged) then
			local radius = targets.attack_distance()
			if d > radius and saving_mana == nil then saving_mana = parts.rest.recovering_mana() end
			-- Crossing the patrol radius on the way to this monster must
			-- not send us back to start the same approach again.
			local pursuing = state.target and state.target.id == o.id and state.target.pursuing == track.route()
			if (d > radius and saving_mana) or (priority <= 1 and not pursuing and track.route() and track.route().rooms
				and not track.done() and S.get("EnableNav") and not parts.journey.hunt_due() and not parts.refill.trip() and not bb.trip()
				and not recovery.corpse() and patrol.diverts(track.route(), me, o.position, radius)) then priority = nil end
		end
		-- A monster on the other side of a wall should not lure a
		-- wounded character out of cover before it can recover.
		if priority and hurt and not (selected and selected.id == o.id)
			and not targets.in_sight(o) and not feedback.threat(o.id) then priority = nil end
		if priority and defending then
			local threat = d <= targets.AT_HAND or feedback.threat(o.id)
				or (smart and recovery.corpse() and recovery.guard(o))
			if not threat or not targets.in_sight(o) then priority = nil end
		end
		if priority then
			if any then return o end
			local candidate = {
				object = o, distance = d, priority = priority, seen = targets.in_sight(o),
				lock = selected ~= nil and o.id == selected.id,
				urgent = smart and urgency(o, fraction, d) or 0, heavy = o.id == heavy,
				focus = state.target ~= nil and state.target.id == o.id,
				vuln = peered and parts.casting.vulned_by_any(o) or false,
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
		or best.urgent == FINISH and "one more hit"
		or best.heavy and "heavy hits"
		or best.urgent >= THREAT and "melee threat" or best.urgent >= WOUNDED and "wounded"
		or best.urgent == ATTACKING and "attacked you"
		or best.focus and "finishing target" or best.vuln and "fellow vulnerability"
		or S.get("TargetSelectMethod") == LEAST_TURN and "least turn" or "in range"
	return best.object, reason, best.distance
end

-- Interrupt checks only need to know whether one eligible monster exists.
function targets.near(range)
	return S.get("EnableCombat") and targets.choose(range, true) ~= nil
end

-- A monster close enough to fight now: what interrupts looting.
function targets.close()
	return targets.near(targets.attack_distance())
end

return targets
