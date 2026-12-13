-- The lists of known places and portals, a page at a time: with no filter, the nearest hundred;
-- the next page from where the last ended, until a short one; a filtered ask as it always was,
-- and no ask past 250.
local function ends(list)
	local first, last = list[1], list[#list]
	return #list, first and first.name or "-", last and last.name or "-"
end

commands.add("pages", "pages the lists", function()
	local page = nav.known_places()
	print("places", ends(page))
	print("nearest", page[1].name, page[2].name, page[3].name, page[4].name)
	print("next", ends(nav.known_places({ from = 101 })))
	print("last", ends(nav.known_places({ from = 601 })))
	print("past", ends(nav.known_places({ from = 602 })))
	print("most", #nav.known_places({ limit = 1000 }), #nav.known_places({ kind = "npc", limit = 1000 }))
	print("kind", #nav.known_places({ kind = "npc" }), ends(nav.known_places({ kind = "lifestone" })))
	print("name", #nav.known_places({ name = "person 59" }))
	print("within", ends(nav.known_places({ within = 10 })))
	-- Every place, a page at a time.
	local from, total, pages = 1, 0, 0
	repeat
		local p = nav.known_places({ from = from, limit = 100 })
		total, pages, from = total + #p, pages + 1, from + 100
	until #p < 100
	print("paged", total, pages)
	print("portals", ends(nav.known_portals()))
	print("portals next", ends(nav.known_portals({ from = 101 })))
	print("portals past", ends(nav.known_portals({ from = 121 })))
end)
