-- A search as the player types, over a world of many places and portals: the words each begin a
-- word of the name; the portals and the places both, nearest first; at most the limit asked for,
-- eight when it asks none, with the total that match; and a search that goes on from the last (a
-- key more) answers what the same search asked afresh does.
local function names(r)
	local out = {}
	for _, it in ipairs(r.items) do
		out[#out + 1] = it.name
	end
	return #r.items, r.total, table.concat(out, ",")
end

commands.add("search", "searches the places and portals", function()
	local one = nav.search("drudge hid")
	print("words", names(one))
	print("found as", one.items[1].list, one.items[1].far > 190 and one.items[1].far < 205, one.from ~= nil)
	print("nearest", names(nav.search("pers")))
	print("limit", names(nav.search("person", { limit = 3 })))
	print("both", names(nav.search("")))
	print("places", names(nav.search("", { portals = false, limit = 3 })))
	print("portals", names(nav.search("", { places = false, limit = 3 })))
	-- A kind narrows the places; the portals stay unless left out.
	print("kind", names(nav.search("", { kind = "lifestone", portals = false })))
	print("kind and portals", names(nav.search("", { kind = "lifestone", limit = 2 })))
	print("within", names(nav.search("person", { within = 22 })))
	-- A name equal to what was typed comes first, however far; then the nearest.
	print("equal", names(nav.search("GATE", { limit = 3 })))
	-- Typed a key at a time, each search going on from the last.
	for _, text in ipairs({ "g", "ga", "gat", "gate", "gate ", "gate 1", "gate 11" }) do
		print("typed", text, names(nav.search(text, { limit = 3 })))
	end
	-- The same searches asked afresh, each after one that it does not go on from.
	for _, text in ipairs({ "gate 1", "gate 11" }) do
		nav.search("person")
		print("afresh", text, names(nav.search(text, { limit = 3 })))
	end
	-- A key taken back, and the same text over other lists, are searches of their own.
	print("back", names(nav.search("gate", { limit = 3 })))
	print("no portals", names(nav.search("gat", { portals = false })))
	print("portals again", names(nav.search("gate", { limit = 3 })))
end)
