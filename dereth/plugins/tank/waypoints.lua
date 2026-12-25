-- The route's waypoints of more than a place: a chat line, a jump, a portal, someone to talk to, a
-- vendor, a checkpoint.

local parts = require("parts")
local run = require("run")
local places = require("places")
local domains = require("domains")
local track = require("track")
local walk = require("walk")
local journey = require("journey")
local S = require("settings")
local vendors = require("vendor")

local waypoints = {}
parts.waypoints = waypoints

local state = {
	portal_tries = 0, -- how many times the portal of the waypoint reached was used
}

-- How near its waypoint what it names is looked for, meters.
local AT_WAYPOINT = 15

-- The object a waypoint names: by its id when the client still knows it, else the nearest one of
-- its name (or of `class` when it has no name) near the character.
local function named_object(p, class)
	if p.id ~= nil and p.id ~= 0 then
		local o = game.world:get(p.id)
		if o ~= nil then
			return o
		end
	end
	local filter = { within = AT_WAYPOINT, sort = "distance" }
	if p.name ~= nil and p.name ~= "" then
		filter.name = p.name
	else
		filter.class = class
	end
	return game.world:first(filter)
end

-- How many times an NPC Talk waypoint's NPC is used, waiting a while each time for its tell.
local NPC_TALK_TRIES, NPC_TALK_WAIT = 12, 5
-- How long a checkpoint waits for the server to place the character on it, and how long between
-- steps forward while it does not.
local CHECKPOINT_WAIT, CHECKPOINT_INCH = 20, 3
-- How long a step forward is, how often the answer is looked for, and how long a host that cannot tell
-- waits, milliseconds.
local INCH, CHECKPOINT_LOOK, CHECKPOINT_BLIND = 250, 200, 1000

