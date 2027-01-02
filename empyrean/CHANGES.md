# Empyrean changes

What each Empyrean release brings for server operators and players, a few lines each. A release's
notes on GitHub start with its section here, as **Highlights**, and follow it with **All
changes**: the subject of every commit since the previous release that changed the server or a
shared crate it is built from, grouped.

Add a line under **Unreleased** when a change lands that an operator or a player would notice. Say
what they see, not how it was done. `cargo xtask release empyrean <version>` turns Unreleased into
the release's own section, dated, and opens a new empty one in the same commit as the version (a
pre-release leaves it for the final release, and its notes show it as it is);
`cargo xtask release-notes empyrean` shows the notes the next release would get
([`RELEASING.md`](RELEASING.md)).

## Unreleased

## 0.7.1 (2027-01-02)

- Fixed a way for a modified client to freeze the server.
- Fixed the server slowing down as players visit more of the world.
- Hosting another month is now refused when a player's house is missing from it.
- Creatures carry weapons and shields as often as they did in retail.
- Host a world of your own that starts from any month of Dereth, with your own artwork in it.
- The retail client can play a world that starts from May 2014, your own artwork included.
- Fixed dyes, emblems and society heraldry being used up without changing the item.
- Players and accounts are backed up once a day.
- Move an ACE server to Empyrean with its accounts, characters and world.

## 0.7.0 (2026-12-30)

- Host any month of the game, from Launch to the end of retail.
- Fixed loot falling through the floor from monsters that leave no corpse.
- Fixed `verify-skill-credits` miscounting on worlds that aren't at the end of retail.
- Launch: fellowships share experience by level and end when their leader leaves.
- Players on linked worlds can now see and hear each other where they stand, when the world turns phasing on.
- Fixed players sometimes freezing on another player's screen after a portal.
- Armor, shields and weapons from loot now weigh what they did on retail.
- Fixed holiday Presents and stamped Silveran Ingots vanishing without giving anything.
- `@modifyskill` now says when the player doesn't have the skill.
- Hot spots now hurt or heal over their whole size, as on retail.
- Hot spots that dungeons were missing now hurt.
- Some dungeon creatures that never appeared now do.
- `publish_portals` now reaches every Dereth client, with no status address needed.
- Fixed two levers missing from the Virindi Edifice.
- Fixed dungeon doors that opened out of your sight still blocking the way.
- Fixed large experience rewards coming out a few points off.
- Fixed NPCs paying twice when used again while their question was open.
- Yes/no questions now close after 10 seconds, and offers of fellowship and allegiance after 15, as on retail.
- Plural names of items and kills now read as on retail.
- Arriving where a creature stands now puts you beside it.
- Fixed players who logged out in their own house coming back at their lifestone.
- Fixed players being pulled back over and over on uneven ramps and stairs.
- Fixed arrows and war spells flying over something that had just climbed a step.
- Scrolls now say which spell is on them and what it does, as on retail.
- Looking at armor with strong banes on it now shows its whole protection.
- Monsters in the wild no longer all face north when they appear.
- Fixed faction creatures ignoring enemies near them until attacked.
- Fixed monsters not casting at a target when another creature stood in between.
- Accepting a trade the other player has just changed now fails, as on retail.
- Fixed crafts and gems being refused until you logged in again after a question timed out behind another.
- New setting `first_on_server_per_character`: each character can do what only a server's first could.
- Fixed logins that never finished on a bad connection to a world with a very long record list.
- The log now says how large the backup before a database upgrade is, and when the disk is too full for it.

## 0.6.3 (2026-12-24)

- Stamina and Mana Drain I to III take 25%, as on retail.
- A target's drain resistance now counts after the spell's cap, as on retail.
- Destroyer Grievvers resist drains more, and Crystal Golems can be drained of health, as on retail.
- Fixed corpses and house storage losing their contents after nobody had been near for five minutes.
- Frore's cold blasts and palisade stakes hurt you once as you step in, not every second.
- Eighteen older weapons, Ashbane among them, now use their retail attack skill.

## 0.6.2 (2026-12-21)

- Launch worlds now run on the Infiltration (February 2005) data files.
- Fixed characters continuing to run on the server after a teleport or death.

## 0.6.1 (2026-12-16)

