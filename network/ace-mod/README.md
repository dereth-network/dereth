# Dereth.Network for ACE

An ACE mod that puts an ACE world on the Dereth Network. Its players, on the unmodified retail
client, can then:

- send a tell to a character on another world, `@tell Bob@coldeve, hi`, and reply with `@r` or by
  clicking the name;
- list characters on other worlds as friends and see them come online and go offline;
- talk in the shared Global room, carried in one of the world's own TurbineChat rooms;
- talk in invite-only channels, which are tell addresses: `@tell oldguard@channel, anyone around?`;
- squelch a remote character, or a whole world;
- find each other in the network's directory, where a character's profile follows its "Allow
  others to see your ..." options;
- get tells to a linked character in Discord while not playing it, and answer them there;
- speak as a linked character in a Discord channel that mirrors one of the world's rooms;
- where the operator turns it on, see and hear the players of other worlds who stand where they
  stand, and be seen and heard by them.

The world talks to a hub over one outbound WebSocket, using the network's protocol (specified in
`docs/network/`). The client sees only messages it already understands. Every character starts off
the network and joins with `@dn on`; `@dn off` takes it off again, and out of the directory, at
once. On the network a character can be seen online, told and found by anyone, subject to
squelches, the operator's blocks and Appear Offline. Where the operator turns phasing on, players of
other worlds also see it where it stands and hear what it says aloud, unless it types `@dn phase
off`. Without a `Settings.json` beside the mod, the world behaves exactly as stock ACE.

## What a world needs

