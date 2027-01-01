# Hosting a month of Dereth

The [empyrean-world](https://github.com/dereth-network/empyrean-world) repository holds Asheron's Call
month by month, from its launch in November 1999 to its last patch in May 2014. One command makes any
of those months ready to host:

```
git clone https://github.com/dereth-network/empyrean-world
cd empyrean-world
empyrean-import world host 2003-06 --out ~/dereth-2003-06
```

A month can be named by its date (`2003-06`), by its patch's name (`"heart of woe"`) or by its folder in
`patches/` (`2003-06-heart-of-woe`). The game as it launched is `launch`, `base` or
`1999-11`; Dark Majesty is also `dm`, and Throne of Destiny `tod`. October 2001 had two patches: `2001-10` is
the first, The Widening Gyre. To see them all:

```
empyrean-import world host --list
```

A month marked `draft` isn't finished: it can be hosted, but some of what its patch changed is still
missing from it.

## What it needs

A month is built from three things. The command looks for each on this computer, and downloads what isn't
here:

| What | Looked for in | Or name it with |
|---|---|---|
| The base data files: February 2005's for a month before Throne of Destiny, the end of retail's for one from it on | the Dereth launcher's Library | `--dats <folder>` |
| The captures of that month's data files | the launcher's Library | `--captures <folder>`, each in a folder of its id |
| ACE's world databases, from February 2005 on | the folder `empyrean-import fetch` keeps them in | `--dumps <folder>` |

Downloads are kept beside the world databases, in `data-files`, or in the folder `--keep` names, and serve every
later month.
`--offline` downloads nothing, and says everything that is missing instead.

## What it makes

The folder holds the server's configuration (`empyrean.toml`), the month (`months/`) and a `README.txt`
with the exact commands to start the server and to join it. Start the server with:

```
empyrean-server --config ~/dereth-2003-06/empyrean.toml
```

It listens on this computer alone, on port 9000. To let others in, or to use another port, add
`--listen 0.0.0.0` or `--listen 0.0.0.0:9010`; the ports to open are in [SETUP.md](SETUP.md), section 3.5.
`--name` gives the world a name.

Players' clients are sent the month's own portals, so that their plugins can plan routes over them. That
includes the portals players are meant to find. To keep those secret, set `publish_portals = false` under
`[server]` in `empyrean.toml`: plugins then use the portals of the whole era, some of which the month didn't
have yet. A folder made before this was on by default keeps the setting it has.

## Joining

**With the Dereth launcher,** choose **Add world** in Worlds and give the server's address and port. The
launcher asks the server which era and systems the month has, and starts the client with them. The Dereth
client always needs the end of retail's data files, and for a month before Throne of Destiny also
February 2005's. The Library downloads both, or takes a folder you have with **Add Folder**. The month's
own changes to them come from the server, the first time you join.

The retail client can join only May 2014, and only in a folder that didn't move on to it from another
month since Throne of Destiny. Every other month needs Dereth.

**With the client alone,** use the command in `README.txt`. It names the data files, the era and the
systems, which the launcher would have asked for.

## Moving on to a later month

Stop the server, and host the later month in the same folder:

```
empyrean-import world host 2003-07 --out ~/dereth-2003-06
```

Characters, accounts and your changes to `empyrean.toml` stay. Before it changes anything, the command
copies the characters to `backups/` and checks them against the new month. If anything fails, the folder
still hosts the month it did. Players who come back are sent only what changed in the data files.

## A month you are changing

A month is put together from every patch before it, which can take many minutes. When a tool has
already written the month whole, as `lyceum month rows` does with your changes in it, give that folder with
`--rows` and it is made in seconds:

```
empyrean-import world host 2003-06 --rows <folder> --out ~/dereth-2003-06
```

Most months name a few things they don't have, such as a ware that isn't in the world yet. The server starts
all the same, so the command says how many there are and lists them in `missing-names.txt` in the month's
folder. To hear only of what your change broke, also give the same month written whole without your changes,
with `--unchanged`. A name that is missing only with the change then stops the command, and nothing is made:

```
empyrean-import world host 2003-06 --rows <folder> --unchanged <folder> --out ~/dereth-2003-06
```

## For a program

The Dereth launcher hosts months with this command, in the folders it keeps its worlds in:

- `--serves <layer>` hosts the month in a folder another program made. It says which month that world serves
  now, by its folder's name in `patches/` (`base` for the launch), or `none` while it has served nothing. The
  same rules go for it: characters are backed up and checked, and never go back. No `README.txt` is written.
- `--end-of-retail` in place of `--out` only says, as a line of JSON, whether this computer has the
  end-of-retail data files, which every client needs for its interface, or the month brings them. Ask before a
  month that takes long to download.
- `--progress` prints a line of JSON for each step: `downloading` (with `what`, `done` and `total` in bytes),
  `unpacking`, `backing-up`, `building` and `checking`.
- `--json` makes the last line one of JSON: the address, the configuration and the client's switches.

`lyceum month play` does all of it for a month you are changing, and opens the game.

## Earlier months

A world with characters can't go back to an earlier month. To try one, host it in another folder. Months
can be skipped, and hosting the same month again takes in changes made to it since.
