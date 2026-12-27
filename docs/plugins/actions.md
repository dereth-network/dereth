# Actions

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

An action is a plugin asking the game to do something. Each becomes the requests the game's own
interface makes for the same gesture, so it passes the same checks and sends the same messages as
the player's click would; a plugin has no other way to send anything. The functions are listed in
[api.md](api.md#actions); who may call them, and when, in
[permissions.md](permissions.md#gestures-and-automation).

## The queue

Every action answers a promise at once, and those in the table below wait their turn. The host
holds one queue for every plugin, in the order the actions were asked for, and sends each as the
game allows. Actions are of two kinds:

- **Immediate** actions are ones the server answers without holding the character busy, and which
  the game's own interface sends whatever else is awaiting an answer (an appraisal or a health
  query in the middle of a cast, the answer to a question while the use that raised it is still
  out). Each goes out on the frame it is asked for, past any action still awaiting its answer,
  unless one whose answer could be taken for its own is still out: a selection waits for the
  selection before it, an appraisal for an earlier appraisal of the same object, an answer for an
  earlier answer to the same question. A selection also waits while an attack is out, or behind a
  cast asked for earlier that names no target, since both go at whatever is selected.
- **Busy-gated** actions are the ones the server holds the character busy for, or refuses while it
  is (as too busy, `0x001D`). They go one at a time, in the order asked for among themselves, the
  next only when the last is settled and:
  - for an item action, the client is not busy with an item (the interface's own rule: one item
    request at a time);
  - for a use or a cast, no use or cast is awaiting its acknowledgement;
  - for a use, a fifth of a second has passed since the last (the interface's own pace for uses);
  - after an item taken up from the world or put into it (a corpse, a chest, the ground), the
    character has stood up from the pickup, or as long as the pickup plays at peace has passed
    since the item arrived, whichever comes first: the server holds the character busy for that
    long after the item, in any stance. A client with no body for the character (no world
    loaded) has no motion to read, and waits only for the item;
  - after a cast the server refused once the character had said its words (its target went out of
    reach, or it can't be cast there), the server has ended it a second time, or two seconds have
    passed: that second end has no error, and would answer the next cast. A wielded caster's own
    spell has no words, so the wait follows any such refusal of it.

| action | kind | why |
|---|---|---|
| `act.select`, `act.clear_selection` | immediate | a selection is the client's own, and a health query that follows it is answered at once, busy or not |
| `act.appraise` | immediate | the server answers an appraisal at once, busy or not; one plugin's go at most five a second |
| `craft.recipes` | immediate | a query that changes nothing; one plugin's go at most one a second |
| `act.confirm`, `social.answer` | immediate | the answer to a question the server is waiting on, often while the act that raised it is still out |
| `items.inscribe` | immediate | an inscription changes no item's place and keeps the character free |
| `character.set_option` | immediate | an option the server records, busy or not |
| `quests.abandon` | immediate | the server takes the contract away at once, busy or not |
| `act.use`, `act.use_on`, `character.use_shortcut`, `act.close_container` | busy-gated | the server walks to the object and plays the use, busy until it is done, and refuses another use meanwhile |
| `magic.cast` | busy-gated | the server is busy from the cast to its acknowledgement, and refuses a cast while it casts or picks something up |
| `items.move`, `items.split`, `items.merge`, `items.unwield` | busy-gated | one item request at a time; taking an item from a corpse, a chest or the ground keeps the server busy through the pickup |
| `items.drop`, `items.give`, `items.wield` | busy-gated | one item request at a time; the server refuses a drop or a give while busy, and a wield from the ground is a pickup |
| `items.salvage` | busy-gated | its answer (the items gone, or an acknowledgement) is told from another action's only by being the one out |
| `vendor.*`, `trade.*` | busy-gated | the server refuses a buy or a sale while busy; a trade's steps each depend on the last |
| `combat.set_mode`, `combat.attack` | busy-gated | a stance change plays before what follows it (a cast needs the magic stance); the server refuses an attack while busy |
| `social.fellowship_*`, `social.friend_*`, `character.raise_*`, `character.train_skill`, `character.set_shortcut` | busy-gated | each depends on the last (a fellowship made before it recruits; a raise's cost is the level's before it) |

The other actions are not in this queue: the movements (`nav.*`, [nav.md](nav.md)), `combat.stop`,
the pre-game actions (`session.*`), `net.fetch`, `services.call`, `files.import`, the player's keys
(`bindings.*`) and `quests.refresh_flags`, whose two lines go out at once (or which joins the
request already out).

An action that waits more than 30 seconds for its turn fails as `busy`. A plugin may have at most
256 actions queued. Unloading a plugin drops its queued actions.

## How an action ends

Each action has a completion signal, read from what the client applied, and a timeout counted from
when it was sent. The promise settles with the first of them, in the frame in which the client
applied what settled it, after that frame's state events. Actions out together settle as their own
answers come, each once; those settled in the same frame, in the order they were asked for.

| failure | meaning |
|---|---|
| `timeout` | no answer within the action's time |
| `busy` | it waited more than 30 seconds for its turn |
| `refused (0x…)`, `refused (words)` | the server refused it: the number is the reason it gave, or, where the server answers in words, its own words (a friend add of a name no character has fails `refused (That character does not exist.)`, a cast at someone the spell can't be cast on `refused (This spell cannot be cast on …)`) |
| `failed (0x…)` | a use or a cast was acknowledged as failed, with the reason |
| `refused by the client` | the client's own checks stopped it: nothing was sent (a use while busy, an item already moving, a spell the character cannot cast). It may carry the check that stopped it in brackets, `refused by the client (why)`, so a plugin should match the prefix. A cast blocked by the spell-component check gives `refused by the client (missing components)` |
| `target_gone` | an attack's target stopped being the selection before the attack was answered: its swing was dropped, or canceled if it had gone out, and never lands on what is selected now ([automation](automation.md)) |
| `denied_by_world` | the world does not allow the action's automation domain without a gesture |
| `unavailable` | the host has no way to carry it out, so nothing was sent: a host inside another program fails at once each action that program gives it no way to ask for. `unavailable (why)` is one the host cannot carry out just now, with the reason |
| `vendor changed` | the shop the plugin intended to use closed or was replaced before its turn |
| `vendor has a pending cart` | the player has items in a cart or a sale split in progress. A plugin order or close leaves them alone |

**Vendor orders.** The plugin's order starts with empty carts and submits just the items
it supplied. A count includes every copy, even for items that cannot stack. Each such
copy needs its own slot. Only the order's own rows are cleared, including on a refusal.
The vendor can answer before the pack or purse updates. Check for delivery before placing
another order.

**Which refusal is an action's.** A server refusal names no request: `Communication_WeenieError`
(`0x028A`) and its form with a string (`0x028B`) carry only a reason, and
`Character_ServerSaysAttemptFailed` (`0x00A0`) and `Trade_TradeFailure` (`0x0207`) only the object
they are about. So an action takes a refusal as its own by what it is about: one naming an object
settles only an action on that object (a buy or a sale also takes one naming the vendor or the
character, the server's refusal of a whole transaction, whose reason comes with its
acknowledgement), and one of something the character said (a tell to someone who is not there, a channel, a chat
emote, a message blocked by a squelch, a gag, the notice that someone told is away) settles no
action, whatever is outstanding when it arrives. Any other refusal settles the busy-gated action outstanding.
An immediate action is settled only by its own answer, never by a refusal.
Movements, pre-game operations and HTTPS requests are settled by their own signals.

| action | sends | settles when | timeout | domain |
|---|---|---|---|---|
| `act.select(id)` | nothing (a local selection) | the object is selected | 2 s | none |
| `act.clear_selection()` | nothing (nothing is selected, as the Escape key leaves it) | nothing is selected | 2 s | none |
| `act.close_container([id])` | the close of the open corpse or chest, as its window's close button sends it; with none open, or `id` naming another, it fails at the call | the corpse or chest is closed | 10 s | `loot` |
| `act.appraise(id)` | an appraisal request, without opening the examination window | the appraisal arrives; the value is the appraisal | 5 s | none |
| `act.confirm(question, yes)` | the answer to a question about the plugin's own act: a `craft.confirm` question about its combine, or a `game.confirm` question after its give or use; any other question fails as `not_yours`, one already answered or gone as `no_such_question` | the question is answered | 2 s | `craft` for a craft question; none after a give or use (the give or use took its own) |
| `craft.recipes(items)` | a query of what `items` (1 to 64 of the character's own; any other is refused at the call) make used on one another, to a world that offered recipe answers; to any other it fails as `no_recipes`. One plugin's queries go a second apart at most | the world answers: the value is a list of `{ item, target, recipe, skill, difficulty, chance, makes = { name, wcid, count }, fails = { item_lost, target_lost } }`, one for each ordered pair with a recipe, `chance` the character's now (0 to 1); a world that says it was asked too soon fails it as `too_soon`, and one that finds an item not the character's as `not_held` | 10 s | none (it reads, and changes nothing); needs the `craft.recipes` capability |
| `act.use(id)` | a use | the use is acknowledged; or, for an item the client moves itself (into the pack, onto the body), when it has moved | 10 s | `loot` for a container or corpse, `nav` otherwise |
| `act.use_on(item, target [, opts])` | one use-with-target request, as the interface for plugins sends it: `target` taken for the use (the player's selection left as it is), and an item the character wields used as a targeted use's second click, so it stays in hand and its own spell is cast; an item used on what it does not take sends nothing (`refused by the client`) | the use is acknowledged | 20 s (a healing kit used in a fighting stance takes some ten seconds) | `heal` for a healing kit, or a wielded item's spell with `purpose = "heal"`; a wielded item's spell `buff` on oneself or what one holds, on anyone else `support` when the spell helps (the spell table marks it beneficial) and `combat` when not; `craft` otherwise |
| `items.move(id [, container [, slot]])` | a put-in-container | the item is in the container, or the client's item request is answered | 20 s (the server walks to an item in the world and waits while the character is busy) | `loot` from an open corpse or chest, `craft` otherwise |
| `items.split(id, count [, container])` | a split into a container | the stack has shrunk | 10 s | as `items.move` |
| `items.merge(id, target [, count])` | a merge | the stack has shrunk or gone | 10 s | as `items.move` |
| `items.drop(id)` | a drop | the item is on the ground or gone | 10 s | `craft` |
| `items.give(id, target [, count])` | a give | the item has left, or its stack has shrunk | 10 s | `trade` |
| `items.wield(id [, opts])` | wield or wear the item. With `{ offhand = true }`, put a one-handed melee weapon in the left hand on worlds with dual wield | the player wields it, in the left hand if requested | 10 s | `combat` for a weapon, caster or ammunition; else `craft` |
| `items.unwield(id)` | a put-in-container to the main pack | as `items.move` | 10 s | as `items.wield` |
| `items.inscribe(id, text)` | an inscription | at once | 2 s | `craft` |
| `items.salvage(ids [, tool])` | the salvage of the items, with the pack's salvaging tool when none is named | every item has left the pack (salvaged into bags), or the use is acknowledged | 10 s | `craft` |
| `vendor.buy{ … }` | buy these quantities at the open vendor, then clear this order's rows | the vendor answers | 10 s | `vendor` |
| `vendor.sell(ids)` | sell these items at the open vendor, then clear this order's rows | the vendor answers | 10 s | `vendor` |
| `vendor.close()` | close the original shop only if its carts are empty | the vendor is closed | 2 s | `vendor` |
| `vendor.fill_components([max_price])` | nothing (the buy list is filled) | at once | 2 s | `vendor` |
| `trade.open(player)` | a use of the player, which opens a trade | the trade is open | 20 s | `trade` |
| `trade.add(id)` | an add to the trade | the item is on the player's side | 10 s | `trade` |
| `trade.accept()`, `trade.decline()`, `trade.reset()`, `trade.close()` | the matching trade message | the trade shows it | 10 s | `trade` |
| `social.fellowship_create(name [, share_xp])`, `social.fellowship_quit([disband])`, `social.fellowship_recruit(id)`, `social.fellowship_dismiss(id)`, `social.fellowship_leader(id)`, `social.fellowship_openness()` | the matching fellowship message; a recruit or a leadership the client would not send fails `refused by the client`, naming the check that stopped it in brackets: `(not in a fellowship)` when the character is in none, a recruit of a target that is not a player the client knows `(not a player)`, a leadership of the character itself `(the character itself)`, or of one not in the character's fellowship `(not a member)` | the fellowship shows it | 10 s | `social` |
| `social.friend_add(name)`, `social.friend_remove(id)` | the matching friends message | the friends list shows it | 10 s | `social` |
| `social.answer(question, yes)` | the answer to a question put to the character (`social.question`: a fellowship invitation, an allegiance sworn to it, a Yes/No after the player's own give or use), as the player's click on the game's box sends it; the box closes. A question already answered, by the player or another plugin, or taken back fails as `no_such_question` | the question is answered | 2 s | `social` |
| `character.raise_skill(id)`, `character.raise_attribute(id)`, `character.raise_vital(id)` | a raise by one, at its experience cost | the level has risen | 10 s | only with a gesture |
| `character.set_shortcut(slot, id)` | the object put in shortcut slot `slot` (1 to 18) as the player dropping it there would, or with no `id` the slot's shortcut removed; an empty slot to empty fails at the call | the slot holds it, or nothing | 10 s | only with a gesture |
| `character.use_shortcut(slot)` | a use of what shortcut slot `slot` (1 to 18) holds, as `act.use` sends it; an empty slot fails at the call | as `act.use` | 10 s | as `act.use` |
| `bindings.capture()` | nothing: the host's prompt for a key | the player presses one (`{ key, token }`) or cancels (nil) | none | only with a gesture |
| `bindings.bind(target, token)` | nothing: the key given to the target, taken from whatever had it | the key map holds it; the value is what it was taken from | none | only with a gesture |
| `bindings.unbind(target, key)` | nothing: the key taken off the target | the key map no longer holds it | none | only with a gesture |
| `character.train_skill(id)` | the training of an untrained skill, at its price in skill credits; a skill trained already, or one the game doesn't let the player train, fails at the call | the skill is trained | 10 s | only with a gesture |
| `character.set_option(name, value)` | the option change (`name` in snake case: `view_combat_target`) | the option reads the value | 2 s | only with a gesture |
| `quests.abandon(id)` | the abandon of that contract, as the quest panel's Abandon button sends it; a contract the character does not hold fails as `refused by the client`, and on a world whose game has no contracts as `unavailable (this world has no contracts)`, nothing sent | the contract is gone from `quests.list` | 10 s | only with a gesture |
| `quests.refresh_flags()` | `@myquests`, and behind it a command no server has, whose answer ends the list: two of the plugin's chat lines ([the chat allowance](api.md#the-chat-allowance)); none when it joins a request already out, as a second ask does; a plugin without two left fails at the call | the answer's end, or the server not answering: the value is what `quests.flags()` then answers | 10 s, after which a server that answered nothing is taken as not sharing its flags | none |
| `combat.set_mode(mode)` | the combat toggle, when the mode differs | the character is in (or out of) a combat mode | 5 s | `combat` |
| `combat.attack(target [, opts])` | the target's selection, then the combat window's power, height and release | a swing ended or begun, or the attack sequence's end with no refusal ([automation](automation.md)) | 20 s | `combat` |
| `magic.cast(spell [, target])` | a selection of the target, then the cast | the cast is acknowledged | 10 s | `buff` on oneself or what one holds; on anyone else `support` when the spell helps (the spell table marks it beneficial: a buff, a protection) and `combat` when not; `heal` asked for as a heal |

A spell is cast in magic stance only, as the spell bar is only there in it: a cast asked for in
any other stance fails `not_in_magic_mode` and nothing is sent (a server lets such a cast end with
nothing cast). `fight.ready_magic()` ([automation](automation.md)) takes up a caster and enters
the stance.

A cast that ends well was cast: it may still have been resisted. A server that refuses one in words
acknowledges it as done all the same, so a line of the server's over the view before the character
says the spell's words, or at any time for a wielded caster's own spell, is its refusal.

A server's refusal of anything the player asked for fails the busy-gated action outstanding at the
time.
