# The Dereth Network launcher

The launcher gets you from "I have Asheron's Call" to "in the world I chose". It lists the worlds,
keeps your accounts (passwords only in the system's secret store), checks that your client and data
files suit a world before connecting, starts the client, and keeps itself and the Dereth client up
to date. It can also host a world with Empyrean and build one with Lyceum. A portal above the rail
turns the page to Asheron's Call 2: Auberean, its client; Yalain, a world on this computer; and
Athenaeum, its world builder.

One launcher serves both games. Dereth's release carries it with the Dereth client, and Auberean's
with the Auberean client and a small `launcher-defaults.json` that opens a first run in Auberean's
realm and keeps Auberean's client up to date ([RELEASING.md](RELEASING.md)). The other game's client
is downloaded the first time it is wanted. The window is titled Dereth Network, and its icon is the network's emblem; the game clients keep their own.

| Folder | What |
|---|---|
| this folder | the launcher: a Tauri app (`Cargo.toml`, `src/`, `tauri.conf.json`) with its page in plain HTML, CSS and JavaScript (`ui/`). A workspace of its own |
| [`crates/launch/`](crates/launch/) | `dereth-launch`, the launcher's logic, with no window and no operating system in it. A member of the main workspace |
| [`assets/`](assets/) | the background paintings and the two typefaces the page uses |

## What a release is

| System | The launcher | The client |
|---|---|---|
| Windows | a zip with `dereth.exe`; unzip it anywhere, no installer | `dereth-client.exe`, beside `dereth.exe` |
| macOS | `Dereth.app` | inside it, in `Contents/MacOS` |
| Linux | an AppImage | inside it, beside the launcher |

The plugin author's tool, `dereth-plugin`, comes with each one beside the client.

## Clients and data files

- **The Dereth client** comes in Dereth's package, beside the launcher, and is copied to the
  components folder at the first start (`components/dereth/<version>`, with the plugin tool, MoltenVK
  and any `UserPreferences.ini` beside it). It runs from there: an update replaces the launcher's
  whole bundle on macOS and Linux. It's updated from its game's own releases, apart from the
  launcher. A launcher built from the repository uses the workspace's build instead, `target/release/dereth-client` (then `test-release`, then `debug`); `DERETH_CLIENT` names
  another.
- **The retail client** (Windows only): you can point the launcher at one retail install, the
  folder holding `acclient.exe`. Choosing another replaces it. On macOS and Linux the launcher
  offers only the Dereth client.
- **Downloading the retail client.** With none chosen, the Library's Retail row also offers
  **Download**: acclient 00.00.11.6096's whole install, data files included, from the AC Community
  Preservation Project's archive (a 391 MB archive that unpacks to 1.3 GB, so 1.7 GB free at once;
  the launcher checks the room first). It goes into the launcher's library folder as
  `acclient-6096`, beside the data sets it downloads, so it never lands in a folder of yours: one of
  that name it didn't leave unfinished is left alone, and Download says so. The folder holds
  `.incomplete` until the install is in and checked, and is never read as an install before then.
  The archive is kept in the library's `downloads` until it is unpacked, so a download that stops
  goes on from where it stopped. Before it is used, its `acclient.exe` must be the 6096 build by its
  SHA-256 and every file of that build's manifest must match; anything else is removed and the
  Library says why. It is then the retail client, and its data files a Modern set, as a folder you
  chose would be; **Remove** forgets it and deletes nothing.
- **Data sets**, in the Library, come in two kinds, each with its own default:
  - **Modern**: `client_portal.dat`, `client_cell_1.dat` and `client_local_English.dat`, plus
    `client_highres.dat` when the folder has it.
  - **Classic**: `portal.dat` and `cell.dat` from an older install.

  A folder with only some of the files is refused, naming what's missing. A folder with both kinds
  is two sets. Adding the retail install adds its data files too.

On a world's page you choose **Dereth** or **Retail**. The retail client plays with the data files
beside it. The Dereth client plays with a Modern set, which every world needs, and a Classic set:
required for an era before Throne of Destiny (the world is drawn from it), optional otherwise (it
adds the classic interface). A world that patches data files, or ships its own, gets a private copy
of the set that only the Dereth client can use. The retail client writes what a world sends into the
data files beside it, so the first time it plays a world that patches them, **Play** makes the world
its own copy of the install (1.4 GB), in `retail-copies` in the Library's folder. The world then plays
from its copy with `-rodat off`, and the install itself is never written.

The launcher starts the Dereth client with `--dat-dir` (the Modern set), `--classic-dat-dir`, and
`--era` and `--era-features` for a world that names its era, and `--heritages` for one whose status
lists them. Both clients get the account and
password as `-a <account> -v <password>`. The launcher shows and logs that command line with the
password replaced by `***`.

## The world list

Worlds has three sections: **Custom** (servers you added), **Online** (listed worlds that are up,
or not asked yet) and **Offline** (closed at first). A search shows every match. Each row shows the
world's name, emulator, era, rules and players. A world that says which month of the game it plays
shows that month (`The Iron Coast`, with `November 2002` under it); any other shows its era,
`End of Retail` unless the world says otherwise. Click a row to open it: its description, website,
Discord, emulator and version (`Empyrean | v0.1.2`), and its month, or its era and what it changes.
**PLAY** opens the world's page.

A server you add by hand needs a name, host, port, emulator and rules; its era is whatever it says
when asked.

## Join links

A host can send a friend one link: `https://dereth.network/join#host=...&port=...&name=...`. The
page offers **Open in Dereth** and **Get Dereth**. The world's details are after the `#`, which a
browser never sends, so the site never sees them. **Open in Dereth** opens the launcher's own
`dereth://join?...` link: Worlds opens with Add world filled in, and nothing happens until you
press Add. A link never connects, logs in or carries an account or password. Its host and port are
checked like a world added by hand, and its name is cut to 80 characters.