-- A checkpoint (VTank's): the character stands at the waypoint until the server tells it is
-- there, its own word on where the character stands (`Movement_PositionEvent`, which runs a
-- little behind the client's); while the server places it elsewhere, it steps forward now and
-- then. On a host without the message stream it waits a moment. Answers whether the server put
-- it there.
local function checkpoint(r, p)
	if not host.has("messages") then
		task.sleep(CHECKPOINT_BLIND)
		return false
	end
	local wx, wy = places.global_of(p.position)
	local reach = track.reach()
	local there = false
	local function heard(m)
		local f = m.fields
		if m.dir ~= "received" or f == nil or f.id ~= game.player.id or f.position == nil then
			return
		end
		local o = f.position.origin
		local x, y = places.global_of({ cell = o and o.objcell_id, x = o and o.origin and o.origin.x,
			y = o and o.origin and o.origin.y })
		if x ~= nil and wx ~= nil and math.sqrt((x - wx) ^ 2 + (y - wy) ^ 2) <= reach then
			there = true
		end
	end
	messages.on("Movement_PositionEvent", heard)
	local started, steps = os.clock(), 0
	while run.running() and not there and os.clock() - started < CHECKPOINT_WAIT do
		if os.clock() - started >= CHECKPOINT_INCH * (steps + 1) then
			steps = steps + 1
			pawait(nav.motion("forward", INCH, { walk = true }))
		end
		task.sleep(CHECKPOINT_LOOK)
	end
	messages.off("Movement_PositionEvent", heard)
	run.note(there and "route: the server has the character at checkpoint %d" or "route: checkpoint %d not confirmed in %d s; going on",
		r.at, CHECKPOINT_WAIT)
	return there
end

-- An NPC Talk waypoint (VTank's): the NPC is used, again and again, until it tells the character
-- something (NPC_TALK_TRIES uses at most, then the route goes on, said).
local function npc_talk(r, npc)
	local name = npc.name or ""
	local told = false
	local plainly = name .. " tells you"
	-- A tell names its teller as a link (`<Tell:…>Name<\Tell> tells you`), or plainly.
	local function heard(e)
		local text = e.text or ""
		if e.kind == "tell" and (string.find(text, name .. "<\\Tell> tells you", 1, true) ~= nil
			or string.sub(text, 1, #plainly) == plainly) then
			told = true
		end
	end
	on("chat.line", heard)
	local tries = 0
	while run.running() and not told and tries < NPC_TALK_TRIES do
		tries = tries + 1
		local ok, why = pawait(act.use(npc.id))
		if not ok then
			run.note("route: %s: %s", name, tostring(why))
		end
		walk.wait_for(function()
			return told
		end, NPC_TALK_WAIT)
	end
	off("chat.line", heard)
	run.note(told and "route: %s told the character something (%d uses)" or "route: %s told nothing in %d uses; going on",
		name, tries)
end

-- The longest a jump is charged, and a moment to land from it, milliseconds.
local JUMP_MOST, LAND = 1000, 800
-- How long someone used is given to act, and a portal that did not take is left, milliseconds; how often
-- one is tried; how long it is given to take the character, and portal space to end, seconds.
local NPC_ACTS, PORTAL_AGAIN = 1500, 1000
local PORTAL_TRIES, PORTAL_TAKES, PORTAL_SPACE = 3, 8, 60
-- How long a vendor's wares are given to open, and are left open for another plugin, seconds.
local WARES_OPEN, WARES_LEFT = 5, 60

-- What a waypoint asks once the character has reached it: a chat line typed, a jump, a portal
-- used and passed through (or an NPC of that name used), an NPC used until it speaks, a vendor
-- opened, a checkpoint confirmed. Answers whether the waypoint is done (false: try it again next
-- step).
function waypoints.reached(r, p)
	if p.kind == "chat" and p.text then
		-- A VTank command is answered as the meta's are; anything else is typed.
		if not (parts.engine.command ~= nil and parts.engine.command(p.text)) then
			chat.command(p.text)
		end
	elseif p.kind == "jump" then
		local ok, why = pawait(nav.jump({ heading = p.heading, walk = p.shift == true, ms = math.min(p.ms or 0, JUMP_MOST), direction = p.direction }))
		if ok then
			run.count("jumps")
			run.note("route: jumped at waypoint %d (heading %d, %d ms%s)", r.at, math.floor(p.heading or 0), math.floor(p.ms or 0), p.shift and ", walking" or "")
			-- The leap carries the character; a moment to land before the next leg.
			task.sleep(LAND)
		else
			run.note("route: jump at waypoint %d: %s", r.at, tostring(why))
		end
	elseif p.kind == "portal" then
		local portal = named_object(p, "Portal")
		if portal == nil then
			run.note("route: no portal %s near waypoint %d; going on", tostring(p.name or p.id), r.at)
			return true
		end
		-- VTank's Use Portal/NPC: what it names is an NPC (or anything but a portal), used once.
		if portal.class ~= "Portal" then
			local ok, why = pawait(act.use(portal.id))
			run.note(ok and "route: used %s" or "route: %s: %s", tostring(portal.name), tostring(why))
			task.sleep(NPC_ACTS)
			return true
		end
		state.portal_tries = state.portal_tries + 1
		run.note("route: using %s", tostring(portal.name))
		local ok, why = pawait(act.use(portal.id))
		if ok and walk.wait_for(journey.teleporting, PORTAL_TAKES) then
			walk.wait_for(function()
				return not journey.teleporting()
			end, PORTAL_SPACE)
			run.count("portals")
			state.portal_tries = 0
			run.note("route: through %s", tostring(portal.name))
			return true
		end
		if state.portal_tries >= PORTAL_TRIES then
			run.note("route: %s did not take the character (%s); going on", tostring(portal.name), tostring(why or "no teleport"))
			state.portal_tries = 0
			return true
		end
		task.sleep(PORTAL_AGAIN)
		return false
	elseif p.kind == "use_npc" then
		local npc = named_object(p, "Npc")
		if npc == nil then
			run.note("route: no %s near waypoint %d; going on", tostring(p.name), r.at)
		else
			npc_talk(r, npc)
		end
	elseif p.kind == "checkpoint" then
		checkpoint(r, p)
	elseif p.kind == "vendor" then
		local shop = named_object(p, "Vendor")
		if shop == nil or shop.class ~= "Vendor" or (p.name and p.name ~= "" and shop.name ~= p.name) then
			run.note("route: no vendor %s near waypoint %d; going on", tostring(p.name), r.at)
		else
			local id = shop.id
			local ok, why = pawait(act.use(id))
			if ok and walk.wait_for(function()
				local open = vendor.info()
				return open and open.id == id
			end, WARES_OPEN) then
				run.note("route: %s's wares are open", tostring(shop.name))
				vendors.from_waypoint(p)
				if (S.get("VendorSell") or S.get("VendorBuy")) and domains.can("vendor") then
					-- The macro trades by profile, then closes the wares.
					vendors.trade(parts.engine, run.note, nil, id)
					local open = vendor.info()
					if open and open.id == id and run.active() then pawait(vendor.close()) end
				else
					-- Another plugin may trade; the route goes on once the window closes, or
					-- after a while.
					walk.wait_for(function()
						return vendor.info() == nil
					end, WARES_LEFT)
				end
			else
				run.note("route: %s did not open: %s", tostring(shop.name), tostring(why))
			end
		end
	end
	return true
end

return waypoints
