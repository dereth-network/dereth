# Packages

**Provenance: design.** The plugin interface and plugin sources are Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

## A package

A package is a folder, or a zip of one, with `plugin.toml` at its root (see
[the manifest](manifest.md)), or a script written for UtilityBelt's scripting, its folder holding
`index.lua` and no manifest ([ubscript.md](ubscript.md)). A zip may instead hold one folder with everything in it, as an
archiver makes of a folder; that folder is then the root. A package holds at most 2,000 files and
64 MiB unpacked; a zip that says it unpacks past that is refused before it is unpacked. Only the
file types [the manifest](manifest.md#the-package) lists may be in it (text, Lua, TOML, JSON, XML,
image, font, sound, VTank profile and route files, a compiled plugin's WebAssembly
([wasm.md](wasm.md)), and `.sig`): no native code. A package loads by its manifest and its files
alone; no file in it is a signature the host reads, a `.sig` file included.

The desktop client lists its per-user plugins folder (folders and `.zip` files in it), the retail
client started from the launcher the same folder, the headless client `--plugins <folder or zip>` (a package, or a
folder of them), and the browser client the folders and zips the player added to the page and the
plugins installed there from sources ([where Dereth finds plugins](README.md#where-dereth-finds-plugins)).

## Its hash

A zip file's SHA-256 identifies the download: a plugin source lists it beside the zip's address,
and an author's tool writes it beside a zip it packs (`<zip>.sha256`, a `sha256sum` line). Packing
the same folder always gives the same bytes (files in path order, Deflate, no times), so a release
can be checked against its source by packing the source again.

## Installing from a source: the launcher

The launcher installs plugins for the Dereth client from plugin sources, on its Plugins page:
lists of plugins at their latest release, each one `plugins.json` at an `https://` address.

- **The sources.** Dereth's own source is there from the start, and nothing is installed. The
  player adds others by their list's address, once they confirm it.
- **The checks.** A zip is kept only when it is the file its source lists (its size and SHA-256)
  and its manifest says what the entry says: the id, version, API version, permissions and web
  domains ([checking a release](sources.md#checking-a-release)).
  A release needing a newer API version than the client's is not installed ("needs a newer
  Dereth"), and a list of a higher format is refused whole ("update Dereth").
- **Ids under `network.dereth.`** install only from Dereth's own source: an id says nothing about
  who made a plugin, and a plugin from elsewhere claiming one of Dereth's ids would take its place
  in the client, with its stores.
- **Updates.** An installed plugin updates only from its own source, to a release whose version
  takes precedence over the installed one. The player updates by hand or lets the update setting
  apply them; a release that asks for a permission or a web domain the installed one did not
  always waits for the player.
- **Where.** Under the launcher's data folder, `plugins/sources.json`, `plugins/installed.json`
  and one folder per plugin with its `current.zip`. The launcher offers the client each installed
  plugin's `current.zip` (`--offer-plugins`), which lists it on the first time it finds it and as
  the player leaves it after that; the retail client is offered the same.
- The launcher shows the permissions a manifest names, as information, and how many entries of a
  list it set aside.

The web client's start page installs from sources the same way, with the launcher's own code and
the same rules, and keeps what it installs in the browser
([install-and-update.md](guide/install-and-update.md#the-browser-client)).

## Hosting a source for Dereth

Any static host that serves files over HTTPS will do for the launcher. The web client reads every
source from a page on another host, so a list and its zips need their host to send
`Access-Control-Allow-Origin: *`, as Cloudflare Pages with a `_headers` file, GitHub Pages, GitLab
Pages and `raw.githubusercontent.com` do. A page cannot tell a host that sends none from one that
is offline: the web client says it could not read that source there. GitHub's release downloads
send no such header, so the web client leaves a plugin whose zip is a release asset to the
launcher, which can download it.

The template's Pages workflow makes the list and the zips from the repository's GitHub releases
and deploys them to GitHub Pages, with no branch to keep ([publishing.md](guide/publishing.md)).
Dereth's own source has a host of its own, `https://plugins.dereth.network/plugins.json`:
`cargo xtask deploy plugins` builds it from the samples in `dereth/plugins/` that
`dereth/plugins/published.toml` names, and puts it on its Cloudflare Pages project, with headers
that let any page read it, the list kept five minutes and each versioned zip a year. Its list may
include others (`--include <url>`, [sources.md](sources.md#including-lists)), whose plugins the
launcher offers as Dereth's own.

## The author's tool

`dereth-plugin` (in the workspace's `tools/plugin`; [publishing.md](guide/publishing.md) walks
through it):

```text
dereth-plugin new <folder> [--id <id>] [--name <name>] [--github <username>/<repo>]
                                          a new plugin repository, from the template
dereth-plugin check <folder>              every check a host makes at load, and every script compiled
dereth-plugin pack <folder> <out.zip>     the folder as a zip, and <out.zip>.sha256 beside it
dereth-plugin hash <zip>                  a package zip's id, version and SHA-256
dereth-plugin build <crate> <package>     a Rust plugin built as a component: <package>/plugin.wasm
dereth-plugin release <folder> <version> [--push]
                                          set the version, close the change log's section, commit, tag
dereth-plugin notes <folder> <version>    that version's change-log section
dereth-plugin find <repository> <tag>     the plugin a release tag names
dereth-plugin add <plugins.json> <zip> <url> [--notes <file>] [--name <name>]
                                          list the zip's release in a source
dereth-plugin latest <repository> <releases.json>
                                          the zip of each plugin's latest GitHub release, to download
dereth-plugin site <repository> <releases.json> <zips> <out> [--name <name>]
                                          the repository's source made from its GitHub releases
```

`dereth-plugin build` is described in [wasm.md](wasm.md#writing-one-in-rust).
