-- Supplies: when an order is due, and the vendor trip: to the vendor, trading there by profile, and
-- back (see vendor.lua).

local parts = require("parts")
local run = require("run")
local places = require("places")
local domains = require("domains")
local vitals = require("vitals")
local track = require("track")
local recovery = require("recovery")
local targets = require("targets")
local arms = require("arms")
local hunt = require("hunt")
local walk = require("walk")
local journey = require("journey")
local looting = require("looting")
local healing = require("healing")
local S = require("settings")
local trips = require("trips")
local spells = require("spells")
local recharge = require("recharge")
local vendors = require("vendor")
local bb = require("buffbot")
local craft = require("craft")
local feedback = require("feedback")

local refill = {}
parts.refill = refill

local state = {
	-- The trip under way: { stage = "going" | "trading" | "returning", vendor, back, tries, full }:
	-- `back` the place it left, `full` when a full pack sent it; or nil.
	trip = nil,
	full_trip_done = false, -- whether a trip has been made for the pack that is full now
	vendor_reason = nil, -- why the last trip failed, for the window
	stock = nil, -- what the pack holds of the buy list: { low, empty, reserve, tried, checked, … }
	supply = nil, -- what is running low, in words
}

function refill.trip() return state.trip end
function refill.full_trip_done() return state.full_trip_done end
function refill.stock() return state.stock end
function refill.supply() return state.supply end
function refill.vendor_reason() return state.vendor_reason end
function refill.set_full_trip_done(v) state.full_trip_done = v end
function refill.set_trip(v) state.trip = v end
function refill.set_stock(v) state.stock = v end
function refill.set_supply(v) state.supply = v end
function refill.set_vendor_reason(v) state.vendor_reason = v end

-- The doses a standing order keeps in the pack, which a rest may drink: by name; or nil while the
-- supplier cannot be gone to.
function refill.stamina_reserve()
	local s = state.stock
	if s and s.reserve and next(s.reserve) and vendors.current(s) and S.get("EnableNav")
		and not state.trip and not bb.trip() and not recovery.corpse() and not journey.hunt_due() and not looting.pack_full()
		and not domains.missing("vendor") and not domains.missing("nav") then return s.reserve end
end

-- Another character: what the last one was short of is let go.
function refill.forget()
	state.vendor_reason = nil
	state.supply = nil
end

-- A new run counts the pack again, and carries on only a trip it was started for.
function refill.reset()
	if not run.trip_only() then
		state.trip = nil
	end
	state.full_trip_done = false
	state.stock = nil
	state.supply = nil
	if not state.trip then state.vendor_reason = nil end
end

-- The pack has changed: it is counted again at the next look.
function refill.count_again()
	if state.stock then state.stock.checked = -math.huge end
end

-- Check on the road as well as at waypoints, so an empty supply
-- can interrupt even a long leg. Don't leave combat or a recovery.
function refill.due(exhausted)
	if S.get("BuyList") == "" or not S.get("AutoRestock") or not S.get("VendorBuy") then
		state.stock, state.supply = nil, nil
		return
	end
	if not run.running() or run.paused() or state.trip or bb.trip() or recovery.corpse() or run.buff_only() or run.trip_only() or run.btrip_only()
		or not S.get("EnableNav") or arms.disarmed() or looting.pack_full() or (not exhausted and not vitals.quiet())
		or domains.missing("nav") or domains.missing("vendor") then return end
	return vendors.restock(parts.engine, exhausted)
end

-- Before a distant pull, spend only a verified dose from a standing
-- order. An appraisal can take long enough for a threat to close in.
function refill.ordered_stamina()
	if S.get("RestockAt") <= 0 or not track.route() or track.done() or not domains.can("heal") then return false end
	refill.due()
	local reserve = recharge.stamina_reserve()
	if not reserve or not run.active() then return false end
	return healing.restore("stamina", "Recharge-NoTarg-Stam", true, function(way)
		return way.kind == "food" and reserve[string.lower(way.item.name or "")]
			and recharge.stamina_reserve() == reserve and vitals.quiet() and not targets.close()
	end)
end

-- A busy patrol may never run out of distant targets. Between
-- fights, give a due order priority over starting another chase.
function refill.before_pull()
	if not refill.due() or targets.close() then return false end
	local target = targets.choose()
	if not target then return true end
	local lock = S.get("TargetLock") and game.selection()
	return not (lock and lock.id == target.id) and not feedback.threat(target.id)
		and not (targets.fight_with(target.id) and targets.current().engaged)
end

