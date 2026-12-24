# Phasing, for the people who run it

Provenance: **network specification**; the rules behind it are
[02-link-protocol.md](02-link-protocol.md) section 11 (the messages) and
[03-world-behaviour.md](03-world-behaviour.md) section 11 (what a world shows).

A quiet world feels empty. Phasing puts the players of other worlds into it: somebody on Coldeve and
somebody on Frostfell who both stand at the Holtburg lifestone see each other there, watch each other
walk, jump, cast and wave, and hear what the other says aloud. Neither can touch the other, so nothing
about either world's game changes.

It works with the final retail client as it is. The visitors come to it as ordinary players, in messages
it has always read.

## What your players see

- **A visitor looks like any player**, dressed and armed as its character is, and is named by its
  address: `Bob@coldeve`. It is green on the radar, a color the game uses for nothing else.
- **It can't be touched.** Players walk through it. Attacks, spells, gifts, trades and fellowships don't
  reach it; the player is told *That player is on another world.* It is never a player killer, and the
  keys that pick a monster, or a target in a melee or missile stance, skip it. It can't take a kill, a corpse or a
  drop. On the retail client it takes a click meant for what stands behind it, as any player standing
  there does; the Dereth client clicks through it.
- **It can be talked to.** What it says aloud and its emotes are heard nearby. Clicking its name, or
  `@tell Bob@coldeve, hi`, sends it a tell.
- **Examining it** shows its name and its world. The Dereth client also shows its level, heritage and
  title.
- **Not everybody is there.** In a crowd the hub sends your world at most 50 visitors standing in any one
  landblock, and a player sees the 30 nearest of those at most, so two players may not see quite the
  same crowd. Nobody is shown inside a room your world doesn't have, and a player hears only the
  visitors they are shown.
- **Houses are private.** Nobody of another world is shown in a house, or in the yard of a larger
  house, and a player standing there isn't seen or heard elsewhere and sees no visitors.

**What a player types.** `@dn phase off` takes one character out of it both ways, and `@dn phase on` puts
it back. `@squelch Bob@coldeve` hides one visitor, and `@dn squelch coldeve` a whole world's. Only
characters on the network (`@dn on`) take part, and each is told about phasing once, before anybody sees
it.

## What leaves your world

While a character takes part and somebody of another world is near the same place, your world sends the
hub, and the hub hands to that other world: where the character stands and how it moves, how it looks and
what it holds, its name, level, heritage, gender, title and face, the effects and sounds played on it,
and **what it says aloud nearby, emotes included**. Never its tells, its fellowship, allegiance or room
chat, its spell words or its commands.

The hub writes none of it down. It keeps the latest of each in memory while the character is there, and
forgets it when it goes.

**You are trusting the other operators.** Your world tells the hub where its players stand, so that it is
handed who stands near them. The hub takes a world's word for that. An operator who wanted to could ask
for every place at once, and read where the players of the worlds it phases with are and what they say
aloud. If that matters on your world, phase only with worlds you trust: ask the hub's operator to put you
together in a phase group.

**Your staff stay hidden.** Nothing of a character that is cloaked or made invisible leaves your world, not
even that somebody is there; meanwhile it sees visitors only where others of your world stand near.
**A character appearing offline** isn't sent either, but it still sees visitors, so another operator who
looked for it could tell that somebody of your world is near a place, though not who.

## Should you turn it on?

It suits most worlds. Think twice about:

- **A player-killer world.** A visitor can't fight or be fought, but it can watch, and a player who knows
  somebody on another world can ask who is standing where. Leave phasing off, or keep the arenas out of it
  (`phasing_off_blocks`).
- **A world whose map differs.** Outdoors, visitors stand on what your world has at their height, a roof
  or a bridge, else on your ground, wherever that is: where you moved a town they walk your empty ground,
  and one that would stand inside a building of yours isn't shown. Indoors they are shown only where your
  world has the same room.
- **A world with data files of its own.** Visitors are drawn from your world's files: what yours lack they
  show without, and one whose body your files lack is a plain human.