## 0.6.0 (2026-12-15)
- Items a world update removes are now replaced or refunded, with a note saying why.
- Launch worlds: a new character's first login opens the Welcome Letter.
- Server properties are stored only when you change them; `resetproperty` puts one back.
- Players using OpenAC can now log in.
- Fixed the ping clients measure to the server.
- Fixed long stalls after a packet from the server was lost.
- Fixed players dropping after the server could no longer resend a lost packet.
- Fixed a login just as a shutdown began holding the shutdown up for five minutes.
- Fixed doors, such as the Facility Hub's, that could not be used from one side.
- Fixed point-blank arrows sometimes flying through the monster they were shot at.

## 0.5.0 (2026-12-07)
- Fixed retail clients stopping after running 50 meters.
- Fixed level I spells playing a windup before the cast.
- @teledungeon skips dungeons this world's data doesn't have.
- Fixed players unable to change stance after dying while logging out and coming back.
- Fixed actions begun before logging out finishing after logging back in.
- Fixed NPCs finishing a hand-in on a character that logged out and back in.
- Fixed player killers getting stuck logging off after another was forced off.
- Fixed crashes when a player logs out in the middle of a fight.

## 0.4.4 (2026-12-05)
- Web players now download a world's update at the connection's speed.
- A world's update now keeps to its byte rate over UDP, and web players aren't held to it.
- Worlds with very large records, like New Dereth, now finish patching in the browser.
- Fixed a world that stopped saving after its disk filled for a moment.
- Fixed objects next to you sometimes missing after arriving somewhere quiet.

## 0.4.3 (2026-12-04)
- Fixed a world's own contracts never showing in the journal.
- Launch loot: a weapon's rolled attack and defense bonuses add to its own, in whole percents.
- A world's own skills, spells, experience, creature types and character creation now reach players from its release.
- Fetching a Dereth world takes its newest release.
- `fetch --world ac1999` is retired: Launch is empyrean-world's base.
- World releases now include each layer's world SQL, zipped.
- Fixed a world update failing when an older copy of its pack was cached.
- New Dereth worlds start much faster.
- Every world gets its data patches ready at start in seconds, not half a minute.

## 0.4.2 (2026-12-03)
- New Dereth servers take any land of the world's format, not one exact build.
- Character creation lists the world's own starting areas, not the land's.
- Fetching New Dereth's world gets its newest written patch, not the empty base.
- Fixed New Dereth worlds not starting unless published.
- Worlds play the systems retail had at their month, so Launch lacks the later ones.
- Servers refuse to start when a world change would move saved houses, either way.
- Fixed an item duplication through chests, and monsters losing track of players who log back in.
- Fixed players who built New Dereth's land being sent all of it after the land was rebuilt.
- A world release carries its land's recipe, so hosts build the land without the repository.
- Monsters move and turn more smoothly, as in retail.
- Monsters swing at retail's speed.
- New characters are spread over a starting town's spots, as in retail.
- Fixed dungeons a world brings back from AC1 not appearing on a hosted world.
- Fixed live world edits dropping a world's starting towns and the AC1 dungeons it brings back.
- Fetching a world now takes Dereth's own world releases by default.
- Worlds can define their own loot pools, spells and mutations, starting from ACE's as rows.
- New Dereth now uses the end-of-retail weapon skills, such as Heavy and Light Weapons.
- Fixed a crash when a character held a contract the world doesn't have.
- A change to a world pack's records, land edits or art now makes a new world release.
- Fixed the log filling with "Unable to find" lines for empty scenery on a converted land.
- Fixed land downloads stopping partway when a player's game is busy.
- Very large worlds now send their data manifest to Dereth in parts.
- Fixed new characters getting stuck in portal space when their start spot was blocked.
- A data patch too large to send now tells the player instead of leaving them waiting.
- Fixed small world data records being sent again at every login.
- World check can write every destination it tried, with its verdict, to a file.
- Fixed a world's own contracts never showing in the journal.
- Launch loot: a weapon's rolled attack and defense bonuses add to its own, in whole percents.

## 0.3.19 (2026-11-28)
- New era: New Dereth, on AC2's land from Leafcull 1, 498 P.Y.
- A world can carry its own rules in its pack; your [era] settings still win.
- World checks now catch chests and creatures whose loot type is missing.
- A world's drift can be settled for everything one layer changed, in one line.
- Reloading a running world's overlay now moves the things it places itself too.
- Infiltration and Launch worlds name their own era's towns on the map.
- Each later heritage is now an era setting, and Dereth clients are told which a world allows.
- New players download a world's custom land much faster.
- Launch: the death message names a lost item with its material, such as "Gold Gorget".
- Outdoor creatures spawn only where retail spawned them, never doubled at block edges.
- New Dereth's map names its towns for players patched by the server.

