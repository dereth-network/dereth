# Launcher changes

What each launcher release brings for the people who use it, a few lines each. A release's notes on
GitHub start with its section here, as **Highlights**, and follow it with **All changes**: the
subject of every commit since the previous release that changed the launcher.

Add a line under **Unreleased** when a change lands that a player would notice. Say what they see,
not how it was done. `cargo xtask release launcher <version>` turns Unreleased into the release's own
section, dated, and opens a new empty one in the same commit as the version.

## Unreleased

## 0.5.25 (2027-01-02)

- Retail is no longer offered for months the retail client can't join.
- The retail client can now play worlds that add to the game's files, from its own copy of the client.
- The Accounts page is now Sessions: see who is playing, watch or open their window, and send commands.
- Make a world of your own from any month of Dereth on the Lyceum page, change it and host it.
- Fixed New Dereth worlds not opening in Lyceum, and not publishing from it.
- Fixed changed land not reaching returning players when a New Dereth world was published again.
- Fixed game file downloads starting over, or giving up on a slow connection.
- See when a world you host was last backed up, and restore a backup.
- Mac: fixed a world you host showing up a second time under other servers.
- Import an ACE server, with its players and its world, into a new Empyrean world.

## 0.5.24 (2026-12-30)

- Undoing a world update now puts its data files back too.
- Fixed new Launch worlds not starting until the next check for updates.
- Host any month of the game, from Launch to the end of retail, and move a world on to a later one.
- The world list shows which month of the game a world plays.

## 0.5.23 (2026-12-24)

## 0.5.22 (2026-12-21)
- Launch worlds now need the Infiltration data set, which the Library offers.

## 0.5.21 (2026-12-16)

## 0.5.20 (2026-12-15)
- Plugins are no longer experimental.
- Plugins that run as programs can be installed from a source.
- Plugins can offer to import your files from other programs, such as profiles.
- The launcher can download the retail client.
- Retail starts with Dereth's plugins and fixes; choose which fixes on the Retail page.

## 0.5.18 (2026-12-07)

## 0.5.17 (2026-12-05)
- The launcher says when a newer New Dereth land is out, and asks hosts to rebuild.

## 0.5.16 (2026-12-04)
- Map places now follow each era's hosted world.
- A hosted world says when it follows a local folder of world releases.
- A New Dereth world can now run in the background on Windows.

## 0.5.15 (2026-12-03)
- New Dereth is now offered.
- Hosted New Dereth worlds take new world releases by themselves, with undo.
- Launch, Infiltration and end of retail worlds follow the AC1 world's releases; older worlds can move.
- New Dereth's Build says which data file is missing before it starts.
- Fixed Play failing for a New Dereth world you host.
- New Dereth's data set builds from its newest release; Lyceum isn't needed.
- The Library's New Dereth data set keeps only the files it uses.
- Worlds you host show their status and rules.
- Lyceum: a new New Dereth world starts as a copy of the official one.
- Hosted Yalain worlds follow world database releases.
- The Library offers to rebuild New Dereth's land when it changes, instead of downloading it.
- A GitHub token in the environment lets the launcher update to drafts.
- Fetching or updating an official world shows its progress, and updates take less time.

## 0.5.11 (2026-11-28)
- Worlds you host show their era while they're stopped.
- New Dereth can now be chosen as a world's era.
- Lyceum opens a New Dereth world, asking once for the folder of its land.
- A New Dereth world from Lyceum can be published to a world you host.
- Lyceum: fetch New Dereth's world from the launcher, and update it later.
- Library: build a New Dereth data set from your Asheron's Call 2 files.
- Library: opens on your data sets, with clients and art packs folded.
- Lyceum: build dungeons from AC2's kits when you have Asheron's Call 2's files.
- New Dereth worlds play the end-of-retail data files, chosen for you, and only with Dereth.
- Lyceum: a new world can start on New Dereth's land.

## 0.5.10 (2026-11-23)

## 0.5.9 (2026-11-23)
- Fixed the Navigator routing through destroyed portals on worlds you had joined before.

## 0.5.8 (2026-11-21)
- Fixed the world list cutting off a world's rules, such as Standard.

## 0.5.7 (2026-11-20)
- The Navigator knows the portals and towns of the era your world plays.
- Worlds you add yourself can be set to Launch, Infiltration or the end of retail, unless they say their own.
- The Asheron's Call 2 side no longer says it is in its infancy.
- Library: the Asheron's Call 2 art pack's ground no longer carries the heavy detail grain.
- Asheron's Call 2 worlds show and filter by their rules: Standard, KvK or FFA.
- Hosted Asheron's Call 2 worlds can now be KvK or FFA worlds.

## 0.5.6 (2026-11-17)
- Fixed the Asheron's Call 2 art pack's Build button staying greyed out.
- AC1999 now shows how many players are on.
- Worlds with no players now sort above worlds whose count is unknown.
- Fixed hosted worlds not being offered an update when a release before it was never published.

## 0.5.5 (2026-11-14)
- Library: make an Asheron's Call 2 art pack, creatures included, from your own data set.
- Asheron's Call 2: Play makes a world its own copy of the retail client when it needs one.
- Library: add an art pack from a file on this computer.

## 0.5.4 (2026-11-10)

## 0.5.3 (2026-11-09)
- Publishing an Athenaeum world now takes its clearings along.
- A hosted world can update itself, counting down for its players first.
- Fixed the world list scrolling roughly, and player counts showing over its headings.
- A world you host keeps its firewall permission when its server updates.
- An AC2 world that writes to the retail client's files can now be played from a private copy.
- Icefire, an Asheron's Call 2 server, is now in the world list.
- AC2 worlds no longer show their era as assumed.
- Components you've added now update themselves; there's a setting in the Library to turn it off.
- The Library can now install art packs, also from GitHub releases, and use several at once.
- The Library's sections now fold, and stay the way you left them.

## 0.5.2 (2026-11-07)
- AC1999 is listed and played through a relay.
- Every world can now show a player count, dimmer as it gets older.
- Launch worlds no longer offer the retail client, which can't play them.
- Launch is no longer marked experimental.

## 0.5.1 (2026-11-05)

- A hosted world can now be saved in the Launch era.
- Fixed the Play page offering no older data files for a world you host.
- AC1999 can be listed and played through a relay; off unless turned on.
- Fixed getting the world database for an Infiltration world on an older Empyrean.

## 0.5.0 (2026-11-05)

- A Yalain world's settings can turn on WebSocket connections.
- A Yalain world's update backups are now kept and trimmed with its own.
- The launcher now has its own releases and updates apart from the games.
- macOS: a running game now shows its own name and icon.
- Fixed the page covering the line at the bottom of the window.
