# The manifest: `plugin.toml`

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A package is a folder (or a zip of one) with `plugin.toml` at its root, its Lua files and its data
files. The manifest names the plugin and says what it needs.

```toml
id = "example.xpmeter"            # lowercase reverse-DNS; unique
name = "XP Meter"                 # shown to the player
version = "1.2.0"                 # SemVer 2
api = "0.1"                       # the newest API version whose items it uses
game = "dereth"                   # optional: the game it is for; dereth when absent
entry = "main.lua"                # optional; main.lua when absent
description = "..."               # optional
authors = ["..."]                 # optional
license = "MIT"                   # optional
homepage = "https://..."          # optional

[permissions]                     # optional: requested permissions, each with its reason
"chat.filter" = "Hides the lines you pick."

[capabilities]                    # optional
required = ["ui.window"]          # not loaded without these
optional = ["ui.hud", "audio.play"]   # checked at run time with host.has()

contexts = ["world"]              # optional: where it is active; world, pregame, chargen
replaces = ["example.oldname"]   # optional: ids this plugin takes the place of
ubscript = true                   # optional: a script written for UtilityBelt's scripting

[process]                         # optional (API 0.8): the plugin runs as a program of its own
command = ["python3", "-B", "main.py"]   # the program and its arguments, run in the package's folder
windows = ["py", "-3", "-B", "main.py"]  # optional: the same on Windows, where it differs
platforms = ["windows"]                   # optional: the systems it runs on; every one when absent

[hosts]                           # optional
exclude = ["dereth-headless"]     # hosts (by host.name) it does not run in

[net]                             # optional, with the net.http permission
domains = ["example.org"]         # the hosts its HTTPS requests may reach, and their subdomains

[[import]]                        # optional, any number up to 16: the player's files it offers to import
name = "Profiles"                 # what they are, as the player is shown it
from = ["%APPDATA%/OldTool/profiles", "~/OldTool/profiles"]  # where they may be; the first found
into = "profiles"                 # the folder in its data folder they are copied into
kinds = ["json"]                  # optional: the file extensions copied; every kind when absent
```

## Rules

- **Unknown keys are refused**, in the top level and in every table. A misspelt permission or
  capability must not be silently dropped. A repeated key is an error of the TOML itself.
- `id`: labels of lowercase letters, digits and `-`, each starting with a letter, separated by
  single dots, at least two labels, at most 128 bytes. An id whose first label is `dereth` is
  kept for the host itself (its plugin panel, its stores and its import folder are kept under
  `dereth.plugins`) and is refused by every host and every tool that reads a manifest. The prefix
  is kept for plugin ids only: it names no command, and a host names its own command and windows
  as it likes.