## 0.3.18 (2026-11-23)
- Launch: drudge casters move their arms when they cast, with ac1999's data patches.
- Portal and lifestone ties now confirm the way retail did.
- Dereth clients can ask what their items craft, and the chance of each.
- New characters start at a world's own starting areas, shown on the creation map.
- A world's overlay can list things it places itself, such as portals and where they lead.

## 0.3.17 (2026-11-21)
- Fixed a world's data patch falling back to the slow way when its offer arrived late.
- Relay: the character screen shows ac1999's news again.
- Falling now hurts as it did in retail, by your own jump.

## 0.3.16 (2026-11-20)
- Monsters that run at you now stop at their own reach instead of walking into you.
- Fixed arrows flying through monsters that rush at you.
- Fixed objects placed in caves under the land getting the land's cell.
- Published portal lists now include spawned portals, what each one requires, and towns.
- Fixed quest steps being lost when the item giving them deletes itself first.
- Fixed a use getting stuck when its object vanished on the way.
- Fixed old copies of the server staying in memory after each update on Windows.
- Launch: looted armor comes in more varied colors, and dinnerware drops in materials.
- Launch: corpses and chests list weapons and armor first, valuables last.
- `@emphelp commands` lists only commands that work here, each with a description.
- Developer inspection commands answer in chat, and commands that failed silently say why.
- `@smite` now says when its target is gone or already dead.
- Windows: Task Manager now names the server Empyrean.
- Assessing now shows what retail did, and many creatures have retail's armor.
- Players far apart outdoors now send each other far fewer updates.
- Players' positions move on the server between their reports, and players who stray through walls are put back, as retail's were.

## 0.3.15 (2026-11-17)
- Examining a player now always shows their Enlightenment.
- Fixed admin programs dropped after a few idle seconds on Windows, and ones that fall behind keeping their place.
- Fixed creatures that stand on towers and platforms over steep ground never appearing.
- Salvaging now says which items weren't suitable, and when it fails.
- Adding a friend now answers in retail's words.
- Healing with no stamina left now says you're too tired.
- Closing a trade no longer shows an extra error line.
- Training a skill no longer prints a line in chat.
- A melee attack that can't reach its target now gives up within a second or two.
- Fixed a way to send chat to every player past their chat settings.
- Fixed players getting stuck after arriving in an area just as it unloaded.
- Fixed wielded items meant to be destroyed on death surviving it.
- New limits on logins and new accounts from one address.
- Fixed items duplicated or lost when the server crashed right after a give, trade or purchase.
- Fixed accounts being able to create more characters than the slot limit.
- A creature or item that fails during its tick no longer stops the rest of the world.
- Fixed ways to duplicate or lose items through splitting, giving, trading and vendors.
- `@god` and `@ungod` work on a character of any era, not only the end of retail's.
- Fixed monster missiles hurting whoever the monster turned on instead of what they hit.
- Launcher-managed updates can now skip a release that was never published.

## 0.3.14 (2026-11-14)
- Fixed attacks, spells and items failing for seconds after jumping in place.
- Federation links now tell a proxy's refusal from the hub's.
- Worlds that publish their portals now also publish lifestones, shops and people.
- Launch worlds now accept players on the retail CD's 1999 data files.

## 0.3.13 (2026-11-10)
- Dereth players download a world's own data much faster.

## 0.3.12 (2026-11-09)
- Launch: missiles fly slower, or faster with Use Fast Missiles, and arc lower at long range.
- Launch: bows cost 2 stamina a shot, crossbows and atlatls 3, and throws go by weight.
- Launch: ac1999's data patches can now be served to Dereth players.
- Launch: a missile shot with very little skill can go wild.

## 0.3.11 (2026-11-07)
- Launch is no longer marked experimental.
- Relay: shooting from too far now says Out of Range in the chat.
- Relay: the character page shows an ac1999 character's heritage.
- Relay: the sky and calendar now follow the ac1999 world's clock.
- Launch: spells ask for the tapers of the player's own account.
- A world that hangs now stops itself after five minutes, so it can be restarted.
- Joining the Dereth Network with @dn on now turns on the room that carries Global.
- Launch: long shots lose accuracy near the limit of the weapon's range.
- Launch: enchantments last longer the higher their level.
- Launch: harm and drain spells on others reach less far, and portal spells are harder to cast.
- Launch: how far you throw depends on your Strength and the weapon's weight.
- Launch: Imperil Other can now be resisted.

