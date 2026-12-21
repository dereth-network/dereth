-- Trading at a vendor by profile, and the trip to the vendor and back.
--
-- With a vendor's wares open (at a route's vendor waypoint, on the vendor trip, or by the player's
-- /tank sell), the macro sells and buys, in that order:
--
-- - **Sells** (VendorSell) what the pack holds that the loot profile's Sell rules match, and what
--   the vendor's own profile's Sell rules match. Nothing worn or wielded is sold, nor a pack, nor
--   an item the settings name for the macro's own use (its weapons, caster, ammunition, offhand,
--   consumables).
-- - **Buys** (VendorBuy) each item of the buy list the vendor stocks, up to its count, counting
--   what the pack holds (the Virindi Item Tool's buy list), and by the vendor's own profile: what
--   a Keep # rule matches, up to its count, and one of what a Keep rule matches that the pack
--   lacks (the vendor profiles Mag-Tools reads, named after the vendor). It buys no more than the
--   pyreals carried pay for.
--
-- A vendor's own profile is `vendors/<its name>.utl` in the data folder.
--
-- The **vendor trip** goes to the vendor the macro was given (its place, and where the character
-- stood when it was given, kept with the character): from afar by a journey (portals and recalls
-- too) to where the character stood, then on foot, the vendor used from near and the server
-- walking the character the last of the way; it trades, and goes back to where it left by a
-- journey, and the route carries on from its interrupted leg. It starts on the player's
-- `/tank vendor`, a meta's or a route's `/tank vendor` line, or a full pack (OnFullPack vendor).

local S = require("settings")
local gear = require("gear")
local lootlib = require("dereth.loot")

local V = {}

-- The player's integer property of the pyreals it carries.
local COIN_VALUE = 20

-- The pyreals the character carries.
function V.coins()
	return game.player_int(COIN_VALUE) or 0
end

-- The buy list, with an optional supply shop saved per character outside
-- the list so exported profiles can still use the usual BuyList text ("Prismatic Taper=50,
-- Bread=5"). A name may hold a comma ("Trade Note (250,000)=4"): each entry ends at its count.
function V.buy_list()
	local out = {}
	local list = S.get("BuyList") or ""
	if list == "" then return out end
	local shops = store.character.tank_suppliers or {}
	for name, count in string.gmatch(list, "%s*(.-)%s*=%s*(%d+)%s*,?") do
		if name ~= "" then
			table.insert(out, { name = name, count = tonumber(count), shop = shops[string.lower(name)] })
		end
	end
	return out
end

local function write_list(list)
	local parts = {}
	for _, r in ipairs(list) do
		table.insert(parts, string.format("%s=%d", r.name, r.count))
	end
	S.set("BuyList", table.concat(parts, ", "))
end

local function is_note(name)
	return string.find(string.lower(name or ""), "^trade note%s*%(") ~= nil
end

V.is_note = is_note

local function place_of(p)
	return p and { cell = p.cell, x = p.x, y = p.y, z = p.z } or nil
end

local function merchant(o)
	if not o or o.class ~= "Vendor" or not o.name or o.name == "" then return nil end
	return { name = o.name, id = o.id, place = place_of(o.position), stand = place_of(game.player.position) }
end

function V.nearby(name)
	if name == "" then return game.selection() end
	return game.world:first({ class = "Vendor", name = name, sort = "distance" })
end

-- Changing a quantity keeps the shop. An empty source means the
-- selected merchant. Removing an order also forgets its assignment.
function V.set_buy(name, count, source)
	if not name or name == "" or name:find("=", 1, true) then return "enter an item name" end
	if not count or count < 0 or count > 2147483647 then return "enter a valid quantity" end
	local list, found = {}, false
	local key = string.lower(name)
	local shops = store.character.tank_suppliers or {}
	local shop = shops[key]
	if count == 0 or (source and string.lower(source) == "default") then
		shop = nil
	elseif source then
		if is_note(name) then return "use /tank vendor notes to choose the note shop" end
		shop = merchant(V.nearby(source))
		if not shop then return source == "" and "select a vendor first" or ("vendor not found: " .. source) end
	end
	for _, r in ipairs(V.buy_list()) do
		if string.lower(r.name) == string.lower(name) then
			found = true
			if count > 0 then
				table.insert(list, { name = r.name, count = count })
			end
		else
			table.insert(list, r)
		end
	end
	if not found and count > 0 then
		table.insert(list, { name = name, count = count })
	end
	if shop ~= shops[key] then
		shops[key] = shop
		store.character.tank_suppliers = shops
		V.revision = V.revision + 1
	end
	write_list(list)
	if count <= 0 then
		return found and ("no longer bought: " .. name) or ("not on the buy list: " .. name)
	end
	return string.format("bought up to %d: %s", count, name) .. (shop and (" at " .. shop.name) or "")
end

-- How many of each name the pack holds, stacks counted whole, keyed by the name lower-cased: one
-- look through the pack, for a caller asking after many names.
function V.held_counts(yielding)
	local counts = {}
	for i, it in ipairs(game.inventory.items()) do
		if yielding and i % 32 == 0 then task.checkpoint() end
		local key = string.lower(it.name or "")
		counts[key] = (counts[key] or 0) + (it.stack or 1)
	end
	return counts
end

-- How many of `name` the pack holds, stacks counted whole, without case: from `counts` (what
-- V.held_counts answered) when given, else from a look through the pack.
function V.held(name, counts)
	return (counts or V.held_counts())[string.lower(name or "")] or 0
end

-- Defaults are per character. A merchant may have the same name in two towns.
V.revision = 0
local roles = { "Vendor", "SellVendor", "NoteVendor" }
local function same(a, b)
	if not a or not b then return false end
	if a.id and b.id then return a.id == b.id end
	return a.name == b.name
end

local NOTE, MONEY = 0x40000, 0x40
local function note_row(row)
	return row.type == NOTE or (not row.type and is_note(row.name))
end

local function settings_key()
	local key = {}
	for _, name in ipairs(roles) do table.insert(key, S.get(name)) end
	for _, name in ipairs({ "VendorBuy", "VendorSell", "SellNewLootOnly", "TradeNoteValue", "NoteReserve", "BuyList", "LootProfile", "FullRestockTrip" }) do
		table.insert(key, tostring(S.get(name)))
	end
	return table.concat(key, "\n")
end

-- Fill every order at its own shop, even if two shops sell the same
-- item. A refill only visits shops with low supplies. While there,
-- also top up the other supplies assigned to that shop.
local function suppliers(base, stock)
	local groups, by_shop, listed = {}, {}, false
	local counts, missing
	local function orders(shop)
		local id = shop.id or shop.name
		-- A profile can name a default shop without an object id. An
		-- assignment to that shop supplies its exact location as well.
		local named = by_shop[shop.name]
		if shop.id and named and not named.vendor.id then
			named.vendor, by_shop[id] = shop, named
		end
		if not by_shop[id] then
			by_shop[id] = { vendor = shop, items = {} }
			table.insert(groups, by_shop[id])
		end
		return by_shop[id]
	end
	if base then orders(base) end
	for _, row in ipairs(V.buy_list()) do
		local shop, key = row.shop or base, string.lower(row.name)
		if is_note(row.name) then
			listed = true
		elseif shop then
			local group = orders(shop)
			group.items[key] = true
			if stock and stock.low[key] and not stock.tried[key] then group.due = true end
		elseif not stock and not missing and row.count > 0 then
			counts = counts or V.held_counts()
			if (counts[key] or 0) < row.count then missing = row.name end
		end
	end
	return groups, listed, missing
end

-- Sell first, then collect supplies and finally buy notes. Adjacent
-- stops at the same counter share a visit. A full refill uses the same
-- stops but keeps its stock record for retries and emergency orders.
function V.trip(base, stock)
	local supply_only = stock and not S.get("FullRestockTrip")
	local stops, unassigned = {}, nil
	local function add(v, role)
		if not v then return end
		local stop = stops[#stops]
		if not stop or not same(stop.vendor, v) then
			stop = { vendor = v }
			table.insert(stops, stop)
		elseif not stop.vendor.id and v.id then
			stop.vendor = v
		end
		stop[role] = true
		return stop
	end
	local seller = V.vendor("SellVendor") or base
	if not supply_only and S.get("VendorSell") then add(seller, "sell") end
	if S.get("VendorBuy") then
		local groups, listed, missing = suppliers(base, supply_only and stock)
		for _, group in ipairs(groups) do
			if not supply_only or group.due then
				local stop = add(group.vendor, "supplies")
				stop.orders, stop.default_shop = group.items, same(group.vendor, base)
			end
		end
		if not supply_only then
			local notes = V.vendor("NoteVendor")
			if notes and listed then add(notes, "listed_notes") end
			unassigned = missing
			if S.get("TradeNoteValue") > 0 and not missing then add(notes or base or seller, "convert") end
		end
	end
	if #stops == 0 and not stock then add(base, "visit") end
	if #stops > 0 then
		return { stops = stops, at = 1, vendor = stops[1].vendor, stock = stock, supply_only = supply_only,
			unassigned = unassigned,
			stage = "going", tries = 0, settings = settings_key(), revision = V.revision }
	end
end

-- Preview and departure resolve the same optional route vendor.
function V.plan(E, stock, preview)
	local base = V.vendor()
	if not base and E.route then
		for _, p in ipairs(E.route.points or {}) do
			if p.kind == "vendor" then
				base = V.from_waypoint(p, preview)
				break
			end
		end
	end
	return V.trip(base, stock)
end

function V.unchanged(t)
	return t.settings == settings_key() and t.revision == V.revision and (not t.stock or V.current(t.stock))
end

function V.next_stop(t)
	local stop = t.stops[t.at + 1]
	if not stop then return false end
	if stop.convert and not stop.listed_notes and not stop.supplies
		and (t.short or V.coins() - S.get("NoteReserve") < S.get("TradeNoteValue")) then
		return false
	end
	t.at, t.vendor, t.tries, t.stage = t.at + 1, stop.vendor, 0, "going"
	t.progress, t.distance, t.action = nil, nil, nil
	return true
end


-- One trip can fill several orders. If a shop could not fill one,
-- wait until the player has more than the reserve before that item
-- can trigger another trip. Changing the list or vendor starts over.
function V.restock(E, force)
	local mark, list, name = S.get("RestockAt"), S.get("BuyList"), S.get("Vendor")
	if mark < 0 or mark > 90 or not S.get("AutoRestock") or not S.get("VendorBuy") or list == "" then
		E.stock, E.supply = nil, nil
		return
	end
	local s = E.stock
	if not s or s.mark ~= mark or s.list ~= list or s.name ~= name or s.revision ~= V.revision then
		s = { mark = mark, list = list, name = name, revision = V.revision, checked = -5, tried = {} }
		E.stock = s
	end
	-- A long walking leg also checks here. Bound pack scans even when
	-- the walk polls for an interruption several times a second.
	local now = os.clock()
	if not force and now - s.checked < 5 then return s.due end
	s.checked, s.due = now, nil
	local counts = V.held_counts(true)
	if E.stock ~= s or s.checked ~= now or not V.current(s) then return end
	s.low, s.empty, s.reserve, E.supply = {}, {}, {}, nil
	local shop = mark > 0 and V.vendor()
	for _, item in ipairs(V.buy_list()) do
		local key = string.lower(item.name)
		local have = counts[key] or 0
		if (item.shop or name ~= "") and item.count > 0 and not is_note(item.name)
			and have * 100 <= item.count * mark then
			local label = string.format("%s %d/%d", item.name, have, item.count)
			s.low[key] = true
			if have == 0 then s.empty[key] = true end
			if not s.tried[key] and not s.due then s.due = have == 0 and ("out of " .. item.name) or ("low on " .. label) end
			E.supply = E.supply or label
		else
			s.tried[key] = nil
			-- A saved counter and a positive refill point let a patrol
			-- use spare stamina doses while keeping that many in reserve.
			local source = item.shop or shop
			local keep = math.floor(item.count * mark / 100)
			if keep > 0 and source and (source.stand or source.place) and have > keep then
				s.reserve[key] = keep
			end
		end
	end
	return s.due
end

function V.current(s)
	return S.get("AutoRestock") and S.get("VendorBuy") and V.revision == s.revision and S.get("RestockAt") == s.mark
		and S.get("BuyList") == s.list and S.get("Vendor") == s.name
end

function V.begin_restock(s)
	s.tried, s.checked, s.due = s.low, -5, nil
end


-- A vendor's own profile, `vendors/<name>.utl` in the data folder, read once a text; or nil.
local read = {}
function V.vendor_profile(name)
	if name == nil or name == "" then
		return nil
	end
	local text = files.data("vendors/" .. name .. ".utl")
	if text == nil then
		return nil
	end
	local r = read[name]
	if r ~= nil and r.text == text then
		return r.profile
	end
	local ok, p = pcall(lootlib.load, text)
	read[name] = { text = text, profile = ok and p or nil }
	return ok and p or nil
end

-- A keep name is a sale exception for this character. It does not
-- restrict automatic equipment selection or add a rule to the loot profile.
V.keep_version = 0
local selling
function V.kept_names()
	return store.character.tank_vendor_keep or {}
end

function V.editable(E)
	return not E.trip and (not selling or selling.state ~= "pending")
end

function V.keep(E, name, protect)
	name = string.match(name or "", "^%s*(.-)%s*$")
	local names = V.kept_names()
	if name == "" then
		if not protect then return "name an item to release" end
		local list = {}
		for _, v in pairs(names) do table.insert(list, v) end
		table.sort(list)
		return #list > 0 and "Always keep: " .. table.concat(list, ", ") or "No sale exceptions."
	end
	if not V.editable(E) then return "finish trading first" end
	local key = string.lower(name)
	if protect and names[key] then return "already keeping " .. names[key] end
	if not protect and not names[key] then return "no sale exception for " .. name end
	names[key] = protect and name or nil
	local ok = pcall(function() store.character.tank_vendor_keep = names end)
	if not ok then return "could not save sale exceptions" end
	V.keep_version = V.keep_version + 1
	return protect and "always keeping " .. name or "using sale rules for " .. name
end

-- The names the settings keep for the macro's own use, lower-cased.
local function own_items()
	local out = {}
	for key in pairs(V.kept_names()) do out[key] = true end
	for _, s in ipairs({ "Weapon", "CasterWeapon", "Ammo", "Offhand" }) do
		local v = S.get(s)
		if v ~= nil and v ~= "" then
			out[string.lower(v)] = true
		end
	end
	for _, s in ipairs({ "Weapons", "Consumables", "NoBuffItems" }) do
		for _, n in ipairs(S.list(s)) do
			out[string.lower(n)] = true
		end
	end
	for _, item in ipairs(V.buy_list()) do out[string.lower(item.name)] = true end
	return out
end

-- Check the shop's type and unit price limits before putting anything
-- in the cart. Trade notes and money never belong in a loot sale.
local function sellable(it, buys)
	local kind = it.type or 0
	if bit32.band(kind, NOTE + MONEY) ~= 0 or is_note(it.name) then return false end
	if not buys then return true end
	if bit32.band(kind, buys.types or 0) == 0 then return false end
	local unit = math.floor((it.value or 0) / math.max(1, it.stack or 1))
	return unit > 0 and unit >= (buys.min_value or 0) and unit <= (buys.max_value or math.huge)
end

-- Record only the object that actually came out of a corpse. An item
-- with the same name that was already in the pack gets no such mark.
-- Merged stacks are uncertain, so the original count must still match.
local pickups = {}
local pickup_version = 0
function V.picked_up(id, name, stack)
	if not id or not name or name == "" then return end
	pickups[id] = { name = name, count = stack or 1 }
	pickup_version = pickup_version + 1
end

function V.forget_pickup(id)
	if id and not pickups[id] then return end
	if id then pickups[id] = nil else pickups = {} end
	pickup_version = pickup_version + 1
end

local function new_loot(it)
	local taken = pickups[it.id]
	return taken and it.name == taken.name and (it.stack or 1) == taken.count
end

local function sells(profile)
	if not profile then return false end
	for i, rule in ipairs(profile:rules()) do
		if i % 64 == 0 then task.checkpoint() end
		if rule.action == "sell" then return true end
	end
	return false
end

-- The preview and the real sale apply the same profile and protections.
-- Only the preview needs details for items that will stay in the pack.
local function to_sell(profile, vendor_profile, buys, details)
	local packs, own = {}, own_items()
	for _, p in ipairs(game.inventory.packs()) do packs[p.id] = true end
	local ids, names, refused = {}, {}, 0
	if not profile and not vendor_profile then return ids, names, refused, "No loot or vendor profile loaded" end
	local only_new = S.get("SellNewLootOnly")
	local kept, skipped
	for i, it in ipairs(game.inventory.items()) do
		if i % 24 == 0 then task.checkpoint() end
		local worn = it.wielder ~= nil and it.wielder ~= 0
		local name = it.name or "Unknown"
		local protected = worn or packs[it.id] or gear.protected(it) or own[string.lower(name)]
		local hit = profile and profile:classify(it)
		local vhit = vendor_profile and vendor_profile:classify(it)
		if (hit and hit.action == "sell") or (vhit and vhit.action == "sell") then
			local action
			if protected or not sellable(it) then
				kept, action = true, "Keep"
			elseif only_new and not new_loot(it) then
				skipped, action = true, "Not new"
			elseif not sellable(it, buys) then
				refused, action = refused + 1, "Refused"
			else
				table.insert(ids, it.id)
				table.insert(names, name)
				action = "Sell"
			end
			if details then
				local group = details[action]
				group[name] = (group[name] or 0) + math.max(1, it.stack or 1)
			end
		end
	end
	local reason
	if #ids == 0 then
		if refused > 0 then reason = "This shop refuses the sale items"
		elseif skipped then reason = "No new loot to sell"
		elseif kept then reason = "All matches are protected"
		elseif not sells(profile) and not sells(vendor_profile) then reason = "No Sell rules in the loaded profiles"
		else reason = "No Sell rules match the pack" end
	end
	return ids, names, refused, reason
end

function V.sale_preview(E, shop)
	local profile = V.vendor_profile(shop.name)
	if not profile and not E.profile then return nil, 0, "No loot or vendor profile loaded" end
	local open = vendor.info()
	local buys = open and open.id == shop.id and open.buys or nil
	local groups = { Sell = {}, Keep = {}, Refused = {}, ["Not new"] = {} }
	local ids, _, _, reason = to_sell(E.profile, profile, buys, groups)
	return groups, #ids, reason
end

local function spendable(info)
	return math.max(0, math.min(V.coins(), info.money or math.huge))
end

local function available(row, count)
	if row.amount ~= nil and row.amount >= 0 then return math.min(count, row.amount) end
	return count
end

-- A second stock row of the same name fills just the remaining need.
local function to_buy(info, profile, held, stop, separate)
	local want, planned = {}, {}
	for _, row in ipairs(V.buy_list()) do
		local key = string.lower(row.name)
		local here = stop.orders and stop.orders[key] or not stop.orders and (not row.shop or row.shop.id == info.id)
		want[key] = (here or is_note(row.name)) and row.count or 0
	end
	local rows, left, free = {}, spendable(info), game.inventory.free_slots or 0
	for i, r in ipairs(info.stock or {}) do
		if i % 32 == 0 then task.checkpoint() end
		local key, target = string.lower(r.name or ""), 0
		if (note_row(r) and (stop.listed_notes or (stop.supplies and not separate)))
			or (not note_row(r) and stop.supplies) then
			if want[key] then
				target = want[key]
			elseif profile and stop.supplies then
				local o = game.world:get(r.id)
				local hit = o and profile:classify(o)
				if hit and hit.action == "keep_up_to" then target = hit.count or 0
				elseif hit and hit.action == "keep" then target = 1 end
			end
		end
		local need = available(r, target - (held[key] or 0) - (planned[key] or 0))
		local price = r.price or 0
		if price > 0 then need = math.min(need, math.floor(left / price)) end
		local single = (r.max_stack or 1) <= 1 and not r.pack_slot
		if single then need = math.min(need, free) end
		if need > 0 then
			table.insert(rows, { id = r.id, count = need, name = r.name, price = price })
			planned[key] = (planned[key] or 0) + need
			left = left - need * price
			if not r.pack_slot then free = math.max(0, free - (single and need or 1)) end
		end
	end
	return rows
end

-- Use the vendor's actual price, including this world's fee. Never fall
-- back to a smaller note when the shop lacks the requested denomination.
local function surplus(info, cash)
	local value = S.get("TradeNoteValue")
	local left = math.min(spendable(info), cash or math.huge) - S.get("NoteReserve")
	local free = (game.inventory.free_slots or 0) - math.max(0, S.get("MinFreeSlots"))
	if left < value then return nil, "keeping the cash reserve" end
	if free < 1 then return nil, "no room for notes" end
	for _, r in ipairs(info.stock or {}) do
		if r.type == NOTE and (r.value or 0) == value * math.max(1, r.stack or 1)
			and (r.price or 0) > 0 and r.amount ~= 0 then
			local n = available(r, math.floor(left / r.price))
			if n < 1 then return nil, "keeping the cash reserve after fees" end
			n = math.min(n, (r.max_stack or 1) > 1 and r.max_stack or free)
			return { { id = r.id, count = n, name = r.name, price = r.price } }
		end
	end
	return nil, string.format("no %d trade notes here", value)
end

-- Trade with the open shop. A route waypoint or /tank sell uses one
-- shop's own rules. A trip has separate instructions for each stop.
function V.trade(E, note, t, id)
	local info = vendor.info()
	if not info or not id or info.id ~= id then
		note("vendor: the shop changed")
		return
	end
	local shop = game.world:get(id)
	local name = shop and shop.name or info.name or "the vendor"
	local stop = t and t.stops[t.at] or { sell = S.get("VendorSell"), supplies = S.get("VendorBuy") }
	local profile = not (t and t.supply_only) and V.vendor_profile(name) or nil
	local before, sold, bought = V.coins(), {}, {}
	local issue, empty_sale
	local function warn(why)
		issue = tostring(why)
		E.vendor_reason = name .. ": " .. tostring(why)
		note("vendor: %s", E.vendor_reason)
	end
	-- A pack scan or an action can yield. The player may have paused
	-- the hunt, reassigned a shop or opened another vendor in the meantime.
	local function current()
		if t and (not E.active_run() or E.trip ~= t or not V.unchanged(t)) then return false end
		info = vendor.info()
		return info and info.id == id and not info.currency
	end
	-- The vendor's answer and the inventory updates travel separately.
	-- Check the pack again only while an acknowledged order is incomplete.
	-- Never send a second order to make up for late delivery.
	local function receipt(ok, inspect)
		local result, done = inspect()
		local until_t, pause = os.clock() + 4, 100
		while ok and not done and os.clock() < until_t and current() do
			if t then t.action = "checking delivery" end
			task.sleep(pause)
			pause = math.min(700, 2 * pause)
			result, done = inspect()
		end
		return result, done
	end
	if info.currency then
		if t and stop.supplies then t.short = true end
		warn("this shop takes another currency")
		E.trips.receipt(name, sold, bought, before, before, issue)
		return
	end
	if stop.sell then
		if t then t.action = "selling" end
		local version, loot, rules = V.keep_version, pickup_version, E.profile
		local settings = settings_key()
		local ids, names, refused, reason = to_sell(rules, profile, info.buys)
		empty_sale = reason
		if settings_key() ~= settings or rules ~= E.profile
			or (S.get("SellNewLootOnly") and loot ~= pickup_version) then
			warn("sale settings or loot changed. Check the pack again")
			return
		end
		if V.keep_version ~= version then
			warn("sale exceptions changed. Check the pack again")
			return
		end
		if refused > 0 then warn(string.format("%d sale items skipped", refused)) end
		if #ids > 0 and current() then
			selling = vendor.sell(ids)
			local ok, why = pawait(selling)
			local function remaining()
				local still = {}
				for i, it in ipairs(game.inventory.items()) do
					if i % 32 == 0 then task.checkpoint() end
					still[it.id] = true
				end
				for _, item in ipairs(ids) do
					if still[item] then return still, false end
				end
				return still, true
			end
			local still = receipt(ok, remaining)
			for i, item in ipairs(ids) do
				if not still[item] then table.insert(sold, names[i]) end
			end
			if not ok then warn("selling: " .. tostring(why))
			elseif #sold < #ids then warn("some sale items are still in the pack") end
		end
	end
	local held
	local function purchase(rows, conversion)
		if #rows == 0 or not current() then return end
		local list, expected, price = {}, {}, 0
		for _, row in ipairs(rows) do
			table.insert(list, { id = row.id, count = row.count })
			local key = string.lower(row.name)
			expected[key] = (expected[key] or held[key] or 0) + row.count
			price = price + row.price * row.count
		end
		local purse = spendable(info)
		local ok, why = pawait(vendor.buy(list))
		local function inventory()
			local now = V.held_counts(true)
			for key, count in pairs(expected) do
				if (now[key] or 0) < count then return now, false end
			end
			return now, true
		end
		local now, filled = receipt(ok, inventory)
		-- The purse update can follow the items too. Don't spend that money twice.
		if t then
			t.cash = math.min(t.cash or math.huge, purse) - price
			if not filled then t.short = true end
		end
		local seen = {}
		for _, row in ipairs(rows) do
			local key = string.lower(row.name)
			local got = (now[key] or 0) - (held[key] or 0)
			if not seen[key] and got > 0 then
				table.insert(bought, string.format("%d %s", got, row.name))
				if conversion then E.tally.notes = (E.tally.notes or 0) + got end
			end
			seen[key] = true
		end
		held = now
		if ok and not filled then
			warn("some purchases have not arrived")
		elseif not ok then
			issue = "buying: " .. tostring(why)
			note("vendor: %s", issue)
			E.vendor_reason = name .. ": " .. tostring(why)
		end
	end
	local function check_orders(orders)
		for _, item in ipairs(V.buy_list()) do
			local have = V.held(item.name, held)
			if not is_note(item.name) and (not orders or orders[string.lower(item.name)]) and have < item.count then
				t.short = true
				warn(string.format("still short of %s (%d/%d)", item.name, have, item.count))
				return
			end
		end
	end
	if (stop.supplies or stop.listed_notes) and current() then
		if t then t.action = "buying" end
		held = V.held_counts(true)
		local separate = t and (t.supply_only or not stop.default_shop or S.get("NoteVendor") ~= "")
		purchase(to_buy(info, profile, held, stop, separate))
		if t and stop.supplies then check_orders(stop.orders) end
	end
	if stop.convert and not t.short and current() then
		t.action = "buying notes"
		-- A potion or an arrow can be used between shops. Verify the
		-- whole order again before committing cash to trade notes.
		held = held or V.held_counts(true)
		check_orders()
		if not t.short and current() then
			local rows, why = surplus(info, t.cash)
			if rows then purchase(rows, true) else warn(why) end
		end
	end
	local after = V.coins()
	E.trips.receipt(name, sold, bought, before, after, issue, empty_sale)
	E.tally.sold = (E.tally.sold or 0) + #sold
	E.tally.bought = (E.tally.bought or 0) + #bought
	note("vendor: at %s: sold %d (%s); bought %s; pyreals %d -> %d", name, #sold,
		#sold > 0 and table.concat(sold, ", ") or empty_sale or "nothing", #bought > 0 and table.concat(bought, ", ") or "nothing",
		before, after)
	return { sold = sold, bought = bought, before = before, after = after, held = held }
end

-- The vendor the trip goes to: { name, id, place, stand }, kept with the character, or nil:
-- `place` where it stands, `stand` where the character stood when it was set.
function V.vendor(role)
	role = role or "Vendor"
	local name = S.get(role)
	if name == nil or name == "" then return nil end
	local kept = (store.character.tank_vendor_roles or {})[role]
	if not kept or kept.name ~= name then
		kept = (store.character.tank_vendors or {})[name] or {}
	end
	return { name = name, id = kept.id, place = kept.place, stand = kept.stand }
end

local labels = { Vendor = "Supply shop", SellVendor = "Sell loot", NoteVendor = "Trade notes" }

-- Save a place the player can actually stand, including when a counter
-- or a wall separates the merchant from the rest of the shop.
function V.set_vendor(o, role)
	role = role or "Vendor"
	local shop = merchant(o)
	if not shop then return "select a vendor first" end
	local all = store.character.tank_vendor_roles or {}
	all[role] = shop
	store.character.tank_vendor_roles = all
	V.revision = V.revision + 1
	S.set(role, o.name)
	if role == "Vendor" then return "the vendor trip goes to " .. o.name end
	return labels[role] .. ": " .. o.name
end

function V.clear(role)
	local all = store.character.tank_vendor_roles or {}
	all[role] = nil
	store.character.tank_vendor_roles = all
	V.revision = V.revision + 1
	S.set(role, "")
	return labels[role] .. (role == "Vendor" and " cleared" or ": use the supply shop")
end

function V.notes(value, reserve)
	value = tonumber(value)
	if reserve == nil then reserve = S.get("NoteReserve") else reserve = tonumber(reserve) end
	local function amount(n)
		return n and n >= 0 and n <= 2147483647 and n % 1 == 0
	end
	if not amount(value) or not amount(reserve) then return "/tank notes <value> [keep this much cash]" end
	S.set("TradeNoteValue", value, false)
	S.set("NoteReserve", reserve)
	if value == 0 then return "No surplus cash will be spent on notes." end
	return string.format("Buy notes worth %d each and keep %d pyreals.", value, reserve)
end

-- A vendor waypoint's vendor taken for the trip's, its place kept (when none was set).
function V.from_waypoint(p, preview)
	if p == nil or p.kind ~= "vendor" or p.name == nil then
		return nil
	end
	local all = store.character.tank_vendors or {}
	if preview then
		local kept = all[p.name] or { id = p.id, place = p.position }
		return { name = p.name, id = kept.id, stand = kept.stand, place = kept.place }
	end
	if all[p.name] == nil then
		all[p.name] = { id = p.id, place = p.position }
		store.character.tank_vendors = all
	end
	if S.get("Vendor") == "" then
		S.set("Vendor", p.name)
	end
	return V.vendor()
end

return V
