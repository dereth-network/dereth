# Sample: Quest Tracker

**Provenance: design.** A walk-through of a sample plugin that ships with Dereth; its source is
[`dereth/plugins/quest-tracker/`](../../../../dereth/plugins/quest-tracker/).

| | |
|---|---|
| id | `network.dereth.questtracker`, version 0.1.0, API 0.10 |
| files | `plugin.toml`, `main.lua`, `tracker.lua` |
| permissions | `act.interactive` and `chat.send`, which every plugin has, named to say why it abandons a contract, walks to a contact and asks the server for its quest list |
| capabilities | `quests` and `ui.window` required; `quests.flags`, `retail_ui` and `nav.journey` optional |

## What it does

It shows the character's contracts as the game's quest panel keeps them, in one window,
**Quests**, with four tabs:

- **Contracts**: each contract the character holds, the ones ready to take or do again first
  (marked Ready), then those waiting to be done again, the nearest first, with a countdown, then
  those under way (with their step), then those done for good. A filter keeps the names and
  descriptions holding its words, and the order can be by name instead. Picking one shows its
  description, whom to see and where they stand, where the quest takes place and its own timer.
  **Go there** walks to the contact (where the host plans journeys), **Abandon** gives the contract
  up (pressed twice: the first press only asks again), and **Game's quest page** opens the game's
  own (where the host has it).
- **Other characters**: what each other character on this world had ready or waiting when last
  seen, the ready ones first, with a countdown for the rest: what is ready on an alt, without
  logging in.
- **Server**: the server's own quest list, where it shares one (`quests.flags`): nothing is asked
  until **Refresh** is pressed. Its timed quests, the ready ones first, then by when each is ready
  with a countdown, then those done for good, with their solves out of the most there may be
  (`3 / 10`); the one-time flags (solved at most once, with no wait) apart, with the day each was
  solved. The filter keeps the names holding its words. "This server does not share its quest
  list." where it says so, "No answer." where it says nothing.
- **Character**: the character's society and its rank there, how many augmentations it holds, and
  its enlightenment.

| command | does |
|---|---|
| `/quests` | opens the window and reads the contracts again |

Nothing about any contract or quest ships with the plugin: the names, descriptions, contacts and
places are the game's own data, and the stages, timers and flags are what the server sends.

## The source

The manifest requires `quests` and a window, so it loads only on a host that keeps the character's
contracts and draws windows:

```toml
[capabilities]
required = ["quests", "ui.window"]
optional = ["retail_ui", "nav.journey"]
```

`main.lua` reads the list with `quests.list()` at login and on each `quests.changed`, and keeps it
for the others in `store.world.characters`, by the character's name:

```lua
local function reread()
	list = quests.list()
	local name = game.player.name
	if name then
		local kept = store.world.characters or {}
		kept[name] = tracker.remember(list, os.time())
		store.world.characters = kept
	end
	show()
end

on("quests.changed", function(e)
	...
	reread()
end)
```

The countdowns are redrawn once a second from each contract's `ready_at` and `os.time()`; nothing is
read again for them, and a contract whose `ready_at` has passed reads Ready. `tracker.lua` holds
what is shown: the ready-first order, the countdown's words ("never" past ten years, which is how a
server says a contract can't be done again), a place as the map says it ("42.1N, 33.6E", or
"Indoors"), and what is kept for the other characters.

Abandoning is a gesture, and throws away the contract's progress, and the game's own button asks
nothing. So the plugin asks: the first press arms the button, the second calls
`quests.abandon(id)`, whose promise settles once the server has taken the contract away; the list
follows from the `quests.changed` that names it removed.

The Server tab asks with `quests.refresh_flags()` and reads the answer with `quests.flags()`; the
host keeps the answer out of the chat window and tells when the list has ended. A server's answer
is two things only, its flags or that it does not share them, so the tab needs no parsing of its
own:

```lua
local answer = quests.flags()
if answer and answer.state == "shared" then
	timed, once = tracker.flag_rows(answer.flags, now, filter)
end
```

## Tests

The testkit runs it in a scripted world whose contract table the test gives, on a game clock the
test sets (`dereth/testkit/tests/cpu/plugins/quests.rs`): the order and countdowns, a contract
coming ready, the filter and the order by name, a contract sent again; Abandon pressed once and
twice; one character's contracts read from another's window; and the Server tab over a server that
lists its quests, and one that does not share them.