- **A world of another era.** A Launch or Infiltration world phases with end-of-retail worlds like any
  other: their visitors bring later levels, titles, bodies and gear, drawn as your files allow. To keep
  worlds of one era together, ask the hub's operator for a phase group of their own.
- **A roleplay world with strict rules.** Visitors speak under their own world's rules.

For a live event of your own, `@dn admin phase off` keeps it to your players for the evening, and
`@dn admin phase on` brings the visitors back.

## Turn it on

The world must be on the network already ([network/README.md](../../network/README.md)).

- **Empyrean**: in `empyrean.toml`

  ```toml
  [federation]
  phasing = true
  ```

- **ACE**, with the network's mod: in its `Settings.json`, `"Phasing": true`

and start the server again. Then **tell your players**. Each one on the network is told in game, but only
the first time, so a line on your site or in Discord is fair warning, and the only one when you turn it on
again after a while:

> Players of other worlds can now be seen where you stand, and they see you and hear what you say aloud.
> They can't touch you and you can't touch them. Type `@dn phase off` if you'd rather not.

## Check it

Type `dn admin phase` at the server's console, or `@dn admin phase` in game:

```
Phasing is on, with coldeve, ember. 12 players of this world's seen there, 7 of theirs here (coldeve 5, ember 2).
```

| It says | What to do |
|---|---|
| *No other world phases with this one now.* | Another world of the same game must phase, in your phase group, with neither blocking the other; or the hub's operator has phasing off, keeps your world in a group of its own, or runs a hub older than phasing: ask them. |
| *The hub is not connected ...* | The world's link to the hub is down. The log says why; phasing comes back with it. |
| *Phasing is off: federation.phasing_most 0 is not between 1 and 2000 ...* | A setting can't be used, out of its range or of the wrong kind (a landblock goes in quotes, `"0xA9B4"`). Put it right and start the server again. The rest of the network works meanwhile. |
| *Phasing met a fault ...* or *... after several faults ...* | A bug of ours. Your world and the rest of the network go on without phasing. Tell the hub's operator, with the log's lines from that minute. |

To see it for yourself, put an ordinary character of each of two worlds on the network and stand both at
the same lifestone. A cloaked or invisible character isn't sent anywhere, and sees visitors only where
somebody else of your world stands.

**What the log says**, besides faults: *phasing is on* when the world links to the hub (or *switched off
until dn admin phase on*); *phasing with coldeve, ember*, at most once a minute, as worlds come and go;
and three lines that mean some visitors aren't shown: the world holds as many as it can (2,500), a world
brings more new names than it takes in an hour, or your players see more of the map than phasing takes.
None of them names a player or says where anybody stands. A player's request naming a visitor is
answered, and logged, as one naming an object your world doesn't have.

## Settings

| Empyrean, under `[federation]` | ACE mod | Unless set | |
|---|---|---|---|
| `phasing` | `Phasing` | off | Whether the world phases. |
| `phasing_most` | `PhasingMost` | 30 | The most visitors one player is shown at once, the nearest first. Lower it if your players' machines struggle in a crowd. |
| `phasing_translucency` | `PhasingTranslucency` | 0 | How see-through visitors are, from 0, solid, to 1, unseen. The retail client draws see-through players roughly. |
| `phasing_radar_color` | `PhasingRadarColor` | 7 | Their radar color, 1 to 10. The game already shows lifestones 1 blue, creatures 2 gold, players 3 white, portals 4 purple, player killers 5 red, PK-lite players 6 pink, NPCs and vendors 8 yellow, staff 9 cyan and fellows 10 bright green; 7 green is used for nothing else. |
| `phasing_off_blocks` | `PhasingOffBlocks` | none | Places kept out, by landblock, as `["0xA9B4"]`. Nobody standing in one sees visitors or is seen. `@loc` shows the landblock you stand in as the first four digits. Houses are kept out already. |

