-- Read-only snapshots for a supervisor. Only the fields below are exported, never session
-- credentials, chat, inventory contents, or raw log lines.
local M = {}
local S = require("settings")
local check = require("buffcheck")
local feedback = require("feedback")
local gear = require("gear")
local patrol = require("patrol")
local pets = require("pets")
local vendors = require("vendor")

-- Whether the player has the snapshots exported.
local watching = false
function M.watching() return watching end
function M.set_watching(v) watching = v end

-- Object IDs can repeat across worlds. Keep the world out of the path itself.
function M.path()
	local world = tostring((session.info() or {}).world or "")
	local hash = 5381
	for i = 1, #world do hash = (hash * 33 + string.byte(world, i)) % 4294967296 end
	return string.format("monitor/%08x-%08x.json", hash, game.player.id or 0)
end

local function counters(out, E)
	local t = E.tally()
	out.ended_at = t.ended_at
	out.xp_gained, out.xp_hour = t.xp, E.xp_hour(t)
	out.kills, out.deaths, out.reached = t.kills, t.deaths, t.waypoints
	out.recovered = t.recovered or 0
	out.journey_starts = t.journey_starts or 0
	out.attacks, out.last_attack, out.looted = t.swings, t.last_attack, t.looted
	out.hits, out.criticals, out.damage, out.misses = t.hits, t.criticals, t.damage, t.misses
	out.hits_taken, out.damage_taken, out.evades = t.hits_taken, t.damage_taken, t.evades
	out.last_hit, out.last_hit_kind, out.last_attacker = t.last_hit, t.last_hit_kind, t.last_attacker
	out.spell_hits, out.spell_damage = t.spell_hits, t.spell_damage
	out.spell_damage_taken, out.spells_resisted = t.spell_damage_taken, t.spells_resisted
	out.rests, out.recharges = t.rests, t.recharges
	out.retreats = t.retreats
	out.stuck, out.skipped, out.given_up = t.stuck, t.skipped, t.given_up
	out.summons, out.summon_attempts = t.summons or 0, t.summon_attempts or 0
	out.buffs, out.heals = t.buffs, t.heals
	out.buff_trips, out.bot_buffs = t.buff_trips or 0, t.buffbot_buffs or 0
	out.buff_visits = t.buff_visits or 0
	out.vendor_trips, out.bought, out.sold = t.trips or 0, t.bought or 0, t.sold or 0
	out.notes = t.notes or 0
end

-- Subscribe for a single frame per export. Polling the full set of window,
-- camera and input facts every frame would charge even an idle character.
local window, pending
local function sample(facts)
	off("frame.facts", sample)
	pending = false
	local w = facts.window
	window = w and (w.minimized and "minimized" or w.foreground and "foreground" or "background")
end

-- A gap between Tank callbacks does not by itself identify its cause.
-- Keep it visible for a minute after callbacks resume.
local tick, gap, gap_at, sampled
local function observe()
	if not pending then
		on("frame.facts", sample)
		pending, sampled = true, os.clock()
	end
end

function M.tick(E)
	if not M.watching() and not E.trip() and not E.btrip() then
		tick = nil
		return
	end
	local now = os.clock()
	if gap_at and now - gap_at >= 60 then gap, gap_at = nil, nil end
	if tick and now - tick >= 3 then
		gap, gap_at = math.floor(now - tick + 0.5), now
	end
	tick = now
	E.trips.tick(E, window, now)
	if (E.trip() or E.btrip()) and (not sampled or now - sampled >= 1) then observe() end
end

