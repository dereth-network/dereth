-- Live coverage for the current bot and request. Keep a selection by
-- spell family so a rank change or a late cast cannot move it.
local check = require("buffcheck")
local S = require("settings")
local C = {}
local opened, next_check, plan, choices, selected, active, problem

function C.tree()
	return { id = "coverage", title = "Tank buff coverage", width = 62, auto_open = false,
		ui.label({ id = "coverage_status", text = "No buffbot selected." }),
		ui.list({ id = "coverage_spells", columns = { "Spell", { title = "Use", width = 11 },
			{ title = "Status", width = 10 }, { title = "Time left", width = 11 } },
			rows = {}, height = 9, grow = 1 }),
		ui.row({
			ui.input({ id = "coverage_name", text = "Spell", placeholder = "Armor Other VI or ID", value = "", grow = 1 }),
			ui.button({ id = "coverage_add", text = "Add required", enabled = false,
				tooltip = "Require this buff family at this rank or higher, even before your first visit" }),
		}),
		ui.label({ id = "coverage_help", text = "Select a buffbot in Setup." }),
		ui.row({
			ui.button({ id = "coverage_active", text = "Show active buffs", enabled = false,
				tooltip = "Also offer active buffs from other casters and the server" }),
			ui.button({ id = "coverage_all", text = "Require active", enabled = false,
				tooltip = "Add all new timed benefits shown, including buffs applied by the server" }),
			ui.button({ id = "coverage_rank", text = "Require rank", enabled = false,
				tooltip = "With ranks requires the active list at current ranks. Select a spell to change just its rank." }),
		}),
		ui.row({
			ui.button({ id = "coverage_require", text = "Require", enabled = false,
				tooltip = "Wait for this spell family on every visit" }),
			ui.button({ id = "coverage_optional", text = "Make optional", enabled = false,
				tooltip = "Keep the other required spells. New spells will be optional." }),
			ui.button({ id = "coverage_mode", text = "Lock list", enabled = false }),
			ui.button({ id = "coverage_learn", text = "Learn buffs", enabled = false,
				tooltip = "Start over with the active buffs from this bot" }),
		}),
	}
end

function C.visible(open)
	opened, next_check = open, 0
	if not open then plan, choices, selected, active, problem = nil, nil, nil, nil, nil end
end

local states = { ready = "Ready", missing = "Missing", covered = "Covered", renew = "Renew", active = "Active", weak = "Too weak" }
local function duration(seconds)
	if seconds < 0 then return "Permanent" end
	if seconds == 0 then return "—" end
	return string.format("%dm %02ds", math.floor(seconds / 60), seconds % 60)
end

function C.refresh(E, win, force)
	if not opened or not win or (not force and os.clock() < next_check) then return end
	next_check = os.clock() + 1
	local items = {}
	local result, current = check.report(E, nil, items, active)
	if current ~= plan then selected, problem = nil, nil end
	plan, choices = current, items
	local rows, row, required, offered, can_match = {}, nil, 0, 0, false
	for i, b in ipairs(items) do
		local info = b.row
		if b.required then required = required + 1 end
		if b.available then offered = offered + 1 end
		if b.timed and (b.required or b.available) then can_match = true end
		if b.category == selected then row = i end
		local use = b.available and "—" or b.required and "Required" or "Optional"
		rows[i] = { info[1], use, states[info[3]], duration(info[2]) }
	end
	local custom = result and result.required
	local can_add = result and (not E.btrip() or E.btrip().stage == "holding")
	local editable = can_add and #items > 0
	local status, help = "No buffbot selected.", "Select a buffbot in Setup."
	if result then
		status = string.format("%s • %d/%d ready • %s • Minimum %d", result.name, result.ready,
			result.expected, custom and "Custom" or "Auto", S.get("BuffbotMinimum"))
		if #items == 0 then
			help = active and "No timed buffs found." or "No buffs learned. Learn a set or show active buffs."
		elseif not editable then
			help = "You can edit after this visit or while waiting to retry."
		elseif active and not selected and can_match then
			help = "Choose With ranks to keep at least the ranks you have now."
		elseif active and (not row or items[row].available) then
			help = "Select an active buff and click Require."
		elseif custom then
			help = "New buffs are optional. Your minimum still applies."
		else
			help = "Lock the list to ignore the bot’s count and new buffs."
		end
	end
	local choice = row and items[row]
	if choice and choice.applied then help = choice.applied .. " is active in this family." end
	local rank = choice and check.rank(choice.spell)
	local pinned = choice and choice.rank
	local all = active and not selected and can_match
	win:get("coverage_rank").enabled = (editable and (all or pinned ~= nil or (rank or 0) > 1)) or false
	win:get("coverage_rank").text = all and "With ranks" or pinned and "Any rank" or ((rank or 0) > 1
		and string.format("Require rank %d+", rank) or "Require rank")
	win:get("coverage_status").text = status
	win:get("coverage_help").text = problem or help
	win:get("coverage_add").enabled = can_add or false
	win:get("coverage_spells").rows = rows
	win:get("coverage_spells").selected = row
	win:get("coverage_require").enabled = (editable and row and not items[row].required) or false
	local remove = choice and choice.added
	win:get("coverage_optional").text = remove and "Remove" or "Make optional"
	win:get("coverage_optional").enabled = (editable and choice and
		(remove and (not custom or not choice.required or required > 1 or #plan.buffs == 1)
			or choice.required and required > 1)) or false
	win:get("coverage_mode").text = custom and "Use auto" or "Lock list"
	win:get("coverage_mode").enabled = (editable and #plan.buffs > 0) or false
	win:get("coverage_active").enabled = result ~= nil
	win:get("coverage_active").text = active and "Hide other buffs" or "Show active buffs"
	win:get("coverage_all").enabled = (editable and offered > 0) or false
	win:get("coverage_all").text = offered > 0 and string.format("Require %d active", offered) or "Require active"
	win:get("coverage_learn").enabled = result ~= nil and not E.btrip()
end

function C.select(E, win, row)
	local item = choices and choices[row]
	selected, problem = item and item.category, nil
	C.refresh(E, win, true)
end

function C.choose(E, win, id)
	problem = nil
	if id == "coverage_add" then
		local text, cat = check.add(E, win:get("coverage_name").value, plan)
		E.note("buffbot: %s", text)
		if cat then
			selected = cat
			win:get("coverage_name").value = ""
		else
			problem = text
		end
		C.refresh(E, win, true)
		return
	end
	if id == "coverage_all" or (id == "coverage_rank" and active and not selected) then
		if not active or not plan or not choices then return end
		local text = check.add_active(E, plan, choices, id == "coverage_rank")
		E.note("buffbot: %s", text)
		C.refresh(E, win, true)
		win:get("coverage_help").text = text
		return
	end
	if id == "coverage_active" then
		active, selected = not active, nil
		C.refresh(E, win, true)
		return
	end
	local choice
	for _, b in ipairs(choices or {}) do
		if b.category == selected then choice = b break end
	end
	local action = id == "coverage_mode" and (plan and plan.required and "auto" or "lock")
		or id == "coverage_require" and "require" or id == "coverage_rank" and "rank"
		or choice and choice.added and "remove" or "optional"
	E.note("buffbot: %s", check.choose(E, plan, action, choice))
	C.refresh(E, win, true)
end

return C