- **An ACE server with mod support, built for .NET 10.** ACE ships `0Harmony.dll` and loads mods
  from its `Mods` folder. The mod is built and checked against ACE's own assemblies. On a fork that
  renamed or dropped something a feature needs, that one feature is off and the log says so (see
  [When a feature is off](#when-a-feature-is-off)).
- **The world registered with a hub.** You need its registry key (`drth_...`, shown once) and its
  network slug: 2 to 12 of `a-z` and `0-9`, with single hyphens inside. A few names are reserved:
  the nine retail worlds' names, `channel`, `hub`, `net`, `network`, `local`, `localhost`, `world`,
  `all` and `any`. On the Dereth Network's own hub, register the world yourself on the site (signing
  in with Discord), or claim its community listing there.
- **The world verified, with federation on.** The site gives you a one-time token. With the mod
  installed and ACE running, type `/dn verify <token>` as an Admin or at the console. The hub sends a
  small challenge to the world's game port, and the mod posts it back over HTTPS. A server behind
  several connections, a load balancer or a VPN verifies the same way, since what counts is that the
  world answers at its registered address. The game port must be reachable from the internet, as it
  is for players. (The site can also check a token you put in a page on the world's host, and the
  hub's operator can vouch for a world that can do neither.) Once verified, the hub turns federation
  on, within its daily allowance of new worlds; otherwise turn it on from the site later. Until then
  the hub refuses the link and the mod retries every minute. On your own hub, the command line does
  all of this:

  ```
  dereth-network-hub --db hub.sqlite federation <slug> on
  ```

- **Outbound HTTPS (port 443) to the hub**, for the link (`wss://`), `/dn verify` and the answer to
  the challenge. The mod opens no port of its own and needs no database.

## Install

Get the latest release (`Dereth.Network-<version>.zip`, from the
[releases](https://github.com/dereth-network/dereth/releases) tagged `network-ace-v<version>`), or
build it (below).

1. Copy the `Dereth.Network` folder into ACE's mods folder (`ModsDirectory` in `Config.js`,
   otherwise `Mods` beside `ACE.Server.dll`). Keep the folder's name. It holds `Dereth.Network.dll`,
   `Meta.json`, `Settings.json.example` and `LICENSE`.
2. Copy `Settings.json.example` to `Settings.json` in that folder and set `Slug`, and
   `CharacterScreenMessage` if you want one.
3. Put the registry key in the ACE process's environment, under `DERETH_NETWORK_KEY` (or the name
   `KeyEnvironmentVariable` gives): your service's protected environment file, or the machine's
   secret store. Never put it in `Settings.json`, a launcher or a script you share. Changing the key
   needs ACE restarted.
4. Start ACE. The log shows `[Dereth.Network] on as <slug>, ...` with the features that are on,
   then `connected to the hub` and `welcomed` once the world is running.

The mod doesn't hot-reload: after changing settings, restart ACE or run `mod restart
Dereth.Network` at the console.

## Build

With the .NET 10 SDK, from this folder:

```
dotnet build Dereth.Network/Dereth.Network.csproj -c Release -p:AceDirectory=C:/ACE/Server -o out/Dereth.Network
```

`AceDirectory` is the folder holding your server's `ACE.Server.dll`, `ACE.Common.dll`,
`ACE.Entity.dll`, `ACE.Database.dll`, `ACE.DatLoader.dll`, `0Harmony.dll` and `log4net.dll`. The mod compiles against
them and copies none of them. It needs no NuGet packages.

## Settings (`Settings.json`)

| Setting | Default | What it is |
|---|---|---|
| `HubUrl` | `wss://hub.dereth.network` | The hub: `wss://host[:port][/prefix]`, with no user, query or fragment. |
| `AllowLocalWs` | `false` | Allows plain `ws://` to a hub on this machine (`ws://127.0.0.1:8650`), for testing. Plain `ws://` to any other host is always refused. |
| `Slug` | (none) | This world's network slug, exactly as registered. |
| `KeyEnvironmentVariable` | `DERETH_NETWORK_KEY` | The environment variable holding the registry key. |
| `MinCharacterAgeSeconds` | `0` | How long a character must have played before it can send tells, Global room lines and channel requests to the network. |
| `StorePath` | `Dereth.Network.store.json` | The network's records, relative to the mod's folder. |
| `CharacterScreenMessage` | (none) | The world's message on the character screen; `\n` starts a new line. |
| `Phasing` | `false` | Your players see and hear the players of other worlds who stand where they stand, and are seen and heard by them (see [Players of other worlds](#players-of-other-worlds)). |
| `PhasingMost` | `30` | The most of them one player is shown at once, the nearest first: `1` to `2000`. |
| `PhasingTranslucency` | `0` | How see-through they are drawn, from `0` (solid) to `1` (unseen). |
| `PhasingRadarColor` | `7` | Their color on the radar, `1` to `10`. The game already shows lifestones `1` blue, creatures `2` gold, players `3` white, portals `4` purple, player killers `5` red, PK-lite players `6` pink, NPCs and vendors `8` yellow, staff `9` cyan and fellows `10` bright green; `7` green is used for nothing else. |
| `PhasingOffBlocks` | (none) | Landblocks kept out of it, such as an arena: `["0xA9B4"]`. `@loc` shows the landblock you stand in as its first four digits. |

A setting that can't be served (a bad slug, a `ws://` hub without `AllowLocalWs`, no key in the
variable) keeps the network off, with the reason logged as an error and shown by `@dn admin
block`. So does a setting the mod no longer reads: `EventsRoom` is now `GlobalRoom`, and the error
says so. A `CharacterScreenMessage` the client can't show (anything but Windows-1252 text, a control
character other than a line break or tab, or more than 65,535 characters) also keeps the network
off and sends nothing. A phasing setting that can't be used (mistyped, or out of its range) keeps
only phasing off, and the log and `@dn admin phase` say which one and why.

Which room carries the Global room, and which of the world's rooms are mirrored into Discord, are
set on the hub, not here. An old `DiscordMirrors` setting is ignored, with a note in the log. An old
`GlobalRoom` setting (`General`, `Trade`, `LFG`, `Roleplay`, or empty for none) is read only until
the hub keeps a room for the world: the first link tells the hub, and from then on the hub's choice
holds. `GlobalRoom` will go in a later release.

## The character screen's message

`CharacterScreenMessage` belongs to the world, not the network, so it is sent whenever it's set,
even while the network is off. The world sends it at every login, after the character list, as
`Login_CharacterScreenMessage` (`0xF65A`), which ACE never sends. The Dereth client shows it on the
character screen (in the modern interface's Announcements window, and the classic interface's
message box). Clients of the 2005 era show it in their message box; the final retail client ignores
it.

## The Global room

The retail client has ten fixed TurbineChat rooms and drops lines for any other, so the Global room
borrows one the world doesn't otherwise need, usually **Roleplay**. Lines there still read
`[Roleplay] Bob@coldeve says, "..."`, so say so wherever you describe the room. Don't use LFG: a
small world's LFG would fill with other worlds' requests, and muting it would mute both.

The hub keeps which room it is. Change it on the hub's operator page, or in game with
`@dn admin global <general|trade|lfg|roleplay|off>` (Sentinel and above, and the console);
`@dn admin global` alone says where it is now. The world keeps the hub's choice in its store, so it
starts right while the hub is away.

A line an opted-in character says in that room goes to local listeners as always, then to the other
worlds. A line from another world reaches every local player listening to that room, unless they
squelch the speaker or its world. ACE's own switches still apply: nothing goes out or comes in while
`use_turbine_chat` is off or the room's `chat_disable_<room>` property is on, and ACE's checks (gag,
account and character age, level) decide whether a local line is said at all.

`@dng <text>` (or `@dn global <text>`) says a line in the Global room from wherever the player is
talking, as if said in the carrying room. It needs the character on the network.

## Players of other worlds

With `Phasing` on, your players see and hear the players of other worlds who stand where they stand,
and are seen and heard by them. This is phasing. [Its guide](../../docs/network/09-phasing.md) is
written for operators: what players see, what leaves your world, whether it suits your world, and
what to do when a player complains. Read it before you turn it on, and tell your players.

**Who takes part.** Every character on the network, unless it types `@dn phase off`. Each is told so
in game, once, before anyone sees it. One that is cloaked (or disguised as a creature), invisible or
appearing offline isn't seen or heard, but still sees and hears the others: a cloaked or invisible one
only where another of your players stands near. Two worlds phase only when both turn it on, both run
the same game and neither blocks the other. The hub's operator can also switch phasing off for the
whole hub, or keep worlds apart in phase groups: so when `dn admin phase` says no other world phases
with this one now, that may be why, and the hub's operator can tell you.

**What they see.** A player of another world looks like any player, dressed and armed as its
character is, named by its address (`Bob@coldeve`) and green on the radar. It moves, jumps, casts,
emotes and speaks as its character does. Nobody can attack one, cast at it, or give, trade or use
anything on it: the game says *That player is on another world.* Examining one shows its name and
its world. A tell to it, or a click on its name, reaches its character. In a crowd the hub sends your
world at most 50 visitors standing in any one landblock (2,000 in all), and each player sees the
`PhasingMost` nearest of those.

**Where they stand.** Outdoors, on what your world has at their height, such as a roof or a bridge,
else on your world's ground. Indoors, only where your world has the same room. One that would stand
inside a building your world has there isn't shown.

**Houses are private.** A house's rooms, and the yard of a larger house, are kept out as a landblock in
`PhasingOffBlocks` is: nobody of another world is shown there, and a player of yours who stands there
isn't seen or heard in other worlds and sees nobody of theirs.

**Keeping one away.** `@squelch Bob@coldeve` hides one from the player who types it, and
`@dn squelch coldeve` a whole world's; they still see and hear that player, which `@dn phase off`
ends. `@dn admin block Bob@coldeve` hides one from everyone here, but it still sees and hears your
players. `@dn admin block coldeve` keeps the two worlds apart, both ways.

**What the hub is told.** Always: which landblocks lie around the characters who take part, but not
who stands there or how many. One appearing offline counts among them; one cloaked or made
invisible doesn't, so nothing gives it away. Only while another world says a player of its own is near
the same place: where a character stands and how it moves, how it looks, what it holds, its level,
heritage, gender, title and face, and what it says aloud. The hub takes each world's word for where its
players stand, so you are trusting the other operators: [the guide](../../docs/network/09-phasing.md)
says what that means, and how to phase only with worlds you trust. The hub keeps none of it after.

**Turning it off.** `dn admin phase off` at the console, or `@dn admin phase off` in game, takes
every player of another world away at once, and yours out of theirs. It stays off through restarts
until `dn admin phase on`. `dn admin phase` says how it stands: with which worlds and how many
players, or why it is off.

**When something breaks.** A fault in phasing is logged and goes no further. The players of other
worlds are taken away, and phasing goes on ten seconds later; after the third fault within an hour
it stays off until `dn admin phase on` or a restart. The world and the rest of the network go on.

**What it costs.** Next to nothing while nobody of another world is near. A hundred of your players
running about among a hundred of another world's, all at one place, cost ACE's world thread about half a
percent of one processor core (0.53% on open ground, 0.58% in Holtburg among its buildings), and a pass
of its loop about a millisecond at most (a millisecond and a half as everybody comes into sight). The
link carries about 35 KB a second up and 15 down for that crowd, and each of your players' clients about
4 KB a second more. The harness's phasing-load instrument (`tests/PhasingLoad.cs`) measures it.

## Discord

The hub can mirror the world's own rooms into a channel of a Discord server you run, and the Global
room too. Set each mirror up on the hub's operator page, in a channel where you added the hub's bot
(with View Channel and Manage Webhooks) or through a webhook you made. Mirror the Global room as
itself, not the room that carries it.

A line an opted-in character says in a mirrored room goes to local listeners as always, then to the
Discord channel under the speaker's address (`Ann@coldeve`); other worlds don't see it. Its lines
leave the game, so say so wherever you describe the room. A plain line in the Discord channel stays
there.

**Speaking from Discord.** A player who linked a character (`@dn link`) can say a line in a mirrored
channel with the bot's `/dn say <text>`, as that character (or, with several on the world, the one
chosen with the bot's `/dn identity`). The world says it whether the character is online or not,
under the rules the character would meet in game: on the network, its own link, not banned or
gagged, old enough, within its pace, the room open, and ACE's own chat rules. Listeners see
`[Roleplay] Ann (Discord) says, "..."`, and other worlds see `Ann@coldeve (Discord)`. Otherwise the
hub tells the player why.

**Tells into Discord.** A tell to a linked character that isn't online goes to its player's Discord
direct messages, with no setting to turn on, and their reply comes back as a tell from that
character. The teller sees *Character not available*, as for any offline character. The world only
answers the hub's question of whether the character would have been shown the tell: yes only for an
offline character of this world, on the network, linked by its own `@dn link`, and not squelching or
blocking the teller or its world. A tell from this world to such a character goes to the hub too.
Because ACE doesn't keep an offline character's squelches where the mod can read them, the mod
records them as each linked character logs out; a character that hasn't logged out since the mod was
installed can't be reached this way by its own world's players.

The mod holds no Discord code and no Discord settings: everything Discord is the hub's.

## Commands

`@dn` is the network's command. `/dn` works too (the retail client turns an unknown `/` command into
`@`), `@derethnetwork` is the long form, and `@dng <text>` is short for `@dn global <text>`.
`@dn help` lists the player commands, and `@dn admin` the operator's (`dn admin ...` at the
console).

