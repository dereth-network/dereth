-- Buffbot visits. The spell categories and remaining time on the character decide
-- whether it is ready. Tells can report progress, refusals or how many to expect.
-- A partial visit gets a retry, then a longer wait before the next request.

local check = require("buffcheck")
local S = require("settings")

local T = {}
-- The engine, set by it.
T.E = nil

local state = {
	-- The visit under way: { stage = "going" | …, bot, tries, back, route, … }, `back` the place it
	-- left; or nil.
	trip = nil,
}

function T.trip() return state.trip end
function T.set_trip(v) state.trip = v end

-- How near the buffbot the character walks before asking, meters; how far it looks for it; how
-- near its place counts as there.
local REACH, SEEN, THERE = 4, 60, 10
-- How long a buffbot not where it was is waited for, seconds; how long between asks with no
-- answer, and how many asks.
local ABSENT_WAIT, ASK_GAP, ASKS = 60, 30, 3
-- How long after "Done" buffs still landing are waited for, seconds.
local SETTLE = 3

-- The buffbot: { name, id, place, stand } kept with the character, or nil.
function T.buffbot()
	local name = S.get("Buffbot")
	if name == nil or name == "" then
		return nil
	end
	local kept = (store.character.tank_buffbots or {})[string.lower(name)] or {}
	return { name = name, id = kept.id, place = kept.place, stand = kept.stand }
end

local function place_of(p)
	return p and { cell = p.cell, x = p.x, y = p.y, z = p.z } or nil
end

local function remember(name, o)
	local all = store.character.tank_buffbots or {}
	local saved = { id = o.id, place = place_of(o.position), stand = place_of(game.player.position) }
	all[string.lower(name)] = saved
	store.character.tank_buffbots = all
	return saved
end

-- The selected player (or the nearest in sight of `name`) becomes the buffbot, its place and
-- where the character stands kept; answers the line to tell.
function T.set_buffbot(o)
	if o == nil or o.class ~= "Player" or o.id == game.player.id then
		return "select the buffbot's character first"
	end
	if T.E.visiting(o) then
		return "a player of another world can't buff you"
	end
	local name = string.gsub(o.name or "", "^%+", "")
	remember(name, o)
	S.set("Buffbot", name)
	return "buffs come from " .. name
end

-- A failed request holds off retries for that bot alone.
local retry_at, retry_bot, retry_request
function T.reset()
	retry_at, retry_bot, retry_request = nil, nil, nil
	check.reset()
	check.set_result(nil)
end

function T.require_buff(text)
	local order = string.lower(text)
	if order == "active" or order == "active ranks" then
		return check.add_active(T.E, nil, nil, order == "active ranks")
	end
	local result = check.add(T.E, text)
	return result
end

function T.learn()
	local bot = T.buffbot()
	if bot and not bot.id then T.bot_object(bot) end
	return check.learn(T.E, bot)
end

local function duration(seconds)
	if seconds < 0 then return "permanent" end
	return string.format("%dm %02ds", math.floor(seconds / 60), seconds % 60)
end

-- A read-only check. Unknown categories at a first visit have no names yet.
function T.status()
	local result = check.report(T.E)
	if not result then
		chat.print("[Tank] No buffbot selected.")
		return
	end
	local when = ""
	if result.due == 0 then when = " • Rebuff due"
	elseif result.due then when = " • Rebuff in " .. duration(result.due)
	elseif S.get("BuffbotMinutes") <= 0 then when = " • Manual visits" end
	if result.required then when = when .. string.format(" • Custom, %d required", result.required) end
	chat.print(string.format("[Tank] %s • %d/%d ready%s", result.name, result.ready, result.expected, when))
	if result.landed then chat.print("[Tank] This visit • " .. T.E.trips.visit(result)) end
	if #result.buffs == 0 then
		chat.print("[Tank] With a full set, use /tank buffbot learn or /tank buffbot require active for server buffs.")
		return
	end
	local lines = {}
	for _, b in ipairs(result.buffs) do
		local left = b[2] == 0 and "" or " • " .. duration(b[2])
		table.insert(lines, b[1] .. " • " .. b[3] .. left)
		if #lines == 6 then
			chat.print(table.concat(lines, "\n"))
			lines = {}
		end
	end
	if #lines > 0 then chat.print(table.concat(lines, "\n")) end
end

local function next_request(name)
	if retry_at and retry_bot == string.lower(name) and retry_request == S.get("BuffbotRequest")
		and os.clock() < retry_at then return retry_at end
