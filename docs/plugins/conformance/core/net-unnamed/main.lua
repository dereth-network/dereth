-- A request to a listed domain from a plugin whose manifest does not name net.http fails, naming
-- the permission, and goes nowhere.
task.spawn(function()
	local ok, why = pawait(net.fetch("https://news.example.org/board.txt"))
	print("board", ok, string.find(tostring(why), "net.http", 1, true) ~= nil)
end)
