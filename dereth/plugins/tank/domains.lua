-- What the macro does without a click of the player's needs, per domain, a world that allows the
-- domain without a gesture. A domain the world does not allow so is paused, and said once why; it
-- resumes on its own once allowed. (Within the 30 s after the player's own /tank start the
-- player's gesture covers every domain the world allows at all.)

local parts = require("parts")
local run = require("run")
local S = require("settings")

local domains = {}
parts.domains = domains

local state = {
	paused_domains = {}, -- the domains paused now, each true
	policy_seen = nil, -- the world's policy as last read, and when
	policy_at = -math.huge,
}

function domains.paused() return state.paused_domains end

-- How long the world's policy is taken as read, seconds.
local POLICY_KEPT = 5
-- A click of the player's lets the macro act for a while; one about to run out does not count, seconds.
local CLICK_LEFT = 0.5

local function rule_of(domain)
	if os.clock() - state.policy_at > POLICY_KEPT then
		local ok, info = pcall(policy.info)
		state.policy_seen = ok and info or nil
		state.policy_at = os.clock()
	end
	return state.policy_seen and state.policy_seen.rules and state.policy_seen.rules[domain] or "allow"
end

-- Why the macro may not do `domain` unattended, or nil when it may.
function domains.missing(domain)
	local rule = rule_of(domain)
	if rule == "deny" then
		return string.format("this world does not allow %s automation", domain)
	end
	if rule ~= "allow" then
		return string.format("this world allows %s only with a click of yours", domain)
	end
	return nil
end

function domains.can(domain)
	if (permissions.activation() or 0) > CLICK_LEFT then
		return true
	end
	local why = domains.missing(domain)
	if why == nil then
		if state.paused_domains[domain] then
			state.paused_domains[domain] = nil
			run.note("%s resumes: allowed now", domain)
			parts.engine.show_status()
		end
		return true
	end
	if not state.paused_domains[domain] then
		state.paused_domains[domain] = true
		run.note("%s paused: %s", domain, why)
		parts.engine.show_status()
	end
	return false
end

-- The domains the settings use, and what each lacks, said at the start.
function domains.check()
	local want = { "heal", "buff" }
	if S.get("EnableCombat") then
		table.insert(want, "combat")
	end
	if S.get("EnableNav") then
		table.insert(want, "nav")
	end
	if S.get("EnableLooting") then
		table.insert(want, "loot")
	end
	if S.get("RandomHelperBuffs") then
		table.insert(want, "support")
	end
	local lacking = {}
	for _, d in ipairs(want) do
		local why = domains.missing(d)
		if why ~= nil then
			table.insert(lacking, d .. ": " .. why)
		end
	end
	if #lacking > 0 then
		run.note("unattended, these wait (your /tank start covers 30 s): %s", table.concat(lacking, "; "))
	end
end

return domains