end

function T.due(soon)
	local name, minutes = S.get("Buffbot"), S.get("BuffbotMinutes")
	if not name or name == "" or minutes <= 0 then
		check.set_result(nil)
		return nil
	end
	-- A failed manual visit can leave a hunt short of its required
	-- spells. Delay the next tell, but keep checking the character.
	local delay = next_request(name)
	local why, expected = check.due(T.E, name, not delay and soon or nil)
	if delay and (expected == 0 or not S.get("WaitForBuffs")) then return nil end
	return why
end

-- What the buffbot told the character, since the trip asked: { text, at } each.
local heard = {}

-- A tell from the buffbot, kept for the trip waiting on it.
function T.chat_line(e, parse_tell)
	if e.kind ~= "tell" or T.E == nil or state.trip == nil then
		return
	end
	local name, id, said = parse_tell(e.text)
	local bot = state.trip.bot
	if name and T.E.plain_name(name) == T.E.plain_name(bot.name)
		and (not id or id == 0 or not bot.id or id == bot.id) then
		table.insert(heard, { text = said, at = os.clock() })
	end
end

-- Start the trip, `why` for the log, going back afterward to `back` (else to where it starts);
-- answers the line to tell.
function T.start(why, back, manual)
	local E = T.E
	if state.trip ~= nil then
		return "the buffbot trip is under way"
	end
	local bot = T.buffbot()
	if bot == nil then
		return "no buffbot: select its character and set it on the Buffs page (/tank buffbot set)"
	end
	local p = game.player.position
	state.trip = { stage = "going", bot = bot, tries = 0, back = back or place_of(p), route = E.route(),
		request = S.get("BuffbotRequest"), retry_after = not manual and next_request(bot.name) or nil }
	if E.trip() then state.trip.back = E.trip().back end
	-- A new hunt is waiting. Go straight to it when ready.
	if E.hunt_due() and E.hunt() then state.trip.back = nil end
	E.count("buff_trips")
	E.trips.buffs(state.trip, "on the way")
	local seen = T.bot_object(bot)
	local d = seen and seen:distance() or (bot.place and E.return_distance(bot.place))
	E.note("buffbot trip to %s (%s)%s", bot.name, why,
		d and d < 5000 and string.format(", %d m away", math.floor(d)) or "")
	return "going to " .. bot.name
end

-- Preserve a learned set even when a bot renews only the missing spells.
local function finish(t, why)
	local E = T.E
	if state.trip ~= t then return end
	-- The bot can be absent before the first request. Check a saved
	-- requirement even then, just as we would after a partial cast list.
	check.begin(t)
	local result = check.observe(E, t)
	local n = result.landed or 0
	local incomplete = result.why ~= nil
	if incomplete and S.get("WaitForBuffs") and not E.btrip_only() and S.get("BuffbotMinutes") > 0 then
		-- A visit that never finishes (the bot gone, a rank it cannot cast) is not waited on for
		-- ever: past BuffbotWaitMinutes the run stops for good.
		t.waiting_since = t.waiting_since or os.clock()
		local limit = S.get("BuffbotWaitMinutes")
		if limit > 0 and os.clock() - t.waiting_since >= limit * 60 then
			E.give_up_for_good(string.format("the buffbot visit could not finish in %d min: %s, %d/%d ready",
				limit, why, result.ready, result.expected), "unavailable buffbot")
			return
		end
		-- Leave room for late casts and a busy or rate-limited bot. Stay nearby
		-- instead of setting off for a dangerous hunt without the expected buffs.
		local delay = math.max(30, S.get("BuffbotRetryMinutes") * 60)
		t.stage, t.resume_at = "holding", os.clock() + delay
		E.trips.buffs(t, "waiting " .. delay .. " s", result, true)
		E.note("buffbot: %s, %d buffs landed, %d/%d ready. Waiting here for %d s", why, n, result.ready, result.expected, delay)
		return
	end
	check.save(E, t)
	local covered = result.expected > 0 and not incomplete
	if covered then
		retry_at, retry_bot, retry_request = nil, nil, nil
		if n > 0 then
			E.count("buff_visits")
			E.count("buffbot_buffs", n)
		else
			why = "required buffs are active"
		end
	else
		retry_at = os.clock() + S.get("BuffbotRetryMinutes") * 60
		retry_bot, retry_request = string.lower(t.bot.name), t.request
	end
	E.trips.buffs(t, covered and "covered" or "leaving without full coverage", result, not covered)
	t.stage, t.tries, t.why, t.resume_at = "returning", 0, why, nil
	E.note("buffbot: %s; %d buffs landed%s", why, n,
		not covered and string.format(", asking again in %d min at the soonest", S.get("BuffbotRetryMinutes")) or "")
