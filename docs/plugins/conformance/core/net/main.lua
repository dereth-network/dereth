-- HTTPS to the manifest's domains only: a listed domain's subdomain answers; a request to another
-- domain or another port fails, saying the domain is not listed; a plain http URL and an address
-- are not requests at all; a missing file fails.
task.spawn(function()
	local r = await(net.fetch("https://news.example.org/board.txt"))
	print("board", r.status, r.body)
	print("missing", (pawait(net.fetch("https://example.org/none"))))
	local ok, why = pawait(net.fetch("https://example.com/board.txt"))
	print("other domain", ok, string.find(tostring(why), "example.com:443", 1, true) ~= nil)
	ok, why = pawait(net.fetch("https://example.org:8443/board.txt"))
	print("other port", ok, string.find(tostring(why), "example.org:8443", 1, true) ~= nil)
end)
local ok = pcall(net.fetch, "http://example.org/board.txt")
print("plain http", ok)
ok = pcall(net.fetch, "https://127.0.0.1/board.txt")
print("address", ok)
