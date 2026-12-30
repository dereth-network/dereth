# Plugin API changes

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

What each version of the plugin API added and changed, newest first. A plugin declares the newest
version whose items it uses (`api` in its manifest, [API versions](manifest.md#api-versions)), and
the reference gives every operation, event, action and capability the version that added it.

Dereth 0.4.7 to 0.5.5 ran 0.7, 0.5.6 through 0.5.8 ran 0.16, and 0.5.9
and 0.5.10 ran 0.17. The versions between were steps on the way to 0.16 and were never in a release; a plugin may
still declare any of them, and a 0.16 host runs it.

From 0.7 on, a minor version only adds ([the promise](manifest.md#the-promise)). Under **Changed**
is what a plugin can still notice: a host doing something in more cases or at a better time, a
message that reads differently, or a limit the spec now states as hosts always kept it.

## API 0.19

### Added

- `social.fellowship_watch` keeps the fellows' vitals live for the plugin with the fellowship page
  closed ([api.md](api.md#the-fellows-vitals)).
- `social.tell` tells a player or a creature something by its id, so that an NPC hears it
  ([api.md](api.md#a-tell-by-id)).

How a plugin uses these where the host has them and still runs on an older one:
[manifest.md](manifest.md#what-a-plugin-meets-the-api-it-declares).

## API 0.18

### Added

- `session.logout` takes a `notice`, a short text the character screen shows after the plugin's name
  ([pregame.md](pregame.md#a-notice-with-the-log-out)), on a host with the capability
  `session.notice`. Other hosts log out without it.
- A journey creatures stop fails with `blocked: <creature>`, and its promise's `creature` says which
  ([nav.md](nav.md#a-creature-in-the-way)).

### Changed

- A journey no longer goes back and forth between two ways with a creature on each; and one a
  creature stopped, which failed with `stuck`, `no_route` or `too_many_replans`, fails with `blocked`.
- A `nav.jump`, or a `nav.motion` with `ms`, asked for just after a teleport waits for the character
  to be shown again, and fails with `hidden` after 30 s ([nav.md](nav.md)). It used to answer `true` with the character not having moved.
- A `magic.cast`, or a wielded caster's own spell cast with `act.use_on`, that the server refuses in
  words fails `refused (words)`; it answered as cast. One refused with an error in the same frame as
  its acknowledgement fails too, and a spell that links with a lifestone or a portal no longer fails
  for the server saying that it worked.
- After a cast refused once the character had said its words, the next busy-gated action waits for the
  server to be done with it, two seconds at most ([actions.md](actions.md)). The next `magic.cast`
  could answer as cast before the server had begun it.
- In a dungeon, `nav.sight`, `nav.sights`, `nav.ray`, `nav.shot` and `nav.stand` answer that they
  cannot tell where a line starts in a room the client has not loaded or gets to one
  ([nav.md](nav.md)). Between two places away from the character they could answer clear through a
  wall.

## API 0.17

### Added

- `files.publish_data` accepts replaceable text snapshots. On disk, Dereth writes
  the newest pending report for each path in the background.

- `nav.sit` lets a plugin with `nav.moveto` sit to recover in peace mode and stand
  on stopping or interruption. Check `host.has("nav.sit")` first.
- Lua tasks can call `task.checkpoint()` between pieces of work to yield as they use up
  the current entry's budget.
- The `inventory` filter on `world.find` includes the character's equipment and the contents
  of the main pack and side packs.
- `object.get` exposes `armor_levels`, the nine signed armor levels from
  a creature's appraisal when available.
- `object.get` exposes `cooldown` in seconds, including zero if the shared timer has run
  out and the server has yet to release the items.
- `items.wield` accepts `offhand = true` for a second one-handed melee weapon on worlds
  with dual wield.
- `magic.spell` and `magic.find` include the spell's range in meters at the character's current skill
  and whether the spell table marks it beneficial.
- A player enchantment includes the caster's id when the server sends it.
- `obj:health()` keeps the appraised maximum alongside a selected creature's live health fraction.
- A window can set `auto_open = false` to wait for an explicit request to show it.
- `game.slots` names the equipment slots, each its bit of the location mask `obj.slot` and an
  object's int 9 hold, and their common groups (`armor`, `clothing`, `wearable`, `weapon`).

### Changed

- An entry past its time budget is no longer stopped. It runs to its end, and the time comes out
  of the plugin's share of the next frames. Only an entry still running at 100 ms (or its budget,
  if longer) is stopped. The desktop client checks the game thread's CPU time before stopping
  Lua after a scheduling pause. A plugin is no longer suspended for using more than its share of frames.
- After Dereth 0.5.10, `net.fetch` fails when `headers` names a header the client writes itself, such
  as `Host` ([peers.md](peers.md)), and Lua's own searches, splits, sorts and moves are stopped
  partway once an entry has run too long.
- `vendor.buy` and `vendor.sell` start from empty carts, submit only the items they were given, and
  clear only their own rows afterward, a refusal included. They fail with `vendor changed` when the
  shop they were meant for closed or was replaced before their turn, and with `vendor has a pending
  cart` when the player has items in a cart or a sale split under way.
- `vendor.close()` closes only the shop the plugin's order used, and only when its carts are empty.
- `items.wield` of armor or clothing wears it, as a double-click in the pack does. Before, armor
  outside the clothing slots was refused by the client.
- `combat.attack` with a missile weapon waits up to half a second for the launcher's ready stance
  after a stance change or a move, instead of being refused by the client at once.

## API 0.16

### Added

- Questions put to the character (an invitation into a fellowship, an oath of allegiance, a yes or
  no): the events `social.question` and `social.question_ended`, and the action `social.answer`.
- The status board between plugins (the capability `status`): `status.publish`, `status.read`,
  `status.read_all`, `status.subscribe` and `status.unsubscribe`, and the event `status.changed`.
  Reading and subscribing need the permission `plugins.call`.
- Who changed the selection: `world.selection_changed`'s `source` and `plugin`.
- A list of places may be given packed, as parallel lists of numbers, wherever a list of places is
  taken ([nav.md](nav.md)).
- `nav.known_places` and `nav.known_portals` take `from`, to read past the first page.
- A journey takes `near`, for a place no walk reaches.
- `game.data.landblock` and `game.data.cell` may answer `nil, "pending"` (a compiled plugin: the
  error `pending`) while the record is still being read; ask again the next frame.
- A mirror plugin that joins after the character entered the world is sent a `snapshot` of it
  ([remote.md](remote.md)).
- The plugin connection's mode `fixture`, which only the conformance runner says and only a host
  started for conformance accepts ([conformance.md](conformance.md)).
- A plugin that runs as a program installs from a plugin source: the manifest's `platforms` in
  `[process]`, and a source's `program` and `platforms`. A program's output goes to `program.log`
  in its data folder.
- A source's list may `include` other lists, and a source may be served over `http:` from this
  computer ([sources.md](sources.md)).
- The manifest's `[[import]]`: files of the player's that the launcher offers to copy into the
  plugin's data folder.
- The retail client is one of Dereth's hosts, `dereth-retail` ([the README](README.md#dereths-hosts)).

### Changed

- The chat allowance's refusal reads "a plugin may send three chat lines in any three seconds"; it
  read "one chat line a second (three at once)". The allowance itself is unchanged.
- A missing node raises `no node "<id>"` from every call; one raised `no node with id "<id>"`.
- An action the server turns down in words fails `refused (words)`, with its words: a friend add of
  an unknown name, or of the character itself, fails so instead of timing out.
- A journey to an object no walk reaches ends within the object's use range, or 3 meters when that
  is unknown; it ended within 3 meters.
- A town or landmark that both the map and the world's places name is listed once by
  `nav.known_places` and `nav.search`.
- `nav.known_places` and `nav.known_portals` asked with nothing to narrow them answer a page, at most
  100 by default and nearest first, not the whole list; no ask answers more than 250.
- A window of the plugin's own drawing takes the pointer, presses and drops only where it is drawn
  (an alpha of at least 1/8), and they pass through elsewhere. The pointer passing over it, its
  focus, and the end of a drag that is not a drop on the plugin's own window give no activation.
- `obj.open` follows the client's own animation of a door.
- A manifest naming a capability that begins `x-` is refused.
- Auberean's `chat.line` has no line break at the end of its `text`.
- A canvas holds at most 1,000 commands. The spec said 2,000; hosts always kept it to 1,000.

### Removed or renamed

Nothing.

## API 0.15

### Added

- A forward or backward control held together with a strafe, for a diagonal: `nav.motion`'s `kind`
  and `nav.jump`'s `direction` may be a pair of them.
- The game's fellowship page, `fellowship`, for `retail_ui.open` and `retail_ui.close`.

### Changed

Nothing.

### Removed or renamed

Nothing.

## API 0.14

### Added

- Whether a missile reaches a place: `nav.shot`.
- The rooms around a place, and the ways between them: the action `nav.rooms`.

### Changed

Nothing.

### Removed or renamed

Nothing.

## API 0.13

### Added

- Four questions of the world: `nav.ray` (where a ray first meets something), `nav.walkable`
  (whether a straight walk gets there), `nav.stand` (where a body stands at a place) and the action
  `nav.where` (what ground a place is on).

### Changed

Nothing.

### Removed or renamed

Nothing.

## API 0.12

### Added

- Up to 64 lines of sight at once: `nav.sights`. `nav.sight` takes the same options.
- `nav.path` takes `from`, to plan from elsewhere, and `near`, to end near a place no walk reaches.

### Changed

- `nav.path` answers `complete = false` also when the target is on ground the host has not loaded;
  the route then ends at the best place on the loaded ground.
- `nav.sight` answers nil when either end is on ground the host has not loaded, and once the
  plugin's 128 lines of sight for the frame are spent.

### Removed or renamed

Nothing.

## API 0.11

### Added

- Sounds: the capability and permission `audio.play`, and `audio.play` itself
  ([audio.md](audio.md)). A package may hold `.wav` files.

### Changed

Nothing.

### Removed or renamed

Nothing.

## API 0.10

### Added

- The character's contracts (the capability `quests`): `quests.list`, `quests.get`, the event
  `quests.changed` and the action `quests.abandon`.
- The character's quest flags (the capability `quests.flags`): `quests.flags`, the event
  `quests.flags_changed` and the action `quests.refresh_flags`.
- The shortcut bar (the capability `toolbar`): `toolbar.get`, the event `toolbar.changed` and the
  actions `character.use_shortcut` and `character.set_shortcut`.
- The player's keys (the capability `bindings`): `bindings.of`, `bindings.check` and the actions
  `bindings.capture`, `bindings.bind` and `bindings.unbind`.
- Picks in the world (the capability `world.picks`): the event `world.picked`.
- The camera (the capability and permission `ui.camera`): `ui.camera`.
- The world's light (the capability `world.light`): `world.light` and `world.light_floor`, in Lua
  `game.light()` and `game.light_floor()`.
- Drags (the capability `ui.drag`): `ui.drag`, the events `ui.dropped` and `ui.drag_ended`, and the
  frame fact `drag`.
- The game's own pages: `retail_ui.open`, `retail_ui.close` and `retail_ui.pages`.
- A batch of world drawing in one call: `overlay.batch`, in Lua `draw.batch`.
- Training a skill: the action `character.train_skill`.
- `game.player.animating`.

### Changed

- `game.player.quests` is deprecated for `quests.list()`, and keeps working.
- `game.player.augmentations` lists only the augmentations the character holds, as the game's panel
  does.
- A host reads a manifest's `game` and `api` first, and refuses a plugin it does not run for that
  alone, naming the versions, whatever else the manifest holds.

### Removed or renamed

Nothing.

## API 0.9

### Added

- The actions `act.clear_selection`, `act.close_container` and `nav.release`; with `nav.release`,
  `nav.motion` with no time holds its control until let go.
- The open vendor's terms in `vendor.info()` (`name`, `buy_rate`, `sell_rate`, `currency`,
  `money`, `buys`, and more of each row of stock), and the event `commerce.vendor_changed`.
- A turn at once: `nav.face`'s `at_once`.
- The frame fact `radar`.

### Changed

- Selections, appraisals, recipe queries, confirmations, inscriptions and options go out on the
  frame they are asked for, no longer behind a use, a cast or an item move, and a refusal from the
  server settles none of them.
- After an item is taken up from the world or put into it, the next action that waits its turn
  waits until the character has stood up from the pickup.
- `nav.move_to` turns as it runs, and stops to turn in place only past 45°; it stopped past 15°.
- A control `nav.motion` holds with no time stays held through the plugin's `nav.face`.
- `chat.line`'s `text` has no line break at either end.
- `chat.line`'s `action` marks the lines the client printed for that action, the server turning down
  its move, gift, wield or purchase of an item among them, and no other line of the frame.
- While a plugin runs, the desktop client runs at least thirty frames a second, in the background
  too.

### Removed or renamed

Nothing.

## API 0.8

### Added

- Windows of the plugin's own drawing (the capabilities `ui.immediate` and
  `ui.immediate.textinput`, and the permission `ui.immediate`): `ui.immediate.frame`,
  `ui.immediate.texture`, `ui.immediate.release`, `ui.immediate.copy`, and the events
  `ui.immediate.screen` and `ui.immediate.input` ([immediate.md](immediate.md)).
- Plugins in a process of their own, in any language: the manifest's `[process]`
  ([remote.md](remote.md)).
- The frame facts, `frame.facts`, and each message's bytes, `messages.raw.received` and
  `messages.raw.sent`.
- How far a host backs each capability: `host.capabilities`.
- `chat.line`'s `action`: the plugin action a line was printed for.
- `obj:iid` reads an object's container, wielder, monarch, house owner and pet owner from its
  public description.

### Changed

- A run lock the plugin set with `nav.autorun(true)` stays on through its `nav.face`, which turns
  the character as it runs.

### Removed or renamed

Nothing.

## API 0.7

The first released API, run by Dereth 0.4.7 to 0.5.5. It grew over those releases with its number
unchanged, so a host of an early one may lack an item marked 0.7. The reference marks each item it
had "API 0.7 or earlier".