end

local function settle(t, why)
	local E, result = T.E, check.result()
	if result and result.why then
		why = string.format("%d/%d ready%s", result.ready, result.expected, result.missing and ", missing " .. result.missing or "")
		if not t.retried then
			t.stage, t.retried = "retry", true
			E.trips.buffs(t, "waiting before retry", result, true)
			-- A quiet gap in a long cast list is not a reason to spam the bot.
			local delay = next(t.landed) and ASK_GAP or 8
			t.resume_at = math.max(t.asked_at + delay, os.clock() + SETTLE)
			E.note("buffbot: %s. Waiting for late buffs before asking again.", why)
			return
		end
	end
	finish(t, why)
end

local function done(why)
	local E, t = T.E, state.trip
	state.trip = nil
	-- A circuit can cross itself or pass the same doorway twice. Keep
	-- the current leg when we got back to the point where we left it.
	local back = t.back and E.return_distance(t.back)
	if E.route() and (E.route() ~= t.route or not t.rejoin and (not back or back > THERE)) then
		E.route().at = nil
	end
	local failed = string.find(why, "^could not get back") ~= nil
	E.trips.buffs(t, failed and "could not get back" or t.rejoin or t.back and "back from visit" or "visit ended", nil, failed)
	E.note("buffbot trip: %s", why)
	if E.btrip_only() then
		E.stop("the buffbot trip is done")
	end
end

-- Keep the confirmed part of a larger order if the visit ends
-- early. A tell alone cannot change the next hunt or a custom list.
function T.interrupted()
	local t = state.trip
	if t and t.stage ~= "returning" and t.plan and t.announced and not t.plan.required and next(t.landed) then
		check.save(T.E, t)
	end
end

-- A death on the trip: the buffs that landed went with it. The trip asks again from where the
-- character comes back to life, and ends there: a corpse to go back for, or the route, is the
-- macro's next step.
function T.died()
	T.interrupted()
	local t = state.trip
	if t ~= nil then
		t.stage, t.tries, t.back, t.landed, t.done_at, t.answered, t.asks = "going", 0, nil, nil, nil, nil, 0
		t.absent_since, t.closer, t.asked_at = nil, nil, nil
		t.plan, t.known, t.announced, t.retried, t.covered = nil, nil, nil, nil, nil
		t.last_buff, t.last_check, t.quiet, t.resume_at = nil, nil, nil, nil
		check.set_result(nil)
	end
end

-- The buffbot's character, by its id, else the nearest of its name (an administrator's with its
-- plus sign), within SEEN meters; or nil.
function T.bot_object(bot)
	local o = bot.id and game.world:get(bot.id) or nil
	local want = string.lower(bot.name)
	if not o or string.lower((string.gsub(o.name or "", "^%+", ""))) ~= want then
		o = game.world:first({ class = "Player", within = SEEN, sort = "distance" }, function(p)
			return string.lower((string.gsub(p.name or "", "^%+", ""))) == want
		end)
	end
	-- Known by its id but not where it stands (its distance is nil) is not seen.
	local d = o and o.position and T.E.return_distance(o.position)
	if d ~= nil and d <= SEEN then
		bot.id = o.id
		return o
	end
	return nil
end

local function ask(t)
	local E = T.E
	t.asks = (t.asks or 0) + 1
	t.asked_at = os.clock()
	local line = string.format("/t %s, %s", t.bot.name, t.request)
	local ok, why = pcall(chat.command, line)
	E.trips.buffs(t, ok and "requested buffs" or "request failed", nil, not ok)
	E.note(ok and "buffbot: asked %s for %s" or "buffbot: could not ask %s: %s", t.bot.name,
		ok and t.request or E.plain_error(why))
end