## 0.3.10 (2026-11-05)
- New relay that lets Dereth play an ac1999 server.
- Fixed idle WebSocket connections shutting out browser players.
- Infiltration worlds now leave out what came after February 2005.

## 0.3.9 (2026-11-05)

- Fixed a crash wielding an item that requires a skill the character doesn't have.
- New experimental Launch era: the world and its rules as they were in November 1999.
- Launch: spells have the Charge and the world-wide spell economy of 1999.
- Launch: accounts hold five characters; `max_characters_per_account` changes that.
- Portal storms can now move players out of a crowded landblock, off by default.
- Fetch a world by its era, or build the Launch world from any ac1999 commit, with its own loot and recipes.
- A world will not start on another era's data files unless its operator allows it.
- macOS: Intel Macs are no longer supported; Apple silicon only.

## 0.3.8 (2026-11-02)

## 0.3.7 (2026-11-01)

## 0.3.6 (2026-10-28)

## 0.3.5 (2026-10-26)

- Playtest characters are now believable players of a chosen level and heritage, with loot gear.
- Playtest characters get gear slot by slot, better gear, starter gear and kits, previewed first.
- Playtest characters can hold augmentations, a summoning mastery, titles and quests; backups keep them.
- Playtest characters can be exported; the new import-character command brings them into another world.
- New console commands import a loot table into a running world and test-roll it.

## 0.3.4 (2026-10-24)

- New save-world console command saves everything without stopping the world.
- Programs on the same computer, like the launcher, can use the console.
- Fixed logging back in right after quitting.
- New console commands set up a playtest character from a template, backing it up first.
- A retail client joining a world with its own data is told to play it with Dereth.
- Houses added to a world after retail can be bought and used.
- An operator can publish the world's portal table, so clients can route through portals.

## 0.3.3 (2026-10-20)

- Worlds tell the Dereth Network their WebSocket address.
- New `@reload-dat-overlay`: the world reads its data overlay again and rebuilds landblocks, no restart.

## 0.3.2 (2026-10-15)

- Fixed players showing up in the wrong place after taking a portal.
- Same-world tells to offline Dereth Network players can now reach their Discord DMs.

## 0.3.1 (2026-10-13)

- A player may speak in the Global room, or a room of the world's own, from its Discord mirror with `/dn say`, as one of their linked characters: the line shows here marked `(Discord)`, under the room's own rules for that character, and lines said that way on other worlds show marked too.
- A tell to a linked character who is not playing reaches the player's Discord, unless squelches or the operator's blocks stop it.
- The world's own chat rooms (General, say) are mirrored into a Discord channel from the hub's operator page alone, and the room that carries the Global room is moved there too or in game with `@dn admin global`; `[federation] global_room` is read only until the hub keeps a room.
- A tell, a squelch or a friend added to a name shown with its `(Discord)` mark reaches the character itself.
- `@dn on` puts a character on the Dereth Network for anyone there to see online, tell and find in its directory, its profile kept up to date as it plays and leaving out what its "Allow others to see your ..." options hide; `@dn off` takes it off at once. The visible, reachable, listed, alts and worlds commands are gone.
- `@dn help` lists the commands, one line each.
- `@dn link` gives one link to open, which links the character to the player's Discord account with nothing to type.
- With one character on a world, `/dn say` in Discord speaks as it; with several, it asks which once and remembers.
- `@dn off` pauses a linked character's Discord link until `@dn on`, and "Forget me" on the site takes every linked character off the network.
- A linked character's friends may number 1,000 across the network, the friends panel showing 100, online first.

## 0.3.0 (2026-10-12)

- The Dereth Network: with `[federation]` on, players tell, befriend and chat with characters on other worlds, speak in the Global room with `/dng`, and link their characters to one Discord account (`/dn` lists the commands).
- A `[federation]` setting the world cannot serve stops start-up, saying which and why.

## 0.2.2 (2026-10-09)

- A character waiting to be deleted shows how long is left before it goes, where ACE always shows
  one second.
- Sharper icons in the title bar and the taskbar.
- Creatures and missiles meet the furniture of rooms and dungeons and the trees, rocks and other
  objects of the landscape, as on ACE: a monster stops at them or goes around, a missile that hits
  one is spent, and a monster that cannot see past one picks another attack.