-- With no attack left, waiting for the fight to end can never start
-- the supply run. Only an empty order that could restore this attack
-- justifies breaking off, including a fight on the way to that shop.
function refill.restock(reason, spell)
	local trip = state.trip
	if trip and (not trip.stock or trip.stage == "returning") then return false end
	local low = not trip and refill.due(reason ~= nil)
	local stock = trip and trip.stock or state.stock
	if not run.active() or trip ~= state.trip or not (trip or low) or not stock or not vendors.current(stock) then return false end
	if not trip and (bb.trip() or recovery.corpse()) then return false end
	local need
	if reason then
		local weapon = arms.wielded()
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
		local line = refill.start_trip(low, stock)
		trip = state.trip
		if not trip then return false end
		vendors.begin_restock(stock)
		run.note("%s: %s", low, line)
	end
	if need then
		feedback.stop()
		targets.set_current(nil)
		trip.empty, trip.exhausted = need, reason
		run.note("%s, going for supplies", reason)
	end
	return true
end

-- How near the vendor the character walks before using it, metres; how far it looks for the
-- vendor, metres; and how near it is to be walked to and used (the server's own approach walking
-- the character the last of the way), metres.
local VENDOR_REACH, VENDOR_SEEN, VENDOR_USE = 3, 60, 30
-- How near a saved place or the place the trip left counts as there, meters.
local THERE = 10
-- A vendor further off than this is told without its distance, meters.
local FAR_OFF = 5000

-- The vendor's object, when the client knows it (by its id, else the nearest of its name).
local function vendor_object(v)
	local shop = v.id and game.world:get(v.id)
	if shop and shop.class == "Vendor" and shop.name == v.name then return shop end
	if v.place and (places.return_distance(v.place) or math.huge) > VENDOR_SEEN then return nil end
	return game.world:first({ class = "Vendor", name = v.name, within = VENDOR_SEEN, sort = "distance" })
end

-- Start the vendor trip, `why` for the log: to the vendor the macro was given, else to the
-- current route's first vendor waypoint's. Answers the line to tell.
function refill.start_trip(why, stock)
	if state.trip ~= nil then
		return "the vendor trip is under way"
	end
	local t = vendors.plan(parts.engine, stock)
	if not t then
		return "no vendor: select one and set it on the Vendor page (/tank vendor set)"
	end
	local p = game.player.position
	t.back = p and { cell = p.cell, x = p.x, y = p.y, z = p.z } or nil
	local v = t.vendor
	t.route = track.route()
	state.trip = t
	state.vendor_reason = nil
	trips.shop(t, stock and "restocking" or "on the way")
	if t.unassigned then
		state.vendor_reason = "no supply shop for " .. t.unassigned
		trips.shop(t, state.vendor_reason, true)
		run.note("vendor: %s", state.vendor_reason)
	end
	-- A command can arrive partway through the other trip's walk home.
	if bb.trip() then state.trip.back = bb.trip().back end
	run.count("trips")
	local seen = vendor_object(v)
	local d = seen and seen:distance() or (v.place and places.metres_to(v.place))
	run.note("vendor trip to %s (%s)%s", v.name, why, d and d < FAR_OFF and string.format(", %d m away", math.floor(d)) or "")
	return "going to " .. v.name
end

-- Keep the current leg after a return or while the buffbot still
-- has the same journey home to make.
local function end_trip(why, onward)
	local t = state.trip
	state.trip = nil
	if t ~= nil and t.full then
		state.full_trip_done = true
	end
	local back = t and t.back and places.return_distance(t.back)
	if track.route() and (not t or t.route ~= track.route() or (not onward and (not back or back > THERE))) then
		track.route().at = nil
	end
	if t then trips.shop(t, why, why == state.vendor_reason) end
	run.note("vendor trip: %s", why)
	if run.trip_only() then
		parts.engine.stop("the vendor trip is done")
	end
end

-- To `place` by a journey, else (without journeys) on foot. Answers ok, why.
local function go_to(place, why)
	local ok, r = journey.travel(place, why)
	if ok or r ~= "no journeys" then
		return ok, r
	end
	return walk.to(place, VENDOR_REACH)
end

-- How many times each part of the trip is tried, and the moment between, milliseconds.
local TRIES, AGAIN = 3, 500
-- An approach that comes no nearer than this (meters) for this long (seconds) is a failed try.
local NEARER, NO_PROGRESS = 0.5, 15
-- How long the shop is given to open, seconds.
local OPENS = 5

