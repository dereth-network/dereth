-- Fighting with spells: the debuffs a monster's row asks for, rings, and the attack spell.

local parts = require("parts")
local run = require("run")
local places = require("places")
local domains = require("domains")
local vitals = require("vitals")
local targets = require("targets")
local arms = require("arms")
local S = require("settings")
local metas = require("metas")
local retreat = require("retreat")
local monsters = require("monsters")
local spells = require("spells")
local recharge = require("recharge")
local fellows = require("fellows")
local pets = require("pets")
local gear = require("gear")
local feedback = require("feedback")
local kills = require("kills")

local casting = {}
parts.casting = casting

local state = {
	-- The debuffs cast on each monster, by id: spell family -> { at, lasts, dot } when it landed
	-- (`lasts`, its spell's duration, where the client knows it; `dot`, one that does its damage over
	-- time), or { retry } after one that failed.
	debuffed = {},
	mana_wait = 0, -- until when the caster waits for mana (after a cast it had too little for)
	attack_mana = nil, -- what the last attack spell cost
	random_types = {}, -- the damage types chosen at random, by monster id
	jiggle_side = "strafe_right", -- the last side-step
}

function casting.attack_mana() return state.attack_mana end

function casting.reset()
	state.debuffed = {}
	state.random_types = {}
	state.attack_mana = nil
end

-- The server's answer to a cast the character has too little mana for.
local function no_mana(why)
	return string.find(tostring(why), "0x0401", 1, true) ~= nil
end

-- How long mana is waited for after a cast it did not reach for, seconds.
local MANA_WAIT = 3

-- Even above the recharge threshold a spell can cost more than the
-- remaining mana. At full mana let the server apply mana conversion.
local function restore_mana(spell)
	local m = game.player.mana
	local short = spell and m and m.current and m.max and m.current < m.max and (spell.mana or 0) > m.current
	if os.clock() < state.mana_wait or (not short and not recharge.low("mana", "Recharge-Norm-Mana")) then return false end
	local ok, line = recharge.step("mana", "magic", false)
	if not run.active() then return true end
	if line == nil then
		return false
	end
	run.note("%s", line)
	if ok then
		run.count("recharges")
	elseif no_mana(line) then
		state.mana_wait = os.clock() + MANA_WAIT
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

-- The damage a monster is fought with: its row's damage type or mode; for `random` (VTank's Random
-- damage type) a type chosen at random once a monster, of those the character has an attack spell
-- of; and for `auto` by a character with neither War Magic nor Void Magic trained, the drains (as
-- VTank chooses Drain Auto then), where it knows one.
function casting.damage_of(o, row)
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
		local t = state.random_types[o.id]
		if t == nil then
			local known = known_types()
			t = #known > 0 and known[math.random(#known)] or "auto"
			state.random_types[o.id] = t
			run.log_as("CastInfo", "%s: %s, at random", tostring(o.name), t)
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
function casting.test_pet()
	return pets.test(metas.state(), casting.damage_of)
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
	local damage = o ~= nil and casting.damage_of(o, row) or row.damage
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
	if o and targets.fight_with(o.id) and feedback.resisting(targets.current())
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
function casting.due_debuff(o, row)
	local on = state.debuffed[o.id] or {}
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
function casting.debuff_list()
	local out = {}
	local now = os.clock()
	for id, on in pairs(state.debuffed) do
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

-- How long a debuff that was resisted or fizzled waits, seconds.
local DEBUFF_AGAIN = 5

-- One debuff on `o` that its row wants and it has not got (or will soon lose). Answers true when
-- it cast (or tried to).
local function debuff_step(o, row)
	local s, fam = casting.due_debuff(o, row)
	if s == nil then
		return false
	end
	local on = state.debuffed[o.id] or {}
	state.debuffed[o.id] = on
	if restore_mana(s) then return true end
	local ok, why = pawait(magic.cast(s.id, o.id))
	recharge.other_cast()
	targets.cast_at(o, ok, why)
	if ok then
		local dot = spells.DOTS[fam] == true
		on[fam] = { at = os.clock(), lasts = dot and spells.dot_seconds(s.id) or spells.duration(s.id), dot = dot }
		run.count("debuffs")
		run.log_as("DebuffChoice", "%s on %s", s.name, o.name)
	elseif spells.missing_component(s, why) then
		run.note_once(spells.revision, "missing components for " .. s.name)
	elseif no_mana(why) then
		state.mana_wait = os.clock() + MANA_WAIT
	else
		run.log_as("CastInfo", "%s on %s: %s", s.name, o.name, tostring(why))
		-- Not retried at once: a resisted or fizzled debuff waits a little.
		on[fam] = { retry = os.clock() + DEBUFF_AGAIN }
	end
	return true