| Command | Who | Does |
|---|---|---|
| `@dn` | any player | the character's network status: on or off, its address, the hub, its remote friends, whether it is linked, whether it sees players of other worlds where the world phases, and its directory page |
| `@dn on` | any player | puts the character on the network as `Name@slug` and in the directory. Its profile is its level, heritage, gender, title, experience, attributes, vitals, skills, augmentations and allegiance, plus birth date, age, deaths, chess rank, fishing skill and titles where its options allow. It is sent at once, at each login, at most every five minutes as it changes, and at logout |
| `@dn off` | any player | takes the character off the network and out of the directory; a linked character's link is paused until `@dn on` |
| `@dn friends` | any player | its remote friends, online or offline |
| `@dn friends add <Name@world>`, `@dn friends remove <Name@world>` | any player | adds or removes a remote friend. A linked character's friends are kept by the hub for its player, shared by all their linked characters |
| `@dng <text>`, `@dn global <text>` | on the network | a line in the Global room |
| `@dn squelch <world>`, `@dn unsquelch <world>` | any player | squelches every character of a world. Where the worlds phase, they can still see and hear the player |
| `@dn phase`, `@dn phase on`, `@dn phase off` | any player | whether the character sees and hears the players of other worlds who stand where it stands, and is seen and heard by them; or turns that on or off, at any time, for when the character is on the network and the world phases |
| `@dn channel create\|join\|leave\|members <channel>`, `@dn channel invite <channel> <Name@world>`, `@dn channel list` | on the network | channels (not while gagged or younger than `MinCharacterAgeSeconds`) |
| `@dn link`, `@dn unlink` | on the network | links the character to the player's Discord account: a one-time link to open on the hub's site, good for ten minutes; or unlinks it |
| `@dn help` | any player | the player commands, one line each |
| `@dn admin block <world or Name@world>`, `@dn admin unblock ...` | Sentinel and above, and the console | the operator's blocks, for everyone on this world, both ways. But where the worlds phase, one blocked character can still see and hear your players: block its world to stop that |
| `@dn admin block`, `@dn admin unblock` | Sentinel and above, and the console | alone: the network's state on this world and what is blocked |
| `@dn admin global [general\|trade\|lfg\|roleplay\|off]` | Sentinel and above, and the console | where the world carries the Global room; with a room, asks the hub to move it |
| `@dn admin phase` | Sentinel and above, and the console | how phasing stands: with which worlds and how many players, or why it is off |
| `@dn admin phase on`, `@dn admin phase off` | Sentinel and above, and the console | takes the players of other worlds away at once, and yours out of theirs, until it is turned on again; kept through restarts |
| `@dn verify <token>` | Admin, and the console | verifies the world with the hub (about 15 seconds at most) |

