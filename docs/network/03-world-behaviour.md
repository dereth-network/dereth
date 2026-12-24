# What a world shows a retail player

Provenance: **network specification**; the client's behaviour it relies on is **observed at
runtime** in the final retail client (June 2015).

Empyrean's network module (`empyrean/crates/world/src/federation/`, with its scenarios in
`empyrean/testkit/tests/all/federation/`) and the ACE mod (`network/ace-mod/`) are two
implementations.

A world that has not turned the network on behaves exactly as before: a tell to a name holding `@`
finds nobody, and is answered as any unknown name is.

## 1. Tells

```
@tell Bob@coldeve, long time! still playing?
You tell Bob@coldeve, "long time! still playing?"
Bob@coldeve tells you, "yes! come say hi Sat"
@r see you then
You tell Bob@coldeve, "see you then"
```

### Sending

- **By name.** `@tell Name@world, text` reaches the world as `Communication_TalkDirectByName`
  (`0x005D`). A target name holding `@` is a network address. The world sends the tell to the
  hub; its own address for a local character (`Ann@thisworld`) is a local tell to `Ann`.
- **To an away, linked character of the world's own.** A tell by name (`Ann`, `Ann@thisworld`, or
  either with the mark below) to one of the world's characters that is not online but is on the
  network and linked by itself (section 9) goes to the hub as a tell to `Ann@thisworld`, so that it
  may reach the player's Discord (*A person's Discord*, below): from a sender on the network, while
  the link is up, under the checks and paces below. The sender sees what a tell to another world's
  character not online shows: `Character not available`. A tell to a character online, off the
  network, never linked or unknown, a tell from a sender off the network, and any tell while the
  link is down stay the world's own, as before.
- **By id.** A reply that the client sends by id, `Communication_TalkDirect` (`0x0032`), carries
  the stand-in id the remote sender was shown under; the world turns it back into the address.
- **A marked name.** A name given with the mark a line said from Discord shows beside its speaker
  (section 3), as the client sends a clicked speaker's name or a player copies it, names the
  character without it: the world takes a trailing `(Discord)`, in any case, off the name before it
  resolves it, since no character's name holds a parenthesis
  ([01](01-addresses-and-settings.md) section 1). `Ann (Discord)` is the local `Ann`, and
  `Ann@coldeve (Discord)` the address `Ann@coldeve`, whose tell goes as any tell to an address (on
  to its person's Discord too, section 1, *A person's Discord*). It does so wherever a player gives
  a name: a tell by name, `@friends add` (section 2), a squelch and an unsquelch (section 5), and
  every `@dn` command that takes a name or an address (section 6). With the network off, a name is
  taken as given, as before. Where the mark is shown, it stays.
- **The reply aliases.** When the client remembers a last teller, a typed `@r `, `/r `, `@rp `,
  `@reply ` (or `/` forms) followed by a space is rewritten in the chat box to
  `@tell <last teller's name>, ` and so goes by name; a line that reaches the client's reply
  command unexpanded goes by id. The client remembers a teller only when its id is in
  `0x50000001`–`0x6FFFFFFF`, which every stand-in id is.
- **Checks before sending**: the sender's gag (answered as for a local tell); the sender must be on
  the network (otherwise it is told *You are not on the Dereth Network. Type @dn on to join it.*
  and nothing is sent); the operator's blocks; any minimum character age the operator sets; and the
  hub's per-character pace, which the world keeps itself (*You are sending to the Dereth Network
  too quickly. Wait a moment and try again.*).
- **What the sender sees** comes after the hub's answer, so it is what a local tell would give:

  | outcome | the sender sees |
  |---|---|
  | `delivered` | `You tell Bob@coldeve, "text"` as the outgoing-tell echo (`Communication_TextboxString`, `0xF7E0`) |
  | `afk` | the echo, then *Bob@coldeve is away: <the away text>* (`Communication_WeenieErrorWithString`, `0x028B`, AFK), the line written by the sender's world around the text the recipient's world sent |
  | `squelched` | whatever the world shows a sender squelched by a local character (Empyrean: the echo alone) |
  | `offline` | `Character not available` (`Communication_WeenieError`, `0x028A`, `0x052B`) |
  | `unavailable` | `Character not available`, then *The Dereth Network can't reach coldeve right now.* |
  | `not_on_network` | `Character not available`, then *coldeve isn't on the network.* |
  | `rate_limited` | *The Dereth Network is holding back tells from this world to Bob@coldeve for now. Wait a moment and try again.* (the character's own pace was kept before the tell went, so a refusal is its world's share, or the loop guard) |
  | `not_member` (a channel) | *You are not a member of oldguard@channel.* |
  | dropped from the queue after 60 seconds without a link | `Character not available`, then *The Dereth Network is unavailable.* |
  | no answer within 100 seconds of reaching the hub | `Character not available`, then *The Dereth Network can't reach coldeve right now.* |

### Receiving

A tell from another world is shown to a character that is online and on the network, from anyone.
A tell the hub hands on from the receiving world's own address is refused (`offline`) unless it is
a reply from elsewhere: from one of the world's characters that is not online but is on the network
and linked by itself, whose player answered from where its tell went (*A person's Discord*). Such a
reply is shown as any remote tell, under the character's address and a stand-in id, and the
recipient's own squelches of the character hold. The operator's blocks
and the recipient's squelches apply, and the sender must have a stand-in id (section 8). Otherwise
the answer is `offline` (or `squelched`), and the recipient sees nothing. Only a tell that would be
shown counts against the paces section 8 describes, and one held back by them is answered
`rate_limited`, so a refusal never says more about the recipient than a delivered tell would.

A world still sends a tell's `friend` flag, which worlds of the first version read; it decides
nothing here.

A shown tell is `Communication_HearDirectSpeech` (`0x02BD`), with:

- the sender's address as the name (after the text rules);
- the sender's stand-in id, so the client draws the name as a link and makes the sender its reply
  target;
- the recipient's own id as the target (the client shows a tell only to its target);
- the tell type.

An away recipient still gets the tell, and the answer is `afk` with the away text alone (the
default away text if it set none), cut to the 1,024 characters a link message carries.

### A person's Discord

A tell to a linked character reaches its player's Discord while they are not playing it
([05](05-hub.md) section 5.8), and while the character is on the network: its link pauses while it
is off (section 9). There is no setting for it. The world's part is small, and holds no Discord
code:

- **It answers `reach`** ([02](02-link-protocol.md) section 8): when the hub asks about a tell the
  world answered `offline`, it answers `reachable` true only when the character is its own, not
  online, on the network, linked by itself (it asked for its link, section 9), and would have been
  shown the tell by this section's rules: squelching neither the sender nor the sender's world,
  and blocking neither; false for anything else. It shows nothing, gives no stand-in id, and counts
  a `true` against its pace of tells from the sender's world to the character, as a shown tell
  does. A world that cannot look its characters up while they are not online answers false, or not
  at all. A question about a character that never asked for its link, which the hub asks for an
  earlier character of its name, is answered false. An answer waits with those owed to the teller's
  world (section 8), so a question about a tell from a world already owed its share is not
  answered.
- **A teller of its own world.** A character of the world's own reaches an away, linked character
  this way too (section 1, *Sending*). While the character is away the world cannot ask its
  squelches of its own world's characters, so it keeps them as the character leaves (the characters
  and accounts it squelches for tells, and whether it squelches everyone) and answers `reach` for a
  teller of its own by them; a character that has not left since its world began keeping them is
  reached by no teller of its own world. The answer is otherwise as for any teller.
- **A reply is a tell.** The person's reply reaches the teller's world as a tell from the character
  the tell was for, which may come while that character is not online: the world takes it as any
  tell, by its own rules, and the teller may answer it as any tell. The character's own world is
  told nothing of it, unless it is the teller's world too.

## 2. Friends

- **Adding.** `@friends add Bob@coldeve` (the client sends `Social_AddFriend`, `0x0018`, with the
  name only) adds a remote friend to the character's own network record; the world's ordinary
  friend list holds local characters only. The answer is a `Social_FriendsUpdate` (`0x0021`) row
  of type 1 (added) under the friend's stand-in id, and *Bob@coldeve has been added to your friends
  list.* The friend shows offline until its home world says otherwise. No row of type 1 is sent
  for a friend already listed (the client does not check for duplicates). A character lists at
  most 100 remote friends (the 6096 client's own limit for its list); past that the add is answered
  as a full list (`Communication_WeenieError`, `0x028A`, `0x0561`). A linked character's friend is
  its person's instead (section 9): the world asks the hub to list it, and its row comes with the
  person view, which holds at most 100 of a person's up to 1,000 person friends.
- **Watching.** While a character is online and on the network, its world sends a `watch` for each
  remote friend; the friend's home world answers with `presence`, and again whenever the answer
  changes (a login, a logout, `@dn on` and `@dn off`, a block, the choice to appear offline). A
  character's world keeps each remote friend's status for that character alone, as the friend's
  world showed it to that character, never one character's answer for another.
- **Showing.** A `presence` that changes what the character's client shows is a row of type 4
  (status) with the friend's id, its name as the character listed it (the spelling the client
  holds), and its state; a change from a state the client was already shown is also the line
  *Bob@coldeve has come online.* or *... has gone offline.*, with the name as a link
  (`<Tell:IIDString:<id>:<name>><name><\Tell>`) that starts a tell when clicked. The first report
  after a friend is added, or after its world or the hub comes back, is a state, not news: no line.
  A character is shown at most four changes for one friend at once, then one every five seconds:
  a friend's world that changes its answer faster is shown only its latest state, as that pace
  allows. The client's Send Tell button works for online rows only, and fills
  `@tell Bob@coldeve, ` by name.
