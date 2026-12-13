-- The VM's standard libraries, and a console line cut where the console keeps it.
print("libraries", type(coroutine), type(table), type(string), type(utf8), type(bit32), type(math),
	type(buffer), type(vector), type(integer), type(os), type(debug))
print("none other", io == nil, package == nil, load == nil, dofile == nil, loadfile == nil, loadstring == nil)
local function keys(t)
	local out = {}
	for k in pairs(t) do
		table.insert(out, k)
	end
	table.sort(out)
	return table.concat(out, ",")
end
print("debug", keys(debug), "os", keys(os))
print(string.rep("b", 4096))
print(string.rep("é", 2100))