Remote friends also work through the ordinary `@friends add Bob@coldeve` and the friends panel, and
remote squelches through `/squelch Bob@coldeve`. A name may be given with the mark a line from
Discord shows: `Ann (Discord)` is the local `Ann`, and `Ann@coldeve (Discord)` is `Ann@coldeve`.

## What each feature patches

Each feature is patched only if the server has every method it patches and all else of ACE's that
its own code uses; the mod finds that out before it patches anything. The eight phasing features
(`phasing` and the seven `phase-` ones) are patched only when `Phasing` is on; turning it on needs a
restart, as any setting does. The table is in `Dereth.Network/Core/PatchTargets.cs`, and the patches
in `Dereth.Network/Ace/Patches.cs`.

| Feature | ACE methods | What it does |
|---|---|---|
| `core` | `PlayerManager.Tick` (after) | On the world thread every loop: handles what the hub sent, runs the clock and hands what to send to the link. Without it the network stays off. |
| `tells` | `GameActionTell.Handle` (before) | Sends a tell to an `@` address to the hub, and a tell to a linked offline character of this world to Discord. The sender sees the echo, the away message or `Character not available` once the hub answers. |
| `replies` | `GameActionTalkDirect.Handle` (before) | Sends a reply to a stand-in id back to the remote sender. |
| `friends` | `GameActionAddFriend.Handle`, `GameActionRemoveFriend.Handle` (before); `GameActionRemoveAllFriends.Handle`, `GameEventFriendsListUpdate.WriteEventBody`, `PlayerManager.SwitchPlayerFromOfflineToOnline`, `SwitchPlayerFromOnlineToOffline` (after) | Remote friends in the friends list, their presence at login and logout, a listed character's directory entry, and a linked character's squelches as it leaves. |
| `directory` | `PlayerManager.HandlePlayerDelete` (after) | Takes a deleted character out of the directory at once. Without it the directory notices within half a minute. |
| `appear-offline` | `GameActionSetSingleCharacterOption.Handle` (before and after) | Appearing offline shows the character offline to remote watchers too. |
| `squelch` | `SquelchManager.HandleActionModifyCharacterSquelch` (before) | Squelching an address or a stand-in id; squelching a channel leaves it. |
| `global-room` | `TurbineChatHandler.TurbineChatReceived` (before and after), `TurbineChatHandler.LogTurbineChat` (before) | Sends a line ACE let through in the Global room's carrying room, or a mirrored room, on to the hub. Without it neither the Global room nor Discord mirrors are carried. |
| `names` | `CharacterHandler.CharacterCreateEx`, `AdminCommands.HandleRename` (before) | Refuses `@` in a new or renamed character's name, since it separates addresses. Without it the network stays off. |
| `verify` | `ClientPacket.Unpack` (before) | Answers the hub's challenge on the game port, over HTTPS, while a `/dn verify` waits. Every other datagram is left to ACE. Without it `/dn verify` can't verify in game. |
| `character-screen` | `AuthenticationHandler.SendConnectResponse` (after) | Sends the character screen's message after the character list, when `CharacterScreenMessage` is set. |
| `phasing` | the `Handle` of `GameActionUseItem`, `GameActionUseWithTarget`, `GameActionGiveObjectRequest`, `GameActionIdentifyObject`, `GameActionTargetedMeleeAttack`, `GameActionTargetedMissileAttack`, `GameActionMagicCastTargetedSpell`, `GameActionOpenTradeNegotiations`, `GameActionFellowshipRecruit`, `GameActionAllegianceSwearAllegiance` and `GameActionQueryHealth` (before; the use, gift, attack, cast, trade, recruit and swear ones after too) | A request naming a player of another world is ACE's as for an object it doesn't have: a use ends, an item offered comes back and a missile attack ends, while a melee attack already under way goes on, and a cast during a windup waits its turn, then fails for want of a target. At the request, a player who is shown the other world's player reads *That player is on another world.* Examining one shows its name and its world on an item's page, and selecting one shows it at full health; what the player had selected or examined before is let go of, so that an operator's command doesn't act on it. Phasing can't go without it: on a server that lacks it, phasing stays off. |
| `phase-places` | `GameActionAutonomousPosition.Handle`, `PlayerManager.SwitchPlayerFromOfflineToOnline`, `SwitchPlayerFromOnlineToOffline` (after) | Where a player's client says it is as it moves, and its coming into the world and leaving it. Phasing can't go without it: on a server that lacks it, phasing stays off. |
| `phase-motions` | `Player.BroadcastMovement`, `WorldObject.EnqueueBroadcastMotion` (after) | Carries a player's changes of motion to the worlds that see it at once, the emotes it begins, and the motions the world plays for it, such as a cast's gestures. Without it they see the player move a moment late, and not emote or cast. |
| `phase-teleports` | `Player.Teleport` (after) | Takes a player away from the worlds that see it as soon as a portal or a recall takes it. Without it, that is a moment later. |
| `phase-jumps` | `GameActionJump.Handle` (before), `Player.HandleActionJump` (after) | Carries a player's jumps: where it left the ground and how it leapt. Without it they see the player rise and land, but not leap. |
| `phase-effects` | the three `WorldObject.EnqueueBroadcast` (after) | Carries the effects and sounds the world plays on a player, and a change of its looks at once. Without it they get no effects or sounds, and see a new look some seconds late. |
| `phase-speech` | `Player.HandleActionTalk`, `Player.HandleActionEmote`, `Player.HandleActionSoulEmote` (after) | Carries what a player says aloud, its text emotes and its soul emotes. Without it the player isn't heard in other worlds (it still hears theirs). |
| `phase-resend` | `ControlHandler.ControlResponse` (before) | Answers a client's request to be sent again an object it lacks, for a player of another world it holds: created again for it, with what it holds. Without it the client goes without until it is shown the player anew. |