- **The full list** at login carries the remote friends after the local ones, each with the state
  last reported (offline until one is).
- **Person friends** list their characters for as long as the character is online (section 9).
  Each is a remote friend of this section in every way while it is listed.
- **Removing.** The client removes a friend by id (`Social_RemoveFriend`, `0x0017`), which for a
  remote friend is its stand-in id. The answer is a row of type 2 with the same id **and name** the
  client holds (it removes a stored entry only when both match).
- **A world that goes away**, or a lost hub, shows its characters offline with status rows and no
  lines: they did not log off.
- **Answering watches.** A world answers every `watch` for an address of its own with `presence`,
  naming the character as the watch named it: online only when the character is on the network,
  online and not appearing offline, and the watcher is not blocked; `offline` for anything else. A
  watch for a name the world does not have, for a character not on the network, and from a blocked
  world or character are all answered `offline`, alike, so a watch tells another world nothing a
  tell would not. The world keeps a watcher of a character on the network, at most 100 from one
  world and 1,000 in all for one character (a watcher it lists is always kept), and
  forgets a world's watchers when that world goes. A blocked watcher is kept too, and told nothing
  while the block lasts. A character's status change is sent to its kept watchers that are not
  blocked and to every remote friend it lists. Another world's watches are held to its share of
  this world's pace (a quarter of `messages_per_world`); one past it is neither answered nor
  kept.

## 3. The Global room

- **The slot.** The retail client has ten fixed TurbineChat room slots and drops a line for any
  other room, so a world carries the Global room in one of its own rooms that it does not otherwise
  need — usually Roleplay. Lines there still read `[Roleplay] Bob@coldeve says, "..."`; the
  world should say so wherever it describes the room. LFG should not be used: a small world's local
  LFG would fill with other worlds' requests, and the client's listen option would mute both.
- **Which room, as the hub says.** The hub keeps which room it is for each world
  ([05](05-hub.md) section 5.10), and tells the world ([02](02-link-protocol.md) section 10): from
  then on the world carries the Global room there, or in none (`off`), joining or leaving the
  Global room on its link as that changes, and keeps the hub's word, so that it carries it there
  while the hub is away, a restart included. Its operator moves it on the hub's operator page, or
  with `@dn admin global` (section 6), which asks the hub.
- **Until the hub says.** A world no hub has told carries the Global room where its own settings
  say (Empyrean: `[federation] global_room`; the ACE mod: `GlobalRoom`; Roleplay when they name
  none, no room when they name it empty; a world of Asheron's Call 2 has other rooms, and General
  when it names none: [07](07-ac2-world-behaviour.md) section 7). A hub that holds no room for the world is sent that one,
  once (the seed); from then on the hub's room holds and the setting is not read, and a world whose
  setting names another room logs so once. The setting goes in a later release.
- **Out.** A line a character on the network says in that room goes to the local listeners as any
  room line does, then to the hub as `room.say`. A character off the network is heard only locally.
  A line over the speaker's own pace stays here, and the speaker is told *Your line did not reach
  the other worlds: you are sending too quickly.*; a `rate_limited` answer (the world's share of the
  room is spent) tells it *Your line did not reach the other worlds: the Dereth Network is holding
  back this world's lines for now.*
- **In.** A `room.line` from another world goes to every local player who listens to that room (by
  the room's character option), as a `Communication_TurbineChat` (`0xF7DE`) room event under the
  speaker's address and stand-in id. The client checks that id against its squelch list; the name
  link it draws always carries id 0. A world must not show a room line from one of its own
  characters (it already showed it locally). A room the operator has turned off for the world
  (Empyrean and ACE: `chat_disable_<room>`) carries no line from other worlds either.
- **Discord.** A hub may mirror the Global room into channels of Discord servers ([05](05-hub.md)
  section 5.7). A line said here then reaches Discord too, under the speaker's address; a line said
  in Discord comes back into the game only as below, said by a person as one of its own
  characters. The world should say so wherever it describes the room, since such lines leave the
  game, and stay in those channels, for everyone in their servers to read.
- The operator's minimum character age applies to room lines as to tells (*Your line did not
  reach the other worlds: this character is too new to send to the Dereth Network yet.*), and
  each character's lines are paced by the hub's per-character limit.
- **From anywhere.** `@dng <text>`, or `@dn global <text>`, says a line in the Global room from
  wherever the player is talking. The world takes it exactly as a line the client said in the
  carrying room: shown to that room's local listeners as the room's own line from the speaker,
  under the world's own room rules, then sent as above under every rule here. A character off the
  network is told *You are not on the Dereth Network. Type @dn on to join it.* and nothing is said;
  on a world that carries no Global room the answer is the one line *This world does not carry the
  Global room.*
- **Said from Discord.** A person may say a line in a world operator's mirror of the Global room,
  or of one of the world's own rooms, as one of its own linked characters on this world
  ([05](05-hub.md) section 5.9). The hub asks the world (`say`, [02](02-link-protocol.md) section
  9), and the world says it as that character, online or not, under the rules a line the
  character says itself meets: the character on the network and linked by itself (it asked for
  its code, section 9), its account not banned, the character not gagged and no younger than the
  operator's minimum age, its pace of room lines not spent, the room carried here and not turned
  off, and the character one the room's own rules let speak there (an Olthoi player in a room it
  may not use is not). Otherwise it answers `refused` with the reason (`no_character`,
  `not_on_network`, `not_linked`, `banned`, `gagged`, `too_new`, `rate_limited`, `room_off`,
  `not_allowed`), and shows and sends nothing; the hub tells the person why. A line it says goes
  to the room's local listeners as the room's own line from the character, its name marked:
  `[Roleplay] Ann (Discord) says, "evening all"`; then to the hub as a `room.say` with `via`
  `discord`, under every rule of this section, so that it reaches the other worlds and every
  mirror of the room, the channel it was said in among them. A line said in one of the world's own
  rooms reaches Discord alone, as any line said there. The character is told nothing: its player
  said it.
- **The mark.** A `room.line` with `via` `discord` is shown as any line from another world, its
  speaker's name marked: `[Roleplay] Ann@coldeve (Discord) says, "evening all"`. The mark is
  where it was said, never part of the name a squelch or a link uses. A world that predates the
  mark shows the line without it.