Only a release registers the `dereth://` scheme (in `HKEY_CURRENT_USER\Software\Classes\dereth`
on Windows, the desktop entry and `mimeapps.list` on Linux, `Info.plist` on macOS), so a build from
a checkout never takes it over.

## The interface

On first start the launcher asks which interface to play in: **Horizon** (chosen to begin with),
**Modern** or **Classic**. The answer is the default for every world, kept in the launcher's
state and changed under the Library's **Settings**. Each world starts in the default until you
change the interface in game there; the client keeps that choice for that world alone, under
`[WorldInterface]` in its `UserPreferences.ini`, and the world opens in it from then on. A world
kept in Classic starts in the default when there are no Classic data files, and the game says so.

An earlier launcher wrote its answer as `Interface=<name>` under `[UI]` in the client's
preferences; a launcher whose state has no default takes that one, so it does not ask again. The
file is the one the client reads: in `DERETH_SETTINGS_DIR` if set, else a `UserPreferences.ini`
beside the client, else the client's settings folder.

## A pad

On Windows the launcher can be driven with a pad while its window is in front:

| On the pad | On the page |
|---|---|
| d-pad or left stick | moves the focus that way |
| A (Cross) | presses the focused control; Enter in a text box; the next choice on a list |
| B (Circle) | steps back: closes a row or form, leaves a world's page, or goes back to Play |
| shoulder buttons | the rail's pages in turn: Play, Worlds, Accounts, Plugins, Empyrean, Lyceum and Library |
| right stick | scrolls the list under the focus |
| left and right on a list | its previous and next choice |

Moving the pointer hides the pad's focus again. macOS and Linux read no pad yet.

## Discord

While a game the launcher started is running, Discord shows **Playing Dereth Network** on your
profile, with the world's name, the client (`Dereth` or `Retail client`), the era and the time
played. With several games running it shows the last one started. It never names the character
or the account.

It works with both clients on every world: the launcher talks to the Discord app on the same
computer, with nothing to sign in to. If Discord isn't running nothing happens, and the launcher
looks again every 10 seconds. The Library's **Show what I'm playing on Discord** turns it off.
`DERETH_DISCORD_APPLICATION_ID` names another Discord application, and
`DERETH_DISCORD_LARGE_IMAGE` a picture from its art.

## Where things are

| What | Where |
|---|---|
| settings: `launcher-state.json` (the library, accounts, favorites, recent worlds), and Auberean's realm's own in `auberean-state.json` beside it (its Library, the worlds added for it and everything played there), which a launcher from before the realm never reads or writes | `%APPDATA%\Dereth\launcher` on Windows, `~/Library/Application Support/Dereth/launcher` on macOS, `$XDG_CONFIG_HOME/dereth/launcher` (`~/.config`) on Linux |
| data: private copies of data files, the web view's cache, the world list | `%LOCALAPPDATA%\Dereth\launcher` on Windows, the settings folder on macOS, `$XDG_DATA_HOME/dereth/launcher` (`~/.local/share`) on Linux |
| both, in one folder of your choosing | `DERETH_STATE_DIR` |
| passwords | Windows Credential Manager, the macOS login Keychain, or the Linux desktop's keyring (Secret Service), one entry per account per world: `dereth:world/<slug>/<account>`. With no keyring, the passwords earlier launchers made up for Asheron's Call 2 accounts are in the data folder's `auberean/secrets.json`, readable by you alone, and still play those accounts; no launcher makes one now |

The launcher writes nothing outside its own `launcher` folders, but for one file beside the data folder,
`world-origins.toml`, which Lyceum and Empyrean's import tool use too: where on this computer the world is
that each of your worlds started from. Beside it are the lock those programs take in turn to write it
(`world-origins.toml.lock`) and, when somebody spoiled it by hand, the file as it was
(`world-origins.toml.bad`).