On the Dereth client each player also chooses for themselves how visitors look, solid, faded or hidden:
the option is Players of Other Worlds. Hidden only hides them on that player's screen: they still see
and hear the player, and the player still hears them. `@dn phase off` stops both.

## Turn it off

`dn admin phase off`, at the console or in game, takes every visitor away at once and takes your players
out of the other worlds, with no restart and nobody disconnected. It stays off through restarts until
`dn admin phase on`. Setting `phasing = false` turns it off for good at the next start. No visitor is
left behind either way; the store keeps who was told about phasing, each player's own choice, and (on
Empyrean, for a day) the names of the visitors shown, as it keeps those of tells.

## When a player complains

| The player says | |
|---|---|
| "Somebody from another world is bothering me." | `@squelch Name@world` hides that one from them; it isn't told. It can still see and hear them, as a squelched player on your own world can. A crowd of one world's: `@dn squelch world` hides them all. `@dn phase off` ends all of it. |
| "Everybody is bothered by that one." | `@dn admin block Name@world` hides it from your whole world. |
| "It's that whole world." | `@dn admin block world` keeps the two worlds apart, both ways. Tell the other operator, and the hub's. |
| "I hit it and nothing happens." | It is a visitor: the `@` in its name says so, and the radar shows it green. |
| "I see somebody my friend doesn't." | Each player is shown the nearest ones only, less those they squelch, and in a big crowd the hub sends your world only some of those standing in one landblock. |
| "A visitor stands in front of what I click." | On the retail client it takes the click, as any player standing there does. `@squelch Name@world` hides it, `@dn squelch world` all of its world's; the Dereth client clicks through it. |
| "It stands inside a wall", "in the air" | Your world and its world differ there. It is only drawn there; nothing is in the way. |

## What it costs

A character standing still costs next to nothing and one on the move a few short messages a second, and
only while somebody of another world is near the same place.

A crowd far bigger than most worlds ever see, a hundred players of each of two worlds running about at one
lifestone, costs a world:

- **its server** about a third of a percent of one processor core on Empyrean and half a percent on ACE,
  among a town's buildings as on open ground, about a millisecond at a time at most (on ACE a little
  more as the crowd first comes into sight);
- **its line to the hub** 30 to 35 KB a second up and 15 down (the hub sends at most 50 of those standing in one
  landblock);
- **each player's line** 4 KB a second more, beside the 15 its own world's hundred take.

Whatever other worlds do, it stays within bounds:

- **Your line:** at most ten messages a second come in, 16 KB each, besides what players say aloud. As many
  go out for where your players are, and as many again when all of them change how they look. A slow line
  drops what is out of date, and a tell waits behind at most 64 KB of it, besides what the system buffers.
- **Your server:** visitors wake no monsters, run no physics and save nothing but a number for each name.
  They take their turn a few at a time, and what a world sends over its pace is dropped, not waited for.
- **Your players' machines:** a visitor is one more player to draw, and `phasing_most` bounds how many.

## For the hub's operator

- `phasing off` stops phasing for every world at once, and `phasing on` starts it again. The rest of the
  network goes on.
- `phase-group <slug> <group>` puts a world in a phase group, and `phase-group <slug> --clear` takes it out.
  Worlds phase only within their group, and all the worlds in none are one group together. To take one
  misbehaving world out of phasing alone, give it a group of its own.
- `phasing --per-second <n>` lowers how much of it goes to each world at once, and how much comes from it
  once it links again.
- `GET /v1/admin/phasing` counts what each world sends and is sent, and the log names a world that sends more
  than its pace or asks to see far more of the map than its players could.

[network/hub/DEPLOY.md](../../network/hub/DEPLOY.md) has the details.

## What it doesn't do

- Asheron's Call 2 worlds don't phase yet, and two worlds of different games never would.
- Visitors bring no pets, no corpses and no spell projectiles: a caster's gestures and the effects on itself
  are seen, the bolt that leaves its hands is not.
- Visitors move nothing on your world. One whose door is open can seem to walk through yours, shut.