- **A world's own rooms in Discord.** A world may also have its own rooms (General, say) mirrored
  into Discord ([05](05-hub.md) section 5.7). Its operator mirrors them on the hub's operator page
  alone: the hub tells the world which of its own rooms it mirrors
  ([02](02-link-protocol.md) section 10), and the world sends those, and no other, under the name it
  joins each by. The room that carries the Global room is never one of them: its lines reach the
  hub as the Global room's already, and the operator mirrors the Global room. No setting of the
  world's names them any more: a world whose settings still do (Empyrean: `[federation]
  discord_mirrors`; the ACE mod: `DiscordMirrors`) starts without them, and logs once that they are
  set on the hub's operator page.
  - **Joining.** At every `welcome` the world joins each own room its hub last said it mirrors, by
    its name in lower case (`general`, `trade`, `lfg`, `roleplay`), after `global`; when the hub's
    `rooms` changes them, it joins those that start and leaves those that stop.
  - **Out.** A line a character on the network says there goes to the local listeners as any room
    line does, then to the hub as a `room.say` in that room, under every rule of this section; the
    speaker is told of Discord where a Global line's speaker is told of the other worlds (*Your
    line did not reach Discord: you are sending too quickly.*). The hub says it in Discord alone. A
    line said in a room the hub does not mirror for the world never leaves it.
  - **Not mirrored.** A `not_member` answer says the hub does not mirror the room for this world
    (it stopped before the world heard so, or the hub mirrors nothing). The speaker is told
    nothing, the world logs it once, and the room's lines stay here, unsent, for a minute, so that a
    room the hub does not mirror costs its speakers nothing; the next line after that goes to the
    hub again, and a new `welcome` ends the wait at once.
  - **Nothing comes back.** A `room.line` in one of the world's own rooms is never shown, whoever
    it is from: the hub sends none.
  - The world should say so wherever it describes the room, since its lines leave the game.

## 4. Channels

A channel is a tell address, so it needs no room slot:

```
@tell oldguard@channel, anyone around tonight?
oldguard@channel tells you, "Bob@coldeve: I am!"
```

- `@dn channel create <channel>` makes one, owned by the character;
  `@dn channel invite <channel> Name@world` invites (members may invite); the invitee is told
  *Ann@frost invites you to the channel oldguard@channel. Type @dn channel join oldguard to join
  it.*; `@dn channel join`, `leave`, `members` and `list` do what they say. The last member leaving
  ends the channel.
- An invitation is shown only as a tell from the inviter would be: to a character on the network,
  never past a squelch of the inviter, of the inviter's world or of the channel, or the operator's
  blocks, and within the pace a
  tell from the inviter's world to that character is held to (section 8). The hub hands an
  invitation on once; one repeated is not shown again.
- A gagged character, or one younger than the operator's minimum age, makes no channel request.
- A tell to the channel reaches every other member online as a tell from the channel's address and
  stand-in id, its text the speaker's address, `: ` and the line; the speaker sees the echo. A
  line to one member is held to the pace a tell from the speaker's world to that member is, by the
  hub and by the member's world. A reply goes back to the channel, by name or by id.
- Squelching the channel's address leaves the channel.
- In a channel the hub mirrors into Discord ([05](05-hub.md) section 5.7), a member's line reaches
  Discord too.

## 5. Squelch and blocks

- **A remote character.** `/squelch Bob@coldeve` (the client sends
  `Communication_ModifyCharacterSquelch`, `0x0058`, with the name and id 0) squelches a remote
  character for the one local character; a stand-in id squelches the same way. Its tells, room lines
  and invitations are not shown to that character, nor, where the world phases, its phantom and its
  local lines (section 11); its sender sees what the world shows a sender squelched locally. A remote squelch covers every channel, whatever the message type the client
  sent, and does not appear in the client's own squelch list. A character squelches at most 100
  remote characters and channels (past that: *You squelch 100 characters on other worlds already.
  Unsquelch one first.*).
- **A whole world.** `@dn squelch coldeve` squelches every character of a world for one character;
  `@dn unsquelch` undoes it. A character squelches at most 50 worlds (past that: *You squelch 50
  worlds already. Unsquelch one first.*).
- **The operator.** `@dn admin block <world>` or `@dn admin block Name@world` refuses a world or one
  character for everyone on this world, both ways: what they send is answered `offline` (and a
  watch not at all, so they never see this world's characters online), and what this world's
  characters send them is answered `Character not available`. Nothing about this world's
  characters goes to them: a watch from them is answered `offline`, as a watch for a name this
  world does not have is, and they are told no change. A block made while characters are online
  takes hold at once: everything it covers is told once that this world's characters are offline
  and is no longer watched, its watches are kept but told nothing, and its characters show offline
  here (status rows, without the lines). Lifting a block gives back what it took away: every
  watcher and every friend it covered is shown what it may see now, and the friends it covered are
  watched again. Where the world phases, a block of a whole world keeps the two worlds' phantoms
  apart both ways, and a block of one character hides that character's phantom here, and what it
  says (section 11).

## 6. Commands

The network has one command, `@dn`; `@derethnetwork` is the same command spelled out, and `@dng
<text>` is `@dn global <text>` made short. None of the three names is a command of the retail
client, ACE or GDLE, nor a chat channel name the client resolves, and the client matches a
command's name exactly, so none is taken. The retail client forwards a command it does not know to
the world as `Communication_Talk` (`0x0015`), rewriting `/` to `@`, so `/dn on` arrives as
`@dn on`; a player may type either.

| command | who | does |
|---|---|---|
| `@dn` | any player | the character's network status |
| `@dn on`, `@dn off` | any player | puts the character on the network as `Name@thisworld`, visible, reachable and listed, or takes it off at once, a linked character's link paused until it is back on ([01](01-addresses-and-settings.md) section 2, section 9 here) |
| `@dn friends` | any player | the character's remote friends and their state |
| `@dn friends add <Name@world>`, `@dn friends remove <Name@world>` | any player | a remote friend, exactly as `@friends add` and removing the row in the friends panel do (section 2); for a linked character, a person friend (section 9) |
| `@dng <text>`, `@dn global <text>` | any player on the network | a line in the Global room (section 3) |
| `@dn squelch <world>`, `@dn unsquelch <world>` | any player | a whole world (section 5) |
| `@dn phase`, `@dn phase on`, `@dn phase off` | any player, whether or not the world phases (the help lists them where it does) | whether the character sees and hears players of other worlds where it stands and is seen and heard by them, or turns that on or off (section 11) |
| `@dn channel ...` | any player | channels (section 4) |
| `@dn link` | any player | a one-time link that links this character to the player's Discord account (section 9) |
| `@dn unlink` | any player | unlinks this character |
| `@dn help` | any player | the player's commands, one line each |
| `@dn admin block <x>`, `@dn admin unblock <x>` | the operator (Sentinel and above, and the server console) | the operator's blocks (section 5) |
| `@dn admin block`, `@dn admin unblock` | the operator (Sentinel and above, and the server console) | with nothing after them: the blocks and the world's link to the network |
| `@dn admin global`, `@dn admin global <general\|trade\|lfg\|roleplay\|off>` | the operator (Sentinel and above, and the server console) | where the world carries the Global room (section 3); with a room, asks the hub to carry it there, or nowhere (below) |
| `@dn admin phase`, `@dn admin phase on`, `@dn admin phase off` | the operator (Sentinel and above, and the server console) | how phasing stands, or turns it on or off at once (section 11) |
| `@dn verify <token>` | the operator (Admin, and the server console, as `dn verify <token>`) | proves to the hub that this world is the one its operator registered or claimed, and that it answers at its registered address: the world sends the token to the hub with its key, and answers the challenge the hub sends its game port (below), never waiting on the answer, and shows it when it comes |

**Help.** `@dn help` shows one line for each of the player's commands: the command, ` - ` and what
it does, with no padding:

```
@dn - show your Dereth Network status
@dn on - put this character on the Dereth Network
@dn off - take this character off the Dereth Network
```

and so on for each command of the table, then `@tell <Name@world>, <text> - tell a character on
another world` and `@tell <channel>@channel, <text> - say a line in a channel`. An operator's help
is the same, one line for each of the operator's commands (`dn admin ...` at the console). A word
`@dn` does not know shows the help; a command given without what it needs shows its own line. A
player who types an operator's word without the access is shown the player's help. The game's own
friends commands and friends panel keep working for remote friends too.

**What the player sees:**

| typed | the world shows |
|---|---|
| `@dn on` | *You are on the Dereth Network as Ann@frost. Anyone on the network can see when you are online, send you tells and find your profile in its directory. Type @dn help for the commands.* and *Your profile shows your level, skills, allegiance and more, and changes as you play. Type @dn off to leave the network.*, and on a world that phases, for a character whose player has not turned phasing off, the line of section 11 that tells it of phasing |
| `@dn on`, already on | *You are on the Dereth Network already, as Ann@frost.* |
| `@dn on`, a name holding `@` | *This character's name cannot be a network address, so it cannot join the Dereth Network.* |
| `@dn off` | *You are off the Dereth Network. Nobody on another world can see you or tell you, and your profile is out of its directory.*, and for a linked character *This character's link to your Discord account is paused until you type @dn on.* |
| `@dn off`, already off | *You are not on the Dereth Network.* |
| `@dn`, on | *You are on the Dereth Network as Ann@frost. The hub is connected. You have 2 friends on other worlds. This character is linked to a Discord account.* (the hub *connecting* or *not connected*; *You have no friends on other worlds.*, *1 friend*; the last sentence only when linked), on a world that phases whether it sees players of other worlds (section 11), then *Your directory page: <url>* when the hub has named one |
| `@dn`, off | *You are not on the Dereth Network. Type @dn on to join it as Ann@frost.* |
| any `@dn` command, the network off for the world | *This world is not on the Dereth Network.* |
| `@dn admin block`, `@dn admin unblock` | *This world is on the Dereth Network as frost. The hub is connected. 12 worlds are online. 0 messages are waiting for the hub. The Global room is carried in Roleplay. Rooms mirrored into Discord: none.* and *Blocked: coldeve, Mal@dreamweave.* or *Nothing is blocked.* |

### Moving the Global room in game

`@dn admin global` says where the world carries the Global room, and whence it knows: *This world
carries the Global room in Roleplay, as the Dereth Network's hub keeps it. Type @dn admin global
<general|trade|lfg|roleplay|off> to move it.* (before a hub keeps a room, *..., as
federation.global_room says, until the Dereth Network's hub keeps a room.*, naming the world's own
setting). With a room, the world asks the hub
(`rooms.global`, [02](02-link-protocol.md) section 10), over its link and under its key, and needs
no site and no Discord: *Asking the Dereth Network's hub to carry this world's Global room in
Trade...*; when the hub answers, the world carries the room where the hub says, and tells whoever
typed it (the log, at the console): *The Dereth Network's hub carries this world's Global room in
Trade now.* `off` carries it in no room. A word that is no room is answered with the command's
line of the help; with the link down, *The Dereth Network's hub can't be reached now. Try again once the link
is up.*; a link that goes before the hub answers is said so, to ask again; and a hub that never told
the world its rooms keeps none (it predates them), which the world says, carrying the Global room
as its settings say.

### Verifying in game

`@dn verify <token>` is the world's half of the hub's verification in game ([05](05-hub.md)
section 2.5):

1. The world sends the hub `POST /v1/servers/<slug>/verify` with its key and the token, over
   HTTPS, from whatever address its calls leave by, and shows the operator *Asking the Dereth
   Network's hub to verify this world...* One verification goes at a time: a second
   `@dn verify` before the hub answers is *A verification is on its way to the hub already.*
   The hub may hold the call for up to half a minute while it looks the world up and waits; the
   world waits for it off its game loop.
2. Meanwhile the hub sends the world's game port its challenge, a datagram carrying the world's
   slug and a nonce. While a verification it sent waits for the hub, and for a minute at most
   from when `@dn verify` was typed, the world reads a challenge for its own slug from its game
   port and posts its nonce to `POST /v1/servers/<slug>/verify/answer`, with its key, over
   HTTPS. It posts each nonce once and at most eight nonces for one verification, and never
   answers over UDP. Outside that window, or for another slug, it ignores the datagram, as it
   ignores it with the network off: the challenge's header is one the packet reader of a world
   that does not know it drops.
3. When the hub answers the call, the world shows the operator (the log, at the console) one
   line:

| the hub's answer | the line |
|---|---|
| verified, `approval` `approved` | *The Dereth Network verified this world. It is on the network now; the link comes up within a minute.* |
| verified, `rate_limited` | *The Dereth Network verified this world. Today's allowance of new worlds is spent: turn federation on from the site later.* |
| verified, `not_network_slug` | *The Dereth Network verified this world. Its slug is too long, or reserved, to join the network.* |
| verified, `locked` | *The Dereth Network verified this world, but the hub's operator has locked it.* |
| `401` | *The Dereth Network did not verify this world: the hub does not know this world's key.* and where the key is set |
| `429` | *The Dereth Network did not verify this world: too many attempts. Wait a while and try again.* |
| any other refusal | *The Dereth Network did not verify this world:* and the hub's own message, without its control characters, at most 200 characters, ended with a period unless it already ends with one, a question mark or an exclamation point: *The Dereth Network did not verify this world: The hub's challenge to retail.dereth.network:19000 (99.113.32.94) got no answer: is the game port reachable from the internet?* |
| no answer from the hub | *The Dereth Network's hub could not be reached* and why |

A world that cannot read datagrams before its packet reader cannot be verified in game, and says
so; its operator verifies it with a page on its host, or asks the hub's operator to vouch for it.

## 7. What a world keeps

Its stand-in ids (never reused, a crash included), each character's settings (on the network, and
phasing, with whether it was told of phasing), remote friends and remote squelches, the operator's
blocks and whether its operator switched phasing off (section 11), the directory's listings
(section 10): each listed character's latest profile, which it lists an away character with, and
the listings it owes the hub, with the keys its allegiances are listed under, and the rooms its hub
last told it (section 3) — and nothing else: no message, no presence history, nothing of persons,
nothing of phantoms (it holds each, with what its world shares of it, in memory while it shows it,
and a line of one only while it shows it, section 11). Codes, links and
person friends are the hub's; a linked character's friends are its person friends, and the
characters they list are held only while the character is online, and a world that stops, a crash
included, drops any it saved when it starts again.
A stand-in id no character's record names (as a friend or a squelch) is forgotten a day after it
was last used, and the least lately used past 10,000 sooner: its id is never given again, and the
identity gets a new one if it is seen again. Saving the store copies only what changed since the
last save.

A world on the network must also refuse a new or renamed local character whose name holds `@`
(Empyrean answers creation with the banned-name response and the operator's rename with an
error); with the network off it behaves as its emulator always did. A world that cannot refuse
such names must stay off the network.

## 8. What a world limits

Another world is run by someone else, and the receiving world never trusts it:

- **Stand-in ids** are given only for a line actually shown (a tell delivered, a room line some
  local player hears, a channel line shown), a character a person view lists (section 9) or a
  phantom shown (section 11); a remote world may cause at most 200 new ones at once, then 200 an
  hour, counting the characters of that world a person view names, and an identity past that is not
  shown (its tell is answered `rate_limited`; a person view's character is not listed until a later
  view names it). Its phantoms have an allowance of their own, 1,000 at once and then 1,000 an hour
  (section 11), so that a crowd met in the street never keeps a tell from arriving.
  A local player's friends and squelches that would give a remote character an id of its own (its
  first, or one in place of an id only phasing gave) are held to the pace of its tells, so that no
  player adding and removing names without end uses the block up; one past it is told *You are
  sending to the Dereth Network too quickly.* A phantom's id that a name then meets (a friend, a
  squelch, a tell, a line or a person view) is not handed out: the character gets an id of its own
  from then on, so that an id given in order tells nobody when it was first shown. Once every id in
  the block is given, no new correspondent is shown at all, never under another's id (its tell is
  answered `offline`), which the log says at most once a minute.
- **Its pace.** A world holds each other world to the hub's per-world limits itself as well: its
  room lines to `room_lines_per_world`, and its tells to any one local character to
  `tells_per_recipient` (those over it answered `rate_limited`), so a hub that does not enforce
  them cannot flood this world either.
- **Its answers.** It owes any one other world at most 100 answers at once, sends them after its
  own tells and a world at a time in turn, and leaves a tell from a world owed its share unanswered
  ([02](02-link-protocol.md) section 3); an answer the hub has stopped waiting for (after 30
  seconds) is dropped.
- **Channel lines and invitations** from another world are held to the pace of its tells to the
  recipient (`tells_per_recipient`, shared with its tells), past which they are not shown.
- **Remote friends**: at most 100 for one character (section 2); **remote squelches** at most 100,
  and **squelched worlds** at most 50 (section 5).
- **Presence** is kept only for a remote character a local one lists, and only while that local
  character is online, and shown at the pace section 2 gives.
- **Phantoms**: the world holds at most 2,000 characters of other worlds at once, and shows each
  player at most its share (section 11); what comes of one more is dropped. It brings what another
  world says within what a player can be, takes states and lines a little over the hub's paces and no
  faster, and sends a phantom's moves to a player no faster than its states come (section 11).
- **Watchers** are capped as section 2 says, and another world's watches held to its share.
- **Its own link**: watches and presence answers wait behind everything else, at most 2,000 deep,
  and go a world at a time in turn, to each world at most at nine tenths of its share. A newer one
  for the same pair of characters takes the waiting one's place, and past 2,000 the local
  character with the most waiting loses its oldest (a reconnect sends them again), so no one
  character can push out everyone else's.
- **What its hub sends**: the world takes at most a few hundred frames from its link at a time
  between iterations of its loop, and drops a link whose frames pile up past 20,000 (it links
  again).

## 9. Persons

A player may link their characters to one person, their Discord account, on the site
([01](01-addresses-and-settings.md) section 5, [05](05-hub.md) section 5). The world's part is to
ask the hub on its character's behalf, vouching for the character as it does for a tell, and to
show what the hub answers. Every request below needs the character to be on the network; one that
is not is told *You are not on the Dereth Network. Type @dn on to join it.* Each request but an
`unfriend` counts against the character's pace of channel requests, and each is queued and given
up on as one is (*The Dereth Network is unavailable.*).

### Linking

```
@dn link
Open https://dereth.network/link/#K7QD-2MXP within 10 minutes to link this character to your Discord account. Keep the link to yourself.
```

- `@dn link` asks for a code (`person {op: "code"}`), and shows the link the hub gives, which
  carries the code, and the minutes it lasts, in the one line above. In the client the link is
  text the player copies into a browser. A new code replaces the last; a code works once. A hub
  whose answer is no link carrying the code is shown as *Your link code is K7QD-2MXP. Enter it at
  <url> within 10 minutes to link this character to your Discord account. Keep the code to
  yourself.*
- `rate_limited` is *You have asked for too many links. Wait a while and try again.*;
  `unavailable` is *The Dereth Network's hub does not link characters.*; any other answer is *The
  Dereth Network gave no link.*
- Opening the link signs the player in with Discord if they are not, and links the character to
  that person with nothing to type, moving it there from any other person: the world vouches for
  its characters, and the link is the player at the keyboard. A link used already, or past its
  minutes, says so on the site, and to type `@dn link` for a new one. While the character is online
  its world hears of the link in the person view, and shows *This character is now linked to a
  Discord account.*
- `@dn unlink` (`person {op: "unlink"}`) is *This character is no longer linked to a Discord
  account.*, or *This character is not linked to a Discord account.*
- **A link holds only for the character that asked for its code.** The world keeps, in the
  character's record, that it asked (`@dn link`). A view saying that a character which never asked
  is linked speaks of an earlier character of its name, since deleted: the world takes the
  character as unlinked, lists none of the view's persons, and sends `person {op: "unlink"}` for
  it, quietly. So a name used again is never its earlier holder's person.

### Earlier worlds

A world of this version never sends `person {op: "alts"}` or `person {op: "characters"}`, and reads
the `alts` word of a person view as nothing ([02](02-link-protocol.md) section 6). Nothing of a
person is hidden: a person friend lists every character of its person
([01](01-addresses-and-settings.md) section 5).

### Friends of a linked character

```
@dn friends add Bob@coldeve
Bob@coldeve has been added to your friends list.
Bob@coldeve is online as Bob@dreamweave.
```

- **Adding.** `@dn friends add Name@world` and `@friends add Name@world` from a linked character
  list the person behind `Name@world` (`person {op: "befriend"}`): *Name@world has been added to
  your friends list.*, and the row comes with the next person view. The answer is `ok` for any
  character's address, so it says nothing about whether anyone linked that character. Past the
  hub's limit on a person's friends across the network (the reference hub's: 1,000), the hub answers
  `refused` and the add is answered with the one line *You have as many friends on the Dereth
  Network as it allows. Remove one first.* A character the view lists already is *That character is
  already in your friends list*. From a character nobody links, the same
  commands add the one character, kept on the world (section 2).
- **What the world lists.** While a character is online and on the network, its world sends
  `person.watch {who: <its address>, on: true}`, and the hub answers with the person view, and
  again whenever it changes ([02](02-link-protocol.md) section 6). The world lists every character
  the view's person friends name as a remote friend of the character (section 2: rows, watches
  and presence), except the character
  itself, characters of this world (whose own friends list holds those), any past the 100-friend
  limit, and any new to this world past its world's share of new stand-in ids (section 8), which a
  later view lists. A character the view no longer names goes (a row of type 2, and its watch
  stops); all of them go at logout and at `@dn off`. A view names at most 100 person friends: the
  hub picks them from a person's up to 1,000 ([02](02-link-protocol.md) section 6), and sends the view
  again as that changes.
- **Linking carries friends over.** When the view first says the character is linked (when it is
  linked while online, or when it comes online linked), the world sends `person {op: "carry"}` with
  the friends it keeps for the character. A friend it keeps that the view lists as a handle is the
  person's from then on: listed once, and no longer kept by the world. Those past the hub's limit
  stay the world's.
- **Unlinking hands them back.** The first view after the character is unlinked, by `@dn unlink`,
  on the site or by the person being forgotten, names the friends that held for it. The world keeps
  them for the character from then on, as friends it added, so its friends panel keeps them. A
  character that never asked for its link takes none of them (section 9, Linking).
- **The line.** When a character listed through a person friend, other than the handle, comes
  online, the line is *Bob@coldeve is online as Bob@dreamweave.*, the online character's name the
  link (`<Tell:IIDString:<id>:Bob@dreamweave>Bob@dreamweave<\Tell>`). Every other change is
  section 2's.
- **Removing.** Removing a row listed through a person friend (from the friends panel, or `@dn
  friends remove`) removes that person friend (`unfriend` by its handle), and with it every row it
  listed. `@friends clear` removes the character's person friends with its other friends.
- **Presence is unchanged.** Each listed character's own world answers each watch by its own
  rules (section 2): online while the character is on the network and online, not appearing
  offline and not blocking the watcher.

### Off the network, a link pauses

`@dn off` takes a linked character off the network and keeps its link: the world asks the hub
nothing more. The hub takes the character's listing out of the directory as the sign that it is off
([05](05-hub.md) section 5.4), and while it is: its person's friends' views do not name it (but as
the handle a friend added), a tell to it does not reach the person's Discord (the hub asks the
world no `reach`, and the world would answer false anyway), a reply from Discord as it is not
carried, and the person does not speak as it from Discord. The player is told so, in a second line
after `@dn off`'s: *This character's link to your Discord account is paused until you type @dn on.*
`@dn on` lists it again, and everything comes back with nothing to redo. Only `@dn unlink` breaks
the link.

### Forgetting the person

When a person forgets itself on the site, the hub sends each of its characters' worlds `listing.off`
with `by` `person` ([02](02-link-protocol.md) section 7), at once or at the world's next link. The
world takes the character off the network, as `@dn off` does (its watchers see it offline, the
rows its person friends listed leave its friends panel, its profile is out of the directory), says
it has heard with a listing that is not `on`, and tells the player *You asked the Dereth Network to
forget you, so this character is off the network now. Type @dn on to join it again.*, at once if
the character is in the world, else at its next login. The hub then unlinks it; its first view after
that hands its friends back, when it is next on the network.

## 10. The directory

A character on the network has its profile in the network's directory, on the site
([01](01-addresses-and-settings.md) section 2 says what it publishes). The world composes the
profile, sends it when it changes, and takes it out when the player goes off the network, or holds
it out while the hub's operator says so ([02](02-link-protocol.md) section 7, [05](05-hub.md)
section 6).

### What the world sends

- **The profile** is the character's own, as the world keeps it: every field of
  [02](02-link-protocol.md) section 7 the world has. Attributes, vitals and skills are without
  the effects of spells.
- **The six fields the character's options govern** (date of birth, age, number of deaths, chess
  rank, fishing skill, number of titles) go only while its own "Allow others to see your …" option
  for each is on: the same test the world's appraisal of the character makes before it shows the
  field to another player. Turning one of those options on or off is a change of the profile.
- **The allegiance**: its key, which the world keeps for it while its monarch is the same; its name
  only when the monarch gave it one (a world that fills an unnamed allegiance's name with the
  monarch's sends none); how many characters it holds; the character's rank; and its patron and
  its monarch only while that character is listed. A character of the allegiance that is not listed
  is never named to the hub, nor counted anywhere but in `members`. When a character comes into the
  directory or leaves it, its world should send again, paced, the listings of its listed vassals
  (whose `patron` it is) and, for a monarch, of every listed member, online or not, so that their
  pages link to it, or stop.
- **Nothing else**: nothing of the character's game account, its person, its location, house or
  fellowship, and no time.

### When it sends

| event | sends |
|---|---|
| `@dn on` | a listing, at once |
| the character logs in, on the network | a listing |
| a level gained, a title chosen, a skill, attribute or vital raised, an augmentation taken, an allegiance joined, left or changed, one of the six options turned, or any other change to a field | a listing, at most one every 5 minutes for one character: a change within 5 minutes of the last listing waits until they are up, and only the latest profile goes. The age alone, which grows every second the character plays, is no change of its own: it goes with the next other change, and at logout |
| the character logs out | its latest profile, at once, if it changed since the last listing |
| `@dn off` | a listing that is not `on`, at once |
| the character is deleted, or renamed | a listing that is not `on` for the name it had, at once (a renamed character's new name is listed when it is next in the world) |
| `listing.off` from the hub, `by` `operator` | a listing that is not `on`, at once; the character is held out, and none is sent for it until its next login or its next `@dn on` |
| `listing.off` from the hub, `by` `person` | a listing that is not `on`, at once; the character is off the network (section 9) |
| a `refused` answer | nothing more until the character's next login or its next `@dn on` |

- **Pace.** A world paces its listings under the hub's listings per world
  ([02](02-link-protocol.md) section 5) and `welcome.limits.messages_per_world`, and one
  character's under the listings per character. One answered `rate_limited` is sent again a minute
  later, the latest profile then.
- **Owed.** A world keeps, for each listed character, whether the hub has answered its latest
  profile, and for each character taken out, the listing that says so, saved with the character's
  setting until the hub answers it, so that a lost link, a restart or a crash never leaves a
  character in the directory its player took out. When its link comes up again, after its `hello`
  and the rest of section 2's order, it sends what it owes, the characters taken out first.
- A listing is never sent for a character off the network, or one held out, but to take it out.

### What the player sees

| typed or heard | the world shows |
|---|---|
| `@dn on` | the two lines of section 6 |
| the hub answers `ok` with a page, after `@dn on` | *Your directory page: https://dereth.network/directory/character/?a=Sir%20Bob%40coldeve* |
| `@dn off` | the line of section 6, which says the profile is out of the directory |
| `@dn` | the status line of section 6, then *Your directory page: <url>* when the hub last named one |
| `refused`, `taken_down`, after `@dn on` | *The Dereth Network's operator has taken this character out of the directory for now.* |
| `refused`, `full`, after `@dn on` | *The Dereth Network's directory holds as many of this world's characters as it may.* |
| `unavailable` | *This network's hub keeps no directory, so your profile is not in one.* |
| `listing.off`, `by` `operator` | *The Dereth Network's operator has taken this character out of the directory for now.*, at once if the character is online, else at its next login |
| `listing.off`, `by` `person` | *You asked the Dereth Network to forget you, so this character is off the network now. Type @dn on to join it again.*, at once if the character is online, else at its next login, on the network or not |

A character that was on the network with Listed off under an earlier version is listed at its next
login, since being on the network is being listed.

## 11. Phasing

On a world whose operator turns phasing on, a player on the network sees the characters of other
phasing worlds who stand where they stand, at the same place in this world, and hears what they say
aloud there; and is seen and heard in theirs ([02](02-link-protocol.md) section 11). Each is a
**phantom**: it moves and animates as its character does, plays the effects its world plays on it
and says what its character says, but nothing can touch it. To the client it is an ordinary player,
sent with the messages the world sends for any player, so the final retail client shows it with
nothing new.

### Taking part

- **The operator** turns phasing on for the world (Empyrean: `[federation] phasing`; the ACE mod:
  `Phasing`); it is off otherwise. `@dn admin phase off`, or `dn admin phase off` at the console,
  stops it at once, without a restart, and keeps it off through restarts until `@dn admin phase on`.
  `@dn admin phase` says how it stands: the worlds it phases with now and how many are seen there and
  here, or why it is off.
- **Every character on the network takes part** while its world phases, unless its player types
  `@dn phase off` ([01](01-addresses-and-settings.md) section 2): it sees and hears phantoms, and is
  seen and heard as one. `@dn phase on` and `@dn phase off` are taken at any time, whether or not the
  world phases, the character is on the network or the hub is there, and kept.
- **It is told first.** Before anything of a character goes to another world, its player has been
  told of phasing once, with the line below: with the answer to `@dn on` where the world phases, or
  at its next login, or as soon as the world phases while it is in it. The world remembers that it
  told it.

  *Players of other worlds who stand where you stand can see you and hear what you say aloud, and you
  can see and hear them. Some you can't see may hear you too. Type @dn phase off to stay out of it.*
- **Seen only as its own world shows it.** A character is seen and heard elsewhere only while it
  stands in its own world as the players around it see it: not between places (portal space, a
  login), not cloaked (nor disguised as a creature, which other worlds would show as the player it
  is), hidden or made invisible, and not appearing offline. One rule decides for its
  look, its states and its lines. A character appearing offline still sees and hears phantoms; so does
  one its world hides, but only where somebody its world does show stands near, since the view (below)
  never asks for a place on its account.
- **Places kept out.** An operator may keep places of the world out of phasing (Empyrean:
  `[federation] phasing_off_blocks`; the ACE mod: `PhasingOffBlocks`), a player-killer arena or a
  quest's lair, say: a character standing in one of those blocks neither sees phantoms nor is seen,
  and the view does not name the block.
- **Houses are private.** The cells the game keeps to those a house admits, a house's rooms and
  the yard of a larger house, are kept out the same way, whatever the house's owner allows: a
  character standing in one neither sees phantoms nor is seen, and the view names nothing on its
  account; a phantom whose state puts it in one is not shown.
- **The view** ([02](02-link-protocol.md) section 11) is every block the characters that take part
  can see, but for those its world hides (cloaked or disguised, hidden or made invisible; one between places is
  not), whom a block asked for would give away; it names in `blocked` each world its operator blocks
  wholly (section 5). When they see more than the 2,000 blocks a view may name, those that players
  stand in come first, and the log says so at most once an hour. It is worked out at most every
  quarter second and sent at most once a second.
- **Squelches and blocks** (section 5). A player is not shown the phantom of a character it squelches,
  nor any of a world it squelches, and hears nothing they say; they still see and hear it, as a
  squelched player does in the game, and the answer to `@dn squelch <world>` says so. A world the
  operator blocks wholly sees nothing of this world's characters, and they nothing of it, through the
  hub. A character the operator blocks alone is shown to and heard by nobody here; but the hub hands
  places to worlds, never to characters, so its world is still handed this world's characters: an
  operator who wants none of them to reach it blocks its whole world, as the answer to the block says.

### What a world says of its own characters

Each state a world sends of its own character is what the players around it see of it:

- **Its place and heading** are, on a world that moves its players' bodies itself between their
  clients' reports (Empyrean, unless its operator turned that off), where it has the body now, with
  nothing for its `age`; on one that knows only what a client reports (the ACE mod's), where the client
  last said the character stands, its `age` the time since. A place the client has just given, which
  the world has not moved the body to yet, comes before either, so that a state that goes as the
  motion changes carries the place and heading of that very change; so do the place a jump left from
  and the place it landed at. A client's word is taken only within 20 meters of where the world has the
  character; farther off it is no place the character can be in, and the world's own is sent.
- **Its motion** is the one the world last showed the players around it, from every message of the
  character's own motion it sends them (its client's movement, a stance, an emote, a cast's windups
  and gesture): a forward command the body holds (moving, or a gesture played for its length) is the
  motion's forward; one that is an action (an emote, a windup) goes, with the actions the message
  lists, as the actions the state begins, never as its forward too. While the world itself moves the
  character (a move to an object or a place), after a teleport, and while it runs against something
  ([02](02-link-protocol.md) section 11), it stands, in its stance.
- **On the ground** it is, unless it jumped or its client's latest position or movement message says
  it has no contact with the ground: it falls until one says it has. One its world has just put
  somewhere (a login, a portal, a lifestone) stands there, though its client has said nothing yet.
- **A jump** is at the place the client's jump says it left the ground from. It is in the air until
  its client says it stands on the ground again (a position or a movement message saying it has
  contact), and the state that lands it is at that place; when its client says nothing of it, it lands
  once the time its velocity keeps it up has passed and half a second more with the world having it on
  the ground again (Empyrean: its body on walkable ground; the ACE mod: no longer jumping), or 2
  seconds more in any case, at the place it left from carried by its velocity across for that time, at
  the height it left from. The world keeps this of every character that takes part, watched or not, so
  that one another world comes to watch is in the air only while it is.
- **Put somewhere else** (a portal, a recall, a lifestone, an operator's teleport), it is gone at
  once, and published anew once it is where it arrived, standing there: whatever it was doing is over.
- **What it holds** (`phase.held`) is the items the players around it see in its hands, each as they
  see it: where and how it is held, its setup, its look and scale, how translucent it is, and its
  name, cut to the title rules (its hidden characters and angle brackets left out, at most 64
  characters); an item that cannot be carried within the bounds is left out. It goes after the look
  when the character holds anything, and again within a quarter second of an item being wielded or put
  away, with no items once it holds nothing.
- **Its look** goes again as soon as the world shows the players around it a new one. Its look, its
  details and what it holds are otherwise looked at again every 10 seconds, a few characters at a
  time, so that no pass of the world does many.
- **What it says.** Its lines aloud, its text emotes and its soul emotes go to the hub as it speaks,
  under the world's own rules for local chat (a gagged character says nothing), the text as said, cut
  to 255 characters: never a command, a spell's words, or anything said in a room, a channel or a
  tell.
- **When phasing stops**, the world forgets all of this, and tells it afresh, as it is by then, once
  phasing starts again.

### What a player is shown

For each phantom within sight of a player that takes part (as the world decides sight for any player),
the world sends that player what it sends for another player:

- **`Item_CreateObject`** (`0xF745`) when the phantom comes into sight, where its state places it
  (while it moves, where its character is by now, below), with:
  - its object id the character's stand-in id ([01](01-addresses-and-settings.md) section 4), the
    same for every player, so that a player who clicks its name and replies, or selects it and tells
    it, tells the character on its world (section 1), and a squelch of the id squelches the character;
  - its name its address (`Ann@frost`), so that its world always shows;
  - its look as its world sent it, of the ids this world's files have, and no larger than a player's.
    A setup or a motion table they lack, or a body any part of which would reach farther than 5.5
    meters from where it stands, makes the phantom wear a plain look of the world's own (the plain
    human, at its own size); any other id they lack is left out; and a scale is brought within 0.5 to
    2. Its table of physics effects and its sound table, where this world's files have them, are how
    its effects and sounds play (below);
  - **ethereal**, ignoring collisions and lit: nothing collides with it, a player walks through it,
    and the client offers no attack on it; but it stands on this world's ground and its roofs, is
    stopped by its walls, and steps up and down as a body steps;
  - **falling** where nothing holds it up, and **held at an edge** deeper than a step, along which its
    motion slides it (gravity and edge-slide in its physics state), as any player is: it flies and
    comes down as a player does, and does not run off the edge its character stopped at a moment
    before. Only on ground too steep to walk here does it not fall, since a falling body slides down
    such ground, whatever else it is: there it stands where it is put. As it comes onto such ground, or
    off it, **`Item_SetState`** (`0xF74B`) without gravity, or with it, goes before the rest of what
    that state brings;
  - described as a player (`Player`) that cannot be picked up (`Stuck`), as any player is;
  - **never a player killer's mark** (player killer, player killer lite or free for all), whatever its
    character is, so that it is never attackable and the keys that pick a monster or a target to fight
    pass it by;
  - as translucent as the operator chooses (Empyrean: `[federation] phasing_translucency`; the ACE
    mod: `PhasingTranslucency`; from 0, solid, the default, to 1, unseen), through the object's own
    translucency, which the client draws;
  - its radar blip in the color the operator chooses (Empyrean: `[federation] phasing_radar_color`;
    the ACE mod: `PhasingRadarColor`; one of the radar's ten colors, 1 to 10), green (7) by default:
    the final client colors nothing else green;
  - an instance stamp newer than any the client had under that id, so that a client that still holds
    an older body of it (a server started again, say) takes the new one.
- **Standing as it is created.** The final client sets up each object it creates as a body that falls
  and has not met the ground, and plays the create's motion on it as such a body plays any motion
  (falling) before it takes the create's physics state; a body that falls plays its motion again when
  it meets the ground, one that does not never does, and would fall in place until its next motion. So
  a phantom, created falling as any player is, needs nothing more: it meets the ground where it is put,
  or, in the air, as its fall ends, and takes its motion there. One created on ground too steep to walk
  here, which does not fall, is sent `Movement_SetObjectMovement` with its motion, without the actions
  its state began, right after its create and what it holds. So it is with every create.
- **Effects and sounds.** **`Effects_PlayScriptType`** (`0xF755`) for each effect a state brings, with
  its type and intensity, and **`Effects_SoundEvent`** (`0xF750`) for each sound, with its type and
  volume, in order, on the phantom, each intensity and volume brought within 0 to 1: the client plays
  each through the phantom's own table of physics effects or sound table, so a phantom whose look names
  none this world's files have plays none. A phantom shown after the moment an effect began plays
  nothing of it.
- **A fade.** Some of them make a body fade from sight in the client, for good: the effects `Destroy`,
  `Hide` and `Hidden` (89, 116 and 118) and the one-shot motion that enters a portal. They play, and a
  phantom that is still there 5 seconds later is created afresh, so that it never stays unseen; unless
  the effect that brings a body back (`UnHide`, 117) came first.
- **`Item_DeleteObject`** (`0xF747`) of what it holds, then of the phantom, when it goes: the hub says
  so, its world goes offline, the link goes, nothing is heard of it for 60 seconds, its place is one
  this world shows it nowhere at (below), the player squelches it, turns phasing off or goes off the
  network, it is beyond the blocks around the player's, or it has been out of the player's sight within
  them for 21 seconds, sooner than a client lets an object go by itself (25 seconds), so that its delete
  never comes after the client has let the phantom go. A client that asks for a phantom it holds again
  (`Object_SendForceObjdesc`, `0xF6EA`), as a client does for an object it lacks, is created it again
  where it stands by now, with what it holds and no delete first, at most once in five seconds.
- **Created afresh.** A phantom whose shape changes (its setup, motion table, sound or effects table,
  or scale) is deleted and created again as a new object, with what it holds, where its character is by
  now, at most once in 5 seconds: a change sooner waits. One in the air flies on, and is created afresh
  once it has landed. A change of its colors, textures or parts alone is an `Item_ObjDescEvent`
  (`0xF625`).

**How many.** A player is shown at most a number of phantoms at once (Empyrean: `[federation]
phasing_most`; the ACE mod: `PhasingMost`; 30 unless set), the nearest first. One the client holds
already counts as 5 meters nearer than it is, so that two about as far off never take turns, and the
one its player has selected never goes to make room. Each player's sight is brought up to date every
quarter second, a few players at a time.

### Where a phantom stands

A phantom stands at its place in its block, at its character's own height wherever this world has
something to stand on there, and never below this world's ground. Where that is is worked out once for
each state, and only for a phantom some client holds or is about to:

- **Outdoors**, at its `x` and `y`: at its own `z` when that is within 0.05 meters of this world's
  ground; else on what this world has under it within 10 meters down from its own height (a roof, a
  bridge, a ledge); else on this world's ground there. It is not shown while its place, at that height,
  is inside a room of one of this world's buildings; on a roof, it is.
- **In a building or a dungeon**, at its own `x`, `y` and `z`, in the room of this world that holds
  that place: its own cell, or one its own sees. Past a door of its room it is outdoors. Where no room
  of this world holds it, or this world has no such cell, it is not shown.
- **In a block this world has not loaded** nothing is worked out, and the world loads none for a
  phantom: it waits for a state once a player has brought the block in.
- **At a pace.** The world looks down for what phantoms stand on 1,000 times at once and then 1,000
  times a second, all of them together, each look one whatever it finds; a phantom on the ground needs
  none. With none left one stands at its own height for now, never more than 10 meters over this
  world's ground, and on what is there once it is looked for.

### How a phantom moves

**`Movement_SetObjectMovement`** (`0xF74C`) goes when a state changes its motion or begins an action,
in the air too (the client plays it once the phantom lands), but no sooner than a tenth of a second
after it left the ground (the client keeps the velocity it is given only once it has left the ground;
one sooner goes once that tenth of a second is past; a one-shot action in it, which the client plays
only on the ground, is dropped there, as it is of any player in the air). It
carries the state's commands in this world's own numbers; one the world's motion table does not have is
left out, a speed is brought within 6 either way, and a command at speed 0 is none. A gesture its world
played (a cast's, say) is its motion's forward command, which the client plays in its stance until the
next. Each phantom keeps its own sequence numbers, as any object does.

**Where the client has it.** The world keeps where the clients have the phantom: the place it last sent
(where it created it, slid it, put it or walked it to), carried on since by the motion it sent, at the
speed the client moves a body by that motion (walking 2.6 meters a second, the stride of the walk
itself, running 4, walking backwards 0.65 of a walk, stepping aside 1.25, each times its speed, the
whole no faster than 4 times the run rate; turning carries it nowhere), in the way the client has it
facing.

- **A turn** in its motion turns it, and the way it goes with it, as the client turns it (as fast as
  its motion table's turn turns a body that already moves, in its stance or any, else as its turning in
  place, times the turn's speed, a turn to the left the other way; 1.5 radians a second when this world
  cannot read the table), so that while it moves and turns it goes along an arc.
- **Up a slope** it goes slower across the ground: the client keeps a body on the ground by taking off
  the part of each step that goes into it (straight up the slope, the speed across is the level speed
  times the square of how much the ground's face points up); down a slope or along it, as on the level.
  The world reads the slope from this world's land under the phantom's place, and takes anything else
  it stands on (a roof, a bridge) as level.
- **On ground too steep to walk** here (as steep as the surface the world finds it standing on, or this
  world's land under it, rises), where the client moves no body by its motion, its motion carries it
  nowhere: each place it comes to slides it there (0.05 meters or more, as just stopped, below),
  however it moves, and it is never walked.

**Where its character is by now.** A state's place is where its character stood its `age` before its
world sent it ([02](02-link-protocol.md) section 11), and older again by the time it is used here; and a
phantom's motion is shown here as late as the state that began it came (that state's age: the motion's
lag; none when the world never saw its motion begin). So while its motion moves it on the ground
outdoors, on ground a body walks (not in the air, nor a jump or a landing), the world takes the new
place as where its character is by now, as late as its motion is shown: the state's place carried on by
its motion, at the speed and over the ground as above and along the arc its turn carries it on, facing
as far round, for the state's age and the time since it came, less the motion's lag, never less than
nothing and 1.5 seconds at most, standing on what this world has there. It is carried on only as far as
a body walks that way: the world looks at the way every 2 meters, 8 places at most for one state (what is
farther on waits for the next), and stops at the last place before one where it shows the phantom nowhere, or the ground is too steep to walk, or a body would step higher or
lower than it steps (the edge of a roof or a bridge). A world that sends no age gives 0. That is the
place the world measures, slides and puts it to, sends to a client far off, and creates it at for the
first player shown it. So a correction keeps it as far behind its character as its motion is shown,
never ahead of that, and its stop, which comes as late as its start did, still lands it where its
character stopped. A stop and a landing are where their states say.

Every place a client is sent for a phantom is one its character was at or was going to, never one the
world only reckons its clients have it at, which may lie past a wall or an edge that has stopped it
there: a client puts a body it cannot glide to a place there at once, through whatever is in its way.

**A new place** on the ground is measured from where the clients have it:

- **Higher or lower than a body steps** (0.6 meters up, 1.5 down, each with 0.1 to spare), beyond what
  the steepest walkable slope rises (1.1256 meters a meter) across the ground from where its last state
  put it: a position that places it there at once (a new teleport stamp, so that the client does not
  glide it).
- **Its motion moving it** (walking, running, stepping aside or turning): nothing while it is on its
  way, the place within a meter of that way (while its motion turns it, the arc it goes along, before
  and after where the client has it) and from a meter ahead to a meter and half a second of its travel
  behind, measured along it, so that a place a little late never pulls it back (turning in place, it has
  no way: nothing within a meter); else a **`Movement_PositionEvent`** (`0xF748`) on the ground, over
  which the client glides it, or, farther across than 10 meters outdoors (5 indoors), one that places it
  there at once. On its way, it is sent its place, to glide to, all the same:
  - **when its clients would slow it.** A client carries another player's body on by itself 10 meters
    from the last position it was sent for it, 5 in a building or a dungeon, however the body went since;
    past that it slows it more and more, until it stands still at 50 meters (20). So the place goes once
    the clients have carried the phantom half that far and its motion would carry it past it before its
    next place comes, a second later (half a second in a building or a dungeon, where its world sends
    its states twice as often): about every second for one that runs, every third for one that walks,
    as any player's place goes;
  - **when it goes another way.** Its motion carries it the way the client has it facing, which only a
    turn in its motion turns. So the place of a state whose way is more than half a degree from that, its
    motion not turning it (its turn just ended, or it turned without one), goes, facing the new way,
    before its motion. While its motion turns it, none goes for its heading alone, which the turn carries,
    and the world keeps it facing as its turn turned it where the client has it, whatever way a late
    place faces.
- **Too far off to move**: a client moves nothing farther than 96 meters from its player (an object
  there stands still, whatever its motion, until it is sent a place, which puts it there), nor plays any
  motion there: a change of its motion sent then (a start, a stop, a gesture) plays only once it comes
  nearer, the whole of it, while it all but stands still (a run's start, a fraction of a second, before
  the run itself). So, while its motion moves it, each new place goes as a position on the ground to
  each player whose client has it within a meter of that or farther (by that place, by where its motion
  carried it, or as its last place had it), and to none other; the first place nearer than that goes
  too, and its motion carries it on from there: as a position, but to a client sent a change of its
  motion while it had it within a meter of that or farther, as its delete and its create there (and what
  it holds), since a create starts it in its motion at once, with nothing of the change to play; unless
  its player has it selected, which a delete would undo.
- Otherwise farther across than 10 meters outdoors (5 indoors): a position that places it there at once.
- **Just stopped** (a state that stops its motion, changes it or lands, and every state for 2 seconds
  after a stop or a landing): under 0.05 meters, a position only when its heading turned by more than
  half a degree, else nothing; farther, a position on the ground, never a walk (its stop carried it on
  to there).
- **Standing still** a while: under 0.05 meters as just stopped; up to a meter, a position on the
  ground; farther, with the new place within 90 degrees either side of the way it faces, the game's own
  move-to (`Movement_SetObjectMovement`, movement type 7, to the cell and the place): walking, or
  running when it must cover the gap faster than 3.5 meters a second since the place was last sent to
  the player's client (its create, a position or a walk), not since the last state, which may have come
  again just before (at the character's last run rate, else a rate fitted to that speed between 1 and
  4.5); arriving within 0.3 meters of the place, measured from the phantom's own place rather than from
  the edge of its body (a place on the ground lies a little below where a body stands, and a move-to
  measured from the body's edge to it never arrives), giving up past the gap and 5 meters more, and
  ending facing the character's heading, after a position on the ground where it stands when the walk
  would end past the 10 meters (5 indoors) its clients carry it from the last one; behind it, a position
  that places it there at once.

**A walk** ends when it arrives, when a later message of the phantom's motion cancels it (as it cancels
any move-to), or when its time is up: 3 seconds to turn, the gap at its speed, and a second to spare.
While it runs, a new place within 0.3 meters of where it walks to sends nothing (the walk ends facing
the newest heading), and any other place ends it with the phantom's motion first, unless that place is
walked to in turn: the new walk alone, which cancels the old as any move-to does. One whose time is up
with no other motion since is ended with the phantom's motion and a position at its place, facing its
heading; one it falls off during (a state in the air) is over, and its landing's motion ends it. These
walks are the phantoms' own: the move-to a world sends for its own players and creatures stays the
game's.

**A jump.** On a state that says the character left the ground: first a position that places it at the
place the state gives (where it left the ground), when the phantom is more than a meter from there; then
`Movement_SetObjectMovement` with its stance and forward `Ready`, and **`Movement_VectorUpdate`**
(`0xF74E`) with the velocity it left with: the client flies it as it flies any player's jump, and its own
fall brings it down. A tenth of a second later goes its own motion again (one that ran runs, with any
change since), which the client holds and plays the moment the phantom lands, so that it lands running as
a player does, however late its character's landing comes. A state that says it left the ground with no jump (a fall) brings nothing. While its
states say it is in the air, the world sends no position for it. On the first that says it stands again
goes `Movement_SetObjectMovement` with its motion, then a position on the ground at its place: the client
plays and glides neither in the air, but as soon as the phantom's own flight has brought it down. It is
placed there at once instead, after a `Movement_VectorUpdate` of no velocity, when that flight has more
than 0.3 seconds left or never comes down at that height (its character met something this world does not
have there, or a creature, which a phantom passes through); when its place is farther than a walk from
where that flight brings it down; or, when it fell with no jump, when its place is farther than a walk
from where the clients have it, or higher or lower than a body steps. Its flight brings it down where it
left the ground, carried by its velocity across for as long as a body that leaves the ground that fast
upward takes to come down to the height of its place, falling 9.8 meters a second faster each second.

### What it holds

Each item its world says it holds (`phase.held`, [02](02-link-protocol.md) section 11) whose setup this
world's files have is an object of its own the phantom holds, as the game shows any player's wielded
item: **`Item_CreateObject`** right after the phantom's (whose create lists it among its children), under
an id of the block [01](01-addresses-and-settings.md) section 4 keeps for held objects, parented to the
phantom at its holding place in its placement frame, at the phantom's place, with its look (any other id
this world's files lack left out) and scale (brought within 0.1 to 5), as translucent as the more of its
own and the operator's choice, ethereal, ignoring collisions, lit and never falling. Its description
names only its name, a class, an icon and its type (misc), stuck and hidden from the interface: it shows
in no list, and a click on it passes to the world. An item any part of which would reach farther than 5.5
meters is not shown.

As what it holds changes, place by place: an item put away is deleted; one taken up is created; one drawn
as another object (a new setup, palette, scale, translucency or name) is deleted and created again under a
new id; one held another way, or the same object with the same look at another place, goes with
**`Item_ParentEvent`** (`0xF749`); one whose other changes changed (its palette's ranges, textures or
parts) with **`Item_ObjDescEvent`** (`0xF625`). Held items heard of before the phantom are kept for it.
Whenever the phantom is created afresh, what it holds is created after it, under new ids; a player who
comes to see it is sent them as the others have them.

### What a player can do

- **Nothing touches a phantom**, nor anything it holds. A request naming it or an item it holds (using
  it, using something on it, giving it something, attacking it or casting at it, trading with it,
  recruiting it to a fellowship, swearing to it) is answered as one naming an object the world has none
  of, as ACE answers it: a use ends a walk under way and is done, a gift fails and the item stays, a
  missile attack ends (`Combat_AttackDone`, `0x01A7`, with `ActionCancelled`, so that the client
  neither keeps its power bar nor repeats it), and a melee attack too unless one is already under way,
  which goes on; a cast asked for during another's windup waits its turn and then finds no target. At
  the request the player is told *That player is on another world.* Selecting it lets go of whatever the player had selected before, as selecting
  anything the world has no creature for does, and is answered as for a player at full health. All of
  this is for a player whose client holds the phantom: a request of anybody else's naming its id is the
  world's own, as for any id it has no object for, with no line, so that nobody learns who of other
  worlds stands near the players of this world. So is a squelch or a
  tell by its stand-in id (`Communication_ModifyCharacterSquelch`, `0x0058`; `Communication_TalkDirect`,
  `0x0032`) from a player who was never shown the phantom, while only phasing has given that id: once a
  name meets its character, the character gets an id of its own (section 8), and the one it was
  shown under stays guarded so.
- **Examining it** (`Item_Appraise`, `0x00C8`), by a player shown it, is answered with an appraisal (`Item_SetAppraiseInfo`,
  game event `0x00C9`) under its stand-in id, successful and with no creature profile, so that the client
  shows an item's page: titled with its character's name alone (`GearPlatingName`, string 52), its text
  two lines, *This player is on another world.* and *World:* followed by its world's name (`ShortDesc`,
  string 15). Above that text the page still shows the value and burden it does for any item it is told
  neither of (*Value: ???*, *Burden: Unknown*). What its world shares of it
  ([02](02-link-protocol.md) section 11) goes in properties that page never reads, each left out when its
  world shares none: its level (int 25), its gender (int 113), its title as the character's own title text
  (string 5), its heritage group by this world's own name for it (string 4, as a character's heritage
  group is named in this world's files) and its face, as the game keeps a character's (data ids 9, 10 and
  11, the textures of its eyes, nose and mouth, and 15, 16 and 17, the palettes of its hair, eyes and
  skin, as its world names them); never the heritage group's number (int 188), which an item's page reads
  as a requirement. A client that reads them may show them on a page of its own. Its character's player is
  told nothing. Examining an item it holds is answered the same way, for the phantom, under the item's id.
- **Talking to it is a tell.** A tell to a phantom, by its id or by its name, is a tell to its character on
  its world (section 1).
- **Hearing it.** Each local line its world sends goes, after the text rules ([04](04-text-rules.md)), to
  each player whose client holds the phantom and who stands within local hearing of it, as the world
  carries its own players' local speech (Empyrean and the ACE mod: within 96 meters; in a dungeon, within
  its block): a player never hears somebody they are not shown. It comes from the phantom, its stand-in id
  and its address, so that the name in the line is a link whose reply is a tell to the character:
  - said aloud, as **`Communication_HearSpeech`** (`0x02BB`), speech (chat type 2);
  - a text emote, as **`Communication_HearEmote`** (`0x01E0`);
  - a soul emote, as **`Communication_HearSoulEmote`** (`0x01E2`); its animation comes with the character's
    state, as any action.

  An Olthoi's name (heritage 12 or 13 in its details) ends in `&` in the first two, as in the lines of
  this world's own Olthoi players: by it a client shows what an Olthoi says to anybody else, and what
  anybody else says to an Olthoi, as what the speaker seems to do instead of its words.

### When something goes wrong

Phasing is an extra: the world comes first, and the rest of the network after it.

- **What another world sends** is within the bounds of [02](02-link-protocol.md) section 11 or left out,
  and brought within what a player can be before it is shown (above). A world takes states from the hub at
  no more than one and a half times the pace the hub keeps, and lines at a little over theirs; one over it
  is dropped. A look, details or held items never are.
- **How many it keeps.** A world keeps at most 2,500 characters of other worlds, all of them together:
  the hub hands it at most 2,000 ([05](05-hub.md) section 3), and one may come a moment before the one
  whose place it takes goes. Only a look makes room for one: what comes of a character whose look never
  came is left out, and so is a look past the 2,500th, which the log says at most once a minute.
- **Names.** A phantom that needs a stand-in id its character never had here spends its world's allowance
  of new names: 1,000 at once and then 1,000 an hour for each other world, apart from that of tells
  (section 8). One past it is not shown yet and is tried again every 5 seconds, and the log says so at
  most once a minute.
- **A fault in phasing** never reaches the world or the network: it is logged, every phantom goes, and
  phasing goes on by itself 10 seconds later. A third within an hour stops it until its operator types
  `dn admin phase on` or the server starts again; the log and `dn admin phase` say so.
- **A setting that cannot be served**, out of its range or of the wrong kind (a word for a number, a
  number for a block, which is written in quotes as `"0xA9B4"`), keeps phasing off and nothing else: the
  server starts, the network works, and the log and `dn admin phase` say which setting it is.
- **The log** says when phasing starts and which worlds it phases with, when they change, at most once a
  minute; never which character stands where, nor what anybody says.

### The commands

| typed | the world shows |
|---|---|
| `@dn phase` or `@dn phase on`, taking part | *You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.* |
| the same, standing in a landblock kept out or in a house | *Players of other worlds aren't shown here, and don't see or hear you here. Elsewhere you see and hear those who stand where you stand, and they you.* |
| the same, hidden by its own world (cloaked, disguised, invisible) | *While you are hidden, players of other worlds don't see or hear you, and you see them only where others of this world stand.* |
| the same, appearing offline | *You see and hear players of other worlds who stand where you stand, but while you appear offline they don't see or hear you.* |
| `@dn phase off` | *You no longer see or hear players of other worlds, and they no longer see or hear you.* |
| `@dn phase`, turned off | *You don't see or hear players of other worlds, and they don't see or hear you. Type @dn phase on to start.* |
| `@dn phase` or `@dn phase on`, the world not phasing | *This world doesn't show players of other worlds now. When it does, you will see and hear those who stand where you stand, and they you.* |
| the same, off the network | *Type @dn on to join the Dereth Network. Then you will see and hear players of other worlds who stand where you stand, and they you.* |
| the same, the hub away | *The hub is away just now. When it is back, you will see and hear players of other worlds who stand where you stand, and they you.* |
| `@dn`, on the network of a world that phases | after the status line, *You see players of other worlds where you stand, and they see you.* or *You don't see players of other worlds where you stand.*; in the three cases above, in the same order, *Players of other worlds aren't shown where you stand.*, *While you are hidden, players of other worlds don't see you.* or *You see players of other worlds where you stand; while you appear offline, they don't see you.* |

An operator (Sentinel and above, and the server console, as `dn admin phase`):

| typed | the world shows |
|---|---|
| `@dn admin phase` or `@dn admin phase on`, phasing | *Phasing is on, with coldeve, ember. 12 players of this world's seen there, 7 of theirs here (coldeve 5, ember 2).* |
| the same, no other world phasing | *Phasing is on. No other world phases with this one now.* |
| the same, no link | *Phasing is on. The hub is not connected, so no player of another world is shown.* |
| `@dn admin phase off`, and `@dn admin phase` after it | *Phasing is off, and stays off until you type @dn admin phase on.* |
| any, the settings not turning it on | *Phasing is off. To turn it on, set phasing = true under [federation] in empyrean.toml and start the server again.* (the ACE mod names its own setting and file) |
| any, a setting that cannot be served | *Phasing is off: federation.phasing_most 0 is not between 1 and 2000. Set that right in empyrean.toml and start the server again.* |
| any, just after a fault | *Phasing met a fault and goes on in a few seconds. The log says what it was.* |
| any but `on`, after three faults | *Phasing is off after several faults; the log says what they were. Type @dn admin phase on to turn it on again.* |