-- One step of the trip: on the way, asking and waiting, or on the way back.
function T.step(defending)
	local E = T.E
	local t = state.trip
	if t.stage ~= "returning" and (t.bot.name ~= S.get("Buffbot") or t.request ~= S.get("BuffbotRequest")) then
		T.interrupted()
		E.trips.buffs(t, "settings changed", nil, true)
		t.stage, t.tries, t.why, t.resume_at = "returning", 0, "buffbot settings changed", nil
		check.set_result(nil)
	end
	-- Follow the buffs actually on the character. A late application can
	-- complete the original request even after a bot reported a failure.
	if t.stage == "retry" or t.stage == "holding" then
		local result = check.observe(E, t)
		local quiet = S.get("BuffbotQuietSeconds")
		if not result.why and result.expected > 0 then
			if not t.last_buff or t.done_at or quiet <= 0 or t.quiet >= quiet then
				finish(t, "buffed by " .. t.bot.name)
			elseif not defending then
				task.sleep(500)
			end
			return
		end
		if t.stage == "holding" and (not S.get("WaitForBuffs") or S.get("BuffbotMinutes") <= 0) then
			finish(t, "continuing with the current buffs")
			return
		end
		if defending then return end
		E.set_state(t.stage == "holding" and "Waiting for buffs" or "Buffbot trip")
		-- A bot can resume a long list just before the retry. Give it the
		-- same quiet interval after the newest application.
		if t.last_buff and quiet > t.quiet then
			t.resume_at = math.max(t.resume_at, os.clock() + quiet - t.quiet)
		end
		if os.clock() < t.resume_at then
			task.sleep(500)
			return
		end
		t.stage, t.tries, t.asks = "going", 0, 0
		t.done_at, t.answered, t.closer = nil, nil, nil
		t.last_buff, t.last_check, t.quiet = nil, nil, nil
		t.resume_at, t.absent_since = nil, nil
	end
	if defending then
		if t.stage == "returning" then return end
		if t.stage == "going" or t.stage == "asking" then
			local bot = T.bot_object(t.bot)
			if not bot or (E.return_distance(bot.position) or math.huge) > REACH then return end
			t.stage = "asking"
		end
	else
		E.set_state("Buffbot trip")
	end
	if t.stage == "going" then
		local bot = T.bot_object(t.bot)
		if bot ~= nil and (not t.bot.place or (E.return_distance(bot.position) or math.huge) <= 30) then
			local ok, why = E.approach(bot, REACH)
			if ok then
				t.stage, t.tries = "asking", 0
				return
			end
			if why ~= "walking" and why ~= "stopped" then
				t.tries = t.tries + 1
				if t.tries >= 3 then
					finish(t, string.format("could not get near %s (%s)", t.bot.name, tostring(why)))
				end
			end
			return
		end
		local where = t.bot.stand or t.bot.place
		if where == nil then
			-- A name can be set before the players around us have arrived.
			t.absent_since = t.absent_since or os.clock()
			if os.clock() - t.absent_since < 8 then
				task.sleep(250)
				return
			end
			finish(t, string.format("%s is not in sight and its place is not known", t.bot.name))
			return
		end
		local d = E.return_distance(where)
		if d ~= nil and d <= THERE then
			-- At its place, and it is not there: waited for a while.
			t.absent_since = t.absent_since or os.clock()
			if os.clock() - t.absent_since > ABSENT_WAIT then
				finish(t, string.format("%s is not where it was", t.bot.name))
			else
				task.sleep(1000)
			end
			return
		end
		local function reached()
			if state.trip ~= t or t.stage ~= "going" then return false end
			local o = T.bot_object(t.bot)
			return o and (E.return_distance(o.position) or math.huge) <= REACH
				and (not host.has("nav.path") or nav.sight(o) ~= false)
		end
		local ok, why = E.travel(where, "to " .. t.bot.name, nil, reached)
		if not ok and why == "no journeys" then
			ok, why = E.walk(where, REACH, reached)
		end
		if state.trip ~= t or not E.active_run() then return end
		if reached() then
			t.stage, t.tries = "asking", 0
		elseif not ok then
			t.tries = t.tries + 1
			if t.tries >= 3 then
				finish(t, string.format("could not get to %s (%s)", t.bot.name, tostring(why)))
			end
		end
	elseif t.stage == "asking" then
		-- Learn the approach only once we're standing beside the bot.
		if not t.bot.place then
			local o = T.bot_object(t.bot)
			if o and (E.return_distance(o.position) or math.huge) <= REACH then
				local saved = remember(t.bot.name, o)
				t.bot.place, t.bot.stand = saved.place, saved.stand
			end
		end
		heard = {}
		check.begin(t)
		if t.retry_after and os.clock() < t.retry_after and S.get("WaitForBuffs") and S.get("BuffbotMinutes") > 0 then
			local result = check.observe(E, t)
			if result.expected > 0 then
				t.stage, t.resume_at = "holding", t.retry_after
				E.trips.buffs(t, "waiting before retry", result, true)
				E.note("buffbot: %d/%d ready. Next request in %d s", result.ready, result.expected,
					math.ceil(t.resume_at - os.clock()))
				return
			end
		end
		t.deadline = os.clock() + S.get("BuffbotWaitSeconds")
		ask(t)
		t.stage = "waiting"
	elseif t.stage == "waiting" then
		local now = os.clock()
		local lines = heard
		heard = {}
		local refusal
		for _, l in ipairs(lines) do
			local text = tostring(l.text)
			local lower = string.lower(text)
			t.answered = true
			local place = string.match(lower, "number (%d+) in line")
			local closer = string.match(lower, "come within (%d+)")
			local count = tonumber(string.match(lower, "^done:%s*%d+ of (%d+)")
				or string.match(lower, "^done:%s*(%d+) buff")
				or string.match(lower, "^buffing you now:.-, (%d+) spell"))
			if count and count > 0 and count <= 128 then
				t.announced = math.max(t.announced or 0, count)
			end
			if place ~= nil then
				E.note("buffbot: number %s in line", place)
				t.deadline = now + S.get("BuffbotWaitSeconds")
			elseif closer ~= nil then
				E.note("buffbot: asked to come within %s m", closer)
				t.closer = math.max(2, math.min(REACH, tonumber(closer) - 3))
			elseif string.find(lower, "buffing you now", 1, true) or string.find(lower, "getting my mana back", 1, true) then
				t.deadline, t.quiet = now + S.get("BuffbotWaitSeconds"), 0
			elseif string.find(lower, "^done") then
				-- A generic "done" can end just one part of the order.
				-- Without a count, let the actual casts go quiet.
				if count or t.announced or S.get("BuffbotQuietSeconds") <= 0 then
					t.done_at = now
				end
				E.note("buffbot: %s", text)
			elseif string.find(lower, "ask again") or string.find(lower, "line is full") or string.find(lower, "i don't know")
				or string.find(lower, "not buffing") or string.find(lower, "near enough") then
				refusal = string.format("%s said: %s", t.bot.name, text)
			end
		end
		local result = check.observe(E, t)
		if refusal then
			E.trips.buffs(t, "request declined", result, true)
			finish(t, refusal)
			return
		end
		local quiet = S.get("BuffbotQuietSeconds")
		if (t.done_at and now - t.done_at >= SETTLE)
			or (t.last_buff and quiet > 0 and t.quiet >= quiet) then
			settle(t, (next(t.landed) and "buffed by " or "no buffs from ") .. t.bot.name)
			return
		end
		if not t.answered and os.clock() - t.asked_at >= ASK_GAP then
			if result.expected > 0 and not result.why then
				finish(t, "required buffs are active")
				return
			end
			if t.asks >= ASKS then
				finish(t, string.format("%s did not answer", t.bot.name))
				return
			end
			ask(t)
		end
		if os.clock() > t.deadline and (not t.last_buff or t.quiet >= quiet) then
			settle(t, string.format("waited %d s for %s", S.get("BuffbotWaitSeconds"), t.bot.name))
			return
		end
		if defending then return end
		if t.closer and not t.done_at then
			local bot = T.bot_object(t.bot)
			if bot then E.approach(bot, t.closer) end
			t.closer = nil
		end
		task.sleep(500)
	else
		-- Hurt with nothing to heal with: recover here before walking back into the fight, for
		-- up to three rests.
		if not defending and (t.rests or 0) < 3 and E.rest_before_return and E.rest_before_return() then
			t.rests = (t.rests or 0) + 1
			return
		end
		local d = t.back and E.return_distance(t.back)
		if t.back == nil or (d ~= nil and d <= THERE) then
			done(t.why or "back")
			return
		end
		local ok, why = E.return_trip(t, t.bot.name, REACH)
		if state.trip ~= t or not E.active_run() then return end
		if ok then
			done(t.rejoin or t.why or "back")
		else
			t.tries = t.tries + 1
			if t.tries >= 3 then
				E.set_return_failed(tostring(why))
				done(string.format("could not get back (%s)", tostring(why)))
			end
		end
	end
end

return T