function M.snapshot(E)
	local info = session.info() or {}
	local p, t, r = game.player.position or {}, E.tally(), E.route()
	local weapon, left, ammo = gear.worn()
	local visit = E.btrip() and E.btrip().asked_at and E.buff_check()
	local fellowship = game.player.fellowship
	local disabled = {}
	for domain in pairs(E.paused_domains()) do table.insert(disabled, domain) end
	table.sort(disabled)
	local out = {
		version = 1, time = os.time(), world = info.world, character = game.player.name,
		window = window, update_gap = gap,
		fellows = fellowship and #fellowship.members, leading = fellowship and fellowship.leader == game.player.id,
		phase = info.phase, portal = info.portal_space == true, level = game.player.level,
		style = S.get("CombatStyle"), style_used = gear.style(), stance = game.player.combat_mode, summon = S.get("SummonPets"),
		weapon = weapon and weapon.name,
		offhand = left and left.name, ammo = ammo and ammo.name, loaded = ammo and ammo.stack,
		pet = pets.name(), pet_status = pets.status(),
		hunt = E.going() and E.going().name or E.hunt_name(), traveling = E.going() ~= nil or E.hunt_due() == true,
		destination_error = E.destination_error() or E.state() == "Waiting for enemies" and r and r.wait_reason or nil,
		recovering = E.corpse() and (1 + #E.corpse().earlier) or 0,
		buffbot_stage = E.btrip() and E.btrip().stage,
		buff_landed = visit and visit.landed,
		buff_kept = visit and visit.kept,
		buff_other = visit and visit.other,
		buff_announced = E.btrip() and E.btrip().announced,
		buff_elapsed = E.btrip() and E.btrip().last_buff and math.max(0, math.floor(os.clock() - E.btrip().last_buff)),
		supply = E.supply(), vendor_reason = E.vendor_reason(),
		vendor = E.trip() and E.trip().vendor.name,
		vendor_stage = E.trip() and (E.trip().action or E.trip().stage),
		vendor_stop = E.trip() and E.trip().at, vendor_stops = E.trip() and #E.trip().stops,
		buff_ready = E.buff_check() and E.buff_check().ready, buff_expected = E.buff_check() and E.buff_check().expected,
		buff_missing = E.buff_check() and E.buff_check().missing, buff_required = E.buff_check() and E.buff_check().required,
		buff_retry = E.btrip() and E.btrip().resume_at and math.max(0, math.ceil(E.btrip().resume_at - os.clock())),
		cell = p.cell, x = p.x, y = p.y, z = p.z, ns = p.ns, ew = p.ew,
		running = E.running() == true, paused = E.paused() == true, state = E.going() and "Traveling" or E.state(),
		blocked = table.concat(disabled, ", "), stopped = E.why_stopped(), pause_reason = E.why_paused(),
		target = E.target() and E.target().name, target_id = E.target() and E.target().id,
		route = r and (E.route_name() or S.get("Route")), waypoint = r and r.at, points = r and #r.points or 0,
		detours = r and r.detours or 0,
		holding = r and r.dungeon ~= nil and (E.route_done() == true or E.state() == "Waiting for enemies"),
		patrol = E.scan_status(), combat = S.get("EnableCombat"), navigation = S.get("EnableNav"),
		targeting = S.get("TargetSelectMethod"),
		decision = E.state() == "Resting" and E.rest_detail() or E.target() and E.target().reason,
		free_slots = game.inventory.free_slots, pyreals = vendors.coins(),
	}
	if r and r.covered and not r.modified then
		out.visited, out.rooms = r.visited, r.total
		if r.traps and #r.traps > 0 then out.trap_count = #r.traps end
	end
	local avoiding = {}
	for name in pairs(E.danger() or {}) do
		if E.dangerous(name) then table.insert(avoiding, name) end
	end
	table.sort(avoiding)
	if #avoiding > 0 then out.avoiding = table.concat(avoiding, ", ") end
	counters(out, E)
	gear.report_skills(out, weapon)
	out.damage_6s = feedback.damage()
	if E.running() or t.ended_at then out.started_at = t.started_at end
	local target = E.target() and game.world:get(E.target().id)
	if target then
		local hp = target:health()
		out.aim, out.accuracy = E.target().aim, E.target().accuracy
		out.target_health = hp and hp.fraction
		out.target_distance = target:distance()
		local pos = target.position
		if pos and patrol.block(p) == patrol.block(pos) then
			local x, y, z = E.global_of(p)
			local tx, ty, tz = E.global_of(pos)
			if x and tx then out.dx, out.dy, out.dz = tx - x, ty - y, tz - z end
		end
	end
	for _, name in ipairs({ "health", "stamina", "mana" }) do
		local v = game.player[name]
		if v then out[name], out[name .. "_max"] = v.current, v.max end
	end
	return out
end

-- Escape every control character, including newlines in world names.
local function quote(s)
	return '"' .. string.gsub(s, '[%c"\\]', function(c)
		return string.format("\\u%04x", string.byte(c))
	end) .. '"'
end

local last, path

-- Only the opt-in file needs a local map. Keep the other creatures
-- anonymous. The target already has its own marker.
local function surroundings(E, out)
	local x, y, z = E.global_of(out)
	if not x or out.portal then return end
	local block = patrol.block(out)
	local dots, count = {}, 0
	local nearby = game.world:find({ monster = true, within = 20, sort = "distance", limit = 25 })
	for i, o in ipairs(nearby) do
		if i == 25 then out.nearby_limited = true break end
		local p = o.position
		local tx, ty, tz = E.global_of(p)
		if tx and patrol.block(p) == block and math.abs(tz - z) <= 4 and not o:iid(44) then
			local hp = o:health()
			if not hp or hp.fraction ~= 0 then
				count = count + 1
				if o.id ~= out.target_id then
					table.insert(dots, { math.round((tx - x) * 10), math.round((ty - y) * 10), math.round((tz - z) * 10) })
				end
			end
		end
	end
	out.nearby, out.monsters = count, dots
	local timed, earliest = 0, nil
	local effects = game.player.enchantments or {}
	local report = check.report(E, effects)
	out.buff_ready, out.buff_expected, out.buff_missing, out.buff_required = nil, nil, nil, nil
	if report then
		out.buff_ready, out.buff_expected, out.buff_missing = report.ready, report.expected, report.missing
		out.buff_next, out.buff_next_name, out.buff_required = report.due, report.first, report.required
		out.buff_landed, out.buff_kept, out.buff_other, out.buff_announced = report.landed, report.kept, report.other, report.announced
		if #report.buffs > 0 then out.buff_set = report.buffs end
	end
	for _, e in ipairs(effects) do
		if e.category and e.beneficial ~= false and e.remaining and e.remaining > 0 and e.remaining < math.huge then
			timed = timed + 1
			earliest = math.min(earliest or e.remaining, e.remaining)
		end
	end
	out.timed_buffs, out.buff_seconds = timed, earliest and math.ceil(earliest)
end

function M.reset()
	if pending then off("frame.facts", sample) end
	pending, window, tick, gap, gap_at = nil, nil, nil, nil, nil
	last, path, sampled = nil, nil, nil
end

function M.write(E, leaving, periodic)
	-- The character and world can be gone before context.end arrives. Mark the
	-- last sample offline in the same file without inventing a missing player.
	if leaving then
		if not last then return true end
		last.time, last.phase, last.state = os.time(), "offline", "Offline"
		last.running, last.paused, last.portal, last.traveling = false, false, false, false
		last.target, last.target_id, last.decision, last.pause_reason = nil, nil, nil, nil
		last.target_health, last.target_distance, last.aim, last.accuracy = nil, nil, nil, nil
		last.dx, last.dy, last.dz, last.preview = nil, nil, nil, nil
		last.passages, last.portals, last.traps, last.trap_count = nil, nil, nil, nil
		last.stopped, last.blocked, last.buffbot_stage, last.vendor_stage = nil, nil, nil, nil
		last.vendor, last.vendor_stop, last.vendor_stops, last.vendor_reason, last.supply = nil, nil, nil, nil, nil
		last.buff_ready, last.buff_expected, last.buff_missing, last.buff_retry = nil, nil, nil, nil
		last.buff_landed, last.buff_kept, last.buff_other, last.buff_announced = nil, nil, nil, nil
		last.buff_set, last.buff_next, last.buff_next_name, last.buff_required = nil, nil, nil, nil
		last.window, last.update_gap, last.buff_elapsed = nil, nil, nil
		last.attack_skill, last.attack_value, last.attack_base = nil, nil, nil
		last.melee_defense, last.melee_base, last.missile_defense, last.missile_base = nil, nil, nil, nil
		last.magic_defense, last.magic_base = nil, nil
		last.pet, last.pet_status = nil, nil
		last.nearby, last.nearby_limited, last.monsters = nil, nil, nil
		last.timed_buffs, last.buff_seconds, last.damage_6s = nil, nil, nil
		counters(last, E)
		E.trips.snapshot(last)
	elseif game.player.id and game.player.id ~= 0 then
		observe()
		last, path = M.snapshot(E), M.path()
		E.trips.snapshot(last)
		surroundings(E, last)
		-- Only the file includes the upcoming positions, in tenths of a meter
		-- like Navigator's preview. The snapshot service stays small.
		local r = E.route()
		if r and r.dungeon and not last.portal and patrol.block(last) == r.dungeon then
			local preview = not E.route_done() and patrol.preview(r)
			last.preview = preview and preview.points or nil
			last.passages, last.portals, last.traps = patrol.nearby(r, last)
		end
	else
		return true
	end
	local fields = {}
	for k, v in pairs(last) do
		if type(v) == "string" then
			table.insert(fields, quote(k) .. ":" .. quote(v))
		elseif k == "buff_set" then
			local rows, size = {}, 0
			for i, buff in ipairs(v) do
				local row = "[" .. quote(buff[1]) .. "," .. tostring(buff[2]) .. "," .. quote(buff[3]) .. "]"
				size = size + #row + 1
				if size > 24576 then break end
				rows[i] = row
			end
			table.insert(fields, '"buff_set":[' .. table.concat(rows, ",") .. ']')
		elseif k == "preview" or k == "monsters" or k == "passages" or k == "portals" or k == "traps" then
			local points = {}
			for i, point in ipairs(v) do
				points[i] = "[" .. table.concat(point, ",") .. "]"
			end
			table.insert(fields, quote(k) .. ':[' .. table.concat(points, ",") .. ']')
		elseif type(v) == "boolean" or (type(v) == "number" and math.abs(v) < math.huge) then
			table.insert(fields, quote(k) .. ":" .. tostring(v))
		end
	end
	table.sort(fields)
	local json = "{" .. table.concat(fields, ",") .. "}\n"
	if periodic then
		-- Give the disk write its own callback. Logging out or replacing this
		-- sample in between must never bring an older character back online.
		local sample = last
		task.sleep(0)
		if sample ~= last or not M.watching() or sample.phase == "offline" then return "canceled" end
	end
	local publish = files.publish_data or files.save_data
	return publish(path, json)
end

return M
