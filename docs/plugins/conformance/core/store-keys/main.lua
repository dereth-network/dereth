-- What crosses into the host: a table's keys, and the stores before a character is logged in.
local function refused(f, words)
	local ok, err = pcall(f)
	return not ok and (words == nil or string.find(tostring(err), words, 1, true) ~= nil)
end
store.global.k = { [5] = "five", [-2] = "minus two", name = "n" }
local t = store.global.k
print("number keys", t["5"], t["-2"], t[5], t.name)
store.global.f = { [1.5] = "a", [1e-5] = "b", [1e300] = "c", [2 ^ 53 + 2] = "d", [math.huge] = "e" }
local fkeys = {}
for k in pairs(store.global.f) do
	table.insert(fkeys, k)
end
table.sort(fkeys)
print("other number keys", table.concat(fkeys, " "))
store.global.l = { "a", "b" }
print("a list", #store.global.l, store.global.l[2])
store.global.e = {}
print("empty", type(store.global.e), next(store.global.e))
print("a boolean key", refused(function()
	store.global.x = { [true] = 1 }
end, "only string and number keys can be passed to the host"))
print("a table key", refused(function()
	store.global.x = { [{}] = 1 }
end, "only string and number keys can be passed to the host"))
local deep = {}
local at = deep
for _ = 1, 70 do
	at.d = {}
	at = at.d
end
print("too deep", refused(function()
	store.global.x = deep
end))
print("character before login", refused(function()
	return store.character.x
end, "store.character is available once a character is logged in"))
print("world before login", refused(function()
	store.world.x = 1
end, "store.world is available once a character is logged in"))