end

local EACH_PRIORITY, EACH_ALL = 2, 3

-- With DebuffEachFirst 2 (Priority) or 3 (All): another monster in reach that its row wants
-- debuffed and is not yet, of the target's priority or of any; nearest first. Answers it and its
-- row, or nil.
function casting.debuff_first(target, row)
	local method = S.get("DebuffEachFirst")
	if method ~= EACH_PRIORITY and method ~= EACH_ALL then
		return nil
	end
	local priority = row.priority or 1
	for _, o in ipairs(game.world:find({ monster = true, within = targets.attack_distance(), sort = "distance" })) do
		if o.id ~= target.id and not targets.is_ignored(o.id) then
			local r = monsters.match(o, metas.state())
			local p = r.priority or 1
			if p >= 0 and (method == EACH_ALL or p == priority) and casting.due_debuff(o, r) ~= nil then
				return o, r
			end
		end
	end
	return nil
end

-- One cast of the debuffs a monster's row asks for: a debuff another monster is to have first
-- (DebuffEachFirst), else the first debuff not yet on it. Answers true when it cast (or tried to).
function casting.debuff_cast(target, row)
	local other, other_row = casting.debuff_first(target, row)
	if other ~= nil and debuff_step(other, other_row) then
		return true
	end
	return debuff_step(target, row)
end

