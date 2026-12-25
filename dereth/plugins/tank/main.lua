-- Tank: an unattended macro in the manner of VTank. It walks a route (a VTank .nav file), fights
-- the monsters it meets along the way, loots their corpses by a loot profile (a VTank .utl file),
-- heals and rests as it needs to, gets itself unstuck, and stops or recalls when the pack is full,
-- it has died too often, or it has run long enough.
--
-- /tank start | pause | stop    run the macro (or resume it), pause it keeping the run, or stop it
-- /tank toggle                  run (or resume) the macro, or pause it when it runs: VTank's
--                               Run Macro switch, for a hotkey
-- /tank forcebuff | cancelforcebuff   cast every buff again now (VTank's Force Buff), or stop doing so
-- /tank status                  what it is doing, and the run's tally
-- /tank log [n]                 the last n lines of the run's log
-- /tank trips [n]               recent shop and buffbot visits, including previous logins
-- /tank traps [clear]           check or clear buff loss spots in this dungeon
-- /tank set <setting> <value>   change a setting (/tank settings lists them)
-- /tank route <file>            the route, from the routes folder ("none" for none)
-- /tank route new [kind]        a new route (circular, linear or once), made in the game:
-- /tank route add [coords]      a point here (or at the selected portal, vendor or NPC, which the
--                               route then uses), or at coordinates
-- /tank route portal | talk | vendor   a waypoint using the selected portal or NPC (used once), the
--                               selected NPC (used until it tells the character something), or
--                               the selected vendor (opened)
-- /tank route jump <heading> <true|false> <ms> [forward|strafeleft|straferight]
--                               a jump here: faces the heading, holds shift (walks) or not, and
--                               charges the jump that long before leaping
-- /tank route pause <ms> | chat <text> | recall <spell id> | checkpoint
-- /tank route reverse | points | save <file>   run it the other way round, list it, save it as a
--                               VTank .nav
-- /tank route new follow        a follow route of the selected character (route add sets whom
--                               it follows to the selection)
-- /tank fellow [create <name>]  check the group or create an XP fellowship
-- /tank join [leader]           ask the selected or named leader for a fellowship invitation
-- /tank join status | cancel    check or cancel automatic acceptance of that invitation
-- /tank follow [name]           follow the selected character (or the one named): VTank's FC
-- /tank jump <heading> <true|false> <ms> [direction]   one jump now
-- /tank hunt <place>            travel there (walking, portals, recalls), then run the macro; a
--                               place is "42.2N 33.8E", a cell "0x019E0140", a dungeon's or a
--                               place's name ("Tusker Abode", as the Navigator lists it), "portal
--                               <name>" (where a known portal sends), or "lifestone" / "marketplace"
-- /tank go <place>              travel there, the macro stopped (a place as hunt takes it)
-- /tank give <item> to <person> | pickup <item> | useon <item> on <target>
--                               quest steps: hand an item to a person, pick one up off the ground,
--                               use one on something (a route waiting for each, see quest.lua)
-- /tank profile <file>          the loot profile, from the profiles folder ("none" for none)
-- /tank vendor                  sell loot, refill supplies, buy notes and return
-- /tank vendor set|sell|notes    assign the selected merchant, or give its name after the job
-- /tank notes value [reserve]   buy this denomination from surplus cash (zero switches it off)
-- /tank buffbot [set [name]]    go to the buffbot, ask it for buffs, and come back; with set, the
--                               selected player (or the nearest of that name) becomes the buffbot
-- /tank buffbot status          show the expected buffs and time remaining without asking for buffs
-- /tank buffbot require active [ranks]    add timed benefits, optionally at their current ranks
-- /tank sell                    sell and buy at the vendor whose wares are open
-- /tank lootcontainer           take from the open container what the loot profile takes (VTank's
--                               "Loot this Container")
-- /tank buy [<count> <item>]    buy the item up to the count at vendors (0 takes it off); alone,
--                               the buy list
-- /tank monsters                the monster list; /tank monster <field> <value> <name> sets a row
--                               (priority, attack, ring, streak, damage, weapon, offhand, exvuln,
--                               petdmg, or a debuff on/off)
-- /tank import <file.usd>       read a VTank settings profile from the data folder
-- /tank export <file.usd>       save the settings and monster list as one
-- /tank files                   what is in the data folder
-- /tank meta <file.met>         run a VTank meta with the macro ("none" for none)
-- /tank vt <command>            a VTank command, as a meta types it (/vt opt set, /vt nav load, ...)
--
-- Routes and profiles are looked for in the plugin's data folder (where the player puts files
-- for it) before its own routes/ and profiles/ folders.
--
-- Each thing it does without a click of yours (combat, nav, loot, heal, buff, craft) needs a world
-- that allows it.

local S = require("settings")
local monsters = require("monsters")
local spells = require("spells")
local profile = require("profile")
local metas = require("metas")
local window = require("window")
local buffs = require("buffs")
local recharge = require("recharge")
local routes = require("routes")
local vendors = require("vendor")
local gear = require("gear")
local fellows = require("fellows")
local quest = require("quest")
local bb = require("buffbot")
local pets = require("pets")

-- The words after /tank route that change the route rather than load one.
local ROUTE_EDITS = { new = true, add = true, jump = true, pause = true, chat = true, recall = true,
	checkpoint = true, reverse = true, points = true, save = true, portal = true, talk = true, vendor = true }
local E = require("engine")
local run = require("run")
local patrol = require("patrol")
local monitor = require("monitor")

metas.E = E
metas.import = profile.import
metas.export = profile.export
metas.set_in_text = profile.set_in_text
E.command = metas.command
-- The meta is checked whenever the macro decides what to do; a resumed run starts its "seconds in
-- state" again.
E.before_tick = metas.decide
E.on_resume = metas.resumed
E.on_stop = function()
	metas.stop()