Incoming tells, room lines, channel lines and presence need no patch: they go out as ACE's own
messages (`GameEventTell`, `GameMessageTurbineChat`, a friends-list event, system chat). Nor do
players of other worlds: the mod writes their creation, moves, look and deletion itself, as the
client reads them for any player, and they never enter ACE's world.

### When a feature is off

At load, the log names each feature that is off and why (`feature friends is off: this server has
no ACE.Server...`). That feature then behaves as stock ACE and the others still work. The network
needs `core` and `names`. Phasing needs `phase-places` and `phasing`, and reads ACE's places, looks
and landblocks: on a server that lacks something of those it stays off as a whole, and the log and
`@dn admin phase` name what is missing. A fault inside a patch is logged (at most once a minute per
place) and the action is left to ACE.

## Stand-in ids and the store

A remote character has no object on this world, so the mod gives each remote identity an id of its
own, from `0x60000001` to `0x6EFFFFFF` (the ids above it, to `0x6FFFFFFF`, are kept for what
players of other worlds hold): the retail client only makes a tell sender's name a link, and a
reply target, for ids in the player range. The ids are kept in the store, so a reply, a friend
and a squelch keep meaning the same person across relogs and restarts. An id is never reused. One
that no character's friend or squelch names is forgotten a day after its last use (sooner past
10,000), and its identity gets a new one if seen again. A player of another world shown here gets
an id kept in memory alone, which names it only to your players shown it; once a friend, a squelch
or a tell from it names its character, the character gets an id of its own, kept in the store.