-- Whether a ring is to be cast now (VTank's R column): for a row that attacks too, when
-- MinimumRingTargets monsters or more are within RingDistance; for one that does not, when any
-- monster of a row marked for rings is.
function casting.ring_wanted(row)
	if not row.ring then
		return false
	end
	local n, marked = 0, 0
	for _, o in ipairs(game.world:find({ monster = true, within = S.metres("RingDistance") })) do
		if not targets.is_ignored(o.id) and not targets.is_ghost(o.id) then
			local r = monsters.match(o, metas.state())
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

-- VTank's DoJiggle ("spell dodge mode"): after a cast or a shot at a monster out of melee reach, a
-- short side-step, left and right in turn, so the bolts aimed where the character stood miss.
local JIGGLE_MS = 300

function casting.jiggle(target)
	if not S.get("DoJiggle") or not domains.can("nav") then
		return
	end
	local d = target:distance()
	if d ~= nil and d <= targets.AT_HAND then
		return
	end
	state.jiggle_side = state.jiggle_side == "strafe_left" and "strafe_right" or "strafe_left"
	pawait(nav.motion(state.jiggle_side, JIGGLE_MS))
end

-- The share of its health left at which a monster is finished with Harm.
local HARM_UNDER = 0.35
-- How many times running stamina or mana is drained, and how many drains of it may bring nothing.
local TRANSFERS, DRY = 2, 2
-- Harm takes over once health is back to this share, or after this many drains when the monster's health
-- is not known or has not moved.
local HEALTHY, DRAINS = 0.95, 3

-- A drain can succeed against a monster with no mana or stamina left.
-- Keep doing damage between transfers and stop asking an empty target.
local function drain_spell(o, max, excess)
	local current = targets.fight_with(o.id) or {}
	local h = o:health()
	local left = h and h.fraction
	local harm = spells.best("Harm Other", max, excess)
	if harm and left and left <= HARM_UNDER then return harm, "finish" end
	local health = spells.best(spells.DRAINS.health, max, excess)
	local hurt = (vitals.share("health") or 1) < S.share("Recharge-Norm-HitP")
	if not (hurt and health) and (current.transfers or 0) < TRANSFERS then
		local dry = current.dry or {}
		-- While taking hits, spend casts on damage and health instead of
		-- topping off. A vital below its combat mark still needs a transfer.
		local mark_set = feedback.pressure() > 0 and "Recharge-Norm-" or "Recharge-NoTarg-"
		for _, v in ipairs({ "mana", "stamina" }) do
			local mark = mark_set .. (v == "mana" and "Mana" or "Stam")
			if (dry[v] or 0) < DRY and (vitals.share(v) or 1) < S.share(mark) then
				local s = spells.best(spells.DRAINS[v], max, excess)
				if s then return s, v end
			end
		end
	end
	-- Some worlds limit the transfer to the caster's missing health.
	local drained = current.drains or 0
	if harm and (not health or (drained > 0 and (vitals.share("health") or 0) >= HEALTHY)
		or (drained >= DRAINS and (not left or left == current.before_drain))) then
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

function casting.attack_spell(o, row, damage)
	local s, how = preferred_spell(o, row, damage)
	return spells.within_mana(s, S.get("SpellDiffExcessThreshold-Hunt")), how
end

-- No attack spell is known for `target`: said once for the damage asked, and the monster left alone
-- until there is one, a debuff or a ring to cast on it, or something else to fight it with.
local function leave_spell_less(target, row)
	local style, gears, weapon, held = gear.style(), S.gear_revision, row.weapon, arms.wielded()
	run.note_once(spells.revision .. "/" .. gears, "no attack spell known for " .. (row.damage or "auto"))
	targets.leave_while(target.id, function(o)
		local now, wielded = monsters.match(o, metas.state()), arms.wielded()
		if S.gear_revision ~= gears or gear.style() ~= style or now.weapon ~= weapon
			or (wielded and wielded.id) ~= (held and held.id) or casting.due_debuff(o, now) then
			return false
		end
		local damage = casting.damage_of(o, now)
		if casting.ring_wanted(now) and spells.ring(spells.MODES[damage] and "auto" or damage,
			S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")) then
			return false
		end
		return casting.attack_spell(o, now, damage) == nil
	end)
end

-- How far off its heading the character turns to cast at a monster before a breakable turn looks
-- again, degrees.
local TURN_BREAK = 20

-- Moments waited, milliseconds: for mana, or after a cast that failed; for a caster still busy; and
-- between looks at bolts in the air.
local A_MOMENT, BUSY, IN_THE_AIR = 500, 750, 150
-- How many bolts, at least, go astray before a shot is taken for blocked.
local ASTRAY = 3
-- How long after the first bolt that is decided, at least; and how long the last one is given: this long
-- and its flight at this speed, at most so long, seconds and meters a second.
local ASTRAY_AFTER, FLIGHT, BOLT_SPEED, FLIGHT_MOST = 3, 0.5, 30, 2
-- Beyond this from the target, a caster struck meanwhile looks for cover, meters.
local COVER_BEYOND = 3

-- One cast of the spells a monster's row asks for: its debuffs (and those DebuffEachFirst wants
-- on other monsters first), a ring when the crowd for one is about, else the row's attack spell.
-- With BreakableTurn, a cast at a monster well off to the side turns to it first and looks again:
-- another monster to be fought first is fought instead. Answers true when it cast (or tried to).
function casting.step(target, row)
	-- Too little mana for the last cast: wait a moment for it rather than casting into nothing.
	if os.clock() < state.mana_wait then
		task.sleep(A_MOMENT)
		return true
	end
	if casting.debuff_cast(target, row) then
		return true
	end
	local damage = casting.damage_of(target, row)
	local max, excess = S.get("MaxSpellLevel"), S.get("SpellDiffExcessThreshold-Hunt")
	if casting.ring_wanted(row) then
		local ring = spells.ring(spells.MODES[damage] and "auto" or damage, max, excess)
		if ring ~= nil then
			if restore_mana(ring) then return true end
			kills.attack(run.tally(), target, ring.name)
			local ok, why = pawait(magic.cast(ring.id))
			recharge.other_cast()
			if ok then
				run.log_as("SpellCast", "ring: %s", ring.name)
				casting.jiggle(target)
			elseif spells.missing_component(ring, why) then
				run.note_once(spells.revision, "missing components for " .. ring.name)
			elseif no_mana(why) then
				state.mana_wait = os.clock() + MANA_WAIT
			else
				run.log_as("CastInfo", "ring: %s: %s", ring.name, tostring(why))
				task.sleep(A_MOMENT)
			end
			return true
		end
	end
	-- Debuff only, unless the row casts streaks or rings (a ring row with none in reach of a
	-- ring is fought with the attack spell).
	if row.attack == false and not row.streak and not row.ring then
		return false
	end
	local s, how = casting.attack_spell(target, row, damage)
	if s == nil then
		if gear.magic[gear.style()] and (row.damage or "auto") == "auto" then
			parts.engine.pause("no usable attack spell for " .. gear.style())
		else
			leave_spell_less(target, row)
		end
		return false
	end
	if restore_mana(s) then return true end
	local volley
	if not how and damage ~= "harm" and damage ~= "drain" then
		volley = feedback.volley(targets.current(), target)
	end
	if volley and volley.count >= math.max(ASTRAY, S.get("BlacklistMonsterAttemptCount")) then
		-- Give the last bolt time to arrive and refresh an old appraisal
		-- on worlds where only the selected creature gets live updates.
		if not volley.check then
			act.appraise(target.id)
			local flight = math.min(FLIGHT_MOST, FLIGHT + (target:distance() or 0) / BOLT_SPEED)
			volley.check = math.max(volley.first + ASTRAY_AFTER, os.clock() + flight)
		end
		if os.clock() < volley.check then task.sleep(IN_THE_AIR) return true end
		local focus = targets.current()
		run.note("bolts have not landed on %s", target.name)
		local info = magic.spell(s.id)
		local reach = info and info.range and info.range > 0 and info.range or targets.engage_distance()
		if not volley.moved and retreat.try(parts.engine, math.min(reach, targets.engage_distance()), run.set_state, "shot") then
			volley.count, volley.check, volley.moved = 0, nil, true
		elseif targets.current() == focus then
			targets.blacklist(target.id, target.name, "no clear shot")
		end
		return true
	end
	if S.get("BreakableTurn") and places.turn_to(target) > TURN_BREAK then
		pawait(nav.face(places.bearing_to(target)))
		local again = targets.choose(targets.attack_distance())
		if again ~= nil and again.id ~= target.id then
			run.note("turned to %s; %s comes first", tostring(target.name), tostring(again.name))
			targets.set_current(nil)
			return true
		end
	end
	if how == "fists" then
		-- The fists go down a straight path ahead: aimed by facing the monster.
		pawait(nav.face(places.bearing_to(target)))
	end
	local transfer = how == "mana" or how == "stamina"
	local before = transfer and vitals.share(how)
	local focus = targets.fight_with(target.id)
	if how == "drain" and focus then
		local health = target:health()
		focus.before_drain = health and health.fraction
	elseif how == "finish" and focus then
		focus.reason = "finishing with Harm"
	end
	kills.attack(run.tally(), target, s.name)
	state.attack_mana = s.mana
	if focus then
		focus.ranged, focus.impact, focus.cast_at = true, nil, os.clock()
		focus.watch = how ~= "fists" and (target:distance() or 0) > COVER_BEYOND and retreat.watch(parts.engine, true) or nil
		focus.missile, focus.accuracy, focus.aim = nil, nil, nil
	end
	local ok, why = pawait(magic.cast(s.id, how ~= "fists" and target.id or nil))
	recharge.other_cast()
	if not run.active() then return true end
	targets.cast_at(target, ok, why)
	if not ok and spells.missing_component(s, why) then
		local reason = "missing components for " .. s.name
		local next_spell = casting.attack_spell(target, row, casting.damage_of(target, row))
		if next_spell then
			run.note_once(spells.revision, reason .. ", using " .. next_spell.name)
		else
			arms.no_supplies(row, reason, s)
		end
	elseif not ok and no_mana(why) then
		-- Not the monster's doing: it is not given up for this.
		state.mana_wait = os.clock() + MANA_WAIT
	elseif not ok and (why == "refused (0x001D)" or why == "failed (0x001D)" or why == "failed (0x0402)") then
		-- A busy caster or a fizzle says nothing about this monster.
		task.sleep(BUSY)
	elseif not ok and why ~= "stopped" then
		run.log_as("CastInfo", "%s on %s: %s", s.name, target.name, tostring(why))
		local now = targets.current()
		if now ~= nil then
			now.failed = (now.failed or 0) + 1
			-- A cast gets a try more than a swing: a fizzle is not the monster's doing.
			if now.failed >= S.get("BlacklistMonsterAttemptCount") + 1 then
				targets.blacklist(target.id, target.name, "spells keep failing")
			end
		end
		task.sleep(A_MOMENT)
	elseif ok then
		run.log_as("SpellCast", "%s at %s", s.name, target.name)
		focus = targets.fight_with(target.id)
		if focus then
			focus.failed, focus.engaged = 0, true
			if volley and focus.volley == volley then
				if volley.count == 0 then volley.first = os.clock() end
				volley.count, volley.last = volley.count + 1, os.clock()
			end
			if how == "drain" then focus.drains = (focus.drains or 0) + 1 end
			focus.transfers = transfer and (focus.transfers or 0) + 1 or 0
			if transfer then
				local after = vitals.share(how)
				local dry = focus.dry or {}
				dry[how] = before and after and after > before and 0 or (dry[how] or 0) + 1
				focus.dry = dry
			end
		end
		casting.jiggle(target)
	end
	return true
end

-- Whether monster `o` has a vulnerability on it that the macro cast and that has not run out.
function casting.vulned(o)
	local on = o ~= nil and state.debuffed[o.id] or nil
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
function casting.vulned_by_any(o)
	if casting.vulned(o) or fellows.peer_vulned(o.id) then
		return true
	end
	local imp = state.debuffed[o.id] and state.debuffed[o.id][spells.DEBUFFS.imperil]
	return imp ~= nil and imp.at ~= nil and (imp.lasts == nil or os.clock() < imp.at + imp.lasts)
end

return casting
