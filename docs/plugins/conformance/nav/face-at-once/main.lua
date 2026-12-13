-- Turn at once standing, then again while running by the run lock: each turn is done by the next
-- frame, with no turn of the client's and no turn key, and the run lock stays on.
local heading, frames = nil, 0
on("frame.facts", function(e)
	frames = frames + 1
	if e.player_place ~= nil then
		heading = e.player_place.heading
	end
end)

local function turn(name, to)
	local from = frames
	local ok = pawait(nav.face(to, { at_once = true }))
	local quick = frames - from <= 2
	task.sleep(100)
	print(name, ok, quick, string.format("%.0f", heading or -1))
end

commands.add("go", "turn at once, standing and running", function()
	task.spawn(function()
		turn("standing", 150)
		await(nav.autorun(true))
		task.sleep(300)
		turn("running", 300)
		task.sleep(300)
		nav.autorun(false)
	end)
end)