end
-- The meta the settings name, read with the other files. It is read in a task, so that a large
-- one takes as many entries as it needs; one asked for while another is being read is read next.
local loading, wanted = nil, nil -- the read under way (its name and task), and the one asked after it
local function note_loaded(name, m, why)
	if m == nil then
		E.note("meta %s does not read: %s", name, tostring(why))
	else
		local n = 0
		for _ in pairs(m.states) do
			n = n + 1
		end
		E.note("meta %s: %d states%s", name, n,
			#m.unsupported > 0 and ("; not carried: " .. table.concat(m.unsupported, "; ")) or "")
	end
end
-- `late`: the read was asked for by one that finished after its caller had gone on, so the run
-- and the window catch up with this one however it goes.
local function load_meta(name, late)
	if name == nil or name == "" then
		metas.stop()
		metas.meta, metas.name = nil, nil
		if late and E.on_files then
			E.on_files()
		end
		return
	end
	if metas.name == name and metas.meta ~= nil then
		return
	end
	local text = E.read_file("metas", name)
	if text == nil then
		E.note("no meta %s", name)
		if late and E.on_files then
			E.on_files()
		end
		return
	end
	local waited = false
	local this = { name = name }
	loading = this
	this.task = task.spawn(function()
		local ok, m, why = pcall(metas.load, text, name)
		if not ok then
			m, why = nil, E.plain_error(m)
		end
		if loading == this then
			loading = nil
		end
		note_loaded(name, m, why)
		local after = wanted
		wanted = nil
		if after ~= nil and after ~= name then
			load_meta(after, waited or late)
		elseif waited or late then
			-- Read after its caller went on: the window, then the run, catch up with it, each in an
			-- entry of its own.
			task.sleep(0)
			if E.on_files then
				E.on_files()
			end
			task.sleep(0)
			if m ~= nil and E.running() then
				metas.start()
			end
		end
	end)
	waited = true
	if loading == this then
		-- Still being read: the meta it replaces (stopped) is no longer the macro's meanwhile.
		metas.meta, metas.name = nil, nil
	end
end
-- Whether a meta is being read over several entries: whoever shows it waits for the read's end,
-- which shows it again.
E.meta_loading = function()
	return loading ~= nil
end
E.on_load_meta = function(name)
	if loading ~= nil and loading.task ~= nil and coroutine.status(loading.task) == "dead" then
		-- A read stopped without finishing (over its budget past catching).
		loading = nil
	end
	if loading ~= nil then
		wanted = name or ""
		return
	end
	load_meta(name)
end

window.build(E)

-- Whether the macro is running, published as `running` on the status board where the host keeps
-- one, so that a looter hears it change and waits while the macro loots by its own profile.
local board = host.has("status") and status or nil
local published = nil
function E.publish_running()
	local running = E.running() == true
	if board ~= nil and running ~= published then
		published = running
		board.publish("running", running)
	end
end
E.publish_running()

-- Services for the other plugins in this client, as VTank answered UtilityBelt: the meta's state
-- and the settings, read and set; and whether the macro is running, for a plugin that asks
-- instead, or on a host without the status board.
services.offer("running", function()
	return E.running() == true
end)
-- The run's tally in words, for a plugin that logs the run.
services.offer("tally", function()
	return { running = E.running(), state = E.state(), tally = E.tally_text() }
end)
services.offer("get_meta_state", function()
	return metas.meta and metas.meta.state or nil
end)
services.offer("set_meta_state", function(args)
	local state = type(args) == "table" and args.state or args
	assert(metas.meta ~= nil, "no meta is loaded")
	assert(metas.meta.states[tostring(state)] ~= nil, "the meta has no state " .. tostring(state))
	metas.meta:set_state(tostring(state))
	return metas.meta.state
end)
services.offer("get_setting", function(args)
	local name = type(args) == "table" and args.name or args
	return S.get(tostring(name))
end)
services.offer("set_setting", function(args)
	assert(type(args) == "table", "set_setting takes { name, value }")
	local done, why = S.set(tostring(args.name), args.value, false)
	assert(done, tostring(why))
	window.sync_setting(S.name(tostring(args.name)))
	return S.get(tostring(args.name))
end)

local dirty = false
local function refresh()
	dirty = false
	window.refresh(E)
end

-- A burst of notes or state changes needs only one update to the run log.
run.on_state = function() dirty = true end
run.on_note = run.on_state
local shown_route, shown_at, shown_reverse
local function show_patrol()
	local r = E.route()
	if r and (not r.dungeon or E.route_done() or patrol.block(game.player.position) ~= r.dungeon) then r = nil end
	if r ~= shown_route or (r and (r.at ~= shown_at or r.reversed ~= shown_reverse)) then
		shown_route, shown_at, shown_reverse = r, r and r.at, r and r.reversed
		if board then board.publish("patrol", patrol.preview(r)) end
		dirty = true
	end
end
task.every(250, function()
	monitor.tick(E)
	E.retreat.sample(E)
	show_patrol()
	if dirty then
		refresh()
	end
end)

services.offer("snapshot", function() return monitor.snapshot(E) end)

local retry_export
local function publish(leaving, periodic)
	if not monitor.watching() or (not leaving and retry_export and os.clock() < retry_export) then return end
	local ok, saved = pcall(monitor.write, E, leaving == true, periodic)
	if ok and saved == "canceled" then return end
	if ok and saved then
		if retry_export then E.note("Status export resumed.") end
		retry_export = nil
	elseif not leaving then
		-- One busy write should not end the export. Back off on repeated failures
		-- so an unavailable folder cannot interrupt the hunt every second.
		local first = retry_export == nil
		retry_export = os.clock() + (first and 2 or 61)
		if first then E.note("Could not write the monitor file. Retrying.") end
	end
end
local function set_export(enabled)
	if not enabled then monitor.reset() end
	retry_export = nil
	monitor.set_watching(enabled)
	publish()
	window.win:get("watch").value = monitor.watching()
end
task.every(1000, function()
	patrol.traps.sample(E)
	if window.locate(E) then refresh() end
	if monitor.watching() then task.spawn(publish, false, true) end
	window.coverage.refresh(E, window.win)
end)

-- A manual run, pause, stop or patrol supersedes the delayed start at login.
local scan, login_timer
local function cancel_login()
	if login_timer then
		task.cancel(login_timer)
		login_timer = nil
	end
end

local function cancel_pending()
	cancel_login()
	if E.going() then
		E.set_going(nil)
		nav.stop()
		E.note("journey canceled")
		E.show_status()
		return "Journey canceled."
	end
	if scan then
		scan = nil
		E.set_scan_status("Scan canceled.")
		return E.scan_status()
	end
	return false
end

local function map_dungeon(run_after)
	E.set_destination_error(nil)
	if scan then
		cancel_pending()
		refresh()
		return
	end
	local here = game.player.position
	local block = patrol.block(here)
	if not block or E.running() or window.recording or (E.route_edited() and E.route() and (not E.route().dungeon or E.route().modified)) then
		E.set_scan_status(not block and "Enter a dungeon first." or E.running() and "Stop Tank before mapping."
			or window.recording and "Stop recording first." or "Save your edited route first.")
		E.note("%s", E.scan_status())
		chat.print("[Tank] " .. E.scan_status())
		refresh()
		return
	end
	cancel_pending()
	local token, previous = { start = run_after }, E.route()
	scan = token
	E.set_scan_status("Reading dungeon...")
	refresh()
	task.spawn(function()
		task.sleep(0)
		local function active()
			return scan == token and not E.running() and not window.recording and previous == E.route() and not (previous and previous.modified)
				and patrol.block(game.player.position) == block
		end
		local ok, r, why = pcall(patrol.plan, here, active, function(n)
			if scan ~= token then return end
			E.set_scan_status(string.format("Mapping dungeon • %d cells%s", n, token.start and " • Start queued" or ""))
			dirty = true
		end)
		if scan ~= token then return end
		local ready = false
		if not active() then
			cancel_pending()
		elseif not ok or not r then
			E.set_scan_status(why or "Could not read this dungeon.")
			E.set_destination_error(E.scan_status())
			if not ok then E.note("Dungeon scan: %s", E.plain_error(r)) end
		else
			E.set_route_name(string.format("Patrol %04X", block))
			E.set_route_edited(true)
			E.set_route(r, E.route_name())
			E.set_scan_status(string.format("Patrol ready • %d rooms • Press Start", r.total))
			ready = S.get("EnableNav")
			if not ready then E.set_scan_status("Patrol ready • Turn on navigation") end
		end
		scan = nil
		if ready and token.start then
			E.hunt_at(nil)
			E.set_scan_status(nil)
			E.on_start()
		else
			chat.print("[Tank] " .. E.scan_status())
		end
		refresh()
	end)
end

-- Start the macro, or resume it where it was paused (`opts` as `E.start` takes them).
local function start(opts)
	E.set_destination_error(nil)
	if scan and not opts and not E.hunt() then
		scan.start = true
		E.set_scan_status("Mapping dungeon • Start queued")
		refresh()
		return
	end
	cancel_pending()
	E.set_scan_status(nil)
	if E.running() then
		E.resume("by you")
		refresh()
		return
	end
	S.load()
	E.load_files()
	if E.route() and E.route().dungeon and not E.hunt() and patrol.block(game.player.position) ~= E.route().dungeon then
		E.set_scan_status("Map this dungeon or choose another route first.")
		E.note("%s", E.scan_status())
		refresh()
		return
	end
	-- The meta is checked before the macro first acts, as VTank checks it before the macro's own
	-- work.
	metas.start()
	E.start(opts)
	refresh()
end
E.on_start = start

local function run_here_or_resume()
	if not E.running() then E.hunt_at(nil) end
	start()
end

-- VTank's Run Macro switch, as its hotkey works it: run (or resume), or pause the run under way.
local function toggle()
	if scan and scan.start then
		cancel_pending()
		refresh()
	elseif E.running() and not E.paused() then
		E.pause("by you")
	else
		run_here_or_resume()
	end
end

-- VTank's "Loot this Container", now: the open container taken from by the loot profile.
local function loot_container()
	if game.inventory.open_container == nil then
		return "no container is open"
	end
	task.spawn(function()
		local ok, why = E.loot_container()
		if not ok then
			E.note("%s", why)
		end
		refresh()
	end)
	return "looting the open container"
end

-- VTank's Force Buff: every buff cast again now, whatever time it has left; a pause holds it and
-- a resume carries it on. With the macro stopped, a run for the buffs alone, which ends with them.
function E.force_buff()
	E.note("%s", buffs.start_force())
	if not E.running() then
		start({ buff_only = true })
	end
end

-- What changed the files or the run's state shows in the window.
E.on_files = function()
	window.build(E)
	refresh()
end

on("world.object_created", function(e)
	if E.running() then
		E.object_created(e.id)
	end
end)

-- An object gone: a kill counted while running, and a ghost forgotten whenever.
on("world.object_removed", function(e)
	vendors.forget_pickup(e.id)
	E.object_removed(e.id)
end)

-- The Tank in the player's other clients: a fellow of its own on this machine (PeerFellow).
on("peers.message", function(e)
	fellows.heard(e)
end)

-- Tells to the character: VTank's fellowship commands, with AutoFellowManagement; the buffbot's
-- answers while the macro waits on it; and what the game says of a corpse a death left.
on("chat.line", function(e)
	fellows.chat_line(e)
	bb.chat_line(e, fellows.parse_tell)
	pets.chat_line(e)
	E.corpse_line(e)
end)

-- Total XP changes independently of skill purchases or the source of a gain.
on("character.xp", function(e)
	if E.running() and e.gained > 0 then E.count("xp", e.gained) end
end)

on("character.vital", function(e)
	recharge.changed(e)
	if E.running() and e.vital == "health" and e.previous and e.current < e.previous then
		E.set_hurt_at(os.clock())
	end
end)

on("character.enchantment_removed", function(e)
	patrol.traps.removed(E, e.spell)
end)

on("session.portal_enter", function() patrol.traps.cancel() end)

on("character.death", function()
	patrol.traps.cancel()
	if E.running() then
		E.died()
	end
end)

local destination_name = patrol.destination_name

-- A world may supply no portal table at all. An exact name on one visible
-- entrance is enough to learn the destination on the first trip.
local function nearby_portal(text)
	local pick
	local want = string.lower(text)
	for _, o in ipairs(game.world:find({ class = "Portal", within = 60 })) do
		local name = string.lower(o.name or "")
		if o.position and (name == want or destination_name(name) == want) then
			if pick then return nil, "several nearby portals match " .. text end
			pick = { entrance = { id = o.id, name = o.name, from = o.position } }
		end
	end
	return pick
end

-- A place as the chat says it: map coordinates, else its cell.
local function said_place(p)
	if p.ns ~= nil then
		return string.format("%.1f%s %.1f%s", math.abs(p.ns), p.ns < 0 and "S" or "N", math.abs(p.ew),
			p.ew < 0 and "W" or "E")
	end
	return string.format("cell 0x%08X", p.cell or 0)
end

-- The places the client knows by the name `text` (without case), as the Navigator lists them: the
-- dungeon each portal leads into (by where it sends), the place outdoors each other portal sends
-- to, and the towns and landmarks; one each for a spot several portals lead to. And the names the
-- search found that are not exactly it.
local function named_places(text, browsing)
	if nav.search == nil or not host.has("nav.journey") then
		return {}, {}
	end
	local want = destination_name(string.lower(text))
	local r = nav.search(want, { portals = true, places = true, kind = { "town", "landmark" }, limit = browsing and 24 or 50 })
	local out, seen, near = {}, {}, {}
	local function add(name, kind, place, shown, portal)
		local key = kind .. "|" .. (place.ns ~= nil and string.format("%.2f,%.2f", place.ns, place.ew)
			or string.format("%d:%.0f,%.0f", place.cell or 0, place.x or 0, place.y or 0))
		if not browsing and string.lower(name) ~= want then
			near[name] = true
		elseif not seen[key] then
			seen[key] = true
			table.insert(out, { name = name, kind = kind, place = place, shown = shown, portal = portal })
		end
	end
	for _, e in ipairs(r.items or {}) do
		if e.list == "portal" then
			if e.retired == nil and e.to ~= nil then
				local to = e.to.ns ~= nil and { ns = e.to.ns, ew = e.to.ew }
					or { cell = e.to.cell, x = e.to.x, y = e.to.y, z = e.to.z }
				if to.ns == nil then
					-- A named dungeon covers the map. Its drop is the
					-- destination only when approaching from outside.
					to.drop = true
					add(destination_name(e.name), "dungeon", to, e.from or to, e.name)
				else
					-- Hunting there means inside the dungeon beside it: its portal, of the same
					-- name, is gone through on arrival when no dungeon beside it is known.
					to.portal_named = string.lower(destination_name(e.name))
					add(destination_name(e.name), "destination", to, to, e.name)
				end
			end
		elseif e.at ~= nil then
			local at = e.at.ns ~= nil and { ns = e.at.ns, ew = e.at.ew } or { cell = e.at.cell, x = e.at.x, y = e.at.y, z = e.at.z }
			add(e.name, e.kind, at, at)
		end
	end
	-- Hunting is mostly done inside: a dungeon first, then the rest as the client found them.
	for i, f in ipairs(out) do f.order = i end
	table.sort(out, function(a, b)
		if (a.kind == "dungeon") ~= (b.kind == "dungeon") then return a.kind == "dungeon" end
		return a.order < b.order
	end)
	local others = {}
	for n in pairs(near) do
		table.insert(others, n)
	end
	table.sort(others)
	return out, others, (r.total or 0) > #(r.items or {})
end

-- The inside of a dungeon whose portal stands at `place` (a landmark named for the dungeon, the
-- land a portal of the same name leads to, a portal seen there): where a hunt at that place
-- means to hunt. Answers the place inside and the dungeon's name, or nil.
local function dungeon_beside(place)
	if not nav.known_portals or not host.has("nav.journey") or place == nil then return end
	local near = place.entrance and place.entrance.from or place
	local ok, list = pcall(nav.known_portals, { near = near, within = 30, limit = 8 })
	if not ok or type(list) ~= "table" then return end
	for _, p in ipairs(list) do
		local to = p.to
		if p.retired == nil and to and to.ns == nil and to.cell and to.cell % 65536 >= 0x100 then
			return { cell = to.cell, x = to.x, y = to.y, z = to.z, drop = true }, destination_name(p.name or "")
		end
	end
end

local function find_places(query)
	local items, _, more = named_places(query, true)
	-- A world may not publish its portals. Keep a visible entrance
	-- usable on the first trip, even without a known landing.
	if #items == 0 then
		local want = string.lower(query)
		for _, o in ipairs(game.world:find({ class = "Portal", within = 60, sort = "distance", limit = 32 })) do
			if o.position and o.name and string.find(string.lower(o.name), want, 1, true) then
				local entrance = { id = o.id, name = o.name, from = o.position }
				table.insert(items, { name = destination_name(o.name), kind = "entrance",
					place = { entrance = entrance }, shown = o.position })
			end
		end
	end
	local rows = {}
	for i, f in ipairs(items) do rows[i] = { f.name, f.kind, said_place(f.shown) } end
	local prompt = #rows == 0 and "No matches" or more and "Type more to narrow the list" or "Select a place"
	window.show_places(query, items, rows, prompt)
end

-- Whether the character stands in a dungeon named `want` (lowercase): one a known portal of that
-- name leads into, or one it went into by a portal of that name.
local function inside_named(want)
	local block = patrol.block(game.player.position)
	if not block then return false end
	local names = {}
	local via = E.entrances()[block] or (E.hunt_entrance() and E.hunt_entrance().block == block and E.hunt_entrance())
	if via then table.insert(names, via.entrance.name) end
	if host.has("nav.journey") and nav.known_portals then
		for _, e in ipairs(nav.known_portals({ landblock = block, limit = 128 })) do
			if not e.retired and e.name and patrol.block(e.to) == block and patrol.block(e.from) ~= block then
				table.insert(names, e.name)
			end
		end
	end
	for _, name in ipairs(names) do
		if string.lower(destination_name(name)) == want then return true end
	end
	return false
end

-- Several entrances can have the same name. A hunt in the
-- current dungeon has no reason to choose a different entrance.
local function current_dungeon(found)
	local here = game.player.position
	local block = patrol.block(here)
	if not block then return end
	local current
	for _, f in ipairs(found) do
		if f.kind == "dungeon" then
			if f.place.cell == here.cell then return f.place end
			if patrol.block(f.place) == block then current = current or f.place end
		end
	end
	return current
end

-- The place a name names, or nil and what to say. A dungeon of the name is taken over a place
-- outdoors of the same name (a portal to the land beside a dungeon is often named for it); more than
-- one of the kind taken, or none at all, is said with the places it could be.
local function place_named(text, hunting)
	local found, others = named_places(text)
	if #found == 0 then
		local nearby, problem = nearby_portal(text)
		if nearby or problem then return nearby, problem end
		if #others == 0 then
			return nil, "no place named " .. text .. " is known"
		end
		local some = {}
		for i = 1, math.min(5, #others) do
			some[i] = others[i]
		end
		return nil, string.format("no place named %s is known; did you mean %s?", text, table.concat(some, ", "))
	end
	local dungeons = {}
	for _, f in ipairs(found) do
		if f.kind == "dungeon" then
			table.insert(dungeons, f)
		end
	end
	local current = hunting and current_dungeon(dungeons)
	if current then return current end
	-- Inside a dungeon of this name already, though no journey knows a portal into it: hunt here.
	if hunting and inside_named(destination_name(string.lower(text))) then
		local here = game.player.position
		return { cell = here.cell, x = here.x, y = here.y, z = here.z, drop = true }
	end
	local pick = #dungeons > 0 and dungeons or found
	if #pick == 1 then
		return #dungeons == 0 and dungeon_beside(pick[1].place) or pick[1].place
	end
	local listed = {}
	for i, f in ipairs(pick) do
		listed[i] = string.format("%s (%s) at %s", f.name, f.kind, said_place(f.shown))
	end
	return nil, string.format("%s names %d places: %s; use Find to choose one", text, #pick,
		table.concat(listed, "; "))
end

-- A hunting place as typed: map coordinates, a cell, a known portal's destination, a recall's, or
-- the name of a dungeon or a place the client knows (`place_named`). Answers nil and what to say
-- when it is none of them.
local function hunting_place(words)
	local rest = string.match(table.concat(words, " ", 2), "^%s*(.-)%s*$")
	if words[1] == "hunt" and string.lower(rest) == "here" then
		local here = game.player.position
		if patrol.block(here) then
			return { cell = here.cell, x = here.x, y = here.y, z = here.z, drop = true }
		end
		return nil, "enter a dungeon or use Start to hunt outdoors"
	end
	local ns, nsh, ew, ewh = string.match(rest, "^([%d%.]+)%s*([NnSs])[,%s]*([%d%.]+)%s*([EeWw])$")
	if ns ~= nil then
		if not tonumber(ns) or not tonumber(ew) then return nil, "check the coordinates" end
		local n = tonumber(ns) * ((nsh == "S" or nsh == "s") and -1 or 1)
		local e = tonumber(ew) * ((ewh == "W" or ewh == "w") and -1 or 1)
		return { ns = n, ew = e }
	end
	local cell = string.match(rest, "^0[xX](%x+)$")
	if cell ~= nil then
		if #cell > 8 or tonumber(cell, 16) == 0 then return nil, "check the cell id" end
		return { cell = tonumber(cell, 16) }
	end
	local portal = string.match(rest, "^portal%s+(.+)$")
	if portal ~= nil then
		local found = named_places(portal)
		local current = words[1] == "hunt" and current_dungeon(found)
		if current then return current end
		if #found == 0 then
			local nearby, problem = nearby_portal(portal)
			if nearby or problem then return nearby, problem end
		end
		-- Search accepts a short name. The journey requires the actual portal name.
		if #found == 1 and found[1].portal then portal = found[1].portal end
		return { portal = portal }
	end
	if rest == "lifestone" or rest == "marketplace" then
		return { recall = rest }
	end
	if rest ~= "" then
		return place_named(rest, words[1] == "hunt")
	end
	return nil
end

local function failed_destination(why)
	E.set_destination_error(why)
	E.note("%s", why)
	chat.print("[Tank] " .. string.upper(string.sub(why, 1, 1)) .. string.sub(why, 2) .. ".")
	refresh()
end

-- The Tank goes hunting: travel to `place`, then run the macro there.
local function hunt(place, name)
	cancel_pending()
	-- A destination beside a dungeon: inside it, when the client knows the way in.
	if rawget(place, "portal_named") then place = dungeon_beside(place) or place end
	if E.route() and E.route().rooms then
		-- An automatic circuit belongs to the old hunt. Keep hand-edited routes.
		E.forget_route()
	end
	E.hunt_at(place, name)
	window.hunt_draft = nil
	if window.destination and window.destination.place ~= place then window.destination = nil end
	window.win:get("hunt_at").value = name
	-- A run under way travels there at its next step (a meta's line, say); else the run starts
	-- by traveling there.
	E.set_hunt_due(E.running())
	if E.running() and not E.trip() and not E.btrip() then nav.stop() end
	start()
	chat.print("[Tank] Hunting at " .. name .. ".")
end

-- The character's settings come with it; the macro starts by itself if told to.
on("context.begin", function(e)
	if e.context ~= "world" then return end
	E.forget_route()
	E.forget_hunt()
	window.hunt_draft, window.destination, window.places = nil, nil, nil
	bb.reset()
	patrol.traps.reset()
	fellows.clear_requests()
	gear.clear_used()
	vendors.forget_pickup()
	monsters.forget()
	E.forget_kept_log()
	S.load()
	E.load_corpse()
	-- Why the last run stopped for good (and logged out), said once at the next login.
	local last = store.character.tank_last_stop
	if last and last.why then
		chat.print("[Tank] The last run stopped: " .. last.why .. ".")
		store.character.tank_last_stop = nil
	end
	E.load_files()
	window.build(E)
	refresh()
	if S.get("StartOnLogin") then
		-- A moment in, so what other plugins type at login is done first.
		login_timer = task.after(10000, function()
			login_timer = nil
			if S.get("StartOnLogin") and not E.running() and not scan then
				E.note("starting by itself (StartOnLogin)")
				local name = S.get("HuntOnLogin")
				if name == "" then
					start()
				else
					local place, why = hunting_place({ "hunt", name })
					if place then
						hunt(place, name)
					else
						E.set_scan_status("Login hunt skipped • Check the destination")
						E.note("login hunt skipped: %s", why or name)
						refresh()
					end
				end
			end
		end)
	end
end)

on("context.end", function()
	cancel_pending()
	E.stop("left the world")
	publish(true)
	monitor.reset()
	retry_export = nil
	monitor.set_watching(false)
	window.clear_session()
end)

-- Travel to `place` by a journey, the macro stopped: a run's last step (a meta's leaving of a
-- dungeon), or the player's. The journey is the client's, through portals and by recalls, or by
-- handing a token back where a person sends the character on (asked first).
local function go(place, name)
	cancel_pending()
	E.set_destination_error(nil)
	if E.running() then
		E.stop("going to " .. name)
	end
	local trip = { name = name }
	E.set_going(trip)
	E.set_scan_status(nil)
	E.show_status()
	E.note("going to %s", name)
	task.spawn(function()
		local function active() return E.going() == trip end
		local ok, r = E.travel(place, "to " .. name, active)
		if not active() then return end
		E.set_going(nil)
		if not ok then E.set_destination_error("Could not get to " .. name .. " • " .. tostring(r)) end
		E.show_status()
		E.note(ok and "arrived at %s" or "did not get to %s: %s", name, tostring(r))
		E.save_log()
		refresh()
	end)
end

-- A quest step (see quest.lua), finished before what typed it goes on when it can wait (a route's
-- chat waypoint), else in a task of its own.
local function quest_step(step)
	local function run()
		local ok, line = quest.run(E, step)
		E.note("%s", line)
		chat.print("[Tank] " .. line)
		return ok
	end
	if coroutine.isyieldable() then
		return run()
	end
	task.spawn(run)
	return true
end

-- The vendor trip, now: within the run, or a run for it alone. Answers the line to tell.
local function vendor_go(why)
	local line = E.vendor_trip(why)
	if E.trip() ~= nil and not E.running() then
		start({ trip_only = true })
	end
	return line
end

-- The buffbot trip, now: within the run, or a run for it alone. Answers the line to tell.
local function buffbot_go(why)
	local line = bb.start(why, nil, true)
	if E.btrip() ~= nil and not E.running() then
		start({ btrip_only = true })
	end
	return line
end

-- Trade with the open vendor by profile, now.
local function trade_now()
	local shop = vendor.info()
	if not shop or not shop.id then
		return "no vendor's wares are open"
	end
	task.spawn(function()
		vendors.trade(E, E.note, nil, shop.id)
		refresh()
	end)
	return "selling and buying"
end

-- One jump now, as the route's jump waypoint would make it.
local function jump_now(j)
	task.spawn(function()
		local ok, why = pawait(nav.jump({ heading = j.heading, walk = j.shift, ms = j.ms, direction = j.direction }))
		E.note(ok and "jumped" or "jump: %s", tostring(why))
	end)
end

-- Follow a character, as VTank's MiniRemote FC follows the selected one: the macro's route
-- becomes a follow route of it (or of the character named, near or not). Answers the line to
-- tell.
local function follow(name)
	local who = nil
	if name ~= nil and string.find(name, "@", 1, true) then
		return name .. " is on another world"
	elseif name ~= nil and name ~= "" then
		who = E.character_named(name) or { name = name, id = 0 }
	else
		local why
		who, why = routes.selected_character()
		if who == nil then
			return why
		end
	end
	E.set_route(routes.new("follow", who), "made in the game")
	E.set_route_edited(true)
	E.set_route_name(nil)
	return "following " .. tostring(who.name) .. (E.running() and "" or " once the macro runs")
end
E.follow = follow

-- Read a VTank settings profile from the data folder; answers the line to tell.
local function import_settings(name)
	local text = files.data(name) or files.data("profiles/" .. name)
	if text == nil then
		return "No " .. name .. " in the data folder."
	end
	local ok, line = pcall(profile.import, text)
	E.load_files()
	return ok and line or ("could not read " .. name .. ": " .. E.plain_error(line))
end

-- Save the settings, the monster list, the items, consumables and buffs as a VTank settings
-- profile, in a task (the spell book read first where it has not been); `tell` hears the line
-- to tell.
local function export_settings(name, tell)
	if not string.find(string.lower(name), "%.usd$") then
		name = name .. ".usd"
	end
	task.spawn(function()
		local ok, why = pcall(function()
			return files.save_data(name, profile.export())
		end)
		tell(ok and ("Saved " .. name .. ".") or ("Could not save " .. name .. ": " .. E.plain_error(why)))
		window.build(E)
		refresh()
	end)
end

local read_book

local function open_window(id)
	window.win[id]:show()
	window.visible(id, true)
	refresh()
end

on("ui.clicked", function(e)
	if e.window == "remote" then
		-- VTank's remote control: F, CF and FC.
		if e.id == "F" then
			E.force_buff()
		elseif e.id == "CF" then
			E.note("%s", buffs.cancel_force())
		elseif e.id == "FC" then
			E.note("route: %s", follow(nil))
			window.build(E)
		end
		refresh()
		return
	end
	if not window.win[e.window] then
		return
	end
	local win = window.win
	if e.id == "setup" or e.id == "editor" or e.id == "activity" then
		open_window(e.id)
		return
	elseif e.id == "places" then
		local query = win:get("hunt_at").value or ""
		win:get("place_query").value = query
		find_places(query)
		open_window("places")
		return
	elseif e.id == "place_hunt" or e.id == "place_go" then
		local p = window.places
		local chosen = p and p.items[p.selected]
		-- A hunt at a portal or a place beside a dungeon is a hunt inside it: the dungeon of the
		-- same name in the list, or the one a portal standing there leads into.
		if chosen and e.id == "place_hunt" and chosen.kind ~= "dungeon" then
			local inside
			for _, f in ipairs(p.items) do
				if f.kind == "dungeon" and string.lower(f.name) == string.lower(chosen.name) then
					inside = f
					break
				end
			end
			if not inside then
				local place, name = dungeon_beside(chosen.place)
				if place then inside = { name = name ~= "" and name or chosen.name, kind = "dungeon", place = place } end
			end
			if inside then
				E.note("hunting inside %s, not at its door", inside.name)
				chosen = inside
			end
		end
		if chosen then
			window.destination, window.hunt_draft = not chosen.place.entrance and chosen or nil, chosen.name
			win:get("hunt_at").value = chosen.name
			win.places:close()
			if e.id == "place_go" then go(chosen.place, chosen.name) else hunt(chosen.place, chosen.name) end
		end
		return
	elseif e.id == "edit_route" then
		win:get("editor_pages").selected = window.ROUTE_PAGE
		open_window("editor")
		return
	elseif e.id == "open_buffs" then
		win:get("setup_pages").selected = window.BUFFS_PAGE
		read_book()
	elseif e.id == "loot_container" then
		E.note("%s", loot_container())
	elseif e.id == "map_dungeon" or e.id == "patrol_now" then
		map_dungeon(e.id == "patrol_now")
		return
	elseif e.id == "start" then
		run_here_or_resume()
	elseif e.id == "stop" then
		cancel_pending()
		E.stop("stopped by you")
	elseif e.id == "pause" then
		cancel_pending()
		E.pause("by you")
	elseif e.id == "forcebuff" then
		E.force_buff()
	elseif e.id == "cancelforcebuff" then
		E.note("%s", buffs.cancel_force())
	elseif e.id == "vendor_set" or e.id == "vendor_seller" or e.id == "vendor_notes" then
		local role = e.id == "vendor_set" and "Vendor" or e.id == "vendor_seller" and "SellVendor" or "NoteVendor"
		E.note("%s", vendors.set_vendor(game.selection(), role))
		window.sync_setting(role)
	elseif e.id == "clear:Vendor" or e.id == "clear:SellVendor" or e.id == "clear:NoteVendor" then
		local role = string.sub(e.id, 7)
		E.note("%s", vendors.clear(role))
		window.sync_setting(role)
	elseif e.id == "vendor_status" then
		open_window("preview")
		window.preview.show(E, win, true)
	elseif e.id == "preview_keep" or e.id == "preview_release" then
		window.preview.edit(E, win, e.id == "preview_keep")
	elseif e.id == "preview_refresh" then
		window.preview.show(E, win)
	elseif e.id == "vendor_go" then
		E.note("%s", vendor_go("by you"))
	elseif e.id == "vendor_trade" then
		E.note("%s", trade_now())
	elseif e.id == "buffbot_set" or e.id == "quick_bot" then
		E.note("%s", bb.set_buffbot(game.selection()))
		window.sync_setting("Buffbot")
	elseif e.id == "clear_bot" then
		S.set("Buffbot", "")
		window.sync_setting("Buffbot")
	elseif e.id == "buffbot_status" then
		open_window("coverage")
		window.coverage.refresh(E, win, true)
		return
	elseif e.id == "buffbot_learn" or e.id == "coverage_learn" then
		E.note("%s", bb.learn())
		window.coverage.refresh(E, win, true)
	elseif e.window == "coverage" then
		window.coverage.choose(E, win, e.id)
	elseif e.id == "buffbot_go" then
		E.note("%s", buffbot_go("by you"))
	elseif e.id == "hunt" or e.id == "go" then
		local text = win:get("hunt_at").value or ""
		if e.id == "hunt" and text:match("^%s*$") and patrol.block(game.player.position) then text = "here" end
		local chosen = window.destination
		local place, why
		if chosen and chosen.name == text then
			place = chosen.place
		else
			place, why = hunting_place({ e.id, text })
		end
		if place == nil then
			failed_destination(why or "enter a place or coordinates like 42.2N 33.8E")
		elseif e.id == "go" then
			go(place, text)
		else
			hunt(place, text)
		end
	elseif string.sub(e.id or "", 1, 4) == "use:" then
		local line = window.use_selected(string.sub(e.id, 5))
		if line ~= nil then
			E.note("%s", line)
			window.build(E)
		end
	elseif e.id == "r_load_go" then
		local name = win:get("r_load").value or ""
		S.set("Route", name)
		E.set_route_edited(false)
		E.set_route_name(nil)
		E.set_scan_status(nil)
		E.load_files()
		window.sync_setting("Route")
		window.refresh_route(E)
	elseif e.id == "import" then
		local name = win:get("import_file").value or ""
		if name ~= "" then
			E.note("%s", import_settings(name))
			window.build(E)
		end
	elseif e.id == "export" then
		local name = win:get("export_name").value or ""
		if name ~= "" then
			export_settings(name, function(line)
				E.note("%s", line)
			end)
		end
	else
		window.rebuild, window.files_changed, window.jump_now, window.vt = false, false, nil, nil
		window.quest = nil
		local was_meta = S.get("Meta")
		local line = window.clicked(E, e)
		if line ~= nil then
			E.note("%s", line)
		end
		-- A quest step's button does it now, as the player's /tank line does.
		if window.quest ~= nil then
			metas.command(window.quest)
		end
		-- A control that stands for one of VTank's commands runs it, as `/tank vt` does.
		if window.vt ~= nil then
			metas.command(window.vt)
		end
		if window.files_changed then
			E.load_files()
		end
		-- A new meta made: the meta the settings name now.
		if S.get("Meta") ~= was_meta then
			E.load_files()
		end
		if window.jump_now ~= nil then
			jump_now(window.jump_now)
		end
		if window.rebuild then
			window.build(E)
		else
			window.refresh_route(E)
		end
	end
	refresh()
end)

-- A setting changed in the window: kept, and the files it names read again.
on("ui.changed", function(e)
	if e.window == "remote" then
		-- VTank's remote control: C (follow around corners) and the target lock.
		local name = ({ C = "FollowAroundCorners", lock = "TargetLock" })[e.id]
		if name ~= nil then
			S.set(name, e.value == true)
			E.note("%s %s", name, e.value == true and "on" or "off")
			window.build(E)
		end
		return
	end
	if not window.win[e.window] then
		return
	end
	if e.id == "place_query" then
		find_places(e.value or "")
		return
	end
	-- The meta editor's fields: the rule they hold follows (the window built again for a kind).
	window.rebuild, window.note = false, nil
	if window.meta_changed(e) then
		if window.note ~= nil then
			E.note("meta: %s", window.note)
		end
		if window.rebuild then
			window.build(E)
		end
		return
	end
	if e.id == "r_record" then
		window.recording = e.value == true
		window.recorded_at = nil
		E.note(window.recording and "route: recording while walking" or "route: recording stopped")
		window.refresh_route(E)
		return
	end
	-- A log type switched on or off, as VTank's /vt log <type> on|off.
	local kind = string.match(e.id or "", "^log:(.+)$")
	if kind ~= nil then
		metas.command("/vt log " .. kind .. (e.value == true and " on" or " off"))
		return
	end
	if e.id == "trips" then
		window.trips = e.value == true
		refresh()
		return
	end
	if e.id == "watch" then
		set_export(e.value == true)
		return
	end
	local name = window.changed(e)
	if e.id == "hunt_at" and (E.destination_error() or window.location) then
		E.set_destination_error(nil)
		refresh()
	end
	if name == "EnableNav" then
		E.set_scan_status(nil)
		refresh()
	elseif name == "Buffbot" or name == "BuffbotMinutes" then
		refresh()
	end
	-- The remote control shown or hidden, and its switches kept with the settings they show.
	if name == "MiniRemote" or name == "FollowAroundCorners" or name == "TargetLock" then
		window.build_remote()
	end
	if name == "Route" or name == "LootProfile" or name == "Meta" then
		if name == "Route" then
			E.set_route_edited(false)
			E.set_route_name(nil)
			E.set_scan_status(nil)
		end
		E.load_files()
		-- A meta read: its states to set in the window.
		if name == "Meta" then
			window.build(E)
		end
		refresh()
	end
end)

-- The spell book read for the Buffs page's list, a page a frame, once.
local reading_book = false
read_book = function()
	if spells.ready() or reading_book then
		return
	end
	reading_book = true
	task.spawn(function()
		buffs.want_settings()
		pcall(spells.refresh, true)
		reading_book = false
		window.build(E)
	end)
end

-- The remote control opens with the window, while MiniRemote is on: a window opens only when the
-- player asks.
on("ui.opened", function(e)
	window.visible(e.window, true)
	if e.window == "main" then
		window.build_remote()
		refresh()
	elseif e.window == "activity" then
		refresh()
	end
end)

on("ui.closed", function(e)
	window.visible(e.window, false)
end)

on("ui.selected", function(e)
	if not window.win[e.window] then
		return
	end
	if e.id == "setup_pages" or e.id == "editor_pages" then
		if e.id == "setup_pages" and e.rows and e.rows[1] == window.BUFFS_PAGE then
			read_book()
		elseif e.id == "editor_pages" and e.rows and e.rows[1] == window.SETTINGS_PAGE then
			window.refresh_settings()
		end
		refresh()
	else
		window.rebuild = false
		window.selected(E, e)
		if window.rebuild then
			window.build(E)
		end
		refresh()
	end
end)

-- Recording a route while walking: a point each time the character has gone RouteRecordMetres
-- from the last one the recorder added.
task.every(250, function()
	if not window.recording then
		return
	end
	local x, y = E.global_of(game.player.position)
	if x == nil then
		return
	end
	local last = window.recorded_at
	if last ~= nil and math.sqrt((x - last[1]) ^ 2 + (y - last[2]) ^ 2) < S.get("RouteRecordMetres") then
		return
	end
	window.recorded_at = { x, y }
	E.note("%s", "route: " .. routes.add_point_here(E))
	window.refresh_route(E)
end)

-- With ManaChargesWhenOff, worn items are kept filled from stones and charges while the macro is
-- stopped too (VTank's option), once a minute.
task.every(60000, function()
	if not E.running() and S.get("ManaChargesWhenOff") and E.can("craft") then
		task.spawn(function()
			local ok, line = recharge.refill_worn()
			if line ~= nil then
				E.note("%s", line)
			end
		end)
	end
end)

-- A heartbeat in the log: vitals and the tally once a minute while running.
task.every(60000, function()
	if E.running() then
		E.note("%s: %s", E.state(), E.tally_text())
	end
	refresh()
	E.save_log()
end)

local function tank_command(args, words)
	local w = words[1]
	local changed
	if w == "setup" or w == "edit" or w == "activity" then
		open_window(w == "edit" and "editor" or w)
		return
	elseif w == "patrol" then
		map_dungeon(words[2] == "start")
		return
	elseif w == "monitor" then
		if words[2] == "on" or words[2] == "off" then
			set_export(words[2] == "on")
		end
		chat.print("[Tank] " .. (monitor.watching() and ("Writing " .. monitor.path())
			or "Monitor off. /tank monitor on"))
		return
	elseif w == "start" then
		run_here_or_resume()
		chat.print(scan and "[Tank] Starting when the patrol is ready." or E.running() and "[Tank] Started."
			or "[Tank] Could not start. Check the run log.")
	elseif (w == "hunt" or w == "go") and words[2] ~= nil then
		local place, why = hunting_place(words)
		if place == nil and why ~= nil then
			failed_destination(why)
		elseif place == nil then
			chat.print("[Tank] /tank " .. w .. " 42.2N 33.8E | 0x019E0140 | <dungeon or place name> | portal <name> | lifestone | marketplace")
		elseif w == "go" then
			-- Its notes show in the window; the window is not built again for it.
			go(place, table.concat(words, " ", 2))
			return
		else
			hunt(place, table.concat(words, " ", 2))
		end
	elseif quest.parse(words) ~= nil then
		-- As for a journey: the step's note is all it changes in the window, and the window is
		-- not built again in the moment the step ends, which would make that moment long.
		quest_step(quest.parse(words))
		return
	elseif w == "stop" then
		cancel_pending()
		E.stop("stopped by you")
		chat.print("[Tank] Stopped.")
	elseif w == "pause" then
		local canceled = cancel_pending()
		E.pause("by you")
		chat.print("[Tank] " .. (canceled or "Paused."))
	elseif w == "toggle" then
		toggle()
	elseif w == "lootcontainer" then
		chat.print("[Tank] " .. loot_container())
	elseif w == "forcebuff" then
		E.force_buff()
	elseif w == "cancelforcebuff" then
		chat.print("[Tank] " .. buffs.cancel_force())
	elseif w == "status" or w == nil then
		if w == nil then open_window("main") end
		chat.print(string.format("[Tank] %s%s%s. %s", not E.running() and E.scan_status() or E.state(),
			E.why_paused() and (" (" .. E.why_paused() .. ")") or E.target() and E.target().name and (" on " .. E.target().name) or "",
			metas.meta and (", meta " .. tostring(metas.name) .. " in " .. tostring(metas.meta.state)) or "", E.tally_text()))
	elseif w == "traps" then
		chat.print("[Tank] " .. patrol.traps.command(E, patrol.block(game.player.position), words[2]))
		return
	elseif w == "trips" then
		E.trips.print(words)
	elseif w == "log" then
		local n = tonumber(words[2]) or 10
		for i = math.max(1, #E.log() - n + 1), #E.log() do
			chat.print("[Tank] " .. E.log()[i])
		end
	elseif w == "settings" then
		-- Forty lines a frame, within what a plugin may print in one.
		task.spawn(function()
			for i, name in ipairs(S.names()) do
				chat.print(string.format("[Tank] %s = %s", name, tostring(S.get(name))))
				if i % 40 == 0 then
					task.sleep(0)
				end
			end
		end)
	elseif w == "set" and words[2] ~= nil and words[3] ~= nil then
		local value = table.concat(words, " ", 3)
		local ok, why = S.set(words[2], value)
		chat.print(ok and string.format("[Tank] %s = %s", words[2], tostring(S.get(words[2]))) or ("[Tank] " .. why))
		if not ok then return end
		changed = S.name(words[2])
		if S.name(words[2]) == "Route" then
			E.set_route_name(nil)
			E.set_route_edited(false)
			E.set_scan_status(nil)
		end
		if S.name(words[2]) == "Route" or S.name(words[2]) == "LootProfile" then
			E.load_files()
		end
	elseif w == "meta" and words[2] ~= nil then
		local name = words[2] == "none" and "" or table.concat(words, " ", 2)
		S.set("Meta", name)
		E.load_files()
		if E.running() then
			metas.start()
		end
		chat.print("[Tank] Meta: " .. (name ~= "" and name or "none"))
	elseif w == "vt" then
		-- VTank's commands, typed by hand as a meta types them.
		metas.command("/vt " .. args:gsub("^%s*vt%s*", ""))
	elseif w == "import" and words[2] ~= nil then
		-- A VTank settings profile from the data folder.
		chat.print("[Tank] " .. import_settings(table.concat(words, " ", 2)))
	elseif w == "export" and words[2] ~= nil then
		-- The settings and monster list, as a VTank settings profile in the data folder.
		export_settings(table.concat(words, " ", 2), function(line)
			chat.print("[Tank] " .. line)
		end)
	elseif w == "files" then
		for _, f in ipairs(files.data_list()) do
			chat.print("[Tank] " .. f)
		end
	elseif w == "monsters" then
		for _, r in ipairs(monsters.rows()) do
			local d = {}
			for k, on in pairs(r.debuffs or {}) do
				if on then
					table.insert(d, k)
				end
			end
			table.sort(d)
			chat.print(string.format("[Tank] %s: priority %d, %s%s%s, damage %s%s%s%s%s", r.name, r.priority or 1,
				r.attack == false and "debuff only" or "attack", r.ring and ", rings" or "", r.streak and ", streaks" or "",
				r.damage or "auto",
				(r.weapon or "") ~= "" and (", weapon " .. r.weapon) or "",
				(r.offhand or "") ~= "" and (", offhand " .. r.offhand) or "",
				#d > 0 and (", debuffs " .. table.concat(d, " ")) or "",
				(r.exvuln or "none") ~= "none" and (", extra vuln " .. r.exvuln) or "") ..
				((r.petdmg or "pauto") ~= "pauto" and (", pet " .. r.petdmg) or ""))
		end
	elseif w == "monster" and words[2] ~= nil and words[3] ~= nil then
		-- /tank monster <field> <value> <name ...>, or /tank monster remove <name ...>
		local field = string.lower(words[2])
		if field == "remove" then
			local name = table.concat(words, " ", 3)
			chat.print(monsters.remove(name) and ("[Tank] Removed " .. name .. ".") or ("[Tank] No row " .. name .. "."))
		else
			local value = words[3]
			local name = table.concat(words, " ", 4)
			if name == "" then
				name = monsters.DEFAULT
			end
			local row = monsters.find(name) or {}
			local fields = {}
			if field == "priority" and tonumber(value) then
				fields.priority = tonumber(value)
			elseif field == "attack" or field == "ring" or field == "streak" then
				-- VTank's A, R and S columns.
				fields[field] = value == "on" or value == "true"
			elseif field == "damage" then
				fields.damage = string.lower(value)
			elseif field == "weapon" or field == "offhand" then
				-- A weapon's name may have spaces: /tank monster weapon "Long Sword" <name> is not
				-- possible, so the weapon is named with underscores for spaces.
				fields[field] = (string.gsub(value, "_", " "))
			elseif field == "exvuln" then
				-- VTank's Ex. Vuln: an element's vulnerability cast as well, `auto` for the damage
				-- type's, `none` for none.
				fields.exvuln = string.lower(value)
			elseif field == "petdmg" then
				-- VTank's PetDmg: the element of the pet summoned for it (pauto, auto, none, or an
				-- element).
				fields.petdmg = string.lower(value)
			elseif spells.DEBUFFS[field] ~= nil or field == "vuln" then
				local d = row.debuffs or {}
				d[field] = value == "on" or value == "true"
				fields.debuffs = d
			else
				chat.print("[Tank] /tank monster priority|attack|ring|streak|damage|weapon|offhand|exvuln|petdmg|<debuff> <value> <name>")
				return
			end
			monsters.set(name, fields)
			chat.print("[Tank] " .. name .. ": " .. field .. " " .. value)
		end
	elseif w == "fellow" then
		chat.print("[Tank] " .. fellows.command(words))
		return
	elseif w == "join" then
		chat.print("[Tank] " .. fellows.join(table.concat(words, " ", 2)))
		return
	elseif w == "follow" then
		-- VTank's MiniRemote FC: a follow route of the selected character (or the one named).
		chat.print("[Tank] " .. follow(table.concat(words, " ", 2)))
	elseif w == "route" and ROUTE_EDITS[string.lower(words[2] or "")] then
		chat.print("[Tank] Route: " .. tostring(routes.edit(E, string.lower(words[2]), words)))
		if string.lower(words[2]) == "save" then changed = "Route" end
	elseif w == "jump" then
		local j = routes.jump_of(words, 2)
		if j == nil then
			chat.print("[Tank] /tank jump <heading> <true|false> <ms> [forward|strafeleft|straferight]")
		else
			task.spawn(function()
				local ok, why = pawait(nav.jump({ heading = j.heading, walk = j.shift, ms = j.ms, direction = j.direction }))
				chat.print(ok and "[Tank] Jumped." or ("[Tank] Jump: " .. tostring(why)))
			end)
		end
	elseif w == "vendor" then
		local roles = { set = "Vendor", supplies = "Vendor", sell = "SellVendor", notes = "NoteVendor" }
		local cmd = string.lower(words[2] or "")
		if cmd == "" then
			chat.print("[Tank] Vendor trip: " .. vendor_go("by a command"))
		elseif cmd == "status" and not words[3] then
			window.preview.show(E)
		elseif cmd == "keep" or cmd == "release" then
			chat.print("[Tank] " .. vendors.keep(E, table.concat(words, " ", 3), cmd == "keep"))
		elseif roles[cmd] then
			local name = table.concat(words, " ", 3)
			local o = vendors.nearby(name)
			changed = roles[cmd]
			chat.print("[Tank] " .. vendors.set_vendor(o, changed))
		elseif cmd == "clear" and roles[string.lower(words[3] or "set")] and not words[4] then
			changed = roles[string.lower(words[3] or "set")]
			chat.print("[Tank] " .. vendors.clear(changed))
		else
			chat.print("[Tank] /tank vendor status | /tank vendor [set|sell|notes] [name] | /tank vendor clear [supplies|sell|notes] | /tank vendor keep|release <item>")
		end
	elseif w == "notes" then
		chat.print("[Tank] " .. vendors.notes(not words[4] and words[2], words[3]))
		window.sync_setting("NoteReserve")
		changed = "TradeNoteValue"
	elseif w == "buffbot" then
		local action = string.lower(words[2] or "")
		if action == "status" and not words[3] then
			bb.status()
		elseif action == "require" then
			chat.print("[Tank] " .. bb.require_buff(table.concat(words, " ", 3)))
			window.coverage.refresh(E, window.win, true)
		elseif action == "learn" and not words[3] then
			chat.print("[Tank] " .. bb.learn())
		elseif action == "set" then
			-- The selected player, or the nearest one in sight of the name given.
			local name = string.lower(table.concat(words, " ", 3))
			local o = game.selection()
			if name ~= "" then
				o = game.world:first({ class = "Player", sort = "distance" }, function(p)
					return string.lower((string.gsub(p.name or "", "^%+", ""))) == name
				end)
			end
			chat.print("[Tank] " .. bb.set_buffbot(o))
			changed = "Buffbot"
		elseif action == "clear" and not words[3] then
			S.set("Buffbot", "")
			changed = "Buffbot"
			chat.print("[Tank] Buffbot cleared.")
		elseif action == "" then
			chat.print("[Tank] Buffbot trip: " .. buffbot_go("by a command"))
		else
			chat.print("[Tank] /tank buffbot [set [name]|require <spell>|require active [ranks]|learn|status|clear]")
		end
	elseif w == "sell" then
		chat.print("[Tank] " .. trade_now())
	elseif w == "buy" then
		local n = tonumber(words[2] or "")
		if n ~= nil and words[3] ~= nil then
			local at = table.find(words, "@")
			local name = table.concat(words, " ", 3, at and (at - 1) or #words)
			local source = at and table.concat(words, " ", at + 1) or nil
			chat.print("[Tank] " .. vendors.set_buy(name, math.floor(n), source))
			changed = "BuyList"
		else
			local held = vendors.held_counts()
			for _, r in ipairs(vendors.buy_list()) do
				chat.print(string.format("[Tank] buy %s up to %d (%d held)%s", r.name, r.count,
					vendors.held(r.name, held), r.shop and (" at " .. r.shop.name) or ""))
			end
		end
	elseif (w == "route" or w == "profile") and words[2] ~= nil then
		local name = words[2] == "none" and "" or table.concat(words, " ", 2)
		changed = w == "route" and "Route" or "LootProfile"
		S.set(changed, name)
		if w == "route" then
			E.set_route_name(nil)
			E.set_scan_status(nil)
			E.set_route_edited(false)
		end
		E.load_files()
		chat.print("[Tank] " .. (w == "route" and "Route: " or "Loot profile: ") .. (name ~= "" and name or "none"))
	else
		chat.print("[Tank] /tank start | pause | stop | setup | edit | activity | patrol | monitor on/off | toggle | forcebuff | status | log [n] | trips [n] | traps [clear] | settings | set <setting> <value> | route <file> | profile <file> | fellow [create <name>] | join [leader|status|cancel]")
	end
	-- What a command changed shows in the window (a meta still being read, once it is read).
	if changed == "Route" or changed == "LootProfile" then
		-- Read the directory and update the file pickers separately from parsing the file.
		local win = window.win
		task.after(0, function()
			if window.win == win then
				window.sync_setting(changed)
				refresh()
			end
		end)
		return
	elseif changed then
		window.sync_setting(changed)
	elseif w ~= "start" and w ~= "stop" and w ~= "pause" and w ~= "toggle" and w ~= "status" and w ~= "log" and w ~= "settings" and w ~= "monsters" and w ~= "files" and w ~= "route" and w ~= "hunt" and w ~= nil
		and w ~= "buy" and w ~= "vendor" and w ~= "sell" and not (w == "meta" and E.meta_loading()) then
		window.build(E)
	end
	refresh()
end

commands.add("tank", "/tank start | pause | stop | setup | edit | activity | patrol | monitor on/off | toggle | forcebuff | status | log [n] | trips [n] | traps [clear] | settings | set <setting> <value> | route <file> | profile <file> | hunt <place> | go <place> | fellow [create <name>] | join [leader|status|cancel] | give <item> to <person> | pickup <item> | useon <item> on <target> | vendor | buffbot | sell | buy", tank_command)

-- A `/tank` line a meta's chat action or a route's chat waypoint types is answered as the player's
-- would be (a line a plugin types never reaches its own command).
metas.tank_line = function(line)
	local rest = string.gsub(line, "^%s*[/@][Tt][Aa][Nn][Kk]%s*", "")
	local words = {}
	for word in string.gmatch(rest, "%S+") do
		table.insert(words, word)
	end
	tank_command(rest, words)
end
