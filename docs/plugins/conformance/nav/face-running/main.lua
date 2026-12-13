-- Run by the run lock, turn twice while running, and stop: the run lock stays on through both
-- turns.
commands.add("go", "run, turn and stop", function()
	task.spawn(function()
		await(nav.autorun(true))
		task.sleep(300)
		print("wide", (pawait(nav.face(90))))
		print("narrow", (pawait(nav.face(100))))
		task.sleep(300)
		nav.autorun(false)
	end)
end)