-- One step of the trip. Bound both path and interaction failures. A merchant
-- can disappear between arrival and use, including when the shop is indoors.
function refill.step()
	local t = state.trip
	run.set_state("Vendor trip")
	local function active()
		return state.trip == t and run.active() and not run.died_at()
	end
	local function report(why)
		trips.shop(t, why, true)
		state.vendor_reason = t.vendor.name .. ": " .. why
		run.note("vendor trip: %s", state.vendor_reason)
	end
	local function advance()
		if not vendors.next_stop(t) then return false end
		trips.shop(t, "on the way")
		run.note("vendor: next stop %d/%d: %s", t.at, #t.stops, t.vendor.name)
		return true
	end
	local function back(why)
		if why then report(why) end
		t.stage, t.tries, t.action = "returning", 0, nil
		if t.empty then
			local exhausted = t.exhausted
			t.empty, t.exhausted = nil, nil
			parts.engine.pause(string.format("%s, refill failed at %s", exhausted, t.vendor.name))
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
		if t.tries >= TRIES then
			unavailable(why)
		else
			trips.shop(t, string.format("%s (try %d/%d)", why, t.tries, TRIES), true)
			run.note("vendor: %s: %s (try %d/%d)", t.vendor.name, why, t.tries, TRIES)
			task.sleep(AGAIN)
		end
	end
	if t.stage ~= "returning" and not vendors.unchanged(t) then
		back("the settings changed")
		return
	end
	if t.stage == "going" then
		local shop = vendor_object(t.vendor)
		local d = shop and shop:distance()
		local stand_d = t.vendor.stand and places.return_distance(t.vendor.stand)
		if d and (d <= VENDOR_USE or (stand_d and stand_d <= THERE) or t.progress) then
			-- Walk from the saved spot, even when it was across the square.
			-- A server can walk the character the last few meters to a counter.
			if not t.distance or d < t.distance - NEARER then t.distance, t.progress = d, os.clock() end
			local ok, why = walk.approach(shop, VENDOR_REACH)
			if not active() then return end
			if why == "stuck" then
				run.count("stuck")
				run.note("stuck: asking %s to trade from here", shop.name)
			end
			if ok or (why ~= "walking" and why ~= "stopped") then
				t.stage = "trading"
			elseif os.clock() - t.progress > NO_PROGRESS then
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
		if not domains.can("vendor") then
			back("this world does not allow trading")
			return
		end
		local id = shop.id
		if not vendor.info() then
			t.action = "opening"
			local ok, why = pawait(act.use(id))
			if not active() then return end
			if not (ok and walk.wait_for(function() return not active() or vendor.info() ~= nil end, OPENS)) then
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
		if vendors.unchanged(t) then receipt = vendors.trade(parts.engine, run.note, t, id) end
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
		if bb.trip() and not run.trip_only() then
			end_trip("on to the buffbot", true)
			return
		end
		local why = not run.trip_only() and bb.due(S.get("BuffbotMinutes") * 60) or nil
		if why then
			end_trip("on to the buffbot", true)
			bb.start(why, t.back)
			return
		end
		back()
	else
		local d = t.back and places.return_distance(t.back)
		if not t.back or (d and d <= THERE) then
			end_trip("back from " .. t.vendor.name)
			return
		end
		local ok, why = journey.return_trip(t, t.vendor.name, VENDOR_REACH)
		if not active() then return end
		d = places.return_distance(t.back)
		if ok and (t.rejoin or d and d <= THERE) then
			end_trip(t.rejoin or ("back from " .. t.vendor.name), t.rejoin ~= nil)
		else
			t.tries = t.tries + 1
			if t.tries >= TRIES then
				state.vendor_reason = "could not get back (" .. tostring(ok and "too far away" or why) .. ")"
				end_trip(state.vendor_reason)
			end
		end
	end
end

-- Step: a full pack: to the vendor and back (OnFullPack vendor), once; still full after it, or told
-- to, the macro stops (or recalls and stops).
function refill.full_pack(now)
	now.full = looting.pack_full()
	if not now.full then
		state.full_trip_done = false
	end
	if not S.get("EnableLooting") or looting.profile() == nil or not now.full or recovery.corpse()
		or S.get("OnFullPack") == "keep" or state.trip ~= nil then return false end
	if S.get("OnFullPack") ~= "vendor" or state.full_trip_done then
		parts.engine.give_in(state.full_trip_done and "the pack is still full after the vendor" or "the pack is full")
		return true
	end
	local line = refill.start_trip("the pack is full")
	if state.trip == nil then
		parts.engine.give_in("the pack is full, and " .. line)
		return true
	end
	state.trip.full = true
	return false
end

-- Step: a supply running low sends the character to the vendor.
function refill.low_supplies(now)
	if not now.full and not state.trip and (not now.nearby or refill.before_pull()) then refill.restock() end
	return false
end

-- Step: the vendor trip under way, defending the merchant stop without starting a new hunt there.
function refill.travel(now)
	if state.trip == nil then return false end
	if hunt.defend_trip(now.nearby and now.allowed and not state.trip.empty) then return true end
	if domains.can("nav") then
		refill.step()
	else
		task.sleep(AGAIN)
	end
	return true
end

return refill
