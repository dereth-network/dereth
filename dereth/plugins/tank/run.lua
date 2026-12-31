-- The run: whether the macro runs, is paused or stopped, what it says it is doing, its tally and
-- its log. The engine starts, pauses and stops it.

local parts = require("parts")
local S = require("settings")
local feedback = require("feedback")

local run = {}
-- Set by the plugin: `run.on_state(s)` when what it is doing changes, `run.on_note(line)` for each
-- line of the log.
parts.run = run

local state = {
	running = false,
	paused = false,
	why_paused = nil,
	why_stopped = nil,
	state = "Stopped", -- in words, for the window
	loop = nil, -- the task the run steps in
	dead_at = nil, -- when the character died, until the run takes it up again
	-- A run for an errand alone, which ends with it: a force buff, the vendor trip, the buffbot trip.
	buff_only = false,
	trip_only = false,
	btrip_only = false,
	tally = {},
	log = {},
	unsaved = {}, -- log lines not yet kept with the character
	-- The log as kept with the character, read once a character (reading it back each time cost a
	-- frame 14 ms live: a thousand lines).
	kept_log = nil,
}

function run.running() return state.running end
function run.paused() return state.paused end
function run.why_paused() return state.why_paused end
function run.why_stopped() return state.why_stopped end
function run.state() return state.state end
function run.tally() return state.tally end
function run.lines() return state.log end
function run.loop() return state.loop end
function run.died_at() return state.dead_at end
function run.buff_only() return state.buff_only end
function run.trip_only() return state.trip_only end
function run.btrip_only() return state.btrip_only end
function run.set_paused(v) state.paused = v end
function run.set_why_stopped(v) state.why_stopped = v end
function run.set_loop(v) state.loop = v end
function run.set_running(v) state.running = v end
function run.set_trip_only(v) state.trip_only = v end
function run.set_btrip_only(v) state.btrip_only = v end
function run.set_buff_only(v) state.buff_only = v end
function run.set_why_paused(v) state.why_paused = v end
function run.set_died_at(v) state.dead_at = v end

function run.reset_tally()
	state.tally = {
		kills = 0, deaths = 0, looted = 0, kept = 0, stuck = 0, skipped = 0, waypoints = 0, retreats = 0,
		heals = 0, recharges = 0, rests = 0, given_up = 0, swings = 0, buffs = 0, debuffs = 0, started = os.clock(), started_at = os.time(),
	}
	feedback.reset(state.tally)
	run.forget_said()
end

-- One more (or `n` more) of `what` in the run's tally.
function run.count(what, n)
	state.tally[what] = (state.tally[what] or 0) + (n or 1)
end

function run.forget_log()
	state.log = {}
	state.unsaved = {}
	state.kept_log = nil
end

-- How many lines of the log are kept with the character, and for the window.
local KEPT_LINES, SHOWN_LINES = 1000, 300

-- Keep the run's log with the character (its last lines), so it can be read after the
-- client has closed. Done now and then, not each line: a store write carries the whole table.
function run.save_log()
	if #state.unsaved == 0 then
		return
	end
	local ok = pcall(function()
		local kept = state.kept_log or store.character.tank_log or {}
		for _, line in ipairs(state.unsaved) do
			table.insert(kept, line)
		end
		local drop = #kept - KEPT_LINES
		if drop > 0 then
			local trimmed = {}
			for i = drop + 1, #kept do
				table.insert(trimmed, kept[i])
			end
			kept = trimmed
		end
		store.character.tank_log = kept
		state.kept_log = kept
	end)
	if ok then
		state.unsaved = {}
	end
end

-- The log's types, VTank's (its /vt log): each line is of one, and a type the player turns off
-- (the LogOff setting) is not logged.
run.LOG_TYPES = { "ActiveRule", "SalvageList", "SpellCast", "RuleInfo", "Timers", "CastInfo", "DebuffChoice",
	"Loot", "CharProps", "Misc" }

-- The log's type of that name, without case, or nil.
function run.log_type(name)
	for _, t in ipairs(run.LOG_TYPES) do
		if string.lower(t) == string.lower(tostring(name or "")) then
			return t
		end
	end
	return nil
end

-- Whether lines of `kind` are logged.
function run.logging(kind)
	return not S.listed("LogOff", kind)
end

-- A line kept in the log, for the window, `/tank log` and the character. Answers it as kept.
local function keep(text)
	local line = string.format("%7.1f %s", os.clock() - (state.tally.started or 0), text)
	table.insert(state.log, line)
	while #state.log > SHOWN_LINES do
		table.remove(state.log, 1)
	end
	table.insert(state.unsaved, line)
	return line
end

local function write(fmt, ...)
	-- A missing name (an item not yet described, a rule with none) prints as "?", not an error.
	local args = table.pack(...)
	for i = 1, args.n do
		if args[i] == nil then
			args[i] = "?"
		end
	end
	local ok, text = pcall(string.format, fmt, table.unpack(args, 1, args.n))
	if not ok then
		text = fmt
	end
	local line = keep(text)
	print(line)
	if run.on_note then
		run.on_note(line)
	end
end

-- A line of type `kind` in the macro's log, unless the type is off.
function run.log_as(kind, fmt, ...)
	if run.logging(kind) then
		write(fmt, ...)
	end
end

-- A line in the macro's log (of type Misc): kept for the window and `/tank log`, and printed to
-- the console.
function run.note(fmt, ...)
	run.log_as("Misc", fmt, ...)
end

-- A line every round can come to: said once a run, and again when `mark`, what it was true of (the
-- spells known, the weapons set), is another.
local said = {}
function run.forget_said() said = {} end
function run.note_once(mark, line)
	if said[line] ~= mark then
		said[line] = mark
		run.note("%s", line)
	end
end

-- An error's own words: its first line, without the place in the code it came from.
function run.error_words(err)
	local line = string.gsub(string.match(tostring(err), "^[^\r\n]*"), "^runtime error: ", "")
	return (string.gsub(line, "^[%w_%.]+:%d+: ", ""))
end

-- An error caught, in words for the player. The whole of it, with where it came from, is kept in the
-- log and not printed: what a plugin prints is in the chat window.
function run.plain_error(err)
	local words = run.error_words(err)
	if words ~= tostring(err) and run.logging("Misc") then keep("error: " .. tostring(err)) end
	return words
end

function run.set_state(s)
	if state.state ~= s then
		state.state = s
		if run.on_state then
			run.on_state(s)
		end
	end
end

-- Whether the caller is the run's own task, not one a stop and a start have left behind.
function run.current()
	return state.loop == coroutine.running()
end

-- Whether the run goes on, the character alive or not: running, not paused, and the caller its own
-- task.
function run.going()
	return state.running and not state.paused and run.current()
end

-- Whether the run goes on and the character is alive.
function run.active()
	return run.going() and not state.dead_at
end

return run
