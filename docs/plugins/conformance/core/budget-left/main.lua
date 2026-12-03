-- Every entry can read how much of its time budget is left; a task's long loop sleeps before it
-- runs out.
local function some_left()
	local left = task.budget_left()
	return type(left) == "number" and left > 0
end
print("load", some_left())
task.spawn(function()
	local done = 0
	for _ = 1, 10000 do
		if task.budget_left() < 1 then
			task.sleep(0)
		end
		done = done + 1
	end
	print("task", some_left(), done)
end)
task.after(100, function()
	print("timer", some_left())
end)