The store (`StorePath`) holds the stand-in ids, whether each character is on the network, whether it
phases and was told so, its remote friends and squelches, the operator's blocks, whether the
operator switched phasing off, and the directory's listings. Of a player of another world it holds
nothing until something names its character, and then its name and its id, never where it stood,
how it looked or what it said. It
holds no messages, no presence history and nothing about players' Discord accounts: links, codes and
person friends are the hub's. It is saved within two seconds of a change, through a temporary file
and a rename. Back it up with the server. **Don't delete it**: ids already shown to clients would
come to mean someone else. A store that exists but can't be read keeps the network off until it is
fixed or restored.

## The link

Neither the world thread nor a login ever waits on the network. The link is one `ClientWebSocket` on
a task of its own, sending the key as `Authorization: Bearer`. After a lost link it reconnects after
1, 2, 5, 10 and then every 30 seconds, and a minute after the hub refuses the key (401) or the world
(403). While the link is down, tells, room lines and channel requests wait up to a minute and go in
order when it's back. A tell that waits longer, or gets no answer within 100 seconds, tells its
sender the network is unavailable. Sends are paced to the hub's limits, tells and room lines first.
Shutting down never waits on the network, and waits at most two seconds for the store to reach the
disk.

## Privacy and limits

The mod logs message types, worlds and counts, never the key, a message's text or a link code. A
world learns about players' Discord accounts only through its own characters: whether each is
linked, and who its person friends are. The hub sees addresses and the lines it carries, in transit,
so a world trusts its hub as it trusts its own operators with local tells. Every remote line and name
passes the network's text rules before a client sees it: Windows-1252 only, no name-link markup, no
line breaks, at most 255 characters, and no `^` or `&` in a name.

