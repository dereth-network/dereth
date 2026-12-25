-- The character's vitals, and when it was last hurt.

local parts = require("parts")
local run = require("run")

local vitals = {}
parts.vitals = vitals

local state = {
	hurt_at = nil, -- when the character last lost health to a blow or a spell
}

function vitals.hurt_at() return state.hurt_at end
function vitals.set_hurt_at(v) state.hurt_at = v end

-- Vitals as shares of their maximum (nil where the host cannot tell).
function vitals.share(vital)
	local v = game.player[vital]
	if v == nil or v.max == nil or v.max == 0 then
		return nil
	end
	return v.current / v.max
end

function vitals.text()
	local function pct(v)
		local s = vitals.share(v)
		return s and string.format("%d%%", math.floor(s * 100 + 0.5)) or "?"
	end
	return string.format("H %s S %s M %s", pct("health"), pct("stamina"), pct("mana"))
end

-- The game's number for the magic stance.
local MAGIC = 8

-- The stance VTank's recharge lists are chosen by.
function vitals.stance()
	return game.player.combat_mode == MAGIC and "magic" or "other"
end

-- With no blow for this long the fight is over, seconds.
vitals.QUIET = 6

-- When the character was last hit or swung at.
function vitals.last_threat()
	return math.max(state.hurt_at or -vitals.QUIET, run.tally().defended_at or -vitals.QUIET)
end

-- Whether nothing has hit or swung at the character for `seconds` (else `vitals.QUIET`).
function vitals.quiet(seconds)
	return os.clock() - vitals.last_threat() >= (seconds or vitals.QUIET)
end

return vitals