- `version`: `MAJOR.MINOR.PATCH` with no leading zeros, optionally followed by `-pre` and `+build`.
- `api`: `MAJOR.MINOR`, the newest API version whose items the plugin uses. A host runs a plugin
  when the majors are equal and the host's minor is at least the plugin's; a 1.x host reads a
  `0.N` as `1.0` ([API versions](#api-versions)). A host reads `game` and `api` before the rest of
  the manifest, and refuses a plugin it does not run for that alone. From 1.0, a plugin meets only
  the API it declares, and what it lists as optional
  ([what a plugin meets](#what-a-plugin-meets-the-api-it-declares)).
- `game`: the game the plugin is written for, `dereth` (Asheron's Call, played in Dereth) or
  `auberean` (Asheron's Call 2, played in Auberean); `dereth` when absent. A host runs only its
  own game's plugins: another game's is refused, and the player is told it is a plugin for that
  game ("it is a plugin for Auberean, not Dereth"). The types of the interface are the same for
  both; what a plugin reads, hears and asks of the game is its game's own.
- `entry`: a relative `/`-separated path inside the package, with no empty, `.` or `..` part, and
  the file must exist, except in a package with a `[process]` table, whose program is its entry. A
  `.lua` or `.luau` entry runs in the Lua engine; a `.wasm` entry is a compiled plugin
  ([wasm.md](wasm.md)). A host with no engine for the entry refuses the package with that reason.
- Every permission must be one of [permissions.md](permissions.md), and its value is the reason
  the player is shown when asked.
- Every capability under `required` must be one of the host capabilities in the
  [README](README.md). One under `optional` that the host does not know (a newer host's) is left
  out: the plugin loads, and `host.has` answers false for it.
- No capability's name begins `x-`: a manifest naming one, under either list, is refused, and the
  player is told which and why.
- `contexts`: a non-empty list of `world` (a character is in the world), `pregame` (the login
  and character screens, entering the world, after a disconnection) and `chargen` (the
  character creation screens); `["world"]` when absent. A plugin is active only while the
  session is in one of them ([events](events.md#where-a-plugin-runs)). A plugin that logs
  the player in names `pregame`, and `world` too if it does anything once there.
- `net.domains`: host names (dot-separated labels of letters, digits and `-`, at least two, none
  of them a number), each followed by `:port` when its requests go to a port other than 443;
  matched without case. An address is refused. See [peers.md](peers.md#https-net).
- `replaces`: the ids of plugins this one takes the place of, a plugin renamed to a new id. Each
  is an id as above, neither this plugin's own nor one kept for the client. Where the plugin has
  nothing of its own kept yet, a host gives it what the player had under the first of them that
  has it: each of its stores ([api.md](api.md)), opened from the replaced plugin's and kept under
  the new id from then on (the replaced one's is left as it was), and, for a plugin that comes
  with the client, being enabled.

- `ubscript`: `true` for a script written for UtilityBelt's scripting ([ubscript.md](ubscript.md)):
  its entry runs with UtilityBelt's script API as its globals, and is `index.lua` when the
  manifest names none.

- `process`: how to start the plugin as a program of its own, which reaches its host over a local
  socket ([remote.md](remote.md)). `command` is a non-empty list: the program and its arguments,
  run in the package's folder; a program named by a path is the file in that folder
  ([remote.md](remote.md#starting-a-plugin-from-its-package)). `windows` is the same on Windows, where it differs. `platforms`
  names the systems it runs on (`windows`, `macos`, `linux`), every one when absent; a host on
  another refuses it. A host starts one as it is enabled, and only from a folder: one the player
  names, or the folder the launcher unpacks a package it installed into. A host that starts no
  programs refuses the package.

- `import`: sets of the player's own files the plugin can use, such as another program's
  profiles, which Dereth's launcher offers to copy into the plugin's data folder. Each has a
  `name`, the folders they may be in (`from`: an absolute path, or one starting with
  `%APPDATA%`, `%LOCALAPPDATA%` or `~`, the player's home; no `..`), the folder in the data
  folder they go into (`into`) and, optionally, the extensions copied (`kinds`). The launcher
  shows an Import button for each whose folder is on the computer, with that folder, and copies
  only when the player presses it. It copies the folder's files and the folders in it, never
  moves, links or deletes one, and replaces a file already there only with a newer one. It
  follows no link and skips names that start with a dot.

**A script's folder.** A folder holding `index.lua` and no `plugin.toml` is a script written for
UtilityBelt's scripting, and a package: its manifest is the host's, the id `ubscript.<the
folder's name>` (lowercase, each run of other characters a `-`), the name the folder's, the entry
`index.lua`, active in the world, with no permission named and no capability needed
([ubscript.md](ubscript.md#installing-a-script)).

## The package

- Files are addressed by `/`-separated paths relative to the package root.
- A package may hold only text and data: `.lua`, `.luau`, `.toml`, `.json`, `.xml`, `.txt`, `.md`,
  `.png`, `.ttf`, `.otf`, `.wav` (sounds, [audio.md](audio.md)), the automation file formats
  `.utl`, `.nav`, `.met`, a compiled plugin's `.wasm` ([wasm.md](wasm.md)), and `.sig` (a file some
  older packages carry: kept as any other file, and read as no signature). No native code
  and no executables. A package with a `[process]` table may hold any file: it runs a program of
  its own anyway, and is never installed from a plugin source.
- At most 2,000 files and 64 MiB.
- `require("lib.util")` loads `lib/util.lua` (or `lib/util.luau`) from the package, once.

## API versions

The API version, `MAJOR.MINOR`, is the one number a plugin declares (`api` in its manifest, the
newest API version whose items it uses) and reads (`host.api`, and `host.info().api`). The WIT
package's version is the API version as WIT writes it: API `0.16` is `@0.16.0`. The message bytes
are the game's own protocol, named by `game`.

**Every Dereth client runs the same API.** The desktop, browser, headless and retail clients each
run plugins of API 0.16, and each says which capabilities it backs and how far
(`host.capabilities`, [the README](README.md#dereths-hosts)): a plugin reads that rather than
assuming.

### The promise

- **A minor only adds:** operations, events, actions, capabilities, permissions, fields of an
  event's data or an answer, UI node kinds and their properties, kinds of mark, optional manifest
  keys, and values of a set a plugin reads as open (a failure's name, a chat kind). It may also
  raise a limit a host guarantees, and close a security hole, which the change log says.
- **Only a major removes, renames or changes what something means:** an operation's parameters or
  its result, a value's meaning, what a plugin may do, a guaranteed limit, an order events arrive
  in, the manifest's required keys.
- **A deprecated item keeps working until the next major.** It is deprecated in a minor, with its
  replacement named, and works unchanged for the rest of that major; only a major removes it, and
  only one that was deprecated in a released minor before that major.
- **From 0.7 on, a minor only adds.** No 0.x minor from 0.7 on removes or changes anything.
- **1.0 holds everything 0.x did.** A host of 1.x reads a plugin's `api = "0.N"` as `1.0`, so a
  plugin written for any 0.x runs on every 1.x host.

### How versions meet

A host runs a plugin when, the plugin's `0.N` read as `1.0` on a 1.x host, the majors are equal
and the host's minor is at least the plugin's. Until 1.0 ships, the host's major is 0: a 0.x host
runs a plugin of `0.1` up to its own minor, and refuses a newer minor and any 1.x plugin, saying
why.

| the plugin declares | the host runs | what happens |
|---|---|---|
| `0.2` | `0.16` | it loads |
| `0.17` or `1.0` | `0.16` | it is refused: "it needs plugin API 1.0, and this host has 0.16" |
| `0.7`, `0.16` | `1.x` | it loads, read as `1.0` |
| `1.2` | `1.5` | it loads |
| `1.5` | `1.2` | it is refused: "it needs plugin API 1.5, and this host has 1.2" |
| `2.0` | `1.x` | it is refused for its version |

A host reads the manifest's `game` and `api` before anything else in it, and refuses a plugin it
does not run for that reason alone, naming the versions, whatever else the manifest holds: a newer
manifest may hold keys, capabilities or files this host does not know.

### What a plugin meets: the API it declares

From 1.0, a host holds a plugin to the API its manifest declares (a `0.N` read as `1.0`), as an
older host would show it. A plugin may use an operation, action, event or capability when the host
has it and either it is no newer than the plugin's `api`, or it belongs to a capability the
plugin's manifest lists (the capability of that name, one whose name it begins with before a dot,
or one that brings it as an event). Anything else:
- an operation or an action answers `unknown`;
- an event never reaches the plugin, and subscribing to it answers `unknown`;
- `host.has` answers false for the capability.

Fields of answers and of events' data, values of a set a plugin reads as open, frame facts and the
message stream are not held back: a field newer than the plugin's version may simply be absent on
an older host, so a plugin that reads one allows for nil.

Before 1.0 nothing is held back: a plugin written for any 0.x meets everything the host has, and
every item added in a 0.x is 1.0's. Each operation and event of the schema, each capability and
each action records the version that added it ([the reference](reference/operations.md)); one the
first released host (0.7) had is marked 0.7, whenever it came. To use something newer than its
`api` where the host has it, a plugin lists its capability as optional and checks `host.has`; to
use an addition to a capability with no name of its own, it raises its `api`.

### What each version added

In brief; [changes.md](changes.md) has each version's additions and changes in full.

| version | what it added |
|---|---|
| 0.7 | the first released API |
| 0.8 | windows of the plugin's own drawing (`ui.immediate`, `ui.immediate.textinput`) and the frame facts (`frame.facts`) |
| 0.9 | `commerce.vendor_changed`, and the actions `act.clear_selection`, `act.close_container` and `nav.release` |
| 0.10 | the character's contracts (`quests`, `quests.flags`), the shortcut bar (`toolbar`), the player's keys (`bindings`), picks in the world (`world.picks`), the camera (`ui.camera`), the world's light (`world.light`), drags (`ui.drag`), the game's pages (`retail_ui.open`, `retail_ui.close`), marks in batches, and training a skill |
| 0.11 | sounds (`audio.play`) |
| 0.12 | many lines of sight at once (`nav.sights`), and routes from elsewhere or to near a place |
| 0.13 | rays, straight walks, places to stand and what ground a place is on (`nav.ray`, `nav.walkable`, `nav.stand`, `nav.where`) |
| 0.14 | missile arcs and the rooms around a place (`nav.shot`, `nav.rooms`) |
| 0.15 | a forward or backward control held with a strafe, and the fellowship page |
| 0.16 | the questions put to the character (`social.question`, `social.answer`), the status board between plugins (`status`), and who changed the selection (`world.selection_changed`'s `source` and `plugin`) |