Other worlds are run by someone else, so the mod holds each to limits of its own:

- it paces each world's room lines and tells to each recipient, and answers its watches only
  within its share;
- it answers `offline` alike for an unknown name, a character off the network and a blocked
  watcher;
- it keeps at most 100 watchers from one world and 1,000 in all, and gives at most 200 new stand-in
  ids to one world, then 200 an hour;
- where it phases, it holds at most 2,500 characters of other worlds at once, drops what comes of
  them faster than the hub should hand it on, shows none larger or faster than a player can be, and
  gives at most 1,000 ids to the names of one world, then 1,000 an hour, beside those above;
- it refuses a tell that claims to come from one of its own characters, and shows an invitation
  only where a tell from the inviter would be shown;
- a character can have at most 100 remote friends, and squelch 100 remote characters and 50 worlds,
  and adds friends and squelches that give a character an id of its own (a name new to this world, or
  one of a player of another world shown here) ten at once, then one every 2 seconds;
- it sends nothing about its characters to a world or character the operator blocks, but where the
  worlds phase a blocked character still sees them where they stand.

## Checking a build

The harness in `tests/` compiles the mod's ACE-free sources (`Dereth.Network/Core/`) and checks them
without an ACE server:

```
dotnet build Dereth.Network/Dereth.Network.csproj -c Release -p:AceDirectory=<ACE server folder>
dotnet build tests/Harness.csproj -c Release
dotnet <harness>/Dereth.Network.Harness.dll --vectors ../conformance/vectors --hub <dereth-network-hub executable> \
    --ace <ACE server folder> --mod <the built Dereth.Network.dll>
```