- Objects the world database places stand where it records them wherever the cell dat's
  furniture, landblock objects and scenery alone would move them or keep them out. Those on a
  dais or a platform stay on it, where they used to sink to the floor below: the Town Network
  portals by a quarter of a metre. Those it records partly inside something else stay there too,
  where ACE moves them up to 4 m away or leaves them out: 25 portals are sent on their stone plinths
  and platforms rather than beside them (a client still steps a portal aside where its swirl does
  not fit the arch around it, as retail's does), and 86 objects ACE does not create are there: 61 large
  waterfalls, 21 hot, cold and putrid air effects and a volcano's heat, a pressure plate, a
  spirit, and the portal to Samsur in its dungeon.
- Rocks and other scenery that the landscape sets at a slight pitch stand at the angle they are
  drawn at, where ACE posed them up to 4.4 degrees off it: 11,961 large rock formations and 564
  smaller objects meet creatures and missiles where a player sees them.

## 0.2.0 (2026-10-05)

### Added

- **Eras:** an `[era]` profile chooses the era a world plays. The end of retail, the default, is
  unchanged. Infiltration (February 2005) plays by ClassicACE's rules: characters start outdoors
  in their chosen town with recalls enabled, the level cap is 126 with the three original
  heritages and the era's 36 skills, and combat, vitae, starter gear, the Welcome Letter, loot and
  magic items are the era's. Empyrean credits ClassicACE beside ACE.
- Empyrean runs on the February 2005 data files (`portal.dat` and `cell.dat`), checks a client's
  files against them, and turns away a client with the wrong set, saying why.
- `empyrean-import --era` builds a world pack for an era, and the server refuses a pack built for
  another; `empyrean-import fetch --world 16py` downloads ACE-World-16PY for Infiltration.
- A world's systems (trade, housing, apartments, tinkering, cantrips, spell research, chess,
  titles, contracts, luminance, aetheria, cloaks, trinkets) follow its era and can be set in
  `[era]`. The server refuses what the world lacks, and an item worn in a slot the world lacks
  goes to the pack at log-in.
- **Data overlays:** a world can serve its own changes to the data files as an overlay over a
  locked base set (`[dat_overlay]`), and patches Dereth clients to it; `empyrean-import
  dat-overlay` makes one from a world's data files and its base. Other clients are patched as
  before.
- `GET /status` and `GET /v1/world` report the world's era, its systems, its data files and the
  client versions it admits.
- **Status ping:** a launcher can ask a world on its game port, with no login and no web address,
  whether it is open, how many are on, its era and systems, the server software and the world's
  name. It is on by default; `[status] udp_ping = false` turns it off, and the section's rate
  limits bound how often one address may ask.
- Spell research: with `spell_research` on, a tested formula of components teaches and casts the
  spell it makes. A test is judged in order: an impossible formula, then a wrong target ("Incorrect
  target type"), then a formula that makes no spell, which is spoken and fizzles.
- The character screen carries a message from the world: `server.character_screen_message`, or
  "Welcome to <world name>!" when none is set.
- On Infiltration, experience keeps arriving at the level cap, up to 4,294,967,295.
- `swear_xp_cost` (on for Infiltration): after breaking from a patron, swearing again costs five
  percent of the next level's experience, between 100 and 5,000, a quarter more for each break.

### Changed

- On an era before the item auras, a weapon enchantment such as Swift Killer or Blood Drinker cast
  on yourself lands on your wielded weapon or caster, and fails with one message when you wield
  nothing it can take.
- Speech, emotes and local chat reach the players who know the speaker within range, as ACE sends
  them, instead of everyone in the nearby landblocks.
- On older data files, motion is sent and read in the numbering of the world's files, so a
  February 2005 logout plays its departure in full.
- On the February 2005 data files a new character's arms and hands are bare, as character
  creation dresses them.

### Fixed

- A beneficial spell cast on another player who is not a player killer lands again: every spell
  between two non-player-killers was refused with "... is not a player killer".
- On the February 2005 data files, start-up no longer logs the tables and records those files
  never had.

## 0.1.2 (2026-10-01)

- Swapping weapons in combat leaves you in the new weapon's combat mode: knuckles swapped for a
  wand leave magic mode, and a wand swapped for a bow leaves missile mode with the arrows in hand,
  instead of dropping to peace.

## 0.1.1 (2026-09-29)

- Each release carries fewer files, each with a label naming its system: the five server archives,
  `SHA256SUMS`, `MANIFEST.txt` and `release.json`. The source is GitHub's own source archives of the
  release's tag, which the notes and `NOTICE.txt` name.
- Only a pre-release version (such as `0.2.0-rc.1`) is published as a GitHub pre-release.