**The world list** is the Dereth Network hub's (`https://hub.dereth.network/v1/servers`). The hub
imports the community list (`Servers.xml` from
[acresources/serverslist](https://github.com/acresources/serverslist)) daily and adds the worlds
registered with it. When the hub doesn't answer, the launcher reads the community list itself. It
fetches at most once a day (the refresh button fetches again) and keeps the copy as
`world-list.json`. `DERETH_SERVERS_LIST` names a `Servers.xml` to read instead, and
`DERETH_HUB_LIST` another hub's list.

**A world played through a relay** speaks another wire format than Dereth's. The launcher keeps
these in a table of its own, and lists them. Play starts `empyrean-relay`, which comes with Dereth
beside the client, on this computer's loopback address and starts the client towards it; the relay
goes when the client does. Otherwise the launcher only asks such a world whether it is up, as it asks any
world. Its count of players comes from the hub, which carries it beside its list: while someone plays
it, the relay asks the world how many are on and reports the answer.

**Asheron's Call 2 worlds not on the hub** (Icefire) have no list either. The launcher keeps them
in another table of its own and lists them in that game's realm, played directly by Auberean or the
retail client. It asks them whether they are up as it asks any world. Once the hub lists one
(of that game, under its name or at its address and port), the hub's row shows instead.

**A world's era and systems** come from its Empyrean status, else the launcher's table of worlds
that run a client of their own, else the end of retail. Every Asheron's Call 2 world plays the end
of retail.

**Whether a world is up**, first answer wins:

1. its Empyrean status document, if it has one;
2. the status ping on its game port, which also gives the player count, era, systems and server
   version, asked again every minute;
3. what the hub's list says, from the heartbeat every world on the Dereth Network sends (ACE worlds
   with the network's mod included), read about once a minute;
4. the server-tracker login, which ACE, GDLE and Empyrean all answer: up or down, with no player
   count.

A world with no count of its own takes the hub's, which may come from a player's Dereth client or
from TreeStats. The count grows dimmer as it ages, and hovering over it says where it came from and
how old it is.

On Windows and Linux, a button beside the version under the rail creates a desktop shortcut. On
Linux each start also writes the launcher's application entry (`network.dereth.dereth.desktop`
and its icon under `$XDG_DATA_HOME`), and the Dereth client window's hidden entry with the client's
own icon, so each window gets its name and icon.

## Plugins

The **Plugins** screen installs plugins for the Dereth client from plugin
sources, each a `plugins.json` at an `https://` address listing plugins at their latest release ([sources.md](../docs/plugins/sources.md)).
Dereth's own source is there from the start, with nothing installed; the player adds others by
their address, once they confirm it, and removes them. The screen has four sections that fold,
only the first open at first: the plugins installed; the ones the sources offer that are not
installed, each with its source, what it does and what it uses; the sources; and **Make Your Own**,
which makes a new plugin repository in an empty folder the author chooses, or adds a new plugin to
a plugin repository, as `dereth-plugin new` does
([`docs/plugins/guide/publishing.md`](../docs/plugins/guide/publishing.md)). A plugin's row
opens to everything known about it, and each plugin is installed by itself. A zip is kept only when it is the file its source lists and
its manifest says what its entry says; an id under `network.dereth.` installs only from Dereth's
source.

The launcher reads every source at every start, and again on **Refresh**, which says what is new. An installed plugin updates
only from its own source, to a newer release: by hand, or on its own as **Automatically update
plugins** says (none, all, or only Dereth's, the setting at first). A release that asks for a
permission or a web domain the installed one did not always waits for the player.
Installed also lists the plugins in **folders on this computer** (**Add Plugin Folder**, which
adds the folder chosen at once), marked **Local**; an open Local row's **Location** line has **Open**
and **Remove**, which deletes nothing. A folder is one plugin's own or a plugin repository, whose
plugins are the folders directly in it as `dereth-plugin` has them; any other is refused. Make Your
Own adds the folder it wrote in. They go to the client as they are on disk, never updated; one with an
installed plugin's id is loaded in its place, and the installed one keeps updating.
A folder Make Your Own wrote in also gets a copy of the `dereth-plugin` beside the launcher at its
root, with the `.gitignore` lines that keep it out of git; at every start the launcher makes each
such copy its own tool again, so an update reaches it. Its row says so when the copy could not be
written. A folder added any other way gets none, and one taken off the list keeps its copy.

Each such folder, then each installed plugin's zip, goes to the client with `--offer-plugins`, and
the client loads each the first time it sees it, until the player unticks it in the plugin panel. A source that cannot be read at start says so on its row, not in the notice. The
logic is `dereth-launch`'s `plugins` module; the files are under the launcher's data folder, in
`plugins` (`sources.json`, which also keeps the folders on this computer and those it keeps the
tool in, `installed.json`, a folder per plugin).

## Art packs

The Library's **Art packs** install art packs for the Dereth client's Remaster from art pack sources,
each an `art.json` at an `https://` address listing packs at their latest version
([`docs/art/sources.md`](../docs/art/sources.md)); making a pack is in
[`docs/art/README.md`](../docs/art/README.md). Dereth's own source,
`https://art.dereth.network/art.json`, is there from the start, with nothing installed; the player
adds others by their address, once they confirm it, and removes them. A pack's row opens to what it
is, who made it, its license and the data it was made for.

A source can also be a **GitHub repository** (`https://github.com/<owner>/<repo>`), marked so on its
row: its releases are one pack's versions. The newest release that is neither a draft nor a
pre-release and is tagged with a version (`v0.1.1`) is the pack's latest; its one `*.dat` asset is
the pack, `<file>.sha256` beside it gives the SHA-256 (which must agree with the digest GitHub gives
the asset, where it gives one), and its body describes it. Until it is installed the pack is listed as
`com.github.<owner>.<repo>`; installed, it takes the id and the name its manifest gives. The releases
are asked of GitHub's API at start and on **Refresh** only, with the tag of the last answer
(`If-None-Match`), so an unchanged answer costs nothing against GitHub's limit. Only the desktop
launcher reads these: a web page cannot fetch a release's files.

A pack runs to 2 GiB, so it is streamed to a file beside where it is kept, hashed as it comes, after
the launcher checks the disk has room. A download that stops part way goes on from where it stopped
the next time, when the host answers ranges. The file is kept only when its size and SHA-256 are
the ones its source lists and the pack inside names the id, the version and the content hash the
entry lists; an id under `network.dereth.` installs only from Dereth's source. An installed pack
updates only from its own source, to a higher version: by hand, or at start and on **Refresh**
while **Automatically update components** is on. Nothing is replaced or removed
while a Dereth client the launcher started is running.

The installed packs are kept in an order, and each is on or off. The client is given those that are
on with `--art-pack`, once each, the lowest first, and where two replace the same object, ground,
retail picture or lighting key, the higher one wins. A new pack goes to the top. Packs are the
player's, not a world's: every world the Dereth client plays draws them. The logic is
`dereth-launch`'s `art` module, over `dereth-art-catalog`; the files are under the launcher's data
folder, in `art` (`sources.json`, `installed.json` in the stack's order, `files.json`, a folder per
pack holding its `current.dat`).

**Add a pack file…**, under the installed packs, adds a packed pack from anywhere on this computer,
chosen with the system's file picker. The launcher reads its manifest as it reads a download's: a
file that is not a pack, names no id or version, or has an id under `network.dereth.` or one already
on the list is refused. It goes to the top, on, and moves and turns off like any other; its row says
**local** and gives its path. The launcher keeps the path, not a copy, so a pack rebuilt in
place is what the client gets at the next Play, and its manifest is read again at the next start. It
never updates, and Remove takes it off the list without deleting the file. A file that is gone shows
**File not found** and is left out of what the client is given. These packs are kept in
`files.json`, each with its place in the stack, so `installed.json` stays as earlier launchers read
and write it. In the demo page, `?art=files` starts with two such packs, one of them gone.

## Updates

At start a release asks GitHub's API for the repository's releases and picks the newest launcher
release: tagged `launcher-v<MAJOR>.<MINOR>.<PATCH>`, not a draft or pre-release, newest by version,
never by date. Every other product's releases are passed over, and GitHub's "latest" mark doesn't
matter. It also fetches its game's newer client from that game's own newest release, when it has a
client to replace. The repository is the one the build names (`DERETH_BUILD_SOURCE_URL` at compile time; a
fork's build names its own), else `https://github.com/dereth-network/dereth`. `DERETH_UPDATE_URL`
names a `latest.json` directly instead. If the check fails, the launcher logs it, says nothing and
tries again next start. A launcher built from the repository never checks.

**Drafts.** With a GitHub token in `DERETH_GITHUB_TOKEN`, every release is read with the token and
the newest of all is taken, drafts and pre-releases included; the footnote says **Drafts: on**.
That's for trying a release before it is published ([RELEASING.md](RELEASING.md), "Trying a
draft").

When the release's `latest.json` names a newer version, the launcher downloads this platform's file
in the background and checks its signature against the update key (`plugins.updater.pubkey` in
`tauri.conf.json`) before offering a restart. `latest.json` has a `url` and a minisign `signature`
per platform (`windows-x86_64`, `darwin-aarch64`, `linux-x86_64`); `cargo xtask
package dereth` makes both ([RELEASING.md](RELEASING.md)). On macOS and Linux the updater replaces
`Dereth.app` or the AppImage. On Windows the file is the release zip, which the launcher installs
itself: it unpacks it into `.dereth-update`, renames each file it replaces aside (`dereth.exe`
becomes `dereth.exe.dereth-old`), moves the new ones in and restarts. A failure part-way puts
everything back.

**The other programs.** At the same start, every program the player has downloaded (Empyrean,
Lyceum, Yalain, Athenaeum and the other game's client) is updated to its newest release the same
way, while the Library's **Automatically update components** is on, as it is to
begin with. Off, each waits for its **Update to <version>**; the client the package came with is
updated either way. A program is never replaced while it runs, whoever started it: the launcher
looks for any process running a program from its folder in the components folder, and fetches the
update once there is none, or at the next start. A hosted world runs its own copy of its server
and updates that itself. Each download is checked against its release's `SHA256SUMS`, and a failure
leaves the version in use as it was. The top right of the page shows each one's download, its wait,
and that it is ready or could not update.

On Windows the page is drawn by the Microsoft Edge WebView2 runtime, which Windows 11 includes and
nearly every Windows 10 has. If it's missing, the launcher says so and links the download.

## Hosting a world: Empyrean

The rail has **Play**, **Worlds**, **Accounts** and **Plugins**; then
**Empyrean** and **Lyceum**; then the **Library**. Most players never open the middle two, so neither program comes
with the launcher.

**Getting them.** Each page shows the newest version and offers **Download**, then **Update to
<version>** when a newer one is out (which the launcher takes itself at its next start, unless
that's turned off: [Updates](#updates)), and **Remove**. The launcher asks GitHub when either page opens
(at most every ten minutes) for the newest release tagged `empyrean-v<version>` or
`lyceum-v<version>`. It downloads this system's file and the release's `SHA256SUMS`, and checks one
against the other before unpacking. Offline, or while GitHub is limiting requests, the page says so
and offers **Try again**. Removing a program keeps your worlds.

A development build (one release packaging didn't make) uses the newest `empyrean-server` and
`lyceum-editor` beside the launcher or in its checkout's `target/release`, `target/test-release` or
`target/debug`, and shows `(Local Build)`. Its worlds run that build and never update from a
release. `cargo run -- --downloads` makes it download the programs as a release does.

New Dereth (its era for a hosted or added world, the Library's New Dereth data set, and its world
under Lyceum's **Official Worlds**) is offered in every build; starting the launcher with
`DERETH_NEW_DERETH=0` hides it. A world that plays New Dereth already keeps playing it, on the data
set built for it.

**New world** asks for a name, the month of the game it plays (below), a port no other world uses,
and two switches, both on to begin with: **Automatically create accounts** and **Allow other
players**. Each world's row
shows its state, Empyrean version, players online and uptime
(`Running · Empyrean v0.3.3 · 2 online · up 1 h 4 min`). A world's page has **Start**, **Stop**
(which saves first), **Play** and **Settings**, and four sections:

- **Connect:** its local and public addresses with **Copy**, whether friends elsewhere can reach it,
  **Check from outside**, and **Copy link** for its join link.
- **Console:** its log, with a search box and **Save log**, and, while it runs, a command line: a
  console command, **Add account...**, **Message everyone...**, **Save** or **Shut down in 5
  minutes** (which **Cancel shutdown** stops).
- **Lyceum:** the world base (the ACE world release its database came from, such as `ACE End of
  Retail v0.9.295`) and what it runs, `Unmodified.` or a Lyceum world and its version. From here
  you can publish a Lyceum world to it, publish the latest version, or restore the world base. The
  world must be stopped.
- **Advanced:** **Check for Updates**, **Open world folder**, **Run via System Service** (so it
  keeps running with the launcher closed), **List on the Dereth Network**, and **Delete World**.

**Settings** edits the parts of `empyrean.toml` that matter:

| Section | What |
|---|---|
| World | name, era, month and the way to move it to another (below), data set, world base, the character screen's welcome, and port (the world takes the one after it too). A month between the eras' own decides its era and its data set, so neither is asked. Launch needs the 1999 pair, Infiltration a Classic set, the end of retail a Modern one. Each era has its own world base (`world.pack`, `world.pack.infiltration`, `world.pack.launch`), which **Get world database** downloads |
| Players | the two switches, player limits overall and per IP address, and the shutdown warning |
| Era systems | each of the era's systems, or the month's; **Use defaults for** puts them back |
| Websocket | for browser players: on or off, a TLS proxy or a certificate and key, the address, the pages allowed to connect (`https://play.dereth.network` to begin with) and the public address |
| Dereth Network | on or off, the world's slug, and its key, pasted in and kept in `network.key`, never logged |
| Lyceum world | what it plays, and the overlay's patching rates |
| Advanced | the log level |

The launcher reads a world's player count from its status endpoint on `127.0.0.1`, on a port it
picks from 9100 up and never shows. Settings keeps every other key and comment in the file, and
**Open empyrean.toml** opens it for the rest. A world reads its settings when it starts. Closing the
launcher asks to stop the worlds it started.

**Import from ACE...**, beside **Your world servers**, makes a new world of an ACE server: its
accounts, characters, items, houses and allegiances, its world with the operator's changes, and its
settings. Choose ACE's folder, whose `Config.js` names its databases, or dumps of the three
databases. **Check** reads it all and says what moves, what stays behind and what needs your OK, with
nothing made. Then the world gets a name and a port, and its page says how far it is. ACE is only
read. An import that fails or is canceled leaves no world, and importing again makes another one. It
is the work of the world's own `empyrean-import ace`. Such a world keeps its era and the world it came
with: no release is put in, and Lyceum worlds are published to other worlds.

**Any month of the game.** A world plays one month of `empyrean-world`, from the launch in 1999 to
the end in 2014, and can be moved on to a later one. **New world** has a button for each of four
eras (Launch, Dark Majesty, Throne of Destiny and End of Retail) and under them a slider over that
era's months, an arrow at each end, stepping over the months that aren't finished. Making a month is
the world's own Empyrean's work ([MONTHS.md](../empyrean/MONTHS.md)): the page says what has to be
downloaded and the room it takes before you press **Make world**, says each step as it goes, one bar
over all its downloads, with **Cancel** beside it, and the launcher keeps what it downloaded for the
next month. **Get world database** goes on with a new world's making that was stopped. While the
months can't be read (offline, or GitHub's limit), the form says why and offers the eras' own
worlds.

**Move to another month**, in a world's Settings, has the same slider and asks once before it
starts. A move needs the world stopped. The characters are copied to `backups` first and checked
against the new month, and players are sent only the data files that changed. Once a world has
characters it never goes back to an earlier month or era. When a new release changes the month a
world plays, its page offers it, and taking it makes the month again; nothing changes by itself. For
scripts, each of these answers with a line of JSON:

```sh
dereth --hosted-month list                          # every month, its era, and whether it is written
dereth --hosted-month needs 2001-06-chains-of-command
dereth --hosted-month create 2001-06-chains-of-command "My world" 9000
dereth --hosted-month moves <world id>              # the months a world can be moved to
dereth --hosted-month move 2001-07-lost-in-the-new-horizon <world id>
```

To try a release that isn't published, set `DERETH_WORLD_RELEASES` to a folder holding it
(`<tag>/manifest.json` and its packs) and `DERETH_WORLD_REPOSITORY` to a copy of the world
repository it was made from.

**Can friends reach it?** The launcher asks the router over UPnP for its outside address and which
computer it forwards each game port to; it changes nothing on the router. Friends elsewhere need the
router to forward the game port and the one after it (UDP) to this computer. An internet provider
that shares one address among many homes (a private or `100.64.0.0/10` outside address) keeps them
out. **Check from outside** settles it: the Dereth Network's hub tries the address the request came
from at the world's port and says whether it reached the world. The hub allows a few checks an
hour from one address.

**Other worlds on this computer.** The page also lists Empyrean, ACE and GDLE servers already
running that the launcher didn't start, with their status, log and folders:

| Server | Configuration | Log |
|---|---|---|
| Empyrean | `--config <file>`, else `empyrean.toml` where it was started, else beside `empyrean-server` | the newest `.log` beside the configuration or program, or in a `logs` folder there; or its admin channel |
| ACE | `Config.js` where it was started, else beside the program | the file `log4net.config` names, else `ACE_Log.txt` beside the program |
| GDLE | `-c` or `--config <file>`, else `server.cfg`, else `debug_server.cfg`, where it was started | the file `GDLELogging.conf` names, else `server.log` |

For an Empyrean, the launcher reads `admin-channel.json` in its folder to stream its log, send
console commands and stop it cleanly. For a Windows service, **Let the launcher start and stop this
service** asks once for administrator permission; a `systemctl --user` service is started and
stopped directly, and for a system service the page shows the command. An Empyrean seen running
from a folder is remembered, so **Start** can run it again.

## Building a world: Lyceum

Lyceum's page lists **Your Worlds** (in the Lyceum folder in your Documents; **Open Folder** shows
it) and **Other Worlds** (others Lyceum or the launcher opened). A world in an older format gets
**Upgrade**, which brings it up to date and keeps a backup. Each world has the ways to edit it:

- **Edit Content** opens its creatures, items, quests and where they are, month by month
  (`lyceum-editor --months`). A world without months or updates of its own doesn't have it.
- **Edit Land & Dungeons** opens its ground, buildings and dungeons
  ([how to change them](../lyceum/README.md#edit-land--dungeons)). Dereth's own months don't have it.

Click a world's row for more. **A world that starts from a month**, or has Dereth's months, has
**Delete** (below) and:

- **Host This** makes a world you host from it. For one that starts from a month it offers your newest
  update, such as **First Update**. Your changes are there; the month you started from stays as it was.

**Any other world** shows its era, when it was last saved and what it changes, and has:

- **Export For** Empyrean, ACE or GDLE writes the world for that server (`lyceum export`) into a
  folder you choose.
- **Publish To** publishes it to one of your hosted worlds.
- **Delete** asks to confirm, then deletes the world's folder. It waits until Lyceum is closed. The
  worlds it was published to keep playing it.

**New World** asks for a name, a folder and what the world starts from, makes it and opens it:

- **A Month of Dereth:** the game as it was in the month you choose. The world holds only your own
  changes and reads the rest from Dereth's files in the Library (`worlds/releases`), which the form
  offers to download (`lyceum new --from`). Those files stay as long as they are needed; an update
  puts a newer release beside them.
- **New Dereth:** a copy of the official New Dereth.
- **Empty World:** End of Retail's or Infiltration's land, with nothing of yours on it yet.

**Open World** opens any world by its folder.

A world that somebody else made is its folder: put it with your own, or open it with **Open World**, and
it can be hosted as yours are. One that starts from a month also needs Dereth's months: press
**Download** on Dereth under **Official Worlds** first. To give somebody such a world of yours, give
them its folder. It has everything you changed, your land and dungeons included.

Who can play a world that starts from a month: Dereth clients, always; the retail client, only when it
starts from May 2014.

**Official Worlds** lists Dereth and New Dereth. **Download** on Dereth puts its newest release in the
Library, where **Edit Content** opens it; **Make Your Own** copies all of its months into a world of
yours. **Download** on New Dereth fetches that world's newest version from its public repository into your Lyceum folder and opens it, with no
git needed. A fetched world gets **Update**, which brings it to the newest version. It refuses,
naming the files, while you have changed any, so an update never throws away your own edits.
For now both take the repository's main branch; once a world's repository publishes releases, they
will take its newest release, as Yalain fetches its world.

**Publish To** builds the saved world with the `lyceum` command into the hosted world, which must be
stopped and plays it from then on. Close Lyceum first. Each publish that changes something gets
the next version number, and the world keeps the three newest. Players need the Dereth client,
which the world patches as it joins. A world with a content overlay (`world_overlay_path`) can't be
published to until the overlay is removed or built into its world database.

For scripts, with Lyceum closed, `dereth --publish-host <world-folder> <world.toml>
<lyceum-program>` publishes without a window and prints the result as JSON.

### Where hosting and building keep things

| What | Where |
|---|---|
| Empyrean and Lyceum as downloaded | `components/empyrean/<version>` and `components/lyceum/<version>` in the launcher's data folder, with `current.json` naming the version in use |
| Auberean, Yalain and Athenaeum as downloaded | `components/auberean/<version>`, `components/yalain/<version>` and `components/athenaeum/<version>` there, the same way |
| the Dereth client as downloaded (by a launcher from Auberean's release) | `components/dereth/<version>` there, the same way |
| the world on this computer (Auberean's realm) | `auberean/yalain.sqlite` (accounts and characters) and `auberean/yalain.log` (its log, the one before it as `yalain.log.old`) in the launcher's data folder |
| Athenaeum's worlds | `Athenaeum` in your Documents; the ones the launcher made or opened, in `athenaeum-worlds.json` in its data folder |
| what Auberean says as it plays | `auberean/auberean-<account>.log` in the launcher's data folder, written again at each start; when Auberean stops with an error as it starts, the page shows its last line |
| each world you host | `hosts/<id>` in the launcher's data folder: `empyrean.toml`, `auth.db` (accounts), `shard.db` (characters), `world.pack` and `world.pack.base` (the ACE release it came from), `server.log` and `server.log.old`, `server` (its own Empyrean, one path whatever release it runs; an older world's `runtime/<version>` moves there at its next start or update), `published/snapshot-<n>` (published Lyceum worlds), `months/<month>` (the month it plays: its world database and data files), `client-overlays` (the launcher's client's patches); a Yalain world's, in `hosts-auberean/<id>` beside it, where a launcher from before Auberean's realm never looks (one an earlier build made in `hosts` moves there at start while it is stopped and runs no system service): `yalain.toml`, `yalain.sqlite` (accounts and characters) and its update backups, its log, `server` (its own Yalain) and `server-previous` (the release its last update replaced, for Undo), and `published/snapshot-<n>` (published Athenaeum worlds) |
| backups | `auth.db.backup-update-v<old>-v<new>-<time>` and the same for `shard.db`, made before each update; the newest three are kept |
| the characters before a world was moved to a later month or era | `backups` in the world's folder |
| the game month by month, as downloaded | `worlds/empyrean-world` in the Library's folder, with the data files a month is made from in `captures` there |
| ACE's world release, as downloaded | Empyrean's cache: `%LOCALAPPDATA%\Empyrean\world-database`, `~/Library/Caches/Empyrean/world-database`, `$XDG_CACHE_HOME/empyrean/world-database` |
| a world running in the background | Windows: the service `dereth-<id>`; Linux: `~/.config/systemd/user/dereth-<id>.service`; macOS: `~/Library/LaunchAgents/dereth-<id>.plist` |
| other Empyrean worlds the launcher remembers, and their output | `local-worlds.json` and `local-logs/` in the launcher's data folder |
| Lyceum's worlds | `Lyceum` in your Documents unless you chose another folder |
| the Lyceum worlds opened last | `recent-worlds.toml` in Lyceum's settings folder (`Dereth/lyceum`), and `lyceum-worlds.json` in the launcher's data folder |

**Delete World** deletes the world's folder, its databases included.

## Asheron's Call 2: Auberean's realm

The two portals above the rail pick the game the page is about: Dereth's, or Auberean's. The page
opens in the one it last showed; a first run opens in the one its release names (Auberean's for the
launcher from Auberean's release). In Auberean's realm the rail's Empyrean and Lyceum are **Yalain**
and **Athenaeum**, and Plugins (Dereth's alone) folds away.

**The Library.** Nothing of Asheron's Call 2 comes with the launcher or is downloaded. The realm's
Library is Dereth's, with the game's own things in it:

- **Retail client** (Windows only): the folder that holds `AC2client.exe`, which plays with the
  data files beside it. **Verify** checks every file of the folder against the September 2013
  client's list of files (its data files and settings left out), **Change** points at another,
  **Remove** forgets it.
- **Auberean client:** its version and the folder it is in, with its update and Remove.
- **Data sets:** the `*.dat` files from an install: `portal.dat`, `cell_1.dat` and
  `local_English.dat`, with `highres.dat` when the folder has it. Each set shows its files'
  iterations, portal/cell/local/highres (`End of Retail 137/7/9/7`, what every client told the
  servers at the end; any other is `Older`). **+ Add data files** adds a folder; a folder with only
  some of the files is refused, naming what's missing. The first set is the default, the one
  Auberean, Yalain and Athenaeum are given unless another is chosen; **Set default** makes another
  the default, and **Remove** forgets one (its files stay). Adding the retail client adds its data
  files too.

Each file's header must say it is that file, written at the size it is (a copy cut short is
caught). The launcher keeps the Library in `auberean-state.json`, apart from Asheron's Call's; it
never copies or changes a file in it. With no set yet, Play, Yalain's and Athenaeum's pages offer
**Choose Your Asheron's Call 2 Folder**, which adds an install's retail client and data set at
once. A launcher that kept one install folder before takes it into the Library at its next start.

**The programs.** The launcher from Auberean's release has the Auberean client beside it. Yalain
and Athenaeum, and the Auberean client for a launcher from Dereth's release, are downloaded,
updated and removed as Empyrean and Lyceum are, each its own newest release (`auberean-v<version>`,
`yalain-v<version>`, `athenaeum-v<version>`), checked against the release's `SHA256SUMS`. The
Auberean client comes out of its release, which is the launcher with the client beside it (on
Linux the AppImage unpacks itself to give it up); Athenaeum's AppImage is kept as it is. A
client packaged beside the launcher is copied out as Dereth's is, and the package's own
`launcher-defaults.json` is kept in the data folder, so the game it named outlasts an update. In the
same way a launcher from Auberean's release offers the Dereth client on Play when it is first wanted, from the
newest `dereth-v<version>` release. A development build uses its checkout's builds, as for
Empyrean and Lyceum.

**Join links** name their game: `dereth://join?host=...&port=...&name=...&game=auberean` (and
the site's `https://dereth.network/join#...&game=auberean`) adds the world to Auberean's realm. A
link without `game` is Dereth's, as every link was before; a game this launcher does not know is
refused. Links the launcher writes name the game only for Auberean.

**Play** opens a world's page, a world you host as a listed one: Auberean is started with `--dats
<data set> --host <address> --port <port> --account <name> --glsticketdirect <password>`, the
retail client's own options. A world of Asheron's Call 2's asks, as Asheron's Call's do, for an
account and a password of your own, with the same field and **Save password securely** box; the
world makes the account the first time it logs in, with that password. The password goes to the
client, and is kept in the system's secret store only when the box is checked. **Accounts** shows
an Asheron's Call 2 account's saved password when you ask. The launcher logs the client's command
line with the password replaced by `***`.

The retail client plays from its install with `--rodat`, reading its data files only. A world that
writes into them, one that patches them or serves the admin library (its list row's
`dats.patches_over_wire` or `dats.admin_library`, or for a world you host, its `yalain.toml`),
offers **Create a private copy (3.7 GB)** on its page, as an Asheron's Call world offers a private
set: a copy of the whole install in `auberean-copies` in the Library's folder, made only when you
ask. The world then plays from its copy with `-rodat off`, and the install itself is never written.

**Yalain's page** hosts worlds as Empyrean's page does: **New World** (a name, a data set from the
Library, a port: the world takes it and the three after it, and the two switches), each world in
its own folder under `hosts-auberean/<id>` with its settings in `yalain.toml` (in `empyrean.toml`'s
form), **Start** (which fetches the world database its Yalain pins into your user cache the first time,
`yalain world fetch`), **Stop**, **Play**, **Settings**, its console and log. A world's page has
the same **Websocket** settings, and **Athenaeum** where Empyrean's has **Lyceum**: its world base (`Yalain v0.21.0`, the world
database its Yalain pins) and what it runs, `Unmodified.` or an Athenaeum world and its version;
**Publish Athenaeum World** with a picker of Athenaeum's worlds (or Other...), **Publish Latest**
once the world was saved since, and **Restore World Base**. Its Settings say `Plays the Athenaeum world <name> version <n>,
published <date>.` The world must be stopped. Its console has Empyrean's presets (**Message
everyone...** is `gamecast`). **Advanced** has **Check for Updates** as Empyrean's has, over
`yalain-v<version>` releases and the `upgrade` their `release.json` declares: a patch downloads by
itself, anything else waits for **Update to <version>**, and the download goes in at the next stop
or start: the store backed up (`yalain.sqlite.backup-update-v<old>-v<new>-<time>`, the newest three
kept), the world database the release pins fetched first when it pins another, then the program
replaced where it was, in `server`, the old one kept in `server-previous`. A release that cannot go in leaves the world on the one it ran.
**Undo last update** puts the previous program and the store from before the update back. A world
that finds its ports taken says so on its page. **Run via System Service** works as Empyrean's; on
Windows the service's account cannot read your user cache, so a Yalain world set to run as one
keeps its world database in its own folder (`world-database/<tag>`, which `[server]
world_database_path`, or for a published Athenaeum world `world_base_path`, names) from then on.

**Following the world database.** A Yalain world follows the world database's releases
(`yalain-world`), as an Empyrean world follows its era's world. The launcher checks every hour
while it is open, and a world running in the background checks too. A newer release is fetched
into your user cache and tried first: the world's Yalain checks it and compiles it against the
world's data set. It goes in at the next stop or start by being named in `yalain.toml` (`[server]
world_database` and `world_database_sha256`), and the world base then reads `World database
v0.46.0`. A world set to **Update by itself** (the default) counts down and restarts into it; with
that off, the release waits under **Advanced** for **Update to <tag>**. **Undo world update** goes
back to the release before. A release that needs a newer Yalain waits for Yalain's update. A world
that plays a published Athenaeum world or a world database of its own is left as it is. After
Yalain updates, a world serves the newer of the release it followed and the one the new Yalain
pins. Releases no hosted world serves or can go back to are removed from the cache.

Publishing copies the saved world's own files (`world.toml`, `world.lock` and its packs; not
`.playtest`, `build` or `characters`) into the next snapshot, `published/snapshot-<n>/world`,
fetches the world database release the world names in its `[base]` (if it names one), compiles the
copy against the world's data set as the server will (`yalain world compile`; a world that does
not compile is refused and the world keeps what it played), then points `[server]
world_database_path` at it. Each publish that changes something is the next version; the three
newest snapshots are kept, and the one the world plays always. The compile also builds the world's
overlay (its clearings and shop titles) in the snapshot, from its rows against the world's data
set; Yalain sends players what they lack of it as they log in, and a retail player needs the
world's patching on.

**Athenaeum's page** makes and opens worlds. **New world** makes one with `athenaeum new` in an
`Athenaeum` folder in your Documents and opens the editor on it; **Open World** opens one by its
folder. The editor is started with `<world> --dats <default data set>`, and finds Yalain and Auberean
beside itself. A world's row opens to when it was saved, what it changes, **Export For** and
**Publish To**, which publishes it to one of your Yalain worlds, and **Delete**.

**Export For** writes the world for a Yalain that serves it elsewhere, as a world database package,
in a folder you choose (that folder when it is empty or an earlier export, else `<world>-yalain` in
it): its `world.toml`, naming the release of the world database it lies over (the one it names, else
the one Yalain pins), `world.lock`, its packs and its `overlay` (its clearings and shop titles),
checked with `yalain world compile` against your default data set, which brings the overlay up to
the rows, and a `README.txt` saying how to serve it (`[server] world_database_path`) and which
release to fetch. It is ready to serve with no compile step; an operator whose data files differ
builds the overlay again with `yalain world compile`.

Started with `DERETH_SETTINGS_DIR` set, the launcher gives Auberean `AUBEREAN_SETTINGS_DIR` as a
folder `auberean` in it, so a trial run keeps away from the player's own settings.

## Building

```sh
cargo test -p dereth-launch        # the logic crate, from the repository root
cd launcher
cargo run                          # the launcher, in a native window
cargo run -- --downloads           # the same, downloading the servers and builders as a release does
cargo test                         # the app's own tests
cargo tauri build                  # the release build (`cargo install tauri-cli --version ^2 --locked`)
```

The Tauri app is kept out of the main workspace, so nothing there needs a web view or, on Linux,
WebKitGTK. There's no Node, npm or bundler: `ui/` is plain HTML, CSS and JavaScript, embedded at
build time. `build.rs` copies the paintings, emblems and typefaces from `assets/` into `ui/assets`
(ignored by git), and the launcher's own icon, the network's emblem, from `assets/icon` into
`icons/`: a 256-pixel PNG, the Windows icon (16 to 256 pixels) and the macOS `Network.icns` (16 to
1024), which only `tauri.macos.conf.json` names. All three are drawn down from the emblem's layered
source, `assets/Network.icon`, which a macOS build also compiles with Xcode's `actool` into the
`Assets.car` macOS 26 draws the icon from.

On Windows `cargo tauri build` leaves `target/release/dereth.exe`. On Linux it needs Tauri's build
dependencies (WebKitGTK 4.1 and friends). A release, with the client inside, is built by
`cargo xtask package dereth` ([RELEASING.md](RELEASING.md)).

### The page in a browser

The page also runs in a browser against demo data (`ui/demo.js`), which is how its screenshots are
taken:

```sh
cd launcher && cargo build          # once, to copy the art into ui/assets
cd ui && python3 -m http.server 8765 --bind 127.0.0.1    # then open http://127.0.0.1:8765/
```

A hash opens a screen directly, such as `#worlds`, `#world=eulmore`, `#library`, `#server=running`
or `#make=open`; `?dev=1` shows a development build. The full list is at the top of `demoJump` in
`ui/app.js`. The window opens at, and can't be made smaller than, 1100 by 700.

### The look

What you press is pixel art: the rail, the buttons and the PLAY plate are pixel-grid SVG frames.
What holds or shows something is quiet: dark glass panels with a thin gold line, plain wells for
inputs, and a dot with words for a world's status. The paintings are scaled with
`image-rendering: pixelated`. Text is Cinzel for display and EB Garamond to read.