A section whose input isn't given (no hub, no ACE folder, no vectors found) is reported as not run
and fails the run as incomplete, unless skipped by name with `--skip <section>`. The sections:

- `vectors`: the conformance vectors in `network/conformance/vectors/`;
- `units`: the pieces one by one, the text rules (against Windows' own conversion, on Windows
  only), the world half on an in-memory link with a test clock, and the link client against a
  flooding socket;
- `hub`: the link and the world half against a real hub on loopback: tells, replies, friends, the
  Global room, channels, refusals, the hold while the hub is away, that no log holds a key or a
  message's text, and, with stand-ins for Discord, room mirrors, `@dn verify`, tells into Discord
  and `/dn say`; and two phasing worlds showing each other's players, their moves, jumps,
  effects and lines, and what examining one shows;
- `targets`: every ACE method the mod patches, found in the given `ACE.Server.dll`, and every hook
  checked against its target as Harmony binds it.

`tests/PatchApply` goes one step further. It applies every hook to its ACE method with ACE's own
Harmony, without running ACE, and takes them off again. It renames one thing at a time in copies of
the server in memory, as a fork might, and checks that the mod turns off just the features that need
it. It checks that selecting a player of another world lets go of what was selected before. And it
hands ACE each request that can name a player, to see that none for a player of another world gets
past the mod, and that all others reach ACE as they were sent:

```
dotnet build tests/PatchApply/PatchApply.csproj -c Release -p:AceDirectory=<ACE server folder>
dotnet <out>/Dereth.Network.PatchApply.dll --ace <ACE server folder> --mod <out>/Dereth.Network.dll
```

`tests/Ground` checks where players of other worlds stand, on the client's own `.dat` files. It
drops bodies at thousands of places with ACE's physics, on land, roofs, bridges and stairs, in water
and indoors, and compares where each comes to rest with where the mod stands it. It also checks that
the mod takes every look a player can have, and that every kind of player moves by its own motions.
It takes about a minute:

```
dotnet build tests/Ground/Ground.csproj -c Release -p:AceDirectory=<ACE server folder>
dotnet <out>/Dereth.Network.Ground.dll --ace <ACE server folder> --dats <folder of client_cell_1.dat and client_portal.dat>
```

None of this runs an ACE world. A trial on a running world needs what ACE needs (MySQL or MariaDB
with `ace_auth`, `ace_shard` and `ace_world` from ACE's scripts, the world database imported, and a
`Config.js` pointing at them and the retail client's `.dat` files), then the mod installed against a
hub with federation on, and two clients, one on this world and one on another world on the hub.

## License

AGPL-3.0-only ([LICENSE](LICENSE)), as ACE is. The Windows-1252 best-fit table in
`Dereth.Network/Core/Cp1252BestFit.cs` comes from a Unicode data file used under the Unicode License
v3, whose notice it carries.
