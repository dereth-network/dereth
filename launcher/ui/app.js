// The launcher's page.
//
// The page keeps only what is on screen and being typed: which screen, the world page's choices,
// the search box. Everything the launcher knows comes from the backend's snapshot, read once a
// second, and every action is one call to it. The rules (which clients there are, which data files a
// world may be given) are the backend's.

"use strict";

// What a page that loads this one brings: its backend, its own words, and the parts of screens that
// are its alone. The desktop app and the demo bring none.
const host = window.launcherHost ?? {};

const api = window.__TAURI__
  ? (cmd, args) => window.__TAURI__.core.invoke(cmd, args)
  : host.api ?? window.demoBackend;

// A line in the host's own words, where it has them for `key`.
function say(key, text, ...args) {
  const own = host.words?.[key];
  return typeof own === "function" ? own(...args) : own ?? text;
}

const GUIDE = "https://www.accpp.net/manual-installation";

// How long a notice stays before it goes by itself.
const NOTICE_MS = 7000;

const ui = {
  // The Plugins page: the source being added and whether adding it waits to be confirmed, the
  // search, the slow call under way, the one open row, the closed sections (all but Installed at
  // first), and the new plugin being made: its name, its GitHub repository and what the last one
  // made was.
  plugin: { add: "", confirm: false, search: "", busy: null, open: null, folded: { installed: false, available: true, sources: true, build: true }, make: { name: "", github: "", made: null } },
  // The Library's art packs: the source being added and whether it waits to be confirmed, the
  // slow call under way, and the one open row.
  art: { add: "", confirm: false, busy: null, open: null },
  screen: "home",          // home | worlds | world | library | accounts | plugins | first-run | interface
  realm: "dereth",         // the game the page is about: dereth | auberean
  snap: null,
  homeSel: 0,
  search: "",
  filter: null,            // the Worlds list's one rules filter, of the realm's game's (FILTERS): null | "pve" | "pvp" | "standard" | "kvk" | "ffa"
  expanded: null,          // the Worlds list's one open row: a world's slug, or null
  folded: { favorites: false, custom: false, online: false, offline: true },   // the Worlds list's closed sections
  addServer: null,         // the Worlds list's "add a world" form, while it is open: { name, host, port, emulator, ruleset, error }
  world: null,             // the world page: { view, form, notice }
  // The first start of each realm, until it is left for the Library or the realm has data files.
  firstRun: { dismissed: { dereth: false, auberean: false } },
  // The set on offer whose Download explainer is folded out in the Library.
  libGet: null,
  // The interface question: the interface picked so far (null: the one already saved, else the
  // first offered), whether it was opened from the Library, and whether the first start's question
  // was set aside after its answer could not be saved.
  iface: { pick: null, fromLibrary: false, dismissed: false },
  serverDraft: null,       // { settings, pick }: a new server's form and the month picked in it, until it is made
  serverId: null,          // the server whose page is open
  serverEdit: null,        // { id, settings }: that server's settings, open and as edited, until saved or closed
  months: null,            // the months a world can play, as the launcher last read them: { reading }, { why } or what it answered
  move: null,              // { id, moves, why, pick, asking }: where the server whose Settings are open can move, the month picked, and whether the move waits to be confirmed
  keyDraft: null,          // { id, text, replacing }: a world's network key as pasted, until it is saved or its Settings close
  localKey: null,          // the other world on this computer whose page is open
  logFilter: {},           // per world ("host:<id>", "local:<key>"): what its log is searched for
  cmd: {},                 // per world: its command line, { kind, text, account, password }
  shutdownAt: {},          // per world: when a shutdown asked for from here ends, in ms
  folds: {},               // each folding section's state, by its id, once the person has opened or shut it
  confirmDelete: null,     // the world whose Delete world asks to be confirmed
  lyceumDraft: null,       // { name, parent, start, month, era }: a new Lyceum world's form, until it is made
  lyMonths: null,          // the months of the Dereth here ({ world, months, eras }), or why they can't be read ({ world, why })
  lyMaking: false,         // a new Lyceum world is being made
  lyFetching: null,        // the server world being fetched, until it is
  backupPick: {},          // per hosted world: the backup chosen to restore
  backupAsked: {},         // per hosted world: when a backup was asked for, the last one then, and how often its log said there was none
  confirmRestore: null,    // the hosted world whose backup is about to be restored
  publishPick: {},         // per hosted world: the Lyceum (or Athenaeum) world chosen to publish to it ("" for another)
  athOpen: null,           // the Athenaeum world whose row is open
  athPublish: {},          // per Athenaeum world: the Yalain world chosen to publish it to
  athDelete: null,         // the Athenaeum world whose Delete asks to be confirmed, by its folder
  lyOpen: null,            // the Lyceum world whose row is open, by its world file
  lyExport: {},            // per Lyceum world: the server chosen to export it for
  lyPublish: {},           // per Lyceum world: the hosted world chosen to publish it to
  lyDelete: null,          // the Lyceum world whose Delete asks to be confirmed, by its world file
  retailDelete: null,      // the bytes deleting the downloaded retail client frees, while its Remove asks to be confirmed
  lyNoLand: null,          // the world whose land isn't on this computer, as it was to be edited, by its world file
  lyUpdateAsk: null,       // the official world whose Update asks whether to lose the player's changes, by its world file
  addFind: null,           // { purpose: "retail" | "dats", find }: a folder read from Library, waiting to be confirmed
  shownPasswords: {},      // per account on Accounts ("<world>/<account>"): its kept password as shown, null when none is kept
  ace: null,               // what the Import from ACE page has, once it was opened (`ace.js`)
  // Auberean's realm: the account and password as typed, the listed world whose page is open, and
  // a new Athenaeum world's form.
  ac2: { draft: null, making: false },
};

// ----- small helpers ---------------------------------------------------------------------------------

const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const worldBy = (slug) => ui.snap?.worlds.find((w) => w.slug === slug);
// Whether the backend offers `what`: its snapshot's `offers` names what it does not, and a snapshot
// that names nothing offers everything.
const offered = (what) => ui.snap?.offers?.[what] !== false;
// The two clients: the Dereth client the launcher found beside itself, and the player's retail one.
// The client of `kind` for a world of `game`: Asheron's Call's retail client or the Dereth client,
// or for Asheron's Call 2 the retail client in the player's install or Auberean.
const clientOf = (kind, game = "dereth") => (game === "auberean"
  ? (kind === "retail" ? ac2Ready("retail") : kind === "auberean" ? ac2Ready("auberean") : false) || null
  : (kind === "retail" ? ui.snap?.state.retail : kind === "dereth" ? ui.snap?.dereth : null) ?? null);
// Each game's world server: the program the launcher downloads, and its name.
const SERVERS = { dereth: { product: "empyrean", name: "Empyrean" }, auberean: { product: "yalain", name: "Yalain" } };
const serverOf = (game) => SERVERS[game ?? "dereth"];
// The game of the realm the page is in.
const realmGame = () => REALMS[ui.realm].game;
const clients = () => [ui.snap?.dereth, ui.snap?.state.retail].filter(Boolean);
// The retail client is a Windows program. Elsewhere the page offers the Dereth client alone and
// never mentions retail.
const retailHere = () => offered("retail") && ui.snap?.platform === "windows";
const ROLES = ["portal", "cell", "local", "highres"];

function iterLabel(it) {
  return ROLES.map((r) => it?.[r] ?? "-").join("/");
}
function setIterations(set) {
  const it = {};
  for (const f of set.files) it[f.role] = f.iterations ?? undefined;
  return it;
}
function isEndOfRetail(it) {
  return it.portal === 2072 && it.cell === 982 && it.local === 994 && (it.highres == null || it.highres === 497);
}
// Asheron's Call 2's files at the end of retail: what every client told the servers in their last
// weeks.
function isAc2EndOfRetail(it) {
  return it.portal === 137 && it.cell === 7 && it.local === 9 && (it.highres == null || it.highres === 7);
}
const MONTH_NAMES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
function longDate(iso) {
  const [y, m, d] = String(iso || "").split("-").map(Number);
  return y && m && d ? `${d} ${MONTH_NAMES[m - 1]} ${y}` : iso;
}
// The month a date is in: "November 2002".
function monthYear(iso) {
  const [y, m] = String(iso || "").split("-").map(Number);
  return y && MONTH_NAMES[m - 1] ? `${MONTH_NAMES[m - 1]} ${y}` : "";
}
// A month of the game in a line: "The Iron Coast, November 2002".
const monthWords = (m) => [m.title, m.when ?? monthYear(m.date)].filter(Boolean).join(", ");
function installName(i) {
  if (!i) return "No client";
  if (i.shown_name) return i.shown_name;
  // A retail client goes by its program's own name: acclient, or Asheron's Call 2's AC2client.
  const family = i.kind === "dereth" ? "Dereth client" : i.kind === "auberean" ? "Auberean" : String(i.exe ?? "acclient.exe").replace(/\.exe$/i, "");
  if (i.version && i.build_date) return `${family} ${i.version} (${longDate(i.build_date)})`;
  if (i.version) return `${family} ${i.version}`;
  return i.kind === "dereth" ? family : `${family} (unknown build)`;
}
// Whether `n` lies in the range `[lo, hi]`, both ends included.
const inRange = (r, n) => n != null && n >= r[0] && n <= r[1];
// Whether a Classic set's files carry iterations within `pair` (`{ portal, cell }`, each a range).
function pairHolds(pair, s) {
  const it = setIterations(s);
  return inRange(pair.portal, it.portal) && inRange(pair.cell, it.cell);
}
// Which year's pair a Classic set is, by its files' iterations (the backend's table of pairs):
// February 2005's, which every era before Throne of Destiny is drawn from, or 1999's, which
// ac1999's world plays, and a Launch world restoring no month; `null` for another year's.
const pairOf = (s) => (ui.snap?.classic_pairs ?? []).find((p) => pairHolds(p.iterations, s)) ?? null;
// A Classic pair's name: the pair's, else Classic.
const pairWord = (s) => pairOf(s)?.label ?? "Classic";
// Which year's pair carries the portal and cell iterations of `it` (`{ portal, cell }`), or null.
const pairNamed = (it) => (ui.snap?.classic_pairs ?? []).find((p) => inRange(p.iterations.portal, it?.portal) && inRange(p.iterations.cell, it?.cell)) ?? null;
// Whether a world is drawn from the 1999 pair, as the backend's rule says: ac1999's world, reached
// through a relay, one that names that pair as its base, or one whose server says it opened it.
// Every other world before Throne of Destiny is drawn from the February 2005 pair.
function playsLaunchPair(world) {
  if (world.world_base === "original") return true;
  if (world.world_base === "modern") return false;
  if (world.relayed === true && world.era === "launch") return true;
  return pairNamed(world.dats?.served ?? world.dats?.expected)?.name === "1999";
}
// Whether the Classic set `s` is a pair a world of era `era` is hosted on: the era's, and for
// Launch the 1999 pair too, which a release that restores no month plays as it is.
const pairSuits = (era, s) => !era?.pair || pairHolds(era.pair, s) || (era.name === "launch" && pairOf(s)?.name === "1999");
function setName(s) {
  if (!s) return "No data files";
  if (s.kind === "classic") {
    const it = setIterations(s);
    return `${pairWord(s)}  ${it.portal ?? "-"}/${it.cell ?? "-"}`;
  }
  if (s.kind === "auberean") {
    const it = setIterations(s);
    return `${isAc2EndOfRetail(it) ? "End of Retail" : "Older"}  ${iterLabel(it)}`;
  }
  const it = setIterations(s);
  const o = s.origin;
  const what =
    o.kind === "world" ? `${worldBy(o.slug)?.name ?? o.slug} (private)`
    : o.kind === "custom" ? "Custom data files"
    : isEndOfRetail(it) ? "Modern" : "Modern (older)";
  return `${what}  ${iterLabel(it)}`;
}
// An era, in words; `null` for none.
function eraLabel(name) {
  if (!name) return null;
  return ui.snap?.eras.find((e) => e.name === name)?.label ?? name;
}
// The era a world plays, in words: the month it is on, or the era it names, else the end of retail
// (every Asheron's Call 2 world plays the end of retail, the January 2017 world); for an Empyrean
// world that has not said which, "Checking…" while an answer may still come, then "Unknown".
function eraText(w) {
  if (w.month) return monthWords(w.month);
  if (w.era_state === "checking") return "Checking…";
  if (w.era_state === "unknown") return "Unknown";
  return eraLabel(w.era || "eor");
}
// The era in a line of facts.
function eraFact(w) {
  if (w.month) return eraText(w);
  if (w.era_state === "checking") return "checking era…";
  if (w.era_state === "unknown") return "era unknown";
  return eraText(w);
}
// The era in the Worlds list: the month a world is on by its name, with when it was under it, or
// the era alone.
function eraCell(w) {
  if (!w.month && ["checking", "unknown"].includes(w.era_state)) return esc(eraText(w));
  return `<div class="era-cell"><b>${esc(w.month ? w.month.title : eraText(w))}</b>${w.month ? `<span>${esc(monthYear(w.month.date))}</span>` : ""}</div>`;
}
// Beside the era, a word or two: "verified" when the world said it, "set by host" when it is the
// setting of a world this launcher hosts, "set by you" when the player set it for a world they
// added, "assumed" when it is the end of retail for a world that does not say; nothing while it
// is checking or unknown.
function eraNote(w) {
  if (w.era_state === "checking" || w.era_state === "unknown") return "";
  const said = w.era_source === "world" ? "verified" : w.era_source === "host" ? "set by host" : w.era_source === "player" ? "set by you" : "assumed";
  return `<span class="era-note">(${said})</span>`;
}
// The eras a world the player adds may play, the first "Not sure", which is the end of retail:
// those the launcher offers, and the one chosen already.
function eraOptions(chosen) {
  return `<option value="" ${chosen ? "" : "selected"}>Not sure</option>`
    + (ui.snap?.eras ?? []).filter((e) => e.offered || e.name === chosen).map((e) => `<option value="${esc(e.name)}" ${chosen === e.name ? "selected" : ""}>${esc(e.label)}</option>`).join("");
}
// The era setting of a world the player added: the era the world says it plays, or the one its
// settings give for a world this launcher hosts, which no setting here changes; or else the one
// the player set, "Not sure" when they set none. A world on a month says that alone.
function eraSetting(world) {
  if (world.month) return `<div id="world-era" class="plain">${esc(eraText(world))}</div>`;
  const said = world.era_source === "world";
  const hosted = world.era_source === "host";
  const chosen = said || hosted ? world.era || "eor" : world.era_source === "player" ? world.era : null;
  const locked = said ? ` disabled${tipOf(`${world.name} says it plays ${eraLabel(chosen)}.`)}`
    : hosted ? ` disabled${tipOf(`${world.name} plays ${eraLabel(chosen)}; change it where you host it.`)}` : "";
  return `<select id="world-era" class="field" data-slug="${esc(world.slug)}" style="max-width:260px"${locked}>${eraOptions(chosen)}</select>`;
}
// The server software: "ACE".
const emulatorName = (w) => ({ empyrean: "Empyrean", ace: "ACE", classic_ace: "ClassicACE", gdle: "GDLE", yalain: "Yalain", icefire: "Icefire", unknown: "Unknown" }[w.emulator] ?? w.emulator);
// The server software and, when the world says it, its version: "ACE | v1.77.4778".
function emulatorLabel(w) {
  const name = emulatorName(w);
  const v = (w.emulator_version ?? "").replace(/^v/i, "");
  return v ? `${name} | v${v}` : name;
}
// The systems a world has: its era's table (the end of retail's when no era is named), with what
// the world turned on or off over it, as the client reads them.
function worldFeatures(w) {
  const era = ui.snap.eras.find((e) => e.name === (w.era || "eor")) ?? ui.snap.eras[0];
  const base = era?.features ?? {};
  const said = {};
  for (const part of String(w.era_features ?? "").split(",")) {
    const [k, v] = part.split("=").map((x) => (x ?? "").trim().toLowerCase());
    if (k in base) said[k] = v === "true" || v === "on" || v === "1";
  }
  return systemsOver(base, said);
}
// The systems of the hosted world `h` with the settings `s` before its own changes: its month's,
// else its era's.
const ownSystems = (h, s) => h?.plays?.month_systems ?? eraOf(s.era)?.features ?? {};
// An era's systems, `base`, with those a world turns on or off over them, `said`, as the server
// reads them: housing off takes apartments with it unless they are named, and apartments bring
// housing.
function systemsOver(base, said) {
  const f = { ...base, ...said };
  if (said.housing === false && !("apartments" in said)) f.apartments = false;
  if (f.apartments) f.housing = true;
  return f;
}
function stateLabel(w) {
  return { online: "online", high: "busy", offline: "offline", starting: "starting", unknown: "status unknown" }[w.state] ?? w.state;
}
function bead(cls) {
  return `<i class="dot ${esc(cls)}"></i>`;
}
function clientShort(kind) {
  return { retail: "Retail", auberean: "Auberean" }[kind] ?? "Dereth";
}
function gb(n) {
  return `${(n / 1073741824).toFixed(1)} GB`;
}

// ----- data from the backend ------------------------------------------------------------------------

// Whether the pointer is pressed on something: drawn anew before it is let go of, it would not be
// clicked.
let pressed = 0;
const pressing = () => pressed > 0 && performance.now() - pressed < 3000;
document.addEventListener("pointerdown", () => { pressed = performance.now(); }, true);
for (const over of ["pointerup", "pointercancel"]) document.addEventListener(over, () => setTimeout(() => { pressed = 0; }), true);

// Redrawn only when something changed: an open drop-down would otherwise close under the player
// once a second.
let lastSnap = "";
// Somebody whose characters have run here is no first-time player.
const charactersRan = () => (ui.hadSessions ||= sessions().length > 0) && ui.realm === "dereth";
async function pull() {
  let snap;
  try {
    snap = await api("snapshot");
  } catch (e) {
    console.error(e);
    return;
  }
  // A count's age grows every second; only its look is drawn, so only its look is compared. A
  // download's bytes change on every pull while it goes, and so do those of a month being made: its
  // own line is redrawn for them, not the page, so a page being scrolled is left alone.
  const status = snap.downloads?.status;
  const look = { ...snap };
  if (status) look.downloads = { ...snap.downloads, status: { ...status, done: 0, total: 0 } };
  // How the characters do changes every second: their own rows are painted for it.
  look.sessions = (snap.sessions?.running ?? []).map((x) => x.detached);
  if (snap.hosts) look.hosts = snap.hosts.map((h) => (h.making?.done == null ? h : { ...h, making: { ...h.making, done: 0 } }));
  if (snap.ace?.checking?.done != null) look.ace = { ...snap.ace, checking: { ...snap.ace.checking, done: 0 } };
  const json = JSON.stringify(look, (key, value) => (key === "players_age" ? countLook(value) : value));
  if (!ui.snap) openRealm(snap);
  ui.snap = snap;
  aceEnded();
  // The first start asks which interface the Dereth client plays in, before anything else, while
  // the client's preferences name none.
  const playing = charactersRan();
  if (playing && ["first-run", "interface"].includes(ui.screen) && !ui.iface.fromLibrary) { ui.screen = "home"; lastSnap = ""; }
  if (!playing && ui.realm === "dereth" && (ui.screen === "home" || ui.screen === "first-run") && interfaceAsked()) {
    ui.screen = "interface";
    ui.iface = { ...ui.iface, pick: null, fromLibrary: false };
    lastSnap = "";
  }
  const realmSets = ui.realm === "auberean" ? snap.state.auberean?.dat_sets ?? [] : snap.state.dat_sets;
  if (!playing && ui.screen === "home" && realmSets.length === 0 && !ui.firstRun.dismissed[ui.realm]) {
    ui.screen = "first-run";
    lastSnap = "";
  }
  if (snap.join_waiting) await takeJoin();
  // What is being pressed stays until it is let go of; the next look draws the page.
  if (json !== lastSnap && pressing()) return;
  if (json === lastSnap) {
    paintDownload();
    paintMaking();
    paintAce();
    paintSessions();
    return;
  }
  lastSnap = json;
  render();
}

// A join link came in: Worlds opens with Add world filled in from it, for the person to check and
// add. Nothing connects until they do.
let takingJoin = false;
async function takeJoin() {
  if (takingJoin) return;
  takingJoin = true;
  try {
    const link = await api("take_join");
    if (link) {
      // The world goes in its own game's realm: a link that names no game is Dereth's.
      const game = REALMS[link.game] ? link.game : "dereth";
      if (game !== ui.realm) await setRealm(game);
      ui.addServer = { name: link.name, host: link.host, port: String(link.port), emulator: "unknown", ruleset: "", error: null, fromLink: true, game };
      ui.screen = "worlds";
      ui.world = null;
      render();
      focusSoon("srv-name");
    }
  } finally {
    takingJoin = false;
  }
}

async function act(cmd, args) {
  try {
    const r = await api(cmd, args);
    await pull();
    return r;
  } catch (e) {
    toast(String(e), true);
    return undefined;
  }
}

let localToast = null;
function toast(text, error) {
  localToast = { text, error };
  render();
  setTimeout(() => {
    if (localToast?.text === text) {
      localToast = null;
      render();
    }
  }, NOTICE_MS);
}

// The backend's message goes by itself too, a while after it first appears.
let shownMessage = null;
function expireMessage(msg) {
  const key = msg ? `${msg.error}:${msg.text}` : null;
  if (key === shownMessage) return;
  shownMessage = key;
  if (!key) return;
  setTimeout(() => {
    if (shownMessage === key) api("dismiss_message").then(pull, () => {});
  }, NOTICE_MS);
}

// ----- rendering -----------------------------------------------------------------------------------

// Each log's place before the page is drawn anew: at its newest line, or where the person left it
// (the line at its top, and how far into that line).
function logPlaces() {
  const places = {};
  for (const el of document.querySelectorAll("#main .log[data-log]")) {
    const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 6;
    let anchor = null;
    if (!atEnd) {
      const lines = [...el.children];
      const top = lines.find((l) => l.offsetTop + l.offsetHeight > el.scrollTop);
      if (top) anchor = { text: top.textContent, index: lines.indexOf(top), offset: el.scrollTop - top.offsetTop };
    }
    places[el.dataset.log] = { atEnd, anchor, top: el.scrollTop };
  }
  return places;
}

// A log at its newest line stays there as lines come; one the person scrolled up stays on the line
// they were reading, found again however many old lines left its top.
function keepLogPlaces(places) {
  for (const el of document.querySelectorAll("#main .log[data-log]")) {
    const p = places[el.dataset.log];
    if (!p || p.atEnd) { el.scrollTop = el.scrollHeight; continue; }
    const lines = [...el.children];
    let line = null;
    if (p.anchor) {
      for (let i = Math.min(p.anchor.index, lines.length - 1); i >= 0; i -= 1) {
        if (lines[i].textContent === p.anchor.text) { line = lines[i]; break; }
      }
    }
    el.scrollTop = line ? line.offsetTop + p.anchor.offset : p.top;
  }
}

// Whether the person is selecting in a log: pressing in it, or with text selected there. The
// screen is not drawn anew under them meanwhile, and catches up once they let go.
let pressedInLog = false;
let heldForSelection = false;
function selectingInLog() {
  const sel = window.getSelection?.();
  const inLog = !!sel && !sel.isCollapsed && !!sel.anchorNode?.parentElement?.closest?.("#main .log");
  return pressedInLog || inLog;
}
function catchUp() {
  if (heldForSelection && !selectingInLog() && !slidingMonth) { heldForSelection = false; render(); }
}
document.addEventListener("pointerdown", (ev) => { pressedInLog = !!ev.target.closest?.(".log"); });
document.addEventListener("pointerup", () => { pressedInLog = false; catchUp(); });
document.addEventListener("selectionchange", catchUp);

// Whether the worlds are on screen (home, the list or a world's page), as the backend was last told:
// it asks the worlds how they are again only while they are.
let worldsShown = null;
function tellWorldsShown() {
  const shown = ["home", "worlds", "world"].includes(ui.screen);
  if (shown === worldsShown) return;
  worldsShown = shown;
  api("worlds_shown", { shown }).catch(() => {});
}

// What the screens that do not only play need the backend to offer.
const SCREEN_NEEDS = { server: "hosting", "server-page": "hosting", "server-settings": "hosting", "local-page": "hosting", ace: "hosting", make: "building" };

// Re-rendering replaces the page, so the element being typed into is found again afterwards and the
// caret put back where it was.
function render() {
  if (!ui.snap) return;
  // A screen the backend does not offer is never drawn, however it was reached.
  if (SCREEN_NEEDS[ui.screen] && !offered(SCREEN_NEEDS[ui.screen])) ui.screen = "home";
  tellWorldsShown();
  const active = document.activeElement;
  const keep = active && active.id ? { id: active.id, start: active.selectionStart, end: active.selectionEnd } : null;
  // While a pad moves about the page, the control it focused is focused again once the page is
  // drawn anew, whatever it is.
  const padKeep = !keep && document.body.classList.contains("pad") ? controlKey(active) : null;

  // The rail is redrawn only when it changes, so a change of realm passes its names over in place.
  const railDrawn = rail();
  const railHost = document.getElementById("rail");
  if (railHost.dataset.drawn !== railDrawn) {
    railHost.innerHTML = railDrawn;
    railHost.dataset.drawn = railDrawn;
  }
  // The footnote is redrawn only when it changes, so the button under the pointer stays put.
  const footnote = foot();
  const footHost = document.getElementById("foot");
  if (footHost.dataset.drawn !== footnote) {
    footHost.innerHTML = footnote;
    footHost.dataset.drawn = footnote;
  }
  // The notice is redrawn only when it changes, so it does not pop in again on every screen.
  const notice = statusArea();
  const host = document.getElementById("notice");
  if (host.dataset.drawn !== notice) {
    host.innerHTML = notice;
    host.dataset.drawn = notice;
  }
  expireMessage(ui.snap.message);
  const main = document.getElementById("main");
  const screens = { server: serverList, "server-page": serverPage, "server-settings": settingsPage, "local-page": localPage, ace: acePage, make: makePage, home, worlds, world: worldPage, library, accounts, plugins, "first-run": firstRun, interface: interfacePage };
  // A redraw of the same screen keeps where its lists were scrolled to: opening a row, or a status
  // update arriving, leaves the list where the player had it.
  const sameScreen = main.dataset.screen === ui.screen;
  if (sameScreen && (selectingInLog() || slidingMonth)) { heldForSelection = true; return; }
  const openDetails = sameScreen ? [...main.querySelectorAll("details[open][id]")].map((el) => el.id) : [];
  const scrolled = sameScreen ? [...main.querySelectorAll(".scroll")].map((el) => el.scrollTop) : [];
  const logs = sameScreen ? logPlaces() : {};
  // The Sessions page changes what is drawn in place.
  if (!sameScreen || ui.screen !== "accounts") main.innerHTML = (screens[ui.screen] ?? home)();
  main.dataset.screen = ui.screen;
  for (const id of openDetails) { const detail = document.getElementById(id); if (detail) detail.open = true; }
  main.querySelectorAll(".scroll").forEach((el, i) => {
    if (scrolled[i] !== undefined) el.scrollTop = scrolled[i];
  });
  keepLogPlaces(logs);
  paintSessions();

  if (keep) {
    const el = document.getElementById(keep.id);
    if (el) {
      el.focus();
      if (keep.start != null && el.setSelectionRange) {
        try { el.setSelectionRange(keep.start, keep.end); } catch (_) { /* not a text input */ }
      }
    }
  }
  if (padKeep) padFocus(controlByKey(padKeep), false);
  else if (keep && document.body.classList.contains("pad")) document.getElementById(keep.id)?.classList.add("pad-focus");
}

// ----- Host a world and Build a world --------------------------------------------------------------
//
// Empyrean (the server) and Lyceum (the world builder) are downloaded only when asked, each its own
// newest release; a development build uses its checkout's own builds instead. Host a world lists
// the worlds the player hosts, each with a page of its own, and the other servers running on this
// computer; Build a world makes Lyceum worlds and opens them in the editor.

const comp = (product) => (offered("downloads") ? (ui.snap.components ?? []).find((c) => c.product === product) : undefined);
// Each realm's server and world builder, by the product the backend names: Dereth's Empyrean
// and Lyceum, and Auberean's Yalain and Athenaeum. Each title, with its emblem.
const TOOLS = {
  dereth: { empyrean: ["Empyrean", "assets/emblem/empyrean.webp"], lyceum: ["Lyceum", "assets/emblem/lyceum.webp"] },
  auberean: { empyrean: ["Yalain", "assets/emblem/yalain.webp"], lyceum: ["Athenaeum", "assets/emblem/athenaeum.webp"] },
};
// Asheron's Call 2's programs by their own names, on the pages that name them.
const PRODUCTS = { dereth: "Dereth", auberean: "Auberean", yalain: "Yalain", athenaeum: "Athenaeum" };
const titleOf = (product) => TOOLS[ui.realm][product]?.[0] ?? PRODUCTS[product] ?? product;
const SOFTWARE = { empyrean: "Empyrean", ace: "ACE", gdle: "GDLE" };
// Each program's own emblem, beside its page's title and nowhere else.
const brand = (product) => `<img class="brand" src="${TOOLS[ui.realm][product][1]}" alt="">`;
// Where a world's operator registers it on the Dereth Network.
const NETWORK_REGISTER = "https://dereth.network/operators/#h-register";
const CHEVRON_RIGHT = `<svg viewBox="0 0 8 12" fill="currentColor" aria-hidden="true"><rect x="1" y="1" width="2" height="2"/><rect x="3" y="3" width="2" height="2"/><rect x="5" y="5" width="2" height="2"/><rect x="3" y="7" width="2" height="2"/><rect x="1" y="9" width="2" height="2"/></svg>`;
const mb = (n) => `${Math.max(1, Math.round(n / 1048576))} MB`;
const serverBy = (id) => (ui.snap.hosts ?? []).find((h) => h.id === id);
const localBy = (key) => (ui.snap.local ?? []).find((w) => w.key === key);
// Whether the program is here to use: downloaded, or this checkout's build.
const ready = (product) => { const c = comp(product); return !!(c?.installed || c?.checkout); };
// A version as the page writes it: `v0.3.3`.
const vee = (version) => (/^v/i.test(String(version)) ? String(version) : `v${version}`);
// The program as it is here: its name and version, and whether it is a local build.
function programName(product) {
  const c = comp(product);
  const title = titleOf(product);
  if (c?.checkout) return `${title}${c.checkout_version ? ` ${vee(c.checkout_version)}` : ""} (Local Build)`;
  return c?.installed?.version ? `${title} ${vee(c.installed.version)}` : title;
}
// The world each era's world base is.
const BASE_NAMES = { eor: "ACE End of Retail", infiltration: "ACE Infiltration (2005)", launch: "ac1999 Launch (1999)", newdereth: "New Dereth, Emergence" };
// A world base in words: `ACE End of Retail v0.9.295`, or the era's world alone when its release
// is not known.
const baseName = (era, base) => `${BASE_NAMES[base?.era ?? era] ?? BASE_NAMES.eor}${base?.version ? ` ${base.version}` : ""}`;
// Where the Dereth Network's website shows a listed world.
const networkPage = (slug) => `https://dereth.network/worlds/?q=${encodeURIComponent(slug)}`;
// A world's name: the folder its world.toml is in.
const worldName = (path) => path.split(/[\\/]/).slice(-2, -1)[0] ?? path;
const parentOf = (path) => path.split(/[\\/]/).slice(0, -1).join(path.includes("\\") ? "\\" : "/");
// The Library's default Modern data files, which a new world and Lyceum are given.
const defaultDats = () => ui.snap.state.dat_sets.find((s) => (s.kind ?? "modern") === "modern" && s.origin.kind === "shared")?.path ?? null;
const defaultClassicDats = () => ui.snap.state.dat_sets.find((s) => s.kind === "classic" && s.origin.kind === "shared")?.path ?? null;
// A new Lyceum world's folder name, as Lyceum names worlds: lower case, words joined by hyphens.
const folderName = (name) => String(name ?? "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");

function progressBar(progress) {
  const [done, total] = progress;
  const frac = total ? Math.min(1, done / total) : null;
  return `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>
    <div class="sub">${mb(done)}${total ? ` of ${mb(total)}` : ""}</div>`;
}

// A count of files as a progress bar: how many of how many.
function filesBar(done, total) {
  const frac = total ? Math.min(1, done / total) : null;
  return `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>
    <div class="sub">${done.toLocaleString()}${total ? ` of ${total.toLocaleString()}` : ""} files</div>`;
}

// How an official world's fetch or update is going, under its row: what it is doing, and how far.
// `name` is the world's file, or the name of the world being fetched.
function worldWork(name) {
  const w = comp("lyceum")?.world_work;
  if (!w || w.world !== name) return "";
  const bar = w.done == null ? "" : w.files ? filesBar(w.done, w.total) : progressBar([w.done, w.total]);
  return `<div class="sub">${esc(w.doing)}…</div>${bar}`;
}

// Release notes as the page shows them: their text, with each web link (a Markdown link, or an
// address on its own) a link that opens in the system's browser.
function linkify(text) {
  const out = [];
  const re = /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<>()]*[^\s<>().,;:!?'"])/g;
  let at = 0;
  for (const m of String(text ?? "").matchAll(re)) {
    out.push(esc(text.slice(at, m.index)));
    const url = m[2] ?? m[3];
    out.push(`<a href="#" data-url="${esc(url)}" title="${esc(url)}">${esc(m[1] ?? url)}</a>`);
    at = m.index + m[0].length;
  }
  out.push(esc(String(text ?? "").slice(at)));
  return out.join("");
}

// The program, in one line under its page's title: what is here and the one thing to do about it.
// Where it is stays in the line's tooltip.
function programLine(product) {
  const c = comp(product);
  if (!c) return "";
  const title = titleOf(product);
  if (c.checkout) return `<div class="program-line"><span title="${esc(c.checkout)}">${esc(programName(product))}</span></div>`;
  const busy = c.busy;
  const btns = [];
  let what;
  if (c.installed) {
    what = esc(programName(product));
    if (c.offer.kind === "update") btns.push(`<button class="btn mini-btn" data-get="${product}" ${busy || c.running ? "disabled" : ""}>Update to ${esc(c.offer.version)}</button>`);
    // The client that came with the launcher stays; only a download can be removed.
    if (!c.bundled) btns.push(`<button class="btn mini-btn" data-remove="${product}" ${busy || c.running ? "disabled" : ""} title="Remove the download. Your worlds are kept.">Remove</button>`);
  } else {
    what = c.checking && !c.latest ? `Asking GitHub for the newest ${title}...` : `${title} is not downloaded yet${c.latest_size ? `: ${mb(c.latest_size)}` : ""}.`;
    btns.push(`<button class="btn" data-get="${product}" ${busy ? "disabled" : ""}>Download ${title}${c.latest ? ` ${esc(c.latest)}` : ""}</button>`);
  }
  const said = c.error
    ? `<span class="bad">${esc(c.message)}</span><button class="btn mini-btn" data-act="components-retry">Try again</button>`
    : busy ? `<span class="muted">${esc(c.message ?? "")}</span>`
    : c.running ? `<span class="muted">${title} is open.</span>`
    : c.offer.kind === "update" ? `<span class="warn">${title} ${esc(c.offer.version)} is out.</span>` : "";
  const notes = c.offer.kind !== "none" ? c.latest_notes : c.installed?.notes;
  return `<div class="program-line ${c.installed ? "" : "first"}"><span>${what}</span>${said}<span class="btns">${btns.join("")}</span></div>
    ${busy && c.progress ? progressBar(c.progress) : ""}
    ${notes ? `<details class="notes" id="notes-${product}"><summary>What's new${c.offer.kind !== "none" ? ` in ${esc(c.offer.version)}` : ""}</summary><pre>${linkify(notes)}</pre></details>` : ""}`;
}

// A program the launcher runs as the Library lists a client: its name and version, the folder it
// is in, and the way to update or remove a download. One not here yet is its download line.
function programRow(product) {
  const c = comp(product);
  const exe = c?.checkout ?? c?.installed?.executable;
  if (!exe) return programLine(product);
  const title = titleOf(product);
  const folder = String(exe).replace(/[\\/][^\\/]*$/, "");
  const btns = [];
  if (!c.checkout && c.offer.kind === "update") btns.push(`<button class="btn" data-get="${product}" ${c.busy || c.running ? "disabled" : ""}>Update to ${esc(c.offer.version)}</button>`);
  if (!c.checkout && !c.bundled) btns.push(`<button class="btn" data-remove="${product}" ${c.busy || c.running ? "disabled" : ""} title="Remove the download.">Remove</button>`);
  const said = c.error ? `<span class="bad">${esc(c.message)}</span>`
    : c.busy ? `<span class="muted">${esc(c.message ?? "")}</span>`
    : c.running ? `<span class="muted">${title} is open.</span>`
    : !c.checkout && c.offer.kind === "update" ? `<span class="warn">${title} ${esc(c.offer.version)} is out.</span>` : "";
  return `<div class="row static"><div class="grow"><div class="name">${esc(programName(product))}</div>
      <div class="sub">${esc(folder)}</div>${said ? `<div class="sub">${said}</div>` : ""}</div>
      ${btns.length ? `<div class="btns">${btns.join("")}</div>` : ""}</div>
    ${c.busy && c.progress ? progressBar(c.progress) : ""}`;
}

const PHASES = { stopped: ["unknown", "Stopped"], starting: ["starting", "Starting"], running: ["online", "Running"], stopping: ["starting", "Stopping"], failed: ["offline", "Stopped with an error"] };
const isRunning = (h) => ["starting", "running", "stopping"].includes(h.status.phase);

// How long a world has been up, from when it started (seconds since 1970).
function since(started) {
  if (!started) return null;
  const s = Math.max(0, Math.floor(Date.now() / 1000) - started);
  if (s < 60) return "up under a minute";
  const m = Math.floor(s / 60);
  if (m < 60) return `up ${m} min`;
  const h = Math.floor(m / 60);
  if (h < 48) return `up ${h} h ${m % 60} min`;
  return `up ${Math.floor(h / 24)} days`;
}

// The Empyrean a world runs: its own copy's version, or this checkout's build.
function serverVersion(h) {
  const { product, name } = serverOf(h.game);
  if (!h.checkout) return `${name} ${vee(h.version)}`;
  const v = comp(product)?.checkout_version ?? (/^\d/.test(h.version) ? h.version : null);
  return `${name}${v ? ` ${vee(v)}` : ""} (Local Build)`;
}

// A world in a line: its state, its version, who is on and how long it has been up.
function serverFacts(h) {
  const [, state] = PHASES[h.status.phase] ?? ["unknown", h.status.phase];
  const up = h.status.phase === "running";
  return [state, serverVersion(h), up && h.status.players != null ? `${h.status.players} online` : null,
    up ? since(h.status.started) : null].filter(Boolean).join(" · ");
}

// Start, Stop, the world database a new server needs first, or Cancel while its month is made.
function serverPrimary(h) {
  const busy = !!h.busy;
  if (h.making) return `<button class="btn" data-month-cancel="${h.id}">Cancel</button>`;
  if (isRunning(h)) return `<button class="btn" data-srv-stop="${h.id}" ${h.status.phase === "stopping" ? "disabled" : ""}>Stop</button>`;
  if (!h.prepared) return `<button class="btn" data-srv-prepare="${h.id}" ${busy ? "disabled" : ""}>Get world database</button>`;
  return `<button class="btn" data-srv-start="${h.id}" ${busy ? "disabled" : ""}>Start</button>`;
}

// A world that plays the New Dereth data set, once its converter makes a newer land than the set
// holds: asked once for each such land, Rebuild now (the worlds playing the set stop while it
// builds, and start again after) or Later. While it builds, how far it has got.
function landRebuild(h) {
  const n = ui.snap.newdereth;
  if (!h.plays?.data_set || !n) return "";
  if (n.progress) return `<div class="sub muted small">Building New Dereth's land: step ${n.progress.steps}, ${esc(n.progress.doing)}…</div>`;
  if (!n.rebuild_offer) return "";
  return `<div class="sub warn">New Dereth's land has a new revision. Rebuild now? The world stops while it builds.
      <button class="btn mini-btn" data-act="newdereth-rebuild-now">Rebuild now</button>
      <button class="btn mini-btn" data-act="newdereth-rebuild-later">Later</button></div>`;
}

// A world on the list: its facts in a line, and under them only what it is doing now or why it
// stopped; everything else is on its page.
function serverRow(h) {
  const [dot] = PHASES[h.status.phase] ?? ["unknown"];
  const note = h.making ? null : h.busy ?? (h.status.phase === "failed" ? h.status.message : null);
  return `<div class="row" data-srv-open="${h.id}">${bead(dot)}
      <div class="grow"><div class="name">${esc(h.settings.name)}</div><div class="sub">${esc(serverFacts(h))}</div>
      ${note ? `<div class="sub ${h.status.phase === "failed" ? "bad" : ""}">${esc(note)}</div>` : ""}${makingBlock(h)}${landRebuild(h)}</div>
      <div class="btns">${serverPrimary(h)}<button class="btn" data-srv-play="${h.id}" ${h.status.phase === "running" ? "" : "disabled"}>Play</button></div><span class="chev">${CHEVRON_RIGHT}</span></div>`;
}

// What making a world's month is doing, in words.
const MAKING = { starting: "Starting", dumping: "Copying ACE's databases", "reading-accounts": "Reading the accounts", "reading-characters": "Reading the characters", "sorting-characters": "Sorting the characters", "reading-world": "Reading the world", "reading-release": "Reading ACE's own world", comparing: "Looking for your changes", writing: "Writing the world", looking: "Looking for the newest release", reading: "Reading the month", downloading: "Downloading", unpacking: "Unpacking", "backing-up": "Backing up its characters", building: "Making the world", checking: "Checking the world" };

// A world whose month is being made: the step it is at, and the bytes of a download, painted again
// in place as they come.
function makingBlock(h) {
  const m = h.making;
  if (!m) return "";
  return `<div class="making"><div class="sub">${esc(makingWords(m))}…</div><div data-making-live="${h.id}">${makingBar(m)}</div></div>`;
}
function makingWords(m) {
  // An old copy of the data files goes by its archive's name, which says nothing here.
  const what = String(m.what ?? "").replace(/^(the|a) capture\b.*/, "the month's data files");
  return [MAKING[m.step] ?? m.step, what].filter(Boolean).join(" ");
}
const makingBar = (m) => (m?.done == null ? "" : progressBar([m.done, m.total]));
function paintMaking() {
  for (const el of document.querySelectorAll("[data-making-live]")) {
    const drawn = makingBar(serverBy(el.dataset.makingLive)?.making);
    if (el.dataset.drawn !== drawn) { el.innerHTML = drawn; el.dataset.drawn = drawn; }
  }
}

// ----- the other worlds on this computer

const localDot = (w) => (!w.running ? "unknown" : { online: "online", starting: "starting", offline: "offline" }[w.state] ?? "unknown");

// Who started a world, in a word or two, for its row.
function managerShort(w) {
  const m = w.manager;
  if (!w.running || !m) return null;
  return { windows_service: "a Windows service", systemd: "a systemd service", launchd: "started by launchd", launcher: "started here" }[m.kind] ?? null;
}

function localFacts(w) {
  const state = !w.running ? "Stopped" : w.state === "starting" ? "Starting" : w.state === "offline" ? "Not answering" : "Running";
  return [state, w.software ? `${SOFTWARE[w.software]}${w.version ? ` ${w.version}` : ""}` : null,
    w.running && w.players != null ? `${w.players} playing` : null, w.running ? since(w.started) : null, managerShort(w)].filter(Boolean).join(" · ");
}

// Who starts and stops a world, said plainly: the launcher never stops a process it did not start.
function controlText(w) {
  if (!w.running) return w.cannot_start ?? "Stopped. The launcher can start it from its folder.";
  const m = w.manager ?? { kind: "elsewhere" };
  const mine = w.control?.can_control ? " The launcher starts and stops it." : "";
  const channel = w.channel ? " Its console takes commands from here." : "";
  switch (m.kind) {
    case "windows_service": return `Runs as the Windows service ${m.name}.${mine}${channel}`;
    case "systemd": return `Runs as the ${m.user ? "user's " : ""}systemd service ${m.unit}.${mine}${channel}`;
    case "launchd": return `Started by launchd.${channel}`;
    case "launcher": return null;
    default: return w.channel ? `Started outside the launcher.${channel} Stop asks it to save and stop.` : "Started outside the launcher, which leaves it alone. Stop it where it was started.";
  }
}

function localRow(w) {
  return `<div class="row" data-local-open="${esc(w.key)}">${bead(localDot(w))}
      <div class="grow"><div class="name">${esc(w.name)}</div><div class="sub">${esc(localFacts(w))}</div>
      ${w.message ? `<div class="sub bad">${esc(w.message)}</div>` : ""}</div>
      <span class="chev">${CHEVRON_RIGHT}</span></div>`;
}

// ----- folding sections

// A section that folds: open or shut as the person left it, else as the page opens it.
function fold(id, title, body, open) {
  const isOpen = ui.folds[id] ?? open;
  return `<details class="fold" id="${esc(id)}" ${isOpen ? "open" : ""}><summary><h2>${title}</h2></summary><div class="fold-body">${body}</div></details>`;
}
document.addEventListener("toggle", (ev) => {
  const d = ev.target;
  if (d.classList?.contains("fold") && d.id) ui.folds[d.id] = d.open;
}, true);

// ----- connecting to a world

// Whether friends elsewhere can reach the world, as far as the launcher can tell from inside.
function reachText(port, game) {
  const sh = ui.snap.sharing ?? {};
  // A Yalain world takes four ports, and its friends service TCP on the first.
  const pair = game === "auberean" ? `UDP ports ${port} to ${port + 3}, and TCP port ${port},` : `UDP ports ${port} and ${port + 1}`;
  if (sh.router && sh.shared_address) return "Your internet provider shares its address among many homes, so friends elsewhere can't reach this computer.";
  const f = (sh.forwards ?? []).find(([p]) => p === port);
  if (sh.router && f && f[1]) {
    return f[1] === sh.lan ? `Your router passes port ${port} to this computer.` : `Your router passes port ${port} to another computer (${f[1]}), not this one.`;
  }
  if (sh.router) return `Friends elsewhere need your router to pass ${pair} to this computer. The router lists no such rule.`;
  if (sh.checking) return "Asking your router...";
  return `Friends elsewhere need your router to pass ${pair} to this computer. The launcher can't see your router to check.`;
}

// What the Dereth Network found when it tried the world from outside, in a line.
function outsideText(o) {
  if (!o) return null;
  if (o.checking) return "Asking the Dereth Network to try it from outside...";
  const r = o.outcome;
  if (!r) return null;
  switch (r.kind) {
    case "answered": {
      const at = `${r.address}:${r.port}`;
      if (!r.reached) return `The Dereth Network could not reach it at ${at}. Friends elsewhere can't join yet.`;
      const said = r.world?.name ? `: ${r.world.name}${r.world.players != null ? `, ${r.world.players} playing` : ""}` : "";
      return `Reached from outside at ${at}${said}. Friends elsewhere can join.`;
    }
    case "too_soon": return `Checked a lot lately. Try again in ${Math.max(1, Math.ceil(r.seconds / 60))} min.`;
    default: return r.message;
  }
}

// A join link: the site's page for the world, which offers to open it in the launcher. It names
// the game only for Auberean, so Dereth's links read as they always have.
function joinLink(name, host, port, game) {
  const enc = (v) => encodeURIComponent(v).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  return `https://dereth.network/join#host=${enc(host)}&port=${port}&name=${enc(name)}${game === "auberean" ? "&game=auberean" : ""}`;
}

// Where friends connect: this computer's address on its network and on the internet, each with
// Copy, whether friends elsewhere can reach it, a check from outside, and the link to send them.
// `o`: { kind: "host" | "local", id, name, port, bind }.
function connectBlock(o) {
  if (o.port == null) return `<p class="muted small">The launcher does not know this world's port.</p>`;
  const sh = ui.snap.sharing ?? {};
  const others = !(o.bind === "127.0.0.1" || o.bind === "::1");
  const local = others ? (sh.lan ? `${sh.lan}:${o.port}` : null) : `127.0.0.1:${o.port}`;
  const outside = others && sh.public && !sh.shared_address ? `${sh.public}:${o.port}` : null;
  const row = (label, value) => `<div class="share-row"><span class="lab">${label}</span>${value
    ? `<span class="addr">${esc(value)}</span><button class="btn mini-btn" data-copy="${esc(value)}">Copy</button>`
    : `<span class="muted">Not available</span>`}</div>`;
  const reach = others ? reachText(o.port, o.game) : `Only players on this computer can join.${o.kind === "host" ? " Allow other players in Settings to share it." : ""}`;
  const out = (sh.outside ?? {})[o.port];
  const found = outsideText(out);
  // What the Dereth Network found outside settles what the router could only suggest.
  const reached = out?.outcome?.kind === "answered" && out.outcome.reached;
  const host = outside ? sh.public : local ? local.split(":")[0] : null;
  const link = host ? joinLink(o.name, host, o.port, o.game) : null;
  return `${row("LOCAL ADDRESS", local)}${row("PUBLIC ADDRESS", outside)}
    ${reached ? "" : `<p class="small muted reach">${esc(reach)}</p>`}
    <div class="share-row"><span class="lab"></span>
      ${others ? `<button class="btn mini-btn" data-check-outside="${o.port}" ${out?.checking ? "disabled" : ""} title="The Dereth Network tries this computer at the world's port, as a friend elsewhere would">Check from outside</button>` : ""}
      <button class="btn mini-btn" data-copy-link="${esc(link ?? "")}" ${link ? "" : "disabled"} title="${esc(link ?? "")}">Copy link</button></div>
    ${found ? `<p class="small reach ${reached ? "good" : ""}">${esc(found)}</p>` : ""}`;
}

// ----- the console

// The command line's kinds: a plain command, and the few a host wants most. Yalain's console takes
// its own commands typed (`help` lists them).
const COMMAND_KINDS = [["command", "empyrean>"], ["account", "Add account..."], ["message", "Message everyone..."], ["save", "Save"], ["shutdown", "Shut down in 5 minutes"]];
// Yalain's console has Empyrean's account, message (`gamecast`), save and shutdown commands.
const YALAIN_COMMAND_KINDS = [["command", "yalain>"], ["account", "Add account..."], ["message", "Message everyone..."], ["save", "Save"], ["shutdown", "Shut down in 5 minutes"]];

// The world's log, searched, and under it, for a world that takes commands, its command line.
// `o`: { kind, id, logs, commands, exportable, empty }.
function consoleBlock(o) {
  const target = `${o.kind}:${o.id}`;
  const filter = ui.logFilter[target] ?? "";
  const lines = o.logs.filter((l) => l.toLowerCase().includes(filter.toLowerCase()));
  const log = `<div class="log" data-log="${esc(target)}">${lines.length ? lines.map((l) => `<div>${esc(l)}</div>`).join("") : `<span class="muted">${o.logs.length ? "Nothing matches." : esc(o.empty)}</span>`}</div>`;
  const tools = `<div class="btns log-tools"><input id="log-filter-${esc(o.id)}" class="field mini-field" data-log-filter="${esc(target)}" value="${esc(filter)}" placeholder="Search the log" aria-label="Search the log">
      ${o.exportable ? `<button class="btn mini-btn" data-srv-export="${esc(o.id)}">Save log</button>` : ""}</div>`;
  if (!o.commands) return tools + log;
  const c = ui.cmd[target] ?? { kind: "command", text: "", account: "", password: "" };
  const kinds = (o.game === "auberean" ? YALAIN_COMMAND_KINDS : COMMAND_KINDS).map(([k, l]) => `<option value="${k}" ${c.kind === k ? "selected" : ""}>${esc(l)}</option>`).join("");
  const id = esc(o.id);
  const fields = {
    command: `<input id="cmd-${id}" class="field" data-cmd-field="text" data-cmd="${esc(target)}" value="${esc(c.text)}" placeholder="${o.game === "auberean" ? "A command, as typed at the world's console: help lists them" : "A command, as typed at the world's console"}" autocomplete="off">`,
    account: `<input id="cmd-acct-${id}" class="field" data-cmd-field="account" data-cmd="${esc(target)}" value="${esc(c.account)}" placeholder="Account name" autocomplete="off">
      <input id="cmd-pass-${id}" class="field" type="password" data-cmd-field="password" data-cmd="${esc(target)}" value="${esc(c.password)}" placeholder="Password" autocomplete="new-password">`,
    message: `<input id="cmd-msg-${id}" class="field" data-cmd-field="text" data-cmd="${esc(target)}" value="${esc(c.text)}" placeholder="What everyone playing reads" autocomplete="off">`,
    save: `<span class="muted small grow">Saves every player and the world now.</span>`,
    shutdown: `<span class="muted small grow">Warns everyone playing, then saves and stops in 5 minutes.</span>`,
  }[c.kind];
  const shutdown = ui.shutdownAt[target];
  const left = shutdown ? Math.max(0, Math.ceil((shutdown - Date.now()) / 60000)) : null;
  const pending = shutdown ? `<div class="btns"><span class="warn small">Shutting down${left ? ` in about ${left} min` : ""}.</span><button class="btn mini-btn" data-shutdown-cancel="${esc(target)}">Cancel shutdown</button></div>` : "";
  return `${tools}${log}
    <div class="console-line"><select class="field kind-field" data-cmd-kind="${esc(target)}" aria-label="Command">${kinds}</select>${fields}<button class="btn" data-send="${esc(target)}">Send</button></div>${pending}`;
}

// ----- Host a world's pages

// The game port a new world takes: the first no other world has. The game uses its port and the
// one after it.
// A Yalain world takes four (its login service two, its world service the two above). `other`: the
// port of one more world, which the launcher doesn't know.
function freePorts(game = "dereth", other = null) {
  const width = (g) => (g === "auberean" ? 4 : 2);
  const taken = (ui.snap.hosts ?? []).map((h) => [h.settings.port, width(h.game)])
    .concat((ui.snap.local ?? []).filter((w) => w.port != null).map((w) => [w.port, 2]))
    .concat(other ? [[other, 2]] : []);
  const clash = (port) => taken.some(([at, n]) => port < at + n && at < port + width(game));
  let port = game === "auberean" ? 9200 : 9000;
  while (clash(port)) port += 2;
  return { port };
}

// The Library's data sets of one kind, `modern` or `classic` (any year's pair), which a world of an
// era that plays that kind may be given; `auberean`, Auberean's realm's own.
const librarySets = (kind) => (kind === "auberean" ? ui.snap.state.auberean?.dat_sets ?? [] : ui.snap.state.dat_sets ?? [])
  .filter((s) => (s.kind ?? "modern") === kind && s.origin.kind !== "world");
// Auberean's realm's default data set: the one its programs are given unless another is chosen.
const defaultAc2Set = () => librarySets("auberean").find((s) => s.origin.kind === "shared") ?? null;

const TIP_ACCOUNTS = "If checked, anyone who connects with an unknown account name will automatically have an account created for them with that account name and the provided password.";
const TIP_OTHERS = "If checked, anyone on your local network (or outside your local network if you have properly configured port forwarding) can connect to this world.";
const TIP_PER_ADDRESS = "The most players at once from each unique IP address. Empty is no limit.";
const TIP_WELCOME = "What the character screen says, line by line. Not every client shows it.";
const TIP_YALAIN_WELCOME = "Shown to each player as their character enters the world, line by line.";
const TIP_YALAIN_RULES = "Where players may fight. Standard: only in the world's conflict areas. KvK: players of different kingdoms, anywhere. FFA: anyone, anywhere.";
// A Yalain world's rules, as yalain.toml's server.ruleset names them, and as the list shows them.
const YALAIN_RULESETS = [["standard", "Standard"], ["kingdom-vs-kingdom", "KvK"], ["free-for-all", "FFA"]];
const TIP_PLAY = "Players can play this world in their web browser at https://play.dereth.network. The world needs a secure connection for it: a certificate and its key, or a TLS proxy in front.";
const TIP_PLAY_YALAIN = "Takes connections from web browsers. The world needs a secure connection for it: a certificate and its key, or a TLS proxy in front.";
const TIP_PROXY = "A proxy such as nginx or Cloudflare handles the secure connection. It must be the only way in.";
const TIP_LINK = "Linked, players here can talk with, befriend and tell characters on the other worlds of the Dereth Network.";
const TIP_SLUG = "The world's name on the Dereth Network's website, which can differ from its name here: 2 to 12 lowercase letters and digits, with hyphens between.";
const TIP_KEY = "The key the Dereth Network gave you when you registered the world. It is kept in the world's folder.";
const TIP_LISTEN = "The address and port browsers connect to.";
const TIP_ORIGINS = "The web pages players may play from, one a line. No other page can connect.";
const TIP_PUBLIC = "What browsers connect to, when a proxy changes it. Empty works it out from Listen.";
const TIP_PORT = "Each world consumes two consecutive ports.";

// The page Dereth is played from in a browser, which a world may let its players use.
const PLAY_PAGE = "https://play.dereth.network";

// A row of a form: its label on the left, its field, and a line under it when there is more to
// say than its tooltip. A label with a tooltip shows it, and so does its field.
const tipOf = (tip) => (tip ? ` title="${esc(tip)}"` : "");
const formRow = (id, label, field, { note, tip } = {}) => `<label class="lab" for="${id}"${tipOf(tip)}>${label}</label>${field}${note ? `<p class="note muted">${note}</p>` : ""}`;
const textField = (id, path, s, extra = "") => `<input id="${id}" class="field" data-srv-field="${path}" value="${esc(getField(s, path) ?? "")}" ${extra}>`;
// A check box: its label on the left like any other, the box where a value goes, and after it a
// few words of its own when it has them. A locked box can't be changed, and says why under it.
const checkRow = (id, label, path, on, { tip, trail, locked, note } = {}) => `<label class="lab" for="${id}"${tipOf(tip)}>${label}</label>
  <div class="pair box"><input type="checkbox" id="${id}" data-srv-field="${path}" ${on ? "checked" : ""}${locked ? " disabled" : ""}${tipOf(tip)}>${trail ? `<label class="trail" for="${id}"${tipOf(tip)}>${trail}</label>` : ""}</div>${note ? `<p class="note muted">${note}</p>` : ""}`;
// The game port, and the one after it that the world takes too; a Yalain world, the three after.
function portTrail(port, game) {
  const p = Number(port);
  if (game === "auberean") return Number.isInteger(p) && p >= 1 && p < 65533 ? `to ${p + 3}` : "";
  return Number.isInteger(p) && p >= 1 && p < 65535 ? `and ${p + 1}` : "";
}
const TIP_PORT_YALAIN = "A Yalain world takes four consecutive ports: its login service two, its world service the two above.";
const portRow = (id, s, game) => {
  const tip = game === "auberean" ? TIP_PORT_YALAIN : TIP_PORT;
  return formRow(id, "PORT", `<div class="pair"${tipOf(tip)}><input id="${id}" class="field narrow-field" type="number" min="1" max="${game === "auberean" ? 65532 : 65534}" data-srv-field="port" value="${esc(s.port)}"${tipOf(tip)}><span class="muted small">${esc(portTrail(s.port, game))}</span></div>`, { tip });
};
// Whether a world lets other players in: it listens on more than this computer.
const othersAllowed = (s) => s.bind !== "127.0.0.1" && s.bind !== "::1";

// ----- the month a hosted world plays
//
// A new Empyrean world is made on a month of the game, and moved on from its Settings, with the
// same picker: the era as a button, then the month within it by a slider with an arrow at each
// end. Only the months that can be hosted are there. What the one picked needs is shown under it.

// Asks for the months of the world the open form is for, the person's own (`world`) or the official
// one. The official one's that were read before are shown meanwhile; the person's own world may be
// open at another month by now.
async function readMonths(world = ui.serverDraft?.world?.path ?? null) {
  if (!world && ui.months?.eras && ui.months.world === world) startPick(); else ui.months = { reading: true };
  render();
  try { ui.months = { ...await api("world_months", { world }), world }; } catch (e) { ui.months = { why: String(e) }; }
  startPick();
  render();
}
// The new world's form starts on the month the person's own world was last open at in Lyceum, or on
// the first month of the last era.
function startPick() {
  const draft = ui.serverDraft;
  if (!draft || !ui.months.eras || eraWith(draft.pick?.month)) return;
  const written = ui.months.eras.filter((e) => e.months.length);
  draft.pick = { month: null, world: draft.world?.path ?? null };
  pickMonth(draft.pick, eraWith(ui.months.open) ? ui.months.open : written[written.length - 1]?.months[0]);
}

// A month picked, in a new world's form or in Settings: { id, to, month, last, needs, why }, with
// the world it is for and the months that one can go to, the month last picked in each era, and
// what the month needs, or why it can't be hosted.
const pickOpen = () => (ui.screen === "server-settings" ? ui.move?.pick : ui.serverDraft?.pick) ?? null;
const eraWith = (month) => ui.months.eras.find((e) => e.months.includes(month));
const monthsFor = (pick, era) => (era?.months ?? []).filter((m) => !pick.to || pick.to.includes(m));

// Pick `month`, and ask what it needs. An answer that comes after another month was picked is
// dropped.
async function pickMonth(pick, month) {
  if (!month) return;
  Object.assign(pick, { month, last: { ...pick.last, [eraWith(month).name]: month }, needs: null, why: null });
  render();
  let said;
  try { said = { needs: await api("month_needs", { month, id: pick.id ?? null, world: pick.world ?? null }) }; } catch (e) { said = { why: String(e) }; }
  if (pick.month !== month) return;
  Object.assign(pick, said);
  render();
}

// The eras, and the months of the one picked. An era with no month to go to can't be pressed, and
// nor can the arrow at the end the slider stands at.
function monthPicker(pick) {
  const era = eraWith(pick.month);
  const here = monthsFor(pick, era);
  const at = here.indexOf(pick.month);
  const on = ui.months.months.find((m) => m.id === pick.month);
  const eras = ui.months.eras.map((e, i) => `<button type="button" id="month-era-${i}" class="${e === era ? "on" : ""}" data-month-era="${esc(e.name)}" aria-pressed="${e === era}" ${monthsFor(pick, e).length ? "" : "disabled"}><b>${esc(e.name)}</b><span>${esc(e.span)}</span></button>`).join("");
  const arrow = (id, by, label, glyph) => `<button type="button" id="${id}" class="btn icon-btn" data-month-step="${by}" title="${label}" aria-label="${label}" ${here[at + by] ? "" : "disabled"}>${glyph}</button>`;
  return `<div class="month-picker">
      <div class="era-cards" role="group" aria-label="Era">${eras}</div>
      <div class="month-step">${arrow("month-back", -1, "The month before", "◂")}
        <input type="range" id="month-slider" min="0" max="${here.length - 1}" step="1" value="${at}" aria-label="Month" aria-valuetext="${esc(monthWords(on))}" ${here.length > 1 ? "" : "disabled"}>
        <div class="said" id="month-said">${monthSaid(on)}</div>${arrow("month-on", 1, "The month after", "▸")}</div>
    </div>`;
}
const monthSaid = (m) => (m.title ? `<b>${esc(m.title)}</b><span>${esc(m.when)}</span>` : `<b>${esc(m.when)}</b>`);

// The slider at `value`: its month's words follow it in place, and the month is picked once it is
// let go.
function slideMonth(slider) {
  const pick = pickOpen();
  if (!pick) return;
  const month = monthsFor(pick, eraWith(pick.month))[Number(slider.value)];
  const m = ui.months.months.find((x) => x.id === month);
  document.getElementById("month-said").innerHTML = monthSaid(m);
  slider.setAttribute("aria-valuetext", monthWords(m));
}
// While the pointer holds the slider the page isn't drawn anew under it.
let slidingMonth = false;
document.addEventListener("pointerdown", (ev) => { slidingMonth = ev.target.id === "month-slider"; });
for (const end of ["pointerup", "pointercancel"]) {
  document.addEventListener(end, () => { if (slidingMonth) { slidingMonth = false; setTimeout(catchUp); } });
}

// The game data a month's world plays, which the month decides: the Library's in the folder
// `dats`, or, where it has none yet, `other`.
function monthDataRow(dats, other = "") {
  const set = [...librarySets("classic"), ...librarySets("modern")].find((s) => s.path === dats);
  return `<span class="lab">GAME DATA</span><div class="plain" ${dats ? `title="${esc(dats)}"` : ""}>${esc(set ? setName(set) : dats || other)}</div>`;
}

// What the month picked needs downloaded, and the room it takes, or why it can't be hosted.
function monthNeedsRow(pick) {
  const n = pick.needs;
  let said;
  if (pick.why) said = `<span class="bad">${esc(pick.why)}</span>`;
  else if (!n) said = `<span class="muted">Checking…</span>`;
  else {
    // A month's old copies and pictures are one line: its own data files.
    const own = n.downloads.filter((d) => ["capture", "picture"].includes(d.kind));
    const parts = [];
    for (const { what, bytes } of n.downloads.filter((d) => !own.includes(d))) {
      const same = parts.find((p) => p[0] === what);
      if (same) same[1] = (same[1] ?? 0) + (bytes ?? 0);
      else parts.push([what, bytes]);
    }
    if (own.length) parts.push(["the month's data files", own.reduce((sum, d) => sum + (d.bytes ?? 0), 0)]);
    const list = parts.map(([what, bytes]) => `${what}${bytes ? ` (${bytesText(bytes)})` : ""}`).join(", ");
    const whole = parts.length > 1 ? bytesText(n.bytes) : "Nothing to download.";
    const room = `Takes about ${gb(n.disk)} on the disk${n.free == null ? "." : `, and ${gb(n.free)} are free.`}`;
    said = `${parts.length === 1 ? "" : `<div>${whole}</div>`}
      ${list ? `<div class="${parts.length > 1 ? "small muted" : ""}">${esc(list.charAt(0).toUpperCase() + list.slice(1))}</div>` : ""}
      <div class="small ${n.fits ? "muted" : "bad"}">${esc(room)}</div>`;
  }
  return `<span class="lab">DOWNLOAD</span><div class="needs">${said}</div>`;
}
const bytesText = (bytes) => (bytes >= 1073741824 ? gb(bytes) : mb(bytes));

// Opens the way to move the hosted world `id` to another month: where it can go.
async function readMoves(id) {
  const move = { id, moves: null, why: null, pick: null, asking: false };
  ui.move = move;
  await readMonths(serverBy(id)?.world_release?.made_of?.world ?? null);
  if (ui.months.why) move.why = ui.months.why;
  else try { move.moves = await api("host_moves", { id }); } catch (e) { move.why = String(e); }
  render();
}

// A world's month in its Settings, and the way to another: picked as a new world's is, and asked
// once before it goes.
function monthRows(h, running, changed) {
  const move = ui.move?.id === h.id ? ui.move : null;
  if (!move) return "";
  const m = move.moves;
  const w = h.world_release;
  const on = m?.on ? monthWords(m.on) : w?.named ? monthWords(w.named) : w?.month ? w.name : "";
  const none = m ? m.why ?? (m.to.length ? null : "This is the last month.") : null;
  const off = running ? "Stop the world before changing its month." : changed ? "Save or undo your changes first." : h.busy ? "The world is busy." : "";
  const row = (button, note) => `<span class="lab">MONTH</span><div class="pair month-now">${on ? `<span class="small fit">${esc(on)}</span>` : ""}${button}</div>${note ? `<p class="note muted">${esc(note)}</p>` : ""}`;
  if (move.why) return row(`<button class="btn mini-btn" data-act="moves-again">Try again</button>`, `The months can't be read right now. ${move.why}`);
  if (!m) return row(`<span class="small muted">Reading the months…</span>`);
  if (none) return row("", none);
  const pick = move.pick;
  if (!pick) return row(`<button class="btn mini-btn" data-act="month-move" ${off ? "disabled" : ""}>Move to another month</button>`, off);
  const to = ui.months.months.find((x) => x.id === pick.month);
  const go = move.asking
    ? `<div class="share-row confirm"><span class="warn">Move ${esc(h.settings.name)} to ${esc(monthWords(to))}?${m.characters ? " Its characters are backed up first, and they can't go back to an earlier month." : ""}</span>
        <button class="btn mini-btn" data-act="month-go" ${off ? "disabled" : ""} title="${off}">Move</button><button class="btn mini-btn" data-act="month-keep">Cancel</button></div>`
    : `<div class="btns end"><button class="btn mini-btn" data-act="month-close">Cancel</button><button class="btn mini-btn" data-act="month-ask" ${pick.needs?.fits && !off ? "" : "disabled"} title="${off}">Move to ${esc(to.title ?? to.when)}</button></div>`;
  return `${row("")}${monthPicker(pick)}${monthNeedsRow(pick)}<div class="wide-row">${go}</div>`;
}

// A new world plays its realm's Library's default data files and lets other players in.
function newServerDraft(called = "My world") {
  const game = realmGame();
  const dats = game === "auberean" ? defaultAc2Set()?.path ?? librarySets("auberean")[0]?.path ?? ""
    : defaultDats() ?? librarySets("modern")[0]?.path ?? "";
  // Named after the worlds of its own game: the other game's worlds are another list.
  const names = new Set((ui.snap.hosts ?? []).filter((h) => (h.game ?? "dereth") === game).map((h) => h.settings.name));
  let name = called;
  for (let n = 2; names.has(name); n += 1) name = `${called} ${n}`;
  return { settings: { name, dats, bind: "0.0.0.0", accounts: true, era: "eor", ...freePorts(game) } };
}

// The game data a world plays: one of the Library's sets of the kind its era is drawn from, as
// the client's rule says (`needs`): for an era before Throne of Destiny the Classic pair whose
// iterations are the era's (the February 2005 pair), else Modern. A Yalain world (`game` auberean)
// plays one of Auberean's realm's sets.
function datsField(id, s, locked, game = "dereth") {
  const era = eraOf(s.era);
  const kind = game === "auberean" ? "auberean" : era?.needs ?? "modern";
  const sets = librarySets(kind).filter((set) => kind !== "classic" || pairSuits(era, set));
  // Only when there is nothing to choose does the screen say anything: which files to add.
  const missing = kind === "auberean" ? "You have no Asheron's Call 2 game files yet. Add them in the Library."
    : kind === "classic" ? `${esc((era?.label ?? "This era").replace(/ \(.*\)$/, ""))} needs the Infiltration game files (February 2005). Add them in the Library.`
    : "You have no end-of-retail game files yet. Add them in the Library.";
  if (!sets.length && !locked) return `<div class="pair"><span class="warn small">${missing}</span><button class="btn" data-go="library">Library</button></div>`;
  const known = sets.some((set) => set.path === s.dats);
  const options = (known || !s.dats ? "" : `<option value="${esc(s.dats)}" selected>${esc(s.dats)}</option>`)
    + sets.map((set) => `<option value="${esc(set.path)}" ${set.path === s.dats ? "selected" : ""} title="${esc(set.path)}">${esc(setName(set))}</option>`).join("");
  return `<select id="${id}" class="field" data-srv-field="dats" ${locked ? `disabled${tipOf("Set by the Lyceum world it plays.")}` : ""}>${options}</select>`;
}

// What a new world asks: its name, an Empyrean world's month, its game data, its port, and two
// choices, laid out as its Settings lay them out, and what its month needs downloaded. While the
// months can't be read it asks its era, and says why.
function newWorldFields(s, game = "dereth", pick = null, own = null) {
  const months = game === "dereth" ? ui.months : null;
  const dats = formRow("new-dats", "GAME DATA", datsField("new-dats", s, false, game));
  const eras = ui.snap.eras.filter((e) => e.offered).map((e) => `<option value="${esc(e.name)}" ${s.era === e.name ? "selected" : ""}>${esc(e.label)}</option>`).join("");
  const plays = pick?.month ? monthPicker(pick) + monthDataRow(pick.needs?.dats, pick.needs ? `${pick.needs.data_files}, downloaded with it` : "")
    : months?.reading ? `<p class="month-picker reading muted">Reading the months…</p>`
    : months && own ? `<p class="note warn">The months can't be read right now. ${esc(months.why ?? "")} <button class="btn mini-btn" data-act="months-again">Try again</button></p>`
    : months ? `${formRow("new-era", "ERA", `<select id="new-era" class="field" data-srv-field="era">${eras}</select>`)}
      <p class="note warn">The months can't be read right now. ${esc(months.why ?? "")} <button class="btn mini-btn" data-act="months-again">Try again</button></p>${dats}`
    : dats;
  return `<div class="form long-labels">
      ${formRow("new-name", "NAME", `<input id="new-name" class="field" data-srv-field="name" value="${esc(s.name)}">`)}
      ${own ? `<span class="lab">MADE FROM</span><div class="plain" title="${esc(own.path)}">${esc(own.title)}, your own world</div>` : ""}
      ${plays}
      ${portRow("new-port", s, game)}
      ${checkRow("new-others", "ALLOW OTHER PLAYERS", "others", othersAllowed(s), { tip: TIP_OTHERS })}
      ${checkRow("new-accounts", "AUTOMATICALLY CREATE ACCOUNTS", "accounts", s.accounts, { tip: TIP_ACCOUNTS })}
      ${pick?.month ? monthNeedsRow(pick) : ""}
    </div>`;
}

// The realm's server or world builder, where the launcher cannot fetch it yet: its page says so.

function serverList() {
  const game = realmGame();
  const { product, name } = serverOf(game);
  const hosts = (ui.snap.hosts ?? []).filter((h) => (h.game ?? "dereth") === game);
  // The other worlds the launcher finds on this computer are Asheron's Call's servers.
  const others = game === "dereth" ? ui.snap.local ?? [] : [];
  const draft = ui.serverDraft;
  const waits = game === "dereth" && (draft?.pick ? !draft.pick.needs?.fits : !!ui.months?.reading || !!draft?.world);
  const pending = draft
    ? `<section class="panel pending"><header><h1>NEW WORLD</h1></header>${newWorldFields(draft.settings, game, draft.pick, draft.world)}
      <div class="btns end" style="margin-top:12px"><button class="btn" data-act="srv-new-cancel">Cancel</button><button class="btn" data-act="srv-create" ${waits ? "disabled" : ""}>Make world</button></div></section>`
    : "";
  const rows = hosts.map(serverRow).join("")
    || `<p class="muted">${ready(product) ? "No world servers." : `Download ${name} to host a world.`}</p>`;
  const otherRows = others.length ? `<h2>OTHER WORLD SERVERS ON THIS COMPUTER</h2><div class="list">${others.map(localRow).join("")}</div>` : "";
  return `<div class="column wide" style="height:100%">${pending}
      <section class="panel grow"><header>${brand("empyrean")}<h1>${name.toUpperCase()}: HOST A WORLD SERVER</h1>${ready(product) && !ui.serverDraft ? `<button class="btn" data-act="srv-new">+ New world</button>` : ""}</header>
        <div class="scroll">
          ${programLine(product)}
          <div class="h2-row"><h2>YOUR WORLD SERVERS</h2>${game === "dereth" && ready(product) ? `<button class="btn mini-btn" data-ace="open">Import from ACE...</button>` : ""}</div><div class="list">${rows}</div>${otherRows}</div>
      </section>
    </div>`;
}

// A state in words beside its dot: green when all is well, amber when there is something to do,
// gray when it is off.
const stateMark = (dot, words) => `<span class="state">${bead(dot)}<span>${words}</span></span>`;

// Check for Updates, the Empyrean the world runs, and what the last check found: Latest, or a
// newer version to update to.
function updatesBlock(h) {
  const u = h.update ?? {};
  const offered = u.version && !u.pending;
  const running = isRunning(h);
  if (h.checkout) {
    return `<div class="share-row"><button class="btn mini-btn" disabled title="A local build is never updated from a release.">Check for Updates</button><span>${esc(serverVersion(h))}</span></div>`;
  }
  const server = serverOf(h.game).name;
  const found = offered ? stateMark("starting", `${server} ${esc(vee(u.version))} is out`)
    : u.pending ? stateMark("starting", esc(u.message ?? `${server} ${vee(u.version)} goes in at the next start`))
    : u.latest && u.latest === h.version ? stateMark("online", "Latest") : "";
  const said = !offered && !u.pending && !(u.latest && u.latest === h.version) && u.message ? `<p class="small muted">${esc(u.message)}</p>` : "";
  return `<div class="share-row"><button class="btn mini-btn" data-srv-check="${h.id}" ${h.busy ? "disabled" : ""}>Check for Updates</button><span>${esc(serverVersion(h))}</span>${found}
      ${offered ? `<button class="btn mini-btn" data-srv-approve="${h.id}" data-version="${esc(u.version)}" ${h.busy ? "disabled" : ""}>Update to ${esc(u.version)}</button>` : ""}
      ${u.pending ? `<button class="btn mini-btn" data-srv-cancel-update="${h.id}" ${h.busy ? "disabled" : ""}>Cancel update</button>` : ""}
      ${u.rollback ? `<button class="btn mini-btn" data-srv-rollback="${h.id}" ${h.busy || running ? "disabled" : ""}>Undo last update</button>` : ""}</div>
    <label class="check small" title="While it runs, the world checks for a patch of ${server} and for new world releases, counts down for its players, and restarts into it. Other updates still wait for you."><input type="checkbox" data-srv-automatic="${h.id}" ${h.automatic_updates ? "checked" : ""}> Update by itself</label>
    ${said}
    ${offered ? `<details class="notes" id="srv-notes-${h.id}" open><summary>What's new in ${esc(u.version)}</summary><pre>${linkify(u.notes ?? "")}</pre></details>
      <p class="muted small">${h.game === "auberean" ? "Its accounts and characters are backed up first, and Undo last update puts them and the previous Yalain back." : "The databases are backed up first. If the new version does not start, everything is put back."}</p>` : ""}`;
}

// The world's own releases, for a world whose era plays a world repository and for a Yalain
// world's world database: the layer (a world of one layer names none) and release it serves with
// that release's change log, and a newer one found or downloaded. A world that updates by itself
// takes them as it takes its server's updates. A world on another world database (ACE's) is offered
// the move to its era's world, which the host takes; Undo puts the old one back.
function worldBlock(h) {
  const w = h.world_release;
  if (!w) return "";
  const running = isRunning(h);
  const serving = w.release ? `${releaseName(w)}${w.layer && !w.named ? `, ${esc(w.layer)}` : ""}` : worldBase(h);
  // A Yalain world's names itself ("World database v0.46.0").
  const label = h.game === "auberean" && w.release ? "" : "World: ";
  // A folder of releases followed in place of GitHub's (DERETH_WORLD_RELEASES).
  const from = w.releases_from ? `<p class="small muted">${esc(w.releases_from)}</p>` : "";
  if (w.movable && !w.release) {
    return `<div class="share-row"><span>World: ${worldBase(h)}</span>
        <button class="btn mini-btn" data-world-move="${h.id}" ${h.busy || running ? "disabled" : ""} title="${running ? "Stop the world first." : ""}">Move to ${esc(w.name)} ${esc(w.movable)}</button></div>
      ${w.message ? `<p class="small muted">${esc(w.message)}</p>` : ""}
      ${from}
      ${w.movable_notes ? `<details class="notes"><summary>What's in ${esc(w.movable)}</summary><pre>${linkify(w.movable_notes)}</pre></details>` : ""}`;
  }
  const found = w.offered ? stateMark("starting", `${esc(w.name)} ${esc(w.offered)} is out`)
    : w.pending ? stateMark("starting", `${esc(w.name)} ${esc(w.pending)} goes in at the next start`) : "";
  const said = w.message && !w.offered && !w.pending ? `<p class="small muted">${esc(w.message)}</p>` : "";
  return `<div class="share-row"><span>${label}${serving}</span>${found}
      ${w.offered ? `<button class="btn mini-btn" data-world-take="${h.id}" data-release="${esc(w.offered)}" ${h.busy ? "disabled" : ""}>Update to ${esc(w.offered)}</button>` : ""}
      ${w.pending ? `<button class="btn mini-btn" data-world-cancel="${h.id}" ${h.busy ? "disabled" : ""}>Cancel world update</button>` : ""}
      ${w.undo ? `<button class="btn mini-btn" data-world-undo="${h.id}" ${h.busy || running ? "disabled" : ""}>Undo world update</button>` : ""}
      ${!w.undo && w.moved_from ? `<button class="btn mini-btn" data-world-undo="${h.id}" ${h.busy || running ? "disabled" : ""} title="Puts ${esc(w.moved_from)} back.">Undo move</button>` : ""}</div>
    ${said}
    ${from}
    ${w.offered ? `<details class="notes" open><summary>What's new in ${esc(w.offered)}</summary><pre>${linkify(w.offered_notes ?? "")}</pre></details>` : ""}
    ${w.release && w.notes ? `<details class="notes"><summary>Change log</summary><pre>${linkify(w.notes)}</pre></details>` : ""}`;
}

// Run via System Service, or Disable System Service, and whether it runs as one.
function serviceRow(h, running) {
  const why = h.checkout ? "A world on a local build runs only while the launcher is open."
    : running ? "Stop the world to change this."
    : !h.prepared ? "Get the world database first."
    : ui.snap.platform === "windows" ? "The world keeps running when the launcher is closed. Windows asks for administrator permission to set this up."
    : "The world keeps running when the launcher is closed, while you are logged in.";
  const off = running || h.busy || !h.prepared || h.checkout;
  return `<div class="share-row"><button class="btn mini-btn" data-srv-service="${h.id}" data-enabled="${h.service ? 0 : 1}" ${off ? "disabled" : ""} title="${esc(why)}">${h.service ? "Disable System Service" : "Run via System Service"}</button>
      ${h.service ? stateMark("online", "Active") : stateMark("unknown", "Inactive")}</div>`;
}

// List on the Dereth Network, and whether the world is listed, by its slug.
function listRow(h) {
  const slug = h.federation_slug;
  const state = h.listed && slug
    ? stateMark("online", `Listed as <a href="#" data-url="${esc(networkPage(slug))}" title="Its page on the Dereth Network">${esc(slug)}</a>`)
    : stateMark("unknown", "Unlisted");
  return `<div class="share-row"><button class="btn mini-btn" data-url="${esc(h.register_link ?? NETWORK_REGISTER)}" title="The Dereth Network's page for operators">List on the Dereth Network</button>${state}</div>`;
}

// A moment from seconds since 1970, as a person writes it: its day and its time.
const momentOf = (seconds) => `${dateOf(seconds)}, ${new Date(seconds * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}`;

// A world's last backup that wasn't made for restoring another.
const lastBackup = (h) => (h.backups ?? []).find((b) => !b.before_restore);

// Whether the backup asked for is still being made: until there is a newer one, the world's log
// says why there is none, the world stops, or half an hour has gone by.
const noBackups = (h) => h.logs.filter((l) => l.includes("No backup was made:")).length;
function backingUp(h) {
  const asked = ui.backupAsked[h.id];
  if (!asked) return false;
  if (isRunning(h) && Date.now() - asked.at < 30 * 60000 && lastBackup(h)?.id === asked.last && noBackups(h) <= asked.failed) return true;
  delete ui.backupAsked[h.id];
  return false;
}

// A world's backups: when the last was made, one made now, and one restored, which asks first.
// `h.backups`: newest first, each { id, at, bytes, before_restore }.
function backupsBlock(h, running) {
  const all = h.backups;
  const last = lastBackup(h);
  const busy = backingUp(h);
  const row = (label, body) => `<div class="share-row"><span class="lab">${label}</span>${body}</div>`;
  const now = `<button class="btn mini-btn" data-srv-backup="${h.id}" ${running && !h.busy && !busy ? "" : "disabled"} title="${running ? "The world keeps running." : "Start the world first."}">${busy ? "Backing Up..." : "Back Up Now"}</button>`;
  const made = row("LAST BACKUP", `<span>${last ? `${esc(momentOf(last.at))} <span class="muted small">(${bytesText(last.bytes)})</span>` : "None yet"}</span>${now}`);
  if (!all.length) return `<div class="aligned">${made}</div>`;
  const pick = all.find((b) => b.id === ui.backupPick[h.id]) ?? all[0];
  if (ui.confirmRestore === h.id) {
    return `<div class="aligned">${made}
      <div class="confirm"><p class="warn">Restore ${esc(h.settings.name)} to ${esc(momentOf(pick.at))}?</p>
      <p class="small">Characters and accounts go back to how they were then. A backup of the current ones is made first.</p>
      <div class="btns"><button class="btn mini-btn" data-srv-restore="${h.id}" data-backup="${esc(pick.id)}">Restore</button><button class="btn mini-btn" data-act="restore-cancel">Cancel</button></div></div></div>`;
  }
  const options = all.map((b) => `<option value="${esc(b.id)}" ${b === pick ? "selected" : ""}>${esc(momentOf(b.at))}${b.before_restore ? " (before restoring)" : ""}</option>`).join("");
  const why = running ? "Stop the world first." : "";
  return `<div class="aligned">${made}
    ${row("RESTORE", `<select class="field mini" data-backup-pick="${h.id}" aria-label="The backup to restore">${options}</select>
      <button class="btn mini-btn" data-confirm-restore="${h.id}" data-backup="${esc(pick.id)}" ${running || h.busy ? "disabled" : ""} title="${esc(why)}">Restore...</button>`)}
    ${running ? `<p class="small muted">Stop the world to restore a backup.</p>` : ""}</div>`;
}

// Delete World, confirmed in place.
function deleteRow(h, running) {
  if (ui.confirmDelete === h.id) {
    return `<div class="share-row confirm"><span class="warn">Delete ${esc(h.settings.name)}? Its characters, accounts and world database go with it.</span>
      <button class="btn mini-btn" data-srv-delete="${h.id}">Delete World</button><button class="btn mini-btn" data-act="delete-cancel">Cancel</button></div>`;
  }
  const why = running ? "Stop the world first." : h.service ? "Disable the system service first." : "";
  return `<div class="share-row"><button class="btn mini-btn" data-confirm-delete="${h.id}" ${running || h.busy || h.service ? "disabled" : ""} title="${esc(why)}">Delete World</button></div>`;
}

// The world base a world plays, in words: the world release it follows, else ACE's world for its
// era and the release it was made from (a Yalain world's, `Yalain` and the release of its world
// database), its own world database, or nothing yet.
const releaseName = (w) => (w.made_of ? [w.made_of.title, w.named && monthWords(w.named)].filter(Boolean).map(esc).join(", ") : w.named ? `${esc(monthWords(w.named))} (${esc(w.release)})` : `${esc(w.name)} ${esc(w.release)}`);
function worldBase(h) {
  const plays = h.plays ?? {};
  if (plays.database === "own") return `The world's own: <code>${esc(plays.pack)}</code>`;
  if (plays.database === "era" && !h.prepared) return "Not downloaded yet";
  const w = h.world_release;
  if (plays.database === "era" && w?.from_ace != null) return `Your ACE server's${w.from_ace ? `, from ${esc(w.from_ace)}` : ""}`;
  if (plays.database === "era" && w?.release) return releaseName(w);
  if (h.game === "auberean") return `Yalain${plays.base?.version ? ` ${esc(plays.base.version)}` : ""}`;
  return esc(baseName(h.settings.era, plays.base));
}

// The worlds a hosted world's world builder offers to publish to it: Lyceum's, each its
// world.toml, or (a Yalain world's) Athenaeum's, each its folder.
function builderWorlds(h) {
  if (h.game === "auberean") return (ac2().worlds ?? []).map((w) => ({ path: w.path, name: worldName(`${w.path}/world.toml`) }));
  // One of months is hosted a month at a time, not published.
  return (comp("lyceum")?.worlds ?? []).filter((w) => !w.months).map((w) => ({ path: w.path, name: worldName(w.path) }));
}

// The Lyceum world a world plays, or that it plays its world base unmodified; and the ways to
// publish one, publish the newest saved, or go back to the world base. A Yalain world's is the
// same with Athenaeum's worlds, which publish without the editor.
function lyceumBlock(h, running) {
  const ath = h.game === "auberean";
  const builder = ath ? "Athenaeum" : "Lyceum";
  const p = h.publication;
  const lyceum = ath || ready("lyceum");
  // A month of the person's own world takes what they changed since when they say so.
  const of = h.world_release?.made_of;
  if (of) {
    const why = !lyceum ? "Download Lyceum first." : running ? "Stop the world first." : "Brings in what you have changed in your world since. Characters are kept.";
    return `<div class="aligned"><div class="share-row"><span class="lab">MADE FROM</span><span title="${esc(of.world)}">${worldBase(h)}</span></div>
      <div class="share-row"><button class="btn mini-btn" data-act="month-again" ${lyceum && !running && !h.busy ? "" : "disabled"} title="${esc(why)}">Make It Again</button><span class="muted small">With your changes since.</span></div></div>`;
  }
  const busy = !!h.busy || (!ath && !!comp("lyceum")?.busy);
  const playing = p
    ? `${builder} world <b>${esc(p.key)}</b>${p.revision ? ` version <b>${p.revision}</b>` : ""}`
    : "Unmodified.";
  const why = !lyceum ? "Download Lyceum first." : running ? "Stop the world first." : "";
  let publish;
  if (p && h.source_gone) {
    publish = `<div class="share-row"><span class="muted small">The ${builder} world it was published from is gone.</span></div>`;
  } else if (p) {
    const latest = h.unpublished_changes === false;
    const next = latest ? `<b>${esc(p.key)}</b>${p.revision ? ` version <b>${p.revision}</b>` : ""} is the latest`
      : `<b>${esc(p.key)}</b>${p.revision ? ` version <b>${p.revision + 1}</b>` : ""}`;
    publish = `<div class="share-row"><button class="btn mini-btn" data-srv-republish="${h.id}" ${lyceum && !running && !busy && !latest ? "" : "disabled"} title="${esc(latest ? "The saved world is the one published." : why)}">Publish Latest</button><span>${next}</span></div>`;
  } else {
    const worlds = builderWorlds(h);
    const pick = ui.publishPick[h.id] ?? worlds[0]?.path ?? "";
    const options = worlds.map((w) => `<option value="${esc(w.path)}" ${w.path === pick ? "selected" : ""} title="${esc(w.path)}">${esc(w.name)}</option>`).join("")
      + `<option value="" ${pick === "" ? "selected" : ""}>Other...</option>`;
    publish = `<div class="share-row"><button class="btn mini-btn" data-srv-publish="${h.id}" ${lyceum && !running && !busy ? "" : "disabled"} title="${esc(why)}">Publish ${builder} World</button>
      <select class="field mini" data-publish-pick="${h.id}" aria-label="The ${builder} world to publish" ${lyceum ? "" : "disabled"}>${options}</select></div>`;
  }
  if (h.world_release?.from_ace != null) {
    return `<div class="aligned"><div class="share-row"><span class="lab">WORLD BASE</span><span>${worldBase(h)}</span></div>
      <p class="small muted">This world keeps the world your ACE server had. Publish Lyceum worlds to another one.</p></div>`;
  }
  return `<div class="aligned"><div class="share-row"><span class="lab">WORLD BASE</span><span>${worldBase(h)}</span></div>
    <div class="share-row"><span class="lab">RUNNING</span><span>${playing}</span></div>
    ${publish}
    <div class="share-row"><button class="btn mini-btn" data-srv-unpublish="${h.id}" ${p && !running && !h.busy ? "" : "disabled"} title="${p ? "The world goes back to its world base, and its era and game data may change again." : "It plays its world base already."}">Restore World Base</button></div>
    ${running ? `<p class="small muted">Stop the world to publish or restore its world base.</p>` : ""}</div>`;
}

function serverPage() {
  const h = serverBy(ui.serverId);
  if (!h) { ui.screen = "server"; return serverList(); }
  const [dot] = PHASES[h.status.phase] ?? ["unknown"];
  const u = h.update ?? {};
  const note = h.making ? null : h.busy ?? h.status.message ?? h.message;
  const running = isRunning(h);
  const offered = u.version && !u.pending;
  // A Yalain world has what Empyrean's has, with Athenaeum's worlds for Lyceum's.
  const empyrean = (h.game ?? "dereth") === "dereth";
  const server = serverOf(h.game).name;
  const advanced = `<div class="aligned">${updatesBlock(h)}
    ${worldBlock(h)}
    <div class="share-row"><button class="btn mini-btn" data-srv-folder="${h.id}" title="${esc(h.folder)}">Open world folder</button></div>
    ${serviceRow(h, running)}
    ${listRow(h)}
    ${deleteRow(h, running)}</div>`;
  return `<div class="column wide" style="height:100%">
      <section class="panel grow"><header><button class="btn icon-btn back" data-go="server" title="Back to your world servers">${CHEVRON_LEFT}</button><h1>${esc(h.settings.name.toUpperCase())}</h1>
          ${serverPrimary(h)}<button class="btn" data-srv-play="${h.id}" ${h.status.phase === "running" ? "" : "disabled"}>Play</button>
          <button class="btn" data-act="srv-settings">Settings</button></header>
        <div class="scroll">
          <div class="facts">${bead(dot)}<span>${esc(serverFacts(h))}</span></div>
          ${note ? `<p class="small ${h.status.phase === "failed" ? "bad" : ""}">${esc(note)}</p>` : ""}
          ${makingBlock(h)}
          ${h.prepared || h.making ? "" : `<p class="small warn">Before its first start the world needs its world database, a one-time download. Get world database fetches it.</p>`}
          ${offered ? `<p class="small warn">${server} ${esc(u.version)} is out. It is under Advanced.</p>` : ""}
          ${fold(`fold-connect-${h.id}`, "CONNECT", connectBlock({ kind: "host", id: h.id, name: h.settings.name, port: h.settings.port, bind: h.settings.bind, game: h.game }), true)}
          ${fold(`fold-console-${h.id}`, "CONSOLE", consoleBlock({ kind: "host", id: h.id, game: h.game, logs: h.logs, commands: h.status.phase === "running", exportable: true, empty: `Nothing yet. ${server}'s output shows here while the world runs.` }), true)}
          ${fold(`fold-lyceum-${h.id}`, empyrean ? "LYCEUM" : "ATHENAEUM", lyceumBlock(h, running), !!h.publication || !!h.world_release?.made_of)}
          ${h.backups ? fold(`fold-backups-${h.id}`, "BACKUPS", backupsBlock(h, running), false) : ""}
          ${fold(`fold-advanced-${h.id}`, "ADVANCED", advanced, !!offered)}
        </div>
      </section>
    </div>`;
}

// The log levels `server.log_level` takes, as the file writes them.
const LOG_LEVELS = ["error", "warn", "info", "debug", "trace"];

// A value written the same way whatever order its keys were set in, to tell edited settings from
// the saved ones.
const stable = (v) => Array.isArray(v) ? `[${v.map(stable).join(",")}]`
  : v && typeof v === "object" ? `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${stable(v[k])}`).join(",")}}`
  : JSON.stringify(v);

// Settings as they are saved: the allowed pages one to a line, blank lines dropped.
function cleanSettings(s) {
  const c = structuredClone(s);
  if (c.websocket) c.websocket.allowed_origins = (c.websocket.allowed_origins ?? []).map((o) => o.trim()).filter(Boolean);
  return c;
}

// Sets a setting by its path in the form: `name`, or `websocket.listen`.
function setField(s, path, v) {
  const keys = path.split(".");
  let o = s;
  for (const k of keys.slice(0, -1)) o = o[k] ??= {};
  o[keys[keys.length - 1]] = v;
}
const getField = (s, path) => path.split(".").reduce((o, k) => o?.[k], s);

// A date from seconds since 1970, as a person writes it.
function dateOf(seconds) {
  const d = new Date(seconds * 1000);
  return longDate(`${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`);
}

// The era a world is set to play: its label, the data files it is drawn from (`needs`), and its
// own systems.
const eraOf = (name) => ui.snap.eras.find((e) => e.name === (name || "eor")) ?? ui.snap.eras[0];

// After the era changes, the game data follows it to the kind of data files the new era plays,
// unless the files chosen are of that kind already.
function eraChanged(s) {
  const sets = librarySets(eraOf(s.era)?.needs ?? "modern");
  if (!sets.some((set) => set.path === s.dats)) s.dats = (sets.find((set) => set.origin.kind === "shared") ?? sets[0])?.path ?? s.dats;
}

// A world's settings as its Settings screen edits them: a copy, with the page Dereth is played
// from among the allowed pages of a world that names none. Like any change, that is written only
// when the person saves.
function editCopy(h) {
  const s = structuredClone(h.settings);
  s.websocket ??= {};
  if (!(s.websocket.allowed_origins ?? []).some((o) => o.trim())) s.websocket.allowed_origins = [PLAY_PAGE];
  return s;
}

// The form for a new world, an Empyrean one's on a month: of the person's own world `own`, when
// that is what is hosted ({ path, title }), which is also what it is called at first.
function newWorld(own = null) {
  ui.serverDraft = newServerDraft(own?.title);
  ui.serverDraft.world = own;
  if (realmGame() === "dereth") return readMonths();
  render();
}

// The network key's row: a box to paste it into and Save, or, once it is kept, only that it is.
// A kept key is never drawn again.
function keyField(h) {
  const draft = ui.keyDraft?.id === h.id ? ui.keyDraft : null;
  if (h.plays?.network_key && !draft?.replacing) {
    return `<div class="pair"><span class="small fit">Key saved</span><button class="btn mini-btn" data-act="key-replace">Replace</button></div>`;
  }
  return `<div class="pair"><input id="set-fed-key" class="field" type="password" data-key-field autocomplete="off" spellcheck="false" placeholder="Paste the key from the Dereth Network" value="${esc(draft?.text ?? "")}"${tipOf(TIP_KEY)}>
      <button class="btn mini-btn" data-act="key-save" ${draft?.text?.trim() && !h.busy ? "" : "disabled"}>Save</button>
      ${draft?.replacing ? `<button class="btn mini-btn" data-act="key-cancel">Cancel</button>` : ""}</div>`;
}

// A world's Settings: everything that matters in its empyrean.toml, a folding section to each
// part. The rest stays in the file, which Open empyrean.toml opens.
function settingsPage() {
  const h = serverBy(ui.serverId);
  if (!h) { ui.screen = "server"; return serverList(); }
  if (ui.serverEdit?.id !== h.id) ui.serverEdit = { id: h.id, settings: editCopy(h) };
  const s = ui.serverEdit.settings;
  const changed = stable(cleanSettings(s)) !== stable(cleanSettings(editCopy(h)));
  const running = isRunning(h);
  const plays = h.plays ?? {};
  // A world that plays a Lyceum world keeps the era and data files it was published for, and a
  // published one sends its data to Dereth players. One that plays the New Dereth data set is held
  // to neither, and sends its land.
  const built = !!plays.data_set || !!plays.month_files;
  const locked = !!plays.dat_overlay && !built;
  // One that came from an ACE server keeps its era too.
  const eraKept = locked ? "Set by the Lyceum world it plays." : h.world_release?.from_ace != null ? "It came from your ACE server." : "";
  const sends = !!plays.published || built;
  const era = eraOf(s.era);
  const id = h.id;
  // The file the world keeps its settings in.
  const config = h.game === "auberean" ? "yalain.toml" : "empyrean.toml";

  // The eras the launcher offers, and the one the world plays, which it keeps.
  const eras = ui.snap.eras.filter((e) => e.offered || e.name === h.settings.era).map((e) => `<option value="${esc(e.name)}" ${s.era === e.name ? "selected" : ""}>${esc(e.label)}</option>`).join("");
  // The world base: the one it plays, or the one saving switches it to.
  const eraChangedHere = s.era !== h.settings.era;
  const next = eraChangedHere && plays.database === "era" ? (plays.era_bases ?? []).find((b) => b.era === s.era) : null;
  const database = eraChangedHere && plays.database === "era" ? `Saving will switch world base to ${esc(baseName(s.era, next))}`
    : worldBase(h);
  // Infiltration and the end of retail can still take ACE's world database instead of
  // empyrean-world's, the operator's choice. A month is made from empyrean-world alone.
  const month = h.world_release?.month;
  const aceToo = !month && (s.era === "eor" || s.era === "infiltration");
  const getDatabase = plays.database === "era" && !h.prepared && !eraChangedHere
    ? `<button class="btn mini-btn" data-srv-prepare="${id}" ${running || h.busy ? "disabled" : ""}>Get world database</button>${aceToo ? `<button class="btn mini-btn" data-srv-prepare-ace="${id}" ${running || h.busy ? "disabled" : ""} title="ACE's world database from GitHub, in place of empyrean-world's.">Use ACE's instead</button>` : ""}` : "";
  const world = `<div class="form long-labels">
      ${formRow("set-name", "NAME", textField("set-name", "name", s))}
      ${month ? "" : formRow("set-era", "ERA", `<select id="set-era" class="field" data-srv-field="era" ${eraKept ? `disabled${tipOf(eraKept)}` : ""}>${eras}</select>`)}
      ${monthRows(h, running, changed)}
      ${month ? monthDataRow(s.dats) : formRow("set-dats", "GAME DATA", datsField("set-dats", s, locked))}
      <span class="lab">WORLD BASE</span><div class="pair"><span class="small">${database}</span>${getDatabase}</div>
      ${formRow("set-welcome", "WELCOME", `<textarea id="set-welcome" class="field area" rows="3" data-srv-field="welcome" placeholder="Welcome to ${esc(s.name)}!"${tipOf(TIP_WELCOME)}>${esc(s.welcome ?? "")}</textarea>`, { tip: TIP_WELCOME })}
      ${portRow("set-port", s)}
    </div>`;

  const players = `<div class="form long-labels">
      ${checkRow("set-others", "ALLOW OTHER PLAYERS", "others", othersAllowed(s), { tip: TIP_OTHERS })}
      ${s.bind !== "127.0.0.1" && s.bind !== "0.0.0.0" && s.bind !== "::1" ? `<p class="note muted">Listens on ${esc(s.bind)}, as ${config} says.</p>` : ""}
      ${checkRow("set-accounts", "AUTOMATICALLY CREATE ACCOUNTS", "accounts", s.accounts, { tip: TIP_ACCOUNTS })}
      ${formRow("set-max", "MAXIMUM PLAYERS", `<input id="set-max" class="field narrow-field" type="number" min="1" max="10000" data-srv-field="max_players" value="${esc(s.max_players ?? 128)}">`)}
      ${formRow("set-per", "MAXIMUM PLAYERS FROM EACH ADDRESS", `<input id="set-per" class="field narrow-field" type="number" min="1" max="10000" data-srv-field="max_per_address" value="${s.max_per_address > 0 ? esc(s.max_per_address) : ""}" placeholder="No limit"${tipOf(TIP_PER_ADDRESS)}>`, { tip: TIP_PER_ADDRESS })}
      ${formRow("set-warn", "SHUTDOWN WARNING", `<div class="pair"><input id="set-warn" class="field narrow-field" type="number" min="0" max="99999" data-srv-field="shutdown_warning" value="${esc(s.shutdown_warning ?? 60)}"><span class="muted small">seconds</span></div>`)}
    </div>`;

  const said = s.systems ?? {};
  const on = systemsOver(ownSystems(h, s), said);
  // A month that isn't made yet hasn't said its systems.
  const unmade = month && plays.database === "era" && !plays.month_systems;
  // Whose systems they are before this world's changes.
  const whose = plays.month_systems ? h.world_release?.named?.title ?? h.world_release?.name ?? "its month" : era?.label;
  // The systems a person would look for by name, in the order they came, and any flag this world
  // changed; the other flags follow the era, folded away.
  const box = (f) => {
    const mine = f.name in said;
    return `<label class="check small ${mine ? "changed" : ""}" title="${mine ? `Changed from ${esc(whose)}` : `As ${esc(whose)} has it`}"><input type="checkbox" data-srv-system="${esc(f.name)}" ${on[f.name] ? "checked" : ""}>${esc(f.label)}${f.dated ? ` <span class="muted">(${esc(f.dated)})</span>` : ""}</label>`;
  };
  const shown = ui.snap.features.filter((f) => f.dated || f.name in said);
  const order = (f) => { const at = String(f.dated ?? "").match(/\d+/); return at ? Number(at[0]) : 9999; };
  const others = ui.snap.features.filter((f) => !f.dated && !(f.name in said));
  const systems = `<div class="features">${[...shown].sort((a, b) => order(a) - order(b)).map(box).join("")}</div>
    ${others.length ? fold(`set-other-rules-${id}`, "OTHER RULES", `<p class="small muted">These follow the ${plays.month_systems ? "month" : "era"}.</p><div class="features">${others.map(box).join("")}</div>`, false) : ""}
    <div class="btns" style="margin-top:8px"><button class="btn mini-btn" data-act="set-systems-reset" ${Object.keys(said).length ? "" : "disabled"}>Use defaults for ${esc(whose)}</button></div>`;

  // The endpoint on or off, and the pages that may connect to it, the page Dereth is played from
  // among them to begin with.
  const ws = s.websocket ?? {};
  const origins = ws.allowed_origins ?? [];
  const proxy = !!ws.behind_tls_proxy;
  const websocket = `<div class="form long-labels">
      ${checkRow("set-ws-enabled", "ENABLE WEBSOCKET CONNECTIONS", "websocket.enabled", !!ws.enabled, { tip: h.game === "auberean" ? TIP_PLAY_YALAIN : TIP_PLAY })}
      ${checkRow("set-ws-proxy", "BEHIND A TLS PROXY", "websocket.behind_tls_proxy", proxy, { tip: TIP_PROXY })}
      ${proxy ? "" : `${formRow("set-ws-cert", "CERTIFICATE", textField("set-ws-cert", "websocket.tls_certificate", s, `placeholder="The certificate file (PEM)"`))}
        ${formRow("set-ws-key", "KEY", textField("set-ws-key", "websocket.tls_private_key", s, `placeholder="Its private key file (PEM)"`))}`}
      ${formRow("set-ws-listen", "LISTEN", textField("set-ws-listen", "websocket.listen", s, `placeholder="0.0.0.0:9443"${tipOf(TIP_LISTEN)}`), { tip: TIP_LISTEN })}
      ${formRow("set-ws-origins", "ALLOWED PAGES", `<textarea id="set-ws-origins" class="field area" rows="2" data-srv-field="websocket.allowed_origins" placeholder="${PLAY_PAGE}"${tipOf(TIP_ORIGINS)}>${esc(origins.join("\n"))}</textarea>`, { tip: TIP_ORIGINS })}
      ${formRow("set-ws-public", "PUBLIC ADDRESS", textField("set-ws-public", "websocket.public_url", s, `placeholder="wss://play.example.org/ws"${tipOf(TIP_PUBLIC)}`), { tip: TIP_PUBLIC })}
    </div>`;

  const network = `<div class="form long-labels">
      ${checkRow("set-fed-on", "LINK TO THE DERETH NETWORK", "federation.enabled", !!s.federation?.enabled, { tip: TIP_LINK })}
      ${formRow("set-fed-slug", "SLUG", textField("set-fed-slug", "federation.slug", s, `placeholder="my-world"${tipOf(TIP_SLUG)}`), { tip: TIP_SLUG })}
      ${formRow("set-fed-key", "KEY", keyField(h), { tip: TIP_KEY })}
      <span></span><div class="pair"><button class="btn mini-btn" data-url="${esc(h.register_link ?? NETWORK_REGISTER)}" title="The Dereth Network's page for operators">Link this world</button>
        ${h.listed ? `<span class="good small">Listed on the Dereth Network.</span>` : `<span class="muted small">Not listed yet.</span>`}</div>
    </div>`;

  const patching = `<details class="notes" id="set-patching-${id}"><summary>Patching</summary>
      <div class="form long-labels" style="margin-top:8px">
        ${checkRow("set-patch-on", "SEND TO DERETH CLIENTS", "patching.enabled", sends || (s.patching?.enabled ?? true), { tip: "Sends the Lyceum world's data to a Dereth client that joins without it. Off, such a client is turned away.", locked: sends, note: sends ? (plays.data_set ? "This is how players get New Dereth's land." : plays.month_files ? "This is how players get the month's data files." : "This is how players get the Lyceum world.") : "" })}
        ${formRow("set-patch-records", "RECORDS A MINUTE", `<input id="set-patch-records" class="field narrow-field" type="number" min="0" data-srv-field="patching.records_per_minute" value="${esc(s.patching?.records_per_minute ?? 60000)}">`)}
        ${formRow("set-patch-bytes", "BYTES A SECOND", `<input id="set-patch-bytes" class="field narrow-field" type="number" min="1" data-srv-field="patching.bytes_per_second" value="${esc(s.patching?.bytes_per_second ?? 1048576)}">`)}
      </div></details>`;
  const lyceum = `${h.publication ? `<p class="small" title="${esc(h.publication.source)}">Plays the Lyceum world <b>${esc(h.publication.key)}</b>${h.publication.revision ? ` version ${h.publication.revision}` : ""}${plays.published ? `, published ${esc(dateOf(plays.published))}` : ""}.</p>`
      : plays.data_set ? `<p class="small" title="${esc(plays.dat_overlay)}">Plays the New Dereth data set from your Library.</p>`
      : plays.month_files ? `<p class="small">Plays its month's own data files.</p>`
      : plays.dat_overlay ? `<p class="small">Plays the data overlay in <code>${esc(plays.dat_overlay)}</code>.</p>`
      : `<p class="small muted">Plays no Lyceum world. Publish one from the world's page, under Lyceum.</p>`}
    ${plays.content_overlay ? `<p class="small muted">Changes to its content made in the world are kept in <code>${esc(plays.content_overlay)}</code>.</p>` : ""}
    ${plays.dat_overlay ? patching : ""}`;

  const levels = LOG_LEVELS.map((v) => `<option value="${v}" ${s.log_level === v ? "selected" : ""}>${v}</option>`).join("");
  const advanced = `<div class="form long-labels">
      ${formRow("set-log", "LOG LEVEL", `<select id="set-log" class="field narrow-select" data-srv-field="log_level">${levels}</select>`)}
    </div>`;

  // A Yalain world's settings are kept in yalain.toml, in empyrean.toml's form: the same rows
  // where Yalain has the setting.
  const yalain = h.game === "auberean";
  const yalainWorld = `<div class="form long-labels">
      ${formRow("set-name", "NAME", textField("set-name", "name", s))}
      ${formRow("set-dats", "GAME DATA", datsField("set-dats", s, false, "auberean"))}
      <span class="lab">WORLD BASE</span><div class="pair"><span class="small">${worldBase(h)}</span>${getDatabase}</div>
      ${formRow("set-welcome", "WELCOME", `<textarea id="set-welcome" class="field area" rows="3" data-srv-field="welcome" placeholder="No message"${tipOf(TIP_YALAIN_WELCOME)}>${esc(s.welcome ?? "")}</textarea>`, { tip: TIP_YALAIN_WELCOME })}
      ${formRow("set-rules", "RULES", `<select id="set-rules" class="field narrow-select" data-srv-field="ruleset"${tipOf(TIP_YALAIN_RULES)}>${YALAIN_RULESETS.map(([v, l]) => `<option value="${v}" ${(s.ruleset ?? "standard") === v ? "selected" : ""}>${l}</option>`).join("")}</select>`, { tip: TIP_YALAIN_RULES })}
      ${portRow("set-port", s, "auberean")}
    </div>`;
  const athenaeum = h.publication
    ? `<p class="small" title="${esc(h.publication.source)}">Plays the Athenaeum world <b>${esc(h.publication.key)}</b>${h.publication.revision ? ` version ${h.publication.revision}` : ""}${plays.published ? `, published ${esc(dateOf(plays.published))}` : ""}.</p>`
    : plays.database === "own" ? `<p class="small">Plays the world database in <code>${esc(plays.pack)}</code>.</p>`
    : `<p class="small muted">Plays no Athenaeum world. Publish one from the world's page, under Athenaeum.</p>`;
  const sections = yalain
    ? `${fold(`set-world-${id}`, "WORLD", yalainWorld, true)}
          ${fold(`set-players-${id}`, "PLAYERS", players, true)}
          ${fold(`set-websocket-${id}`, "WEBSOCKET", websocket, false)}
          ${fold(`set-network-${id}`, "DERETH NETWORK", network, false)}
          ${fold(`set-athenaeum-${id}`, "ATHENAEUM WORLD", athenaeum, !!h.publication)}
          ${fold(`set-advanced-${id}`, "ADVANCED", advanced, false)}
          <div class="btns" style="margin-top:14px"><button class="btn" data-srv-config="${id}" title="${esc(h.folder)}">Open yalain.toml</button><span class="muted small">Everything else is in yalain.toml.</span></div>`
    : `${fold(`set-world-${id}`, "WORLD", world, true)}
          ${fold(`set-players-${id}`, "PLAYERS", players, true)}
          ${unmade ? "" : fold(`set-systems-${id}`, "ERA SYSTEMS", systems, false)}
          ${fold(`set-websocket-${id}`, "WEBSOCKET", websocket, false)}
          ${fold(`set-network-${id}`, "DERETH NETWORK", network, false)}
          ${fold(`set-lyceum-${id}`, "LYCEUM WORLD", lyceum, locked)}
          ${fold(`set-advanced-${id}`, "ADVANCED", advanced, false)}
          <div class="btns" style="margin-top:14px"><button class="btn" data-srv-config="${id}" title="${esc(h.folder)}">Open empyrean.toml</button><span class="muted small">Everything else is in empyrean.toml.</span></div>`;
  return `<div class="column wide" style="height:100%">
      <section class="panel grow"><header><button class="btn icon-btn back" data-act="set-close" title="Back to the world">${CHEVRON_LEFT}</button><h1>SETTINGS</h1>
          <span class="muted small">${esc(h.settings.name)}</span>
          <button class="btn" data-act="set-cancel" ${changed ? "" : "disabled"}>Undo changes</button>
          <button class="btn" data-act="srv-save" ${changed && !h.busy ? "" : "disabled"}>Save</button></header>
        <div class="scroll">
          ${running ? `<p class="small warn">The world reads its settings when it starts: changes take effect at its next start.</p>` : ""}
          ${h.message?.startsWith("Saved") || h.busy ? `<p class="small">${esc(h.busy ?? h.message)}</p>` : ""}
          ${sections}
        </div>
      </section>
    </div>`;
}

// A world the launcher found running on this computer, or remembers: what it is, who runs it, its
// log and console, and its folders.
function localPage() {
  const w = localBy(ui.localKey);
  if (!w) { ui.screen = "server"; return serverList(); }
  const control = controlText(w);
  const c = w.control;
  const places = [["folder", "Folder", w.folder], ["config", w.config ? w.config.split(/[\\/]/).pop() : "Config", w.config], ["data", "Data", w.data], ["dats", "Game data", w.dats], ["log", "Log", w.log]]
    .filter(([, , path]) => path)
    .map(([place, label, path]) => `<button class="btn mini-btn" data-reveal-local="${esc(w.key)}" data-place="${place}" title="${esc(path)}">${esc(label)}</button>`).join("");
  const stoppable = w.running && (w.ours || w.channel || c?.can_control);
  const buttons = [
    !w.running && !w.cannot_start ? `<button class="btn" data-local-start="${esc(w.key)}">Start</button>` : "",
    stoppable ? `<button class="btn" data-local-stop="${esc(w.key)}" data-now="${w.stopping && w.ours ? 1 : 0}" title="${w.stopping && w.ours ? "Ends it at once, without saving" : "Asks it to save and stop"}">${w.stopping && w.ours ? "Stop now" : "Stop"}</button>` : "",
    `<button class="btn" data-local-play="${esc(w.key)}" ${w.running && w.port != null && w.state !== "offline" ? "" : "disabled"}>Play</button>`,
  ].join("");
  const service = !c ? "" : c.can_grant
    ? `<div class="share-row"><button class="btn mini-btn" data-allow-service="${esc(w.key)}" title="Windows asks for administrator permission once">Let the launcher start and stop this service</button></div>`
    : !c.can_control && c.start_command ? `<p class="small muted">Start it with <code>${esc(c.start_command)}</code>${w.channel ? "" : `, and stop it with <code>${esc(c.stop_command)}</code>`}.</p>` : "";
  const takes = (w.ours || w.channel) && !w.stopping;
  const advanced = `${places ? `<div class="share-row">${places}</div>` : ""}
    ${w.software === "empyrean" ? `<div class="share-row">${w.listed ? `<span class="good">Listed on the Dereth Network.</span>` : `<button class="btn mini-btn" data-url="${NETWORK_REGISTER}">List on the Dereth Network</button>`}</div>` : ""}
    ${!w.running ? `<div class="share-row"><button class="btn mini-btn" data-local-forget="${esc(w.key)}">Forget this world</button></div>` : ""}`;
  const empty = w.log || w.channel ? "The log is empty." : w.software === "empyrean" && !w.ours ? "Empyrean writes its log where it was started: the launcher can't see it." : "The launcher found no log.";
  return `<div class="column wide" style="height:100%">
      <section class="panel grow"><header><button class="btn icon-btn back" data-go="server" title="Back to your world servers">${CHEVRON_LEFT}</button><h1>${esc(w.name.toUpperCase())}</h1>${buttons}</header>
        <div class="scroll">
          <div class="facts">${bead(localDot(w))}<span>${esc(localFacts(w))}</span></div>
          ${control ? `<p class="small muted">${esc(control)}</p>` : ""}
          ${service}
          ${w.stopping ? `<p class="small warn">Saving and stopping.${w.ours ? " Stop now ends it at once, without saving." : ""}</p>` : ""}
          ${w.message ? `<p class="small bad">${esc(w.message)}</p>` : ""}
          ${fold(`fold-connect-${w.key}`, "CONNECT", connectBlock({ kind: "local", id: w.key, name: w.name, port: w.port, bind: w.host }), true)}
          ${fold(`fold-console-${w.key}`, takes ? "CONSOLE" : "LOG", consoleBlock({ kind: "local", id: w.key, logs: w.logs, commands: takes, exportable: false, empty }), true)}
          ${fold(`fold-advanced-${w.key}`, "ADVANCED", advanced, false)}
        </div>
      </section>
    </div>`;
}

// ----- Build a world

// What a Lyceum world changes, counted, as Lyceum says, in words: only what it changes at all.
const FACT_WORDS = [
  ["terrain", "landblock with terrain edits", "landblocks with terrain edits"],
  ["statics", "static", "statics"],
  ["buildings", "building", "buildings"],
  ["dungeons", "dungeon", "dungeons"],
  ["rooms", "room", "rooms"],
  ["spawns", "spawn", "spawns"],
  ["weenies", "weenie", "weenies"],
  ["textures", "new texture", "new textures"],
  ["models", "new model", "new models"],
];
function factsText(facts) {
  const said = FACT_WORDS.filter(([k]) => facts?.[k] > 0).map(([k, one, many]) => `${facts[k]} ${facts[k] === 1 ? one : many}`);
  return said.length ? said.join(" · ") : "Nothing changed yet.";
}

// The servers a Lyceum world is exported for.
const EXPORT_TARGETS = [["empyrean", "Empyrean"], ["ace", "ACE"], ["gdle", "GDLE"]];

// The ways to edit world `w`: its content, and its land and dungeons, each where it can be.
function editButtons(w, on, why = "") {
  const button = (edit, label, does) => `<button class="btn" data-lyceum-world="${esc(w.path)}" data-edit="${edit}" ${on ? "" : "disabled"} title="${esc(why || does)}">${label}</button>`;
  return (w.content ? button("content", "Edit Content", "Creatures, items, quests and where they are") : "")
    + (w.land ? button("land", "Edit Land &amp; Dungeons", "The land, buildings and dungeons") : "");
}

// A Lyceum world's row: its name with where it is under it, and the ways to edit it; opened, what it changes,
// and the ways to export it and to publish it to a world you host.
function lyceumRow(w, on, busy) {
  const c = comp("lyceum");
  const open = ui.lyOpen === w.path;
  const updating = c?.world_work?.world === w.path;
  // A Lyceum world is published to the Empyrean worlds you host.
  const hosts = (ui.snap.hosts ?? []).filter((h) => (h.game ?? "dereth") === "dereth");
  const btns = `${editButtons(w, on && !busy && !updating, updating ? "This world is being updated." : "")}
    ${w.fetched ? `<button class="btn" data-ly-update="${esc(w.path)}" ${!busy && !c?.running && !c?.world_work ? "" : "disabled"} title="Update to the latest official world version.">Update</button>` : ""}
    ${w.outdated ? `<button class="btn" data-lyceum-upgrade="${esc(w.path)}" ${on && !busy && !c.running ? "" : "disabled"} title="Bring the world's files up to this Lyceum's format, keeping a backup">Upgrade</button>` : ""}`;
  const row = `<div class="row ly-row" data-ly-row="${esc(w.path)}"><span class="fold-mark">${open ? "▾" : "▸"}</span>
      <div class="grow"><div class="name">${esc((w.months && w.title) || worldName(w.path))}</div><div class="sub" title="${esc(w.path)}">${esc(w.fetched ?? (w.begins ? `Starts from ${w.begins}` : parentOf(w.path)))}</div>
      ${w.outdated ? `<div class="sub warn">Its files are in an earlier format.</div>` : ""}
      ${landAsk(w)}${lyceumUpdateAsk(w)}${worldWork(w.path)}</div>
      <div class="btns">${btns}</div></div>`;
  if (!open) return row;
  const target = ui.lyExport[w.path] ?? "empyrean";
  const exportOpts = EXPORT_TARGETS.map(([v, l]) => `<option value="${v}" ${v === target ? "selected" : ""}>${l}</option>`).join("");
  const hostId = hosts.some((h) => h.id === ui.lyPublish[w.path]) ? ui.lyPublish[w.path] : hosts[0]?.id;
  const host = hosts.find((h) => h.id === hostId);
  const hostOpts = hosts.map((h) => `<option value="${esc(h.id)}" ${h.id === hostId ? "selected" : ""}>${esc(h.settings.name)}</option>`).join("");
  const publishWhy = !hosts.length ? "Make a world in Empyrean first." : host && isRunning(host) ? `Stop ${host.settings.name} first.` : "";
  // A world of months is opened, changed and sent on in Lyceum, and hosted a month at a time: it is
  // neither exported nor published.
  if (w.months) {
    const why = !ready("empyrean") ? "Download Empyrean first." : !on ? "Download Lyceum first." : w.begins ? "Host it, with your changes." : "Host a month of it, with your changes.";
    return `<div class="ly-world open">${row}<div class="ly-detail" data-stop>
      ${w.begins ? `<p class="small muted">${esc(parentOf(w.path))}</p>` : ""}
      ${w.made_from ? `<div class="strip"><span><b>MADE FROM</b>Dereth ${esc(w.made_from)}</span></div>` : ""}
      <div class="ly-actions"><div class="share-row"><button class="btn mini-btn" data-act="ly-host" data-path="${esc(w.path)}" ${on && ready("empyrean") ? "" : "disabled"} title="${esc(why)}">Host This</button></div>
      ${lyceumDeleteRow(w, busy, c?.running)}</div></div></div>`;
  }
  const facts = [["ERA", eraLabel(w.era) ?? w.era], ["SAVED", w.saved ? dateOf(w.saved) : "never"]];
  const detail = `<div class="ly-detail" data-stop>
      <div class="strip">${facts.map(([k, v]) => `<span><b>${k}</b>${esc(v)}</span>`).join("")}</div>
      ${w.facts ? `<p class="small">${esc(factsText(w.facts))}</p>` : ""}
      <div class="ly-actions"><div class="share-row"><button class="btn mini-btn" data-ly-export="${esc(w.path)}" ${on && !busy ? "" : "disabled"}>Export For</button>
        <select class="field mini" data-ly-export-pick="${esc(w.path)}" aria-label="The server to export for">${exportOpts}</select></div>
      <div class="share-row"><button class="btn mini-btn" data-ly-publish="${esc(w.path)}" ${on && !busy && hosts.length && !(host && isRunning(host)) && !host?.busy ? "" : "disabled"} title="${esc(publishWhy)}">Publish To</button>
        ${hosts.length ? `<select class="field mini" data-ly-publish-pick="${esc(w.path)}" aria-label="The world you host to publish it to">${hostOpts}</select>` : `<span class="muted small">You host no worlds yet.</span>`}</div>
      ${lyceumDeleteRow(w, busy, c?.running)}</div>
    </div>`;
  return `<div class="ly-world open">${row}${detail}</div>`;
}

// A world built on New Dereth's land, when that isn't on this computer: where it is built, or the folder of one that
// was built elsewhere.
function landAsk(w) {
  if (ui.lyNoLand !== w.path) return "";
  return `<div class="share-row confirm" data-stop><span class="warn">New Dereth's land isn't built on this computer yet.</span>
    <button class="btn mini-btn" data-act="ly-land-build" title="Its data files are made in the Library, from Asheron's Call 2's">Go to Library</button>
    <button class="btn mini-btn" data-act="ly-land-choose" data-path="${esc(w.path)}" title="Choose the folder with overlay_cell.dat and overlay_portal.dat">Choose Folder</button>
    <button class="btn mini-btn" data-act="ly-land-cancel">Cancel</button></div>`;
}

// Open world \`world\` in Lyceum, to change what \`edit\` says; with \`choose\`, over a land the player chooses.
async function openLyceum(world, edit, choose = false) {
  ui.lyNoLand = null;
  noLand(await act("open_lyceum", { world, edit, choose, dats: defaultDats(), classic: defaultClassicDats() }));
}

// A world that wasn't opened as its land isn't here says so in its row.
function noLand(opened) {
  if (opened?.kind !== "no_land") return;
  ui.lyNoLand = opened.world;
  render();
}

// An official world's Update over the player's own changes, asked in place: Yes replaces the folder
// with the newest release, No leaves it as it is.
function lyceumUpdateAsk(w) {
  if (ui.lyUpdateAsk !== w.path) return "";
  return `<div class="share-row confirm" data-stop><span class="warn">You have made changes to the world and updating will destroy those changes. Update?</span>
    <button class="btn mini-btn" data-ly-update="${esc(w.path)}" data-overwrite="1">Yes</button><button class="btn mini-btn" data-act="ly-update-cancel">No</button></div>`;
}

// Update a fetched world. One whose files the player changed is updated only once they say yes,
// which overwrites their changes.
async function updateLyceumWorld(world, overwrite) {
  ui.lyUpdateAsk = null;
  const r = await act("update_world_repository", { world, overwrite });
  if (r?.kind === "changed") { ui.lyUpdateAsk = world; render(); return; }
  if (r?.said) toast(r.said);
}

// What deleting a world does to the worlds that start from it, by their names.
function startsText(starts) {
  if (!starts.length) return "";
  const names = starts.length === 1 ? starts[0] : `${starts.slice(0, -1).join(", ")} and ${starts[starts.length - 1]}`;
  return ` ${names} ${starts.length === 1 ? "starts" : "start"} from it and can't be opened without it.`;
}

// A Lyceum world's Delete, confirmed in place.
function lyceumDeleteRow(w, busy, running) {
  if (ui.lyDelete === w.path) {
    return `<div class="share-row confirm"><span class="warn">Delete the Lyceum world ${esc(worldName(w.path))}?${esc(startsText(w.starts))}</span>
      <button class="btn mini-btn" data-ly-delete="${esc(w.path)}">Delete</button><button class="btn mini-btn" data-act="ly-delete-cancel">Cancel</button></div>`;
  }
  return `<div class="share-row"><button class="btn mini-btn" data-ly-confirm-delete="${esc(w.path)}" ${busy || running ? "disabled" : ""} title="${running ? "Cannot delete while Lyceum is open" : ""}">Delete</button></div>`;
}

// What Dereth's files take.
const DERETH_SIZE = "About 200 MB to download, and 1 GB on the disk";

// What a new world can start from: a month of Dereth, New Dereth, nothing, or Lyceum's sample.
const starts = () => [
  ["month", "A Month of Dereth", "The game as it was that month. Change its creatures, items, quests, land and dungeons."],
  ...(ui.snap.new_dereth ? [["newdereth", "New Dereth", "All of it. Change its land and dungeons too."]] : []),
  ["empty", "Empty World", "The game's own land, with only what you put there."],
  ["sample", "Sample World", "May 2014 with nine new pieces of armor, to see how your own are made."],
];

// A new Lyceum world's form, as it opens.
const lyceumDraft = (start) => ({ name: "", parent: null, start, month: "", era: "eor" });

// The new world's rows on what it starts from, and what that asks: which month, or which era's land.
function startRows(d) {
  if (d.start === "copy") return `<span class="lab">START FROM</span><div class="plain">All of Dereth's months, copied (740 MB)</div>`;
  const cards = starts().map(([v, name, says]) => `<button type="button" id="ly-start-${v}" class="${d.start === v ? "on" : ""}" data-ly-start="${v}" aria-pressed="${d.start === v}"><b>${name}</b><span>${says}</span></button>`).join("");
  let more = "";
  if (d.start === "month") {
    more = `<label class="lab" for="ly-month">MONTH</label>${ui.snap.dereth_here ? monthList(d) : derethNeeded()}`;
  } else if (d.start === "sample" && !ui.snap.dereth_here) {
    more = `<span class="lab">DERETH</span>${derethNeeded()}`;
  } else if (d.start === "empty") {
    const eras = [["eor", "End of Retail"], ["infiltration", "Infiltration"]].map(([v, l]) => `<option value="${v}" ${d.era === v ? "selected" : ""}>${l}</option>`).join("");
    more = `<label class="lab" for="ly-era">LAND</label><select id="ly-era" class="field" data-ly-field="era" style="max-width:260px">${eras}</select>`;
  }
  return `<span class="lab">START FROM</span><div class="era-cards start-cards" role="group" aria-label="Start from">${cards}</div>${more}`;
}

// Dereth's months by name, in the eras players know them by.
function monthList(d) {
  const m = ui.lyMonths;
  if (m?.why) return `<div class="plain bad">${esc(m.why)}</div>`;
  if (!m?.eras) return `<div class="plain muted">Reading the months…</div>`;
  const said = (id) => { const x = m.months.find((y) => y.id === id); return `${x.when}${x.title ? `, ${x.title}` : ""}`; };
  const groups = m.eras.filter((e) => e.months.length).map((e) => `<optgroup label="${esc(e.name)}">${e.months.map((id) => `<option value="${esc(id)}" ${id === d.month ? "selected" : ""}>${esc(said(id))}</option>`).join("")}</optgroup>`).join("");
  return `<select id="ly-month" class="field" data-ly-field="month" style="max-width:420px"><option value="" ${d.month ? "" : "selected"} disabled>Choose a month</option>${groups}</select>`;
}

// A month needs Dereth's files: the way to get them, and how far that has got.
function derethNeeded() {
  const working = comp("lyceum")?.world_work;
  const how = worldWork("Dereth");
  return how ? `<div>${how}</div>`
    : `<div class="pair"><span class="small">Dereth isn't on this computer yet. ${DERETH_SIZE}.</span><button class="btn" data-act="dereth-get" ${working ? "disabled" : ""}>Download</button></div>`;
}

// Read the months of the Dereth here for the new world's form, once for each Dereth.
async function readLyMonths() {
  const here = ui.snap.dereth_here;
  if (!here || ui.lyMonths?.world === here.world) return;
  ui.lyMonths = { world: here.world };
  let said;
  try { said = await api("dereth_months"); } catch (e) { said = { why: String(e) }; }
  ui.lyMonths = { ...said, world: here.world };
  render();
}

function makePage() {
  if (ui.realm !== "dereth") return athenaeumPage();
  const c = comp("lyceum");
  const on = ready("lyceum");
  const worlds = c?.worlds ?? [];
  const busy = c?.busy;
  // The official worlds (New Dereth's) the launcher fetched stay among the official worlds, never
  // among the player's own.
  const official = worlds.filter((w) => w.fetched);
  const mine = worlds.filter((w) => w.home && !w.fetched);
  const elsewhere = worlds.filter((w) => !w.home && !w.fetched);
  const rows = mine.map((w) => lyceumRow(w, on, busy)).join("")
    || `<p class="muted">${on ? "No worlds." : "Download Lyceum to build a world."}</p>`;
  const others = elsewhere.length
    ? `<h2>OTHER WORLDS</h2><div class="list">${elsewhere.map((w) => lyceumRow(w, on, busy)).join("")}</div>` : "";
  // The official worlds to fetch: those not in the folder for worlds yet.
  // Dereth itself is kept in the Library, where it is opened as it is, copied, and worlds start from it.
  const toCopy = (c?.offered ?? []).filter((o) => o.copied);
  const here = ui.snap.dereth_here;
  const free = !busy && !c?.world_work;
  // Dereth folds out once it is here, as the worlds beside it do.
  const open = here && ui.lyOpen === here.world;
  const canHost = ready("empyrean");
  const derethRow = (row) => !open ? row : `<div class="ly-world open">${row}<div class="ly-detail" data-stop>
      <p class="small muted">${esc(parentOf(here.world))}</p>
      <div class="ly-actions"><div class="share-row"><button class="btn mini-btn" data-act="dereth-host" ${canHost ? "" : "disabled"} title="${canHost ? "Host a month of it." : "Download Empyrean first."}">Host This</button></div></div></div></div>`;
  const copyRows = toCopy.map((o) => derethRow(`<div class="row ly-row ${here ? "" : "static"}" ${here ? `data-ly-row="${esc(here.world)}"` : ""}><span class="fold-mark">${!here ? "" : open ? "▾" : "▸"}</span><div class="grow"><div class="name">${esc(o.name)}</div>
      <div class="sub about" ${here ? `title="${esc(here.world)}"` : ""}>${esc(here ? here.version : o.about)}</div>${worldWork(o.name)}</div>
      <div class="btns">${here ? `${editButtons({ path: here.world, content: true }, on && free)}
        <button class="btn" data-act="dereth-get" ${free ? "" : "disabled"} title="Update to the latest official world version.">Update</button>`
        : `<button class="btn" data-act="dereth-get" ${on && free ? "" : "disabled"} title="${DERETH_SIZE}">Download</button>`}
        <button class="btn" data-act="ly-copy" ${on && free ? "" : "disabled"} title="Copy all of its months into a world of your own">Make Your Own</button></div></div>`)).join("");
  const toFetch = (c?.offered ?? []).filter((o) => !o.copied && !worlds.some((w) => w.home && worldName(w.path) === o.folder));
  const fetchRows = toFetch.map((o) => `<div class="row ly-row static"><span class="fold-mark"></span><div class="grow"><div class="name">${esc(o.name)}</div>
      <div class="sub about">${esc(o.about)}</div>${worldWork(o.name)}</div>
      <div class="btns"><button class="btn" data-ly-fetch="${esc(o.name)}" ${on && !busy && c?.home && ui.lyFetching !== o.name ? "" : "disabled"}>${ui.lyFetching === o.name ? "Downloading…" : "Download"}</button></div></div>`).join("");
  const officialRows = copyRows + official.map((w) => lyceumRow(w, on, busy)).join("") + fetchRows;
  const fetchable = officialRows ? `<h2>OFFICIAL WORLDS</h2><div class="list">${officialRows}</div>` : "";
  let pending = "";
  const d = ui.lyceumDraft;
  if (d) {
    const where = d.parent ?? c?.home ?? "";
    const ok = folderName(d.name) && !busy && !c?.world_work && !ui.lyMaking && (d.start !== "month" || d.month) && (d.start !== "sample" || ui.snap.dereth_here);
    pending = `<section class="panel pending"><header><h1>NEW WORLD</h1></header>
      <div class="form">
        <label class="lab" for="ly-name">NAME</label><input id="ly-name" class="field" data-ly-field="name" value="${esc(d.name)}">
        ${startRows(d)}
        <label class="lab" for="ly-parent">FOLDER</label>
        <div class="pair"><input id="ly-parent" class="field" data-ly-field="parent" value="${esc(where)}"><button class="btn" data-act="ly-parent">Choose</button></div>
      </div>
      <div class="btns end" style="margin-top:12px"><button class="btn" data-act="ly-cancel">Cancel</button><button class="btn" data-act="ly-create" ${ok ? "" : "disabled"}>${ui.lyMaking ? "Making…" : "Start Building"}</button></div></section>`;
  }
  // What the last action said (an upgrade's or an export's result), but not that the download is
  // ready, which the program's line already shows.
  const said = c?.message && !busy && c.message !== `Lyceum ${c.installed?.version} is ready.` ? `<p class="small ${c.error ? "bad" : ""}">${esc(c.message)}</p>`
    : busy && c?.message ? `<p class="small muted">${esc(c.message)}</p>` : "";
  return `<div class="column wide" style="height:100%">${pending}
      <section class="panel grow"><header>${brand("lyceum")}<h1>LYCEUM: BUILD A WORLD</h1>
          ${on && !d ? `<button class="btn" data-act="ly-new" ${busy ? "disabled" : ""}>+ New world</button>` : ""}
          ${on ? `<button class="btn" data-act="choose-lyceum-world" ${busy ? "disabled" : ""} title="Open any world, by its folder">Open World</button>` : ""}</header>
        <div class="scroll">
          ${programLine("lyceum")}${said}
          <div class="h2-row"><h2>YOUR WORLDS</h2>${c?.home ? `<button class="btn mini-btn" data-act="lyceum-folder" title="${esc(c.home)}">Open Folder</button>` : ""}</div>
          <div class="list">${rows}</div>${others}${fetchable}</div>
      </section>
    </div>`;
}

// The settings the form on screen edits: a new server's, or the open server's, copied when its
// Settings open and kept until they are saved or closed.
function srvSettings() {
  if (ui.serverDraft && ui.screen === "server") return ui.serverDraft.settings;
  if (ui.screen === "ace" && ui.ace?.settings) return ui.ace.settings;
  if (ui.screen !== "server-settings") return {};
  const h = serverBy(ui.serverId);
  if (!h) return {};
  if (ui.serverEdit?.id !== h.id) ui.serverEdit = { id: h.id, settings: editCopy(h) };
  return ui.serverEdit.settings;
}

// Ask GitHub for the newest releases when a page that offers them opens, unless it was asked a
// moment ago.
function checkComponents(force) {
  api("check_components", { force }).then(pull, () => {});
}

// While Host a world is open: a look at the servers on this computer every few seconds, and at
// this computer's address and its router for the worlds' ports now and then. The backend keeps each
// answer a while, so asking often costs nothing.
let lastLook = 0;
function lookAround() {
  if (!["server", "server-page", "local-page"].includes(ui.screen) || !ui.snap) return;
  if (Date.now() - lastLook < 8000) return;
  lastLook = Date.now();
  api("scan_local_worlds", { force: false }).catch(() => {});
  const ports = [...(ui.snap.hosts ?? []).map((h) => h.settings.port), ...(ui.snap.local ?? []).map((w) => w.port).filter((p) => p != null)];
  api("check_sharing", { ports: [...new Set(ports)].sort((a, b) => a - b), force: false }).catch(() => {});
}

// Pass `line` to a world's console: one the launcher hosts, one it started from a folder, or one
// it reaches through its admin channel.
async function sendCommand(target, line) {
  const [kind, ...rest] = target.split(":");
  const id = rest.join(":");
  if (kind === "host") return act("host_command", { id, line });
  return act("local_command", { key: id, line });
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch (_) {
    const area = document.createElement("textarea");
    area.value = text;
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
  toast("Copied.");
}

function rail() {
  const lit = { world: "worlds", "first-run": "home", interface: ui.iface.fromLibrary ? "library" : "home", "server-page": "server", "server-settings": "server", "local-page": "server", ace: "server" }[ui.screen] ?? ui.screen;
  // A section only one realm has (`only`) folds away in the other's.
  const item = (id, label, only) => `<button class="${lit === id ? "lit" : ""}" data-go="${id}"${only ? ` data-realm-only="${only}"` : ""}>${label}</button>`;
  // The realm's own server and world builder. Both realms' names are drawn, and the realm's
  // shown, so changing realm passes from one name to the other rather than redrawing.
  const tool = (id, product) => `<button class="tool ${lit === id ? "lit" : ""}" data-go="${id}">${Object.entries(TOOLS).map(([realm, t]) => `<span data-realm-of="${realm}">${t[product][0].toUpperCase()}</span>`).join("")}</button>`;
  // Playing first, with the plugins the client plays with; then hosting a world (Empyrean) and
  // building one (Lyceum); then the Library, each part apart.
  const divider = '<div class="rail-divider" role="separator"></div>';
  return [
    item("home", "PLAY"),
    item("worlds", "WORLDS"),
    item("accounts", ui.realm !== "dereth" ? "ACCOUNTS" : sessions().length ? `SESSIONS (${sessions().length})` : "SESSIONS"),
    item("plugins", "PLUGINS", "dereth"),
    divider,
    offered("hosting") && tool("server", "empyrean"),
    offered("building") && tool("make", "lyceum"),
    (offered("hosting") || offered("building")) && divider,
    item("library", "LIBRARY"),
  ].filter(Boolean).join("");
}

// A shortcut: a curved arrow leaving a box, drawn on the same pixel grid as the rest of the chrome.
const SHORTCUT_ICON = `<svg viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
  <rect x="0" y="3" width="6" height="1"/><rect x="0" y="3" width="1" height="9"/>
  <rect x="0" y="11" width="9" height="1"/><rect x="8" y="8" width="1" height="4"/>
  <rect x="3" y="7" width="1" height="3"/><rect x="4" y="6" width="1" height="1"/>
  <rect x="5" y="5" width="3" height="1"/><rect x="8" y="3" width="1" height="5"/>
  <rect x="9" y="4" width="1" height="3"/><rect x="10" y="5" width="1" height="1"/></svg>`;

// The footnote under the rail: the launcher's version, that drafts are on when a maintainer's
// GitHub token was given, the website, and where the system has such a thing (Windows and Linux), a
// button that puts a shortcut to the launcher on the desktop.
function foot() {
  const s = ui.snap;
  const shortcut = s.shortcut
    ? `<span class="sep">|</span><button class="iconbtn" data-act="shortcut" title="Create desktop shortcut" aria-label="Create desktop shortcut">${SHORTCUT_ICON}</button>`
    : "";
  const drafts = s.drafts ? `<span class="sep">|</span><span class="warn">Drafts: on</span>` : "";
  return `<span>${esc(say("foot.version", `Dereth Network ${s.version}`, s.version))}</span>${drafts}<span class="sep">|</span><a href="#" data-url="https://dereth.network">dereth.network</a>${shortcut}`;
}

// A program the launcher updates on its own, in the notice: its download, the wait while it runs,
// then that it is ready or could not update (the version in use stays), until dismissed.
const COMPONENT_TITLES = { empyrean: "Empyrean", lyceum: "Lyceum", ...PRODUCTS };
function autoUpdateLines(c) {
  const a = c.auto;
  const title = COMPONENT_TITLES[c.product] ?? c.product;
  const dismiss = `<button data-dismiss-update="${esc(c.product)}" title="Dismiss">✕</button>`;
  if (a.kind === "downloading") {
    const [done, total] = c.progress ?? [0, null];
    const frac = total ? Math.min(1, done / total) : null;
    return `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>
      <div class="line"><span>Downloading ${title} ${esc(a.version)}${frac == null ? "..." : `  ${Math.round(frac * 100)}%`}</span></div>`;
  }
  if (a.kind === "waiting") {
    const ends = c.product === "empyrean" || c.product === "yalain" ? "stops" : "closes";
    return `<div class="line"><span>${title} will update to ${esc(a.version)} once it ${ends}.</span></div>`;
  }
  if (a.kind === "done") return `<div class="line"><span>${title} ${esc(a.version)} is ready.</span>${dismiss}</div>`;
  return `<div class="line error"><span>${title} could not update to ${esc(a.version)}: ${esc(a.reason)}</span>${dismiss}</div>`;
}

// The notice: a job's progress and the last message, floating over the top right corner rather than
// taking room in any screen, so changing screens never moves it and it never moves them.
function statusArea() {
  const s = ui.snap;
  const job = s.job;
  // The backend's error (a client that stopped at once, say) shows over the page's own notice
  // ("Launching..."), which would otherwise hide it until both are gone.
  const msg = (s.message?.error ? s.message : null) ?? localToast ?? s.message;
  // A launcher update: its download, then the offer to restart, which stays until taken.
  const up = s.update ?? { kind: "none" };
  const updating = up.kind === "downloading" || up.kind === "ready";
  // The programs the launcher updates on its own, the same way.
  const autos = offered("downloads") ? (s.components ?? []).filter((c) => c.auto) : [];
  // An art pack being fetched.
  const art = s.art_progress;
  if (!job && !msg && !updating && !autos.length && !art) return "";
  let html = `<div class="status panel">`;
  if (up.kind === "downloading") {
    const frac = up.total ? Math.min(1, up.done / up.total) : null;
    html += `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>`;
    html += `<div class="line"><span>Downloading Dereth Network ${esc(up.version)}${frac == null ? "..." : `  ${Math.round(frac * 100)}%`}</span></div>`;
  } else if (up.kind === "ready") {
    html += `<div class="line"><span>Dereth Network ${esc(up.version)} is ready.</span><button class="btn" data-act="restart-update">Restart to update</button></div>`;
  }
  for (const c of autos) html += autoUpdateLines(c);
  if (art) {
    const frac = art.total ? Math.min(1, art.done / art.total) : null;
    html += `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>
      <div class="line"><span>Downloading ${esc(art.name)} ${esc(art.version)}${frac == null ? "..." : `  ${Math.round(frac * 100)}%`}</span></div>`;
  }
  if (job) {
    const frac = job.total ? Math.min(1, job.done / job.total) : null;
    html += `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>`;
    html += `<div class="line"><span>${esc(job.what)}${frac == null ? "..." : `  ${Math.round(frac * 100)}%`}</span>${job.cancellable ? `<button class="btn" data-act="job-cancel">Cancel</button>` : ""}</div>`;
  }
  if (msg) {
    html += `<div class="line ${msg.error ? "error" : ""}"><span>${esc(msg.text)}</span><button data-act="dismiss" title="Dismiss">✕</button></div>`;
  }
  return html + `</div>`;
}

// ----- Home ---------------------------------------------------------------------------------------

// Two combinations are the same when the world, the account, the client and (for the Dereth
// client) the data files are.
function sameCombo(a, b) {
  return a.world_slug === b.world_slug && (a.account ?? "").toLowerCase() === (b.account ?? "").toLowerCase()
    && a.client === b.client && (a.client !== "dereth" || (a.dat_set_id ?? null) === (b.dat_set_id ?? null));
}

// Every favourite, then the recent combinations that are not favourites.
function homeEntries() {
  const s = ui.snap.state;
  const favs = s.favourites.map((f) => ({ ...f, fav: f }));
  const recents = s.recent.filter((r) => !s.favourites.some((f) => sameCombo(f, r))).map((r) => ({ ...r, fav: null }));
  // A world the list no longer names is not offered; the backend forgets it once the list is read.
  const listed = (e) => ui.snap.worlds.length === 0 || !!worldBy(e.world_slug);
  return [...favs, ...recents].filter(listed).filter((e) => inRealm(worldBy(e.world_slug)));
}

function home() {
  const entries = homeEntries();
  const game = realmGame();
  ui.homeSel = Math.min(ui.homeSel, Math.max(0, entries.length - 1));
  const sel = entries[ui.homeSel];
  const canPlay = !!(sel && sel.account && sel.client && clientOf(sel.client, game) && worldBy(sel.world_slug)?.endpoint
    && (game !== "auberean" || ac2().check?.ok));
  const running = ui.snap.running;

  let list;
  if (entries.length === 0) {
    list = `<p class="muted">Nothing here yet. Pick a world to play, and it will be here next time.</p>
      <div class="btns"><button class="btn" data-go="worlds">Browse worlds</button></div>`;
  } else {
    list = `<div class="list">` + entries.map((e, i) => {
      const w = worldBy(e.world_slug);
      const era = w ? eraFact(w) : "era unknown";
      const end = !w ? "not listed" : w.state === "offline" ? "offline" : w.players != null ? `${w.players} online` : "players unknown";
      const pin = e.fav
        ? `<span class="star" title="Favorite">★</span><button class="btn icon-btn" data-unfav="${esc(e.fav.id)}" title="Remove from favorites">✕</button>`
        : `<button class="btn icon-btn" data-fav="${i}" title="Add to favorites">☆</button>`;
      return `<div class="row ${i === ui.homeSel ? "sel" : ""} ${e.fav ? "fav" : ""}" data-home="${i}" data-dbl-home="${i}">
          ${bead(w?.state ?? "unknown")}
          <div class="grow"><div class="name">${esc(w?.name ?? e.world_slug)}</div>
          <div class="sub">${esc(e.account || "no account yet")} · ${esc(clientShort(e.client))} · ${esc(era)}</div></div>
          <div class="end">${w ? playersCount(w, end) : esc(end)}</div>
          <div class="pin">${pin}</div>
        </div>`;
    }).join("") + `</div>`;
  }
  const runningLine = running.length
    ? `<p class="small good">Running: ${running.map((r) => `${esc(worldBy(r.world_slug)?.name ?? r.world_slug)} / ${esc(r.account)}`).join(", ")}</p>`
    : "";
  // A launcher from Auberean's package fetches Dereth's client when it is first wanted, and one from
  // Dereth's Auberean; Asheron's Call 2 plays over the player's own install, chosen here first.
  const client = game === "auberean"
    ? `${ac2().check?.ok ? "" : installLine()}${ac2Ready("auberean") ? "" : `<div class="client-line">${programLine("auberean")}</div>`}`
    : !ui.snap.dereth && comp("dereth") ? `<h2>THE CLIENT</h2>${programLine("dereth")}` : "";
  return `<div class="column narrow">
      <section class="panel"><header><h1>PLAY AGAIN</h1></header>${sessionsNote()}
        <div class="scroll">${client}${list}</div>${runningLine}</section>
      <button class="play" data-act="home-play" ${canPlay ? "" : "disabled"}>PLAY</button>
    </div>`;
}

// ----- Worlds -------------------------------------------------------------------------------------

// The rules each game's worlds are filtered by: the filter's key, which a world carries as its
// `rules`, and the ruleset the list shows. An Asheron's Call 2 world says where its players may
// fight: at peace but for its conflict areas, kingdoms against each other anywhere, or anyone.
const FILTERS = {
  dereth: [["pve", "PvE"], ["pvp", "PvP"]],
  auberean: [["standard", "Standard"], ["kvk", "KvK"], ["ffa", "FFA"]],
};
const realmFilters = () => FILTERS[realmGame()] ?? FILTERS.dereth;

// A world's rules as the list shows them: an Asheron's Call 2 world's by its filter's name (one
// registered as PvE before such worlds had their own reads Standard), any other's as it says them.
function rulesText(w) {
  const own = w.game === "auberean" ? FILTERS.auberean.find(([k]) => k === w.rules)?.[1] : null;
  return own ?? w.ruleset ?? "";
}

// The rulesets a world added by hand may name, by its game.
const RULESETS = {
  dereth: [["", "Unknown"], ["PvE", "PvE"], ["PvP", "PvP"]],
  auberean: [["", "Unknown"], ["Standard", "Standard"], ["KvK", "KvK"], ["FFA", "FFA"]],
};

// The emulators a player can name for a server they add, by the backend's names: Unknown, the
// default, then Empyrean first.
// The server software a world added by hand may name, by its game.
const EMULATORS = {
  dereth: [["unknown", "Unknown"], ["empyrean", "Empyrean"], ["ace", "ACE"], ["classic_ace", "ClassicACE"], ["gdle", "GDLE"]],
  auberean: [["unknown", "Unknown"], ["yalain", "Yalain"]],
};

const isCustom = (w) => ui.snap.state.custom_worlds.some((c) => c.slug === w.slug);

// The three sections of the list, in order: the player's own servers, the listed worlds that are
// up (or not yet asked), and the listed worlds that are down.
const SECTIONS = [
  ["favorites", "FAVORITES"],
  ["custom", "CUSTOM"],
  ["online", "ONLINE"],
  ["offline", "OFFLINE"],
];
const sectionOf = (w) => (w.favorite ? "favorites" : isCustom(w) ? "custom" : w.state === "offline" ? "offline" : "online");

function visibleWorlds() {
  const q = ui.search.trim().toLowerCase();
  const rank = { online: 0, high: 0, starting: 1, unknown: 2, offline: 3 };
  // A world this backend cannot reach goes after those it can.
  const reached = (w) => (w.reach?.direct === false ? 0 : 1);
  return ui.snap.worlds
    .filter(inRealm)
    .filter((w) => !q || w.name.toLowerCase().includes(q) || (w.description ?? "").toLowerCase().includes(q))
    .filter((w) => !realmFilters().some(([k]) => k === ui.filter) || w.rules === ui.filter)
    .sort((a, b) => (reached(b) - reached(a)) || (rank[a.state] - rank[b.state]) || (rankedPlayers(b) - rankedPlayers(a)) || a.name.localeCompare(b.name));
}

// A chevron on the same pixel grid as the rest of the chrome: "<" goes back.
const CHEVRON_LEFT = `<svg viewBox="0 0 8 12" fill="currentColor" aria-hidden="true"><rect x="5" y="1" width="2" height="2"/><rect x="3" y="3" width="2" height="2"/><rect x="1" y="5" width="2" height="2"/><rect x="3" y="7" width="2" height="2"/><rect x="5" y="9" width="2" height="2"/></svg>`;

function playersLabel(w) {
  return w.state === "offline" ? "offline" : w.players != null ? `${w.players}` : "unknown";
}

// How long ago, in plain words.
function agoWords(seconds) {
  const plural = (n, unit) => `${n} ${unit}${n === 1 ? "" : "s"} ago`;
  if (seconds < 60) return "just now";
  if (seconds < 3600) return plural(Math.floor(seconds / 60), "minute");
  return plural(Math.floor(seconds / 3600), "hour");
}

const COUNT_FROM = { ping: "From the world", heartbeat: "From the world", client: "From a player's game", treestats: "From TreeStats" };

// How a count of `age` seconds looks: dimmer as it ages.
const countLook = (age) => (age == null ? null : age < 300 ? "" : age < 3600 ? "count-aging" : "count-old");

// A count as it is drawn: dimmer as it ages, with where it came from and its age on hover. The words
// on hover are made when the pointer comes, from the newest age: the page isn't drawn again for
// every second a count ages.
function playersCount(w, text) {
  const age = w.players_age;
  if (w.state === "offline" || w.players == null || age == null) return esc(text);
  return `<span class="${countLook(age)}" data-count="${esc(w.slug)}">${esc(text)}</span>`;
}

document.addEventListener("mouseover", (ev) => {
  const count = ev.target.closest?.("[data-count]");
  const w = count && worldBy(count.dataset.count);
  if (!w || w.players_age == null) return;
  count.title = `${COUNT_FROM[w.players_source] ?? "From the hub"}, ${agoWords(w.players_age)}`;
});

// A count only a player's game reported can't be checked, so it doesn't move a world up the list.
// A world with no count at all goes after one that counts none.
const rankedPlayers = (w) => (w.players == null ? -1 : w.players_source === "client" ? 0 : w.players);

// What a world changes from its era, in words: what it adds and what it goes without. Empty when it
// plays the era as it was.
function eraChanges(w) {
  const era = ui.snap.eras.find((e) => e.name === (w.era || "eor")) ?? ui.snap.eras[0];
  const base = era?.features ?? {};
  const on = worldFeatures(w);
  const names = (want) => ui.snap.features.filter((f) => !!on[f.name] === want && !!base[f.name] !== want).map((f) => f.label.toLowerCase());
  const plus = names(true);
  const minus = names(false);
  return [plus.length ? `plus ${plus.join(", ")}` : "", minus.length ? `without ${minus.join(", ")}` : ""].filter(Boolean).join("; ");
}

// How a world this launcher hosts is, as its server's row on Host a world says it: "Running",
// "Stopped" and so on.
function hostedStatus(w) {
  return PHASES[w.host_phase]?.[1] ?? w.host_phase;
}

// An open row: what the world says about itself, its month, or its era and what it changes, and the
// way to its page.
function worldDetail(w) {
  const links = [["Website", w.links.website], ["Discord", w.links.discord], ["Rules", w.links.rules]].filter(([, u]) => u);
  const changes = w.month ? "" : eraChanges(w);
  const facts = [
    ["EMULATOR", emulatorLabel(w)],
    ["STATUS", w.host_phase ? hostedStatus(w) : w.development_status ?? "unknown"],
    ["RULES", rulesText(w) || "unknown"],
    ["PLAYERS", playersLabel(w)],
    ...(w.reach?.text ? [["REACHED", w.reach.text]] : []),
  ];
  return `<tr class="detail" data-stop><td></td><td colspan="6">
      <div class="detail-body">
        <div class="detail-top">
          <p class="${w.description ? "" : "muted"}">${esc(w.description ?? "No description.")}</p>
          <div class="detail-actions">
            <button class="play mini" data-open-world="${esc(w.slug)}" title="Play on ${esc(w.name)}">PLAY</button>
            ${isCustom(w) ? `<button class="btn" data-trash="${esc(w.slug)}" title="Remove ${esc(w.name)}">Remove</button>` : ""}
          </div>
        </div>
        <div class="strip">${facts.map(([k, v]) => `<span><b>${k}</b>${esc(v)}</span>`).join("")}</div>
        ${links.length ? `<div class="btns">${links.map(([l, u]) => `<button class="btn" data-url="${esc(u)}">${l}</button>`).join("")}</div>` : ""}
        <div class="era-line"><b>ERA</b><span>${esc(eraText(w))}${changes ? `, ${esc(changes)}` : ""}</span>${eraNote(w)}</div>
      </div></td></tr>`;
}

function worldRow(w) {
  const open = ui.expanded === w.slug;
  const pin = w.favorite
    ? `<span class="star" title="Favorite">★</span><button class="btn icon-btn" data-world-fav="${esc(w.slug)}" title="Remove from favorites">✕</button>`
    : `<button class="btn icon-btn" data-world-fav="${esc(w.slug)}" title="Add to favorites">☆</button>`;
  return `<tr data-world="${esc(w.slug)}" class="${w.state === "offline" ? "dim" : ""} ${open ? "open" : ""}">
      <td>${bead(w.state)}</td><td class="name">${esc(w.name)}</td>
      <td>${esc(emulatorName(w))}</td><td>${eraCell(w)}</td>
      <td>${esc(rulesText(w))}</td><td>${playersCount(w, playersLabel(w))}</td><td class="end"><div class="pin">${pin}</div></td></tr>`
    + (open ? worldDetail(w) : "");
}

function worlds() {
  const rows = visibleWorlds();
  const s = ui.snap;
  const searching = ui.search.trim() !== "";
  let body;
  if (rows.length === 0) {
    const msg = s.list_state === "loading" ? "Fetching the world list..."
      : s.list_state === "unavailable" && s.worlds.length === 0 ? say("worlds.unavailable", `The world list is unavailable: ${s.list_error ?? ""}`, s.list_error ?? "")
      : s.worlds.length === 0 ? "No worlds are listed." : "No world matches these filters.";
    body = `<p class="muted">${esc(msg)}</p>`;
  } else {
    // The columns have fixed widths, so folding a section never moves them.
    body = `<table class="worlds"><colgroup><col class="c-dot"><col class="c-world"><col class="c-emu"><col class="c-era"><col class="c-rules"><col class="c-players"><col class="c-end"></colgroup>
      <thead><tr><th></th><th>WORLD</th><th>EMULATOR</th><th>ERA</th><th>RULES</th><th>PLAYERS</th><th></th></tr></thead><tbody>` +
      SECTIONS.map(([key, label]) => {
        const these = rows.filter((w) => sectionOf(w) === key);
        if (these.length === 0) return "";
        // A search shows every match, whether its section is folded or not.
        const open = searching || !ui.folded[key];
        return `<tr class="section ${open ? "" : "shut"}" data-section="${key}"><td colspan="7"><span class="fold">${open ? "▾" : "▸"}</span>${label}<span class="muted small">${these.length}</span></td></tr>`
          + (open ? these.map(worldRow).join("") : "");
      }).join("") + `</tbody></table>`;
  }
  const fetched = s.list_fetched_at ? new Date(s.list_fetched_at * 1000) : null;
  const from = fetched ? fetched.toLocaleString() : "before";
  const stale = s.list_state === "unavailable" && s.worlds.length
    ? `<p class="small warn">${esc(say("worlds.stale", `${s.list_error ?? ""} — showing the list from ${from}`, s.list_error ?? "", from))}</p>` : "";
  const a = ui.addServer;
  const emulatorOpts = (EMULATORS[a?.game ?? REALMS[ui.realm].game] ?? EMULATORS.dereth).map(([v, l]) => `<option value="${v}" ${a?.emulator === v ? "selected" : ""}>${l}</option>`).join("");
  const rulesOpts = (RULESETS[a?.game ?? REALMS[ui.realm].game] ?? RULESETS.dereth).map(([v, l]) => `<option value="${v}" ${a?.ruleset === v ? "selected" : ""}>${l}</option>`).join("");
  const form = a
    ? `<section class="panel pending"><header><h1>ADD A WORLD</h1></header>
        ${a.fromLink ? `<p class="small muted">From a link a friend sent. Check it, then Add.</p>` : ""}
        <div class="form">
          <label class="lab" for="srv-name">NAME</label><input id="srv-name" class="field" autocomplete="off" placeholder="optional" value="${esc(a.name)}">
          ${host.addWorldWhere?.(a) ?? `<label class="lab" for="srv-host">HOST</label><input id="srv-host" class="field" autocomplete="off" placeholder="play.example.org or 203.0.113.7" value="${esc(a.host)}">
          <label class="lab" for="srv-port">PORT</label><input id="srv-port" class="field" autocomplete="off" inputmode="numeric" style="max-width:140px" value="${esc(a.port)}">`}
          <label class="lab" for="srv-emulator">EMULATOR</label><select id="srv-emulator" class="field" style="max-width:220px">${emulatorOpts}</select>
          <label class="lab" for="srv-ruleset">RULES</label><select id="srv-ruleset" class="field" style="max-width:220px">${rulesOpts}</select>
          ${(a.game ?? REALMS[ui.realm].game) === "dereth" ? `<label class="lab" for="srv-era">ERA</label><select id="srv-era" class="field" style="max-width:260px">${eraOptions(a.era)}</select>` : ""}
          ${a.error ? `<p class="note bad">${esc(a.error)}</p>` : ""}
        </div>
        <div class="btns end" style="margin-top:12px"><button class="btn" data-act="server-cancel">Cancel</button><button class="btn" data-act="server-add">Add</button></div>
      </section>`
    : "";
  return `<div class="column wide" style="height:100%">
      ${form}
      <section class="panel grow"><header><h1>WORLDS</h1><span class="muted small">${rows.length} worlds</span>
        <button class="btn" data-act="server-open" title="Add a world by its address">+ Add world</button>
        <button class="btn icon-btn" data-act="refresh" title="Fetch the world list again">↻</button></header>
        <div class="btns" style="margin-bottom:12px">
          <input id="search" class="field" autocomplete="off" style="max-width:360px" placeholder="search" value="${esc(ui.search)}">
          <div class="toggle" role="group" aria-label="Rules">${realmFilters().map(([k, l]) => `<button class="${ui.filter === k ? "on" : ""}" data-filter="${k}" aria-pressed="${ui.filter === k}">${l}</button>`).join("")}</div>
        </div>
        ${stale}
        <div class="scroll">${body}</div>
      </section>
    </div>`;
}

// ----- one world ------------------------------------------------------------------------------------

async function openWorld(slug, notice, preset) {
  const game = worldBy(slug)?.game ?? "dereth";
  // An Asheron's Call world is asked whether it is up.
  if (game === "auberean") checkComponents(false);
  else api("probe_world", { slug }).catch(() => {});
  let view;
  try {
    view = await api("world_view", { slug });
  } catch (e) {
    toast(String(e), true);
    return;
  }
  const p = view.prefs;
  const known = view.accounts.map((a) => a.username);
  const account = preset?.account ?? (known.find((a) => a.toLowerCase() === (p.account ?? "").toLowerCase()) || known[0] || view.account_hint || "");
  const offered = (k) => (game === "auberean" ? ["auberean", "retail"].includes(k) && !!clientOf(k, game) : view.clients.some((c) => c.kind === k));
  // Auberean plays one of its realm's own sets.
  const sets = game === "auberean" ? librarySets("auberean") : view.dat_sets;
  const more = host.moreSets?.(view.world) ?? [];
  const validSet = (id) => sets.some((s) => s.id === id) || more.some((s) => s.id === id);
  const validClassic = (id) => view.classic_sets.some((s) => s.id === id);
  const client = [preset?.client, p.client, view.default_client].find((k) => k && offered(k)) ?? (game === "auberean" ? "auberean" : view.clients[0]?.kind ?? null);
  // Each kind starts on what was played here last, else its own default, else (for the Modern
  // kind, where a world's own copy may be the only one) the first there is.
  const fallback = sets.find((s) => s.origin.kind === "shared") ?? sets[0];
  const set = [preset?.dat_set_id, p.dat_set_id].find(validSet) ?? fallback?.id ?? more.find((s) => s.fallback)?.id ?? null;
  // The Classic sets come default first; a world drawn from a pair takes the first there is.
  const classicDefault = view.classic_sets.find((s) => s.origin.kind === "shared")
    ?? (requiredKind(view.world) === "classic" ? view.classic_sets[0] : null);
  const classic = [preset?.classic_set_id, p.classic_set_id].find(validClassic) ?? classicDefault?.id ?? null;
  const acct = view.accounts.find((a) => a.username === account);
  ui.world = {
    view,
    form: {
      account,
      adding: known.length === 0 && !view.account_hint,
      password: preset?.password ?? "",
      remembered: false,
      remember: acct ? acct.remember : true,
      client,
      dat_set_id: set,
      classic_set_id: classic,
    },
    notice: notice ?? null,
  };
  ui.screen = "world";
  await recallPassword();
  render();
  focusSoon(ui.world.form.adding ? "acct-name" : "password");
}

// The world's page read again, with what is on it kept.
async function reopenWorld() {
  if (ui.screen === "world" && ui.world) await openWorld(ui.world.view.world.slug, null, formChoice() ?? undefined);
}

function focusSoon(id) {
  setTimeout(() => document.getElementById(id)?.focus(), 0);
}

async function recallPassword() {
  const w = ui.world;
  if (!w || !w.form.account) return;
  w.form.remembered = await api("has_password", { slug: w.view.world.slug, username: w.form.account });
}

// Whether the world on the page is Asheron's Call 2's: played with its own clients and the player's
// install.
const ac2World = (w) => (worldBy(w.view.world.slug) ?? w.view.world).game === "auberean";

function formChoice() {
  const w = ui.world;
  const f = w.form;
  if (!f.account.trim() || !f.client) return null;
  if (!f.password && !f.remembered) return null;
  return {
    world_slug: w.view.world.slug,
    account: f.account.trim(),
    password: f.password || null,
    remember: f.remember,
    client: f.client,
    dat_set_id: ["dereth", "auberean"].includes(f.client) ? f.dat_set_id : null,
    classic_set_id: f.client === "dereth" ? f.classic_set_id : null,
  };
}

// Which kind of data files the world's era needs: the Classic pair for an era before Throne of
// Destiny, the Modern files for any other, and for an era nobody has named.
function requiredKind(world) {
  // A world that names the set it is drawn from needs that one, whatever its era.
  if (["modern", "classic"].includes(world.world_base)) return world.world_base;
  if (world.world_base === "original") return "classic";
  return ui.snap.eras.find((e) => e.name === world.era)?.needs ?? "modern";
}

// Whether the Dereth client has the data files the world's era needs: the Modern files always,
// and the Classic pair too for an era before Throne of Destiny.
function hasRequiredSet() {
  const w = ui.world;
  const world = worldBy(w.view.world.slug) ?? w.view.world;
  if (w.form.client !== "dereth") return true;
  const needs = requiredKind(world);
  const bothKinds = host.moreSets?.(world).find((s) => s.id === w.form.dat_set_id)?.both_kinds;
  return !!w.form.dat_set_id && (needs === "modern" || (needs === "classic" && bothKinds) || !!w.form.classic_set_id);
}

// Whether PLAY can go, and what the account field warns about: redrawn in place while typing, so
// the field being typed in is never replaced under the player.
function worldCanPlay() {
  const w = ui.world;
  const world = worldBy(w.view.world.slug) ?? w.view.world;
  if (ac2World(w)) return !!formChoice() && !!world.endpoint && w.view.reach?.direct !== false && !!clientOf(w.form.client, "auberean") && (w.form.client === "retail" || !!w.form.dat_set_id);
  return !!formChoice() && !!world.endpoint && w.view.reach?.direct !== false && hasRequiredSet();
}
function worldNotice() {
  const w = ui.world;
  const f = w.form;
  const world = worldBy(w.view.world.slug) ?? w.view.world;
  const creates = world.account_model === "auto_create_on_first_login" && f.account.trim() && !w.view.accounts.some((a) => a.username.toLowerCase() === f.account.trim().toLowerCase());
  return creates ? "New here? This world creates your account the first time you sign in, so check the spelling." : w.notice ?? "";
}
function syncWorld() {
  const play = document.querySelector('[data-act="world-play"]');
  if (play) play.disabled = !worldCanPlay();
  const note = document.getElementById("world-note");
  if (note) {
    const text = worldNotice();
    note.textContent = text;
    note.hidden = !text;
  }
}

function worldPage() {
  const w = ui.world;
  if (!w) return home();
  const world = worldBy(w.view.world.slug) ?? w.view.world;
  const f = w.form;

  const isAc2 = world.game === "auberean";
  const playersFact = world.players != null ? `${world.players} ${world.players === 1 ? "player" : "players"}` : "players unknown";
  const facts = [stateLabel(world), playersFact, rulesText(world), eraFact(world), isAc2 ? null : emulatorLabel(world)].filter(Boolean);
  const links = [["Website", world.links.website], ["Discord", world.links.discord], ["Rules", world.links.rules]].filter(([, u]) => u);
  const custom = ui.snap.state.custom_worlds.some((c) => c.slug === world.slug);

  const accountField = f.adding
    ? `<div class="pair"><input id="acct-name" class="field" autocomplete="off" placeholder="account name" value="${esc(f.account)}">
        ${w.view.accounts.length ? `<button class="btn" data-act="known-accounts">Known accounts</button>` : ""}</div>`
    : `<div class="pair"><select id="account" class="field">${w.view.accounts.map((a) => `<option ${a.username === f.account ? "selected" : ""}>${esc(a.username)}</option>`).join("")}</select>
        <button class="btn" data-act="add-account">+ Add account</button></div>`;
  const note = worldNotice();

  // The client: the Dereth client or the retail one, as two buttons; for Asheron's Call 2, Auberean
  // or the retail client in the player's install.
  const ac2Btn = (kind) => {
    const ok = clientOf(kind, "auberean");
    const why = ok ? "" : kind === "retail" ? "No retail client of September 2013: add one in the Library" : "Download Auberean first";
    return `<button class="btn seg ${f.client === kind ? "on" : ""}" data-client="${kind}" ${ok || kind === "auberean" ? "" : "disabled"} title="${esc(why)}">${kind === "retail" ? "RETAIL" : "AUBEREAN"}</button>`;
  };
  const clientBtn = (kind) => {
    const c = w.view.clients.find((x) => x.kind === kind);
    const why = !c ? (kind === "retail" ? "No retail client yet: add one in the Library" : "The Dereth client was not found")
      : !c.runnable ? "Needs Windows" : installName(c.install);
    return `<button class="btn seg ${f.client === kind ? "on" : ""}" data-client="${kind}" ${c ? "" : "disabled"} title="${esc(why)}">${kind === "retail" ? "RETAIL" : "DERETH"}</button>`;
  };
  const chosen = w.view.clients.find((x) => x.kind === f.client);
  const clientRow = retailHere()
    ? null
    : `<div class="plain">${chosen ? esc(installName(chosen.install)) : `<span class="warn">The Dereth client was not found beside the launcher.</span>`}</div>`;
  const clientNote = !chosen ? "" : !chosen.runnable ? `<span class="warn small">needs Windows</span>` : `<span class="muted small">${esc(installName(chosen.install))}</span>`;
  const needs = requiredKind(world);
  const option = (s, chosen) => `<option value="${esc(s.id)}" ${s.id === chosen ? "selected" : ""}>${esc(setName(s))}${s.origin.kind === "shared" ? "  (default)" : ""}</option>`;
  const none = (chosen) => `<option value="" ${chosen ? "" : "selected"}>None</option>`;
  const more = host.moreSets?.(world);
  const setOpts = none(f.dat_set_id) + w.view.dat_sets.map((s) => option(s, f.dat_set_id)).join("")
    + (more ?? []).map((s) => `<option value="${esc(s.id)}" ${s.id === f.dat_set_id ? "selected" : ""}>${esc(s.label)}</option>`).join("")
    + (w.view.offers_private_copy ? `<option value="__private">Create a private copy (1.4 GB)</option>` : "")
    + (world.dats.custom && !more ? `<option value="__custom">Add this world's downloaded data files...</option>` : "");
  const classicOpts = none(f.classic_set_id) + w.view.classic_sets.map((s) => option(s, f.classic_set_id)).join("");
  const eraName = world.month?.title ?? eraText(world);
  const dataNote = world.era_state === "checking" || world.era_state === "unknown"
    ? "Unknown era. Modern data files are required; add Classic ones too in case this world plays an era before Throne of Destiny."
    : world.world_base === "modern" && world.dats.custom
    ? `${world.name} plays ${eraName} with custom Modern data files. Classic data files enable the classic user interface.`
    : needs === "classic" && playsLaunchPair(world)
    ? `${eraName} needs the AC1999 data files (iterations 102/67), which the Library offers. Modern data files are used for the end of retail interface.`
    : needs === "classic"
    ? `${eraName} needs the Infiltration data files (iterations 2112/1593), which the Library offers. Modern data files are used for the end of retail interface.`
    : world.era === "newdereth"
    ? `${eraName} plays the end-of-retail Modern data files, and the world sends its land when you join. Classic data files enable the classic interface.`
    : `${eraName} needs Modern data files. Classic data files enable the classic interface.`;
  const missing = f.client === "dereth" && !hasRequiredSet();
  // A world that plays with its own files, and none of the player's sets is them: where they come
  // from, and the way to point at them.
  const ownFiles = world.dats.custom && w.view.dat_sets.length === 0 && f.client === "dereth"
    ? `<p class="note warn">${esc(w.view.refused_sets?.[0]?.why ?? world.dats.custom.license_note ?? "This world plays on custom data files.")}
         ${world.dats.custom.url ? `<button type="button" class="btn" data-url="${esc(world.dats.custom.url)}">Where to get them</button>` : ""}</p>`
    : "";
  // A world that writes into the retail client's files plays from a copy of the install of its own,
  // which PLAY makes first when there is none.
  const retailData = (retail, copies, size) => w.view.copies_retail
    ? `<label class="lab">DATA</label><div class="plain">The data files beside the retail client <span class="muted small">${esc(retail?.path ?? "")}</span></div>
       <span></span><span class="muted small">PLAY first makes this world its own copy of the retail client (${size}).</span>`
    : copies?.[world.slug]
    ? `<label class="lab">DATA</label><div class="plain">This world's own copy of the retail client <span class="muted small">${esc(copies[world.slug])}</span></div>`
    : `<label class="lab">DATA</label><div class="plain">The data files beside the retail client <span class="muted small">${esc(retail?.path ?? "")}</span></div>`;
  const dataRow = f.client === "retail"
    ? retailData(ui.snap.state.retail, ui.snap.state.retail_copies, "1.4 GB")
    : `<label class="lab" for="dats">MODERN DATA</label><select id="dats" class="field">${setOpts}</select>
       <label class="lab" for="classic">CLASSIC DATA</label><select id="classic" class="field">${classicOpts}</select>
       <p class="note ${missing ? "warn" : "muted"}">${esc(dataNote)}</p>${ownFiles}`;
  const remembers = ui.snap.vault_name === "memory only" ? "Remember until the launcher closes" : "Save password securely";
  // Asheron's Call 2: the client, and the data files it plays (the retail client its own).
  const ac2Sets = librarySets("auberean");
  const moreOption = (s) => `<option value="${esc(s.id)}" ${s.id === f.dat_set_id ? "selected" : ""}>${esc(s.label)}</option>`;
  const ac2Data = f.client === "retail"
    ? retailData(ui.snap.state.auberean?.retail, ui.snap.state.auberean?.retail_copies, "3.7 GB")
    : ac2Sets.length || more?.length
    ? `<label class="lab" for="dats">DATA</label><select id="dats" class="field">${ac2Sets.length ? "" : none(f.dat_set_id)}${ac2Sets.map((s) => option(s, f.dat_set_id)).join("")}${(more ?? []).map(moreOption).join("")}</select>`
    : `<label class="lab">DATA</label><div class="pair"><span class="warn small">You have no Asheron's Call 2 game files yet. Add them in the Library.</span><button class="btn" data-go="library">Library</button></div>`;
  const ac2Client = `${offered("client_choice") ? `<label class="lab">CLIENT</label><div class="pair">${ac2Btn("auberean")}${ac2().retail ? ac2Btn("retail") : ""}</div>
      ${f.client === "auberean" && !ready("auberean") ? `<span></span>${programLine("auberean")}` : ""}` : ""}
      ${ac2Data}`;

  // A host whose own keeper of passwords takes the sign-in draws it, and the page is a form that
  // keeper can watch; a form's buttons other than PLAY say that they do not submit it.
  const login = host.worldLogin?.(world, f);
  const page = login ? 'form id="world-form" autocomplete="on"' : "div";
  return `<${page} class="column wide">
      <section class="panel"><header><button type="button" class="btn icon-btn back" data-go="worlds" title="Back to worlds">${CHEVRON_LEFT}</button><h1>${esc(world.name.toUpperCase())}</h1>
          ${links.map(([l, u]) => `<button type="button" class="btn" data-url="${esc(u)}">${l}</button>`).join("")}
          ${custom ? `<button type="button" class="btn" data-act="server-remove">Remove world</button>` : ""}</header>
        <div class="scroll">
          <div class="facts">${bead(world.state)}<span>${facts.map((f) => f === playersFact ? playersCount(world, f) : f === eraFact(world) ? esc(f) + eraNote(world) : esc(f)).join("  ·  ")}</span></div>
          ${world.description ? `<p class="muted small">${esc(world.description)}</p>` : ""}
          <div class="form" style="margin-top:14px">
            ${login ?? `<label class="lab" for="${f.adding ? "acct-name" : "account"}">ACCOUNT</label>${accountField}
            <label class="lab" for="password">PASSWORD</label>
            <div class="pair"><input id="password" class="field" type="password" autocomplete="off"
                placeholder="${f.remembered && !f.password ? "saved" : ""}" value="${esc(f.password)}">
              <label class="check"><input type="checkbox" id="remember" ${f.remember ? "checked" : ""}>${esc(remembers)}</label></div>`}
            <p class="note warn" id="world-note" ${note ? "" : "hidden"}>${esc(note)}</p>
            ${isAc2 ? ac2Client : `${offered("client_choice") ? `<label class="lab">CLIENT</label>${clientRow ?? `<div class="pair">${clientBtn("dereth")}${w.view.retail_can_play ? clientBtn("retail") : ""}${clientNote}</div>`}` : ""}
            ${dataRow}`}
            ${custom && !isAc2 ? `<label class="lab" for="world-era">ERA</label>${eraSetting(world)}` : ""}
            ${host.worldRows?.(w.view) ?? ""}
          </div>
        </div>
      </section>
      <button class="play" data-act="world-play" ${worldCanPlay() ? "" : "disabled"}>PLAY</button>
    </${login ? "form" : "div"}>`;
}

// Playing a combination again, with its kept password.
const choiceOf = (e) => ({ world_slug: e.world_slug, account: e.account, password: null, remember: true, client: e.client, dat_set_id: ["dereth", "auberean"].includes(e.client) ? e.dat_set_id ?? null : null, classic_set_id: e.client === "dereth" ? e.classic_set_id ?? null : null });

// Play `choice`; the page then stays on `after`.
async function play(choice, after = "home") {
  const out = await act("launch", { choice });
  if (!out) return;
  if (out.kind === "launched") {
    // The client takes this page, which waits as it is for its return.
    if (out.stays) { ui.homeSel = 0; return; }
    toast(`Launching ${out.world} | ${out.account}...`, false);
    ui.screen = after;
    const at = homeEntries().findIndex((e) => sameCombo(e, choice));
    ui.homeSel = at < 0 ? 0 : at;
    render();
  } else if (out.kind === "need_password") {
    await openWorld(choice.world_slug, out.message, { ...choice, password: "" });
  } else if (out.kind === "choose_set") {
    // Its page starts on the sets there are, for the player to choose and play.
    await openWorld(choice.world_slug, out.message, { ...choice, password: "" });
  } else {
    toast(out.message, true);
  }
}

// ----- the library ---------------------------------------------------------------------------------

// What a game the launcher started shows on Discord, on unless the player turns it off: one
// setting, in both realms' Library.
function discordRow() {
  const s = ui.snap.state;
  return `<div class="row static"><div class="grow">
      <label class="check" title="While a game the launcher started is running, Discord on this computer shows its world, its client and its era."><input type="checkbox" id="discord-presence" ${s.settings.discord_presence !== false ? "checked" : ""}>Show what I'm playing on Discord</label></div></div>`;
}

// Whether the programs the player added are kept up to date on their own, on unless the player turns
// it off: one setting, in both realms' Library. The client the launcher came with always is.
function updatesRow() {
  const s = ui.snap.state;
  return `<div class="row static"><div class="grow">
      <label class="check" title="When checked components you've downloaded (Empyrean, Lyceum, etc.) will automatically update."><input type="checkbox" id="update-components" ${s.settings.update_components !== false ? "checked" : ""}>Automatically update components</label></div></div>`;
}

// A section of the Library that folds: its heading, with ▾ or ▸, opens and closes it, and the
// launcher keeps which way it was left, by `key` within the realm. `sub` is a section within a group,
// its heading smaller. Each is open at first unless `closed`.
function libOpen(key, closed = false) {
  return ui.snap.state.settings.library_open?.[`${realmGame()}.${key}`] ?? !closed;
}
function libFold(key, label, body, { sub = false, closed = false, extra = "" } = {}) {
  const open = libOpen(key, closed);
  return `<h2 class="fold-head ${sub ? "lib-sub" : "lib-group"}" data-lib-fold="${esc(key)}" data-lib-closed="${closed ? 1 : 0}"><span class="fold">${open ? "▾" : "▸"}</span>${label}${extra}</h2>`
    + (open ? `<div class="${sub ? "lib-sub-body" : "lib-group-body"}">${body}</div>` : "");
}

// The Library of the realm's game, Dereth's and Auberean's alike: the retail client (on Windows),
// the game's own client and where it is, the data sets, and the update and Discord settings. Asheron's Call's
// sets are of two kinds, Modern and Classic; Asheron's Call 2's of one, the *.dat files from an
// install. The retail client plays with the data files beside it.
function library() {
  const ac2Realm = realmGame() === "auberean";
  const s = ui.snap.state;
  const r = ac2Realm ? s.auberean?.retail : s.retail;
  // Asheron's Call's end-of-retail client, which its Retail row can download.
  const offer = !ac2Realm && downloads().retail;
  let retail;
  if (r) {
    const files = r.manifest_result && `${r.manifest_result.matched} of ${r.manifest_result.total} files match`;
    // An unmodified client says nothing of it, and one that runs a single copy nothing of that.
    const modified = r.modifications.length ? "modified" : null;
    const tags = (ac2Realm ? [modified, files]
      : [modified, r.multi_instance ? "multi-client" : null, files]).filter(Boolean);
    const warn = ac2Realm
      ? (ac2().retail && !ac2().retail.september_2013 ? "not the September 2013 client, the one these files are for" : "")
      : r.client_id === "unknown" ? "not a build we know; it may still work" : !r.net_version ? "logon version unknown; no listed world may accept it" : ui.snap.platform !== "windows" ? "needs Windows to run" : "";
    retail = `<div class="row static"><div class="grow"><div class="name">${esc(installName(r))} <span class="muted small">${esc(tags.join("; "))}</span></div>
        <div class="sub">${esc(r.path)}${warn ? ` <span class="warn">— ${esc(warn)}</span>` : ""}</div></div>
        <div class="btns"><button class="btn" data-act="verify-retail">Verify</button><button class="btn" data-act="choose-retail">Change</button><button class="btn" data-act="forget-retail">Remove</button></div></div>`;
    // The downloaded client's Remove deletes its folder, confirmed in place with what it frees.
    if (r.downloaded && ui.retailDelete !== null) {
      retail += `<div class="share-row confirm"><span class="warn">Delete the downloaded retail client? It frees ${gb(ui.retailDelete)}.</span>
        <button class="btn mini-btn" data-act="retail-delete">Delete</button><button class="btn mini-btn" data-act="retail-delete-cancel">Cancel</button></div>`;
    }
  } else {
    // Asheron's Call's points at the community's guide to installing it, and can download the
    // end-of-retail client's install; Asheron's Call 2 has neither.
    retail = `<div class="row static"><div class="grow"><div class="sub">No retail client chosen. Show me where ${ac2Realm ? "ac2client.exe" : "acclient.exe"} is.</div></div>
        <div class="btns"><button class="btn" data-act="choose-retail">Choose Folder</button>${offer ? `<button class="btn" data-get-ask="${esc(offer.id)}" title="${esc(mb(offer.download))}" ${downloadGoing() ? "disabled" : ""}>Download</button>` : ""}${ac2Realm ? "" : `<button class="btn" data-url="${GUIDE}">Open Community Guide</button>`}</div></div>`;
  }
  // Under the Retail row: how the retail client's download goes, or the explainer its Download
  // folds out while no retail client is chosen.
  const retailBelow = (offer ? getBelow([offer], r ? null
    : `Dereth Network will try to fetch the end-of-retail client, ${offer.label}, from a community archive and verify it. It needs ${gb(offer.peak)} free while it unpacks; the client takes ${gb(offer.size)}.`) : "")
    + (r && !ac2Realm ? retailFixes() : "");
  const d = ui.snap.dereth;
  const own = ac2Realm
    ? (ac2().here
      ? `<div class="row static"><div class="grow"><div class="name">${esc(ac2().here.shown_name)}</div><div class="sub">${esc(ac2().here.path)}</div></div></div>${host.libraryClientRows?.(ui.snap) ?? ""}`
      : programRow("auberean"))
    : (d
      ? `<div class="row static"><div class="grow"><div class="name">${esc(installName(d))}</div><div class="sub">${esc(d.path)}</div></div></div>`
      : comp("dereth") ? programRow("dereth")
      : `<div class="row static"><div class="grow"><div class="sub warn">The Dereth client was not found beside the launcher.</div></div></div>`)
      + (host.libraryClientRows?.(ui.snap) ?? "");
  // Dereth's Library opens on its data sets: its clients start folded, and Classic, New Dereth and
  // the art packs too, unless the player left them open.
  const folded = !ac2Realm;
  const clients = libFold("clients", "CLIENTS",
    (retailHere() ? libFold("clients.retail", "RETAIL", `<div class="list">${retail}</div>${retailBelow}`, { sub: true, closed: folded }) : "")
    + libFold(ac2Realm ? "clients.auberean" : "clients.dereth", ac2Realm ? "AUBEREAN" : "DERETH", `<div class="list">${own}</div>`, { sub: true, closed: folded }),
    { closed: folded });
  const setRow = (d) => {
    const size = d.files.reduce((n, f) => n + (f.size ?? 0), 0);
    const pairBroken = d.kind === "classic" && !(d.files.some((f) => f.role === "portal") && d.files.some((f) => f.role === "cell"));
    const facts = [d.created_by_launcher ? gb(size) : d.files.every((f) => f.read_only) ? "read-only" : null, d.last_patched_by_server && "patched by its world", d.files.some((f) => f.error) && "some files unreadable", pairBroken && "portal.dat or cell.dat is missing"].filter(Boolean);
    const isDefault = d.origin.kind === "shared";
    const defaultBtn = isDefault ? `<span class="tag">DEFAULT</span>`
      : d.origin.kind === "unassigned" ? `<button class="btn" data-default-set="${esc(d.id)}">Set default</button>` : "";
    return `<div class="row static"><div class="grow"><div class="name">${esc(setName(d))} <span class="muted small">${esc(facts.join("; "))}</span></div>
        <div class="sub">${esc(d.shown_path ?? d.path)}</div></div>
        <div class="btns">${defaultBtn}${d.origin.kind === "world" ? `<button class="btn" data-reset-set="${esc(d.id)}">Reset</button>` : ""}<button class="btn" data-delete-set="${esc(d.id)}">${d.created_by_launcher ? "Delete" : "Remove"}</button></div></div>`;
  };
  // Each kind: its sets, or a line saying there are none, then its buttons and what they fold out.
  const kindBody = (kind, rows, none) => `<div class="list">${rows.map(setRow).join("") || `<p class="muted">${none}</p>`}</div>${setButtons(kind)}`;
  let sets;
  if (ac2Realm) {
    sets = libFold("sets", "DATA SETS", kindBody("auberean", s.auberean?.dat_sets ?? [], say("library.no-auberean", "No data files yet.")));
  } else {
    sets = libFold("sets", "DATA SETS",
      libFold("sets.modern", "MODERN", `<p class="muted small">The data files from a modern, post-ToD install.</p>${kindBody("modern", s.dat_sets.filter((d) => d.kind === "modern"), say("library.no-modern", "No modern data files yet."))}`, { sub: true })
      + libFold("sets.classic", "CLASSIC", `<p class="muted small">The data files from a pre-ToD install.</p>${kindBody("classic", s.dat_sets.filter((d) => d.kind === "classic"), say("library.no-classic", "No classic data files yet."))}`, { sub: true, closed: true })
      + (ui.snap.new_dereth && ui.snap.newdereth ? libFold("sets.newdereth", "NEW DERETH", newDereth(), { sub: true, closed: true }) : ""));
  }

  // The launcher's own settings: the interface every world starts in, its updates and Discord.
  const settingRows = (ac2Realm ? "" : interfaceRow()) + (offered("downloads") ? updatesRow() : "") + (offered("discord") ? discordRow() : "");
  const settings = settingRows ? libFold("settings", "SETTINGS", `<div class="list">${settingRows}</div>`) : "";

  let pending = "";
  // A folder read for the other realm's Library waits for that one.
  if (ui.addFind && (ui.addFind.realm ?? ui.addFind.find.game ?? "dereth") === realmGame()) {
    const { purpose, find: f } = ui.addFind;
    // The retail client is its program with the data files beside it; data files are either kind.
    const ok = purpose === "retail" ? !!(f.retail && f.dats) : !!(f.dats || f.classic);
    pending = `<section class="panel pending"><header><h1>${purpose === "retail" ? "RETAIL CLIENT" : "DATA FILES"}</h1></header>
      <p class="muted small">${esc(f.folder)}</p>${findSummary(f, purpose)}
      <div class="btns end" style="margin-top:10px">
        <button class="btn" data-act="add-cancel">Cancel</button><button class="btn" data-act="add-confirm" ${ok ? "" : "disabled"}>Add</button></div></section>`;
  }
  return `<div class="column wide" style="height:100%">
      ${pending}
      <section class="panel grow"><header><h1>LIBRARY</h1></header>
        <div class="scroll library-page">${clients}
          ${sets}
          ${!ac2Realm && ui.snap.art ? artPacks() : ""}
          ${host.librarySections?.(ui.snap) ?? ""}
          ${settings}</div>
      </section>
    </div>`;
}

// ----- art packs ------------------------------------------------------------------------------------

// An art pack's facts, for its open row: what it is in full, who made it, its license, what land it
// was made for, its size and what changed in it.
function artDetail(r, extra) {
  const made = { "end-of-retail": "end of retail", 1999: "1999", newdereth: "New Dereth" };
  const facts = [["VERSION", r.version], ["AUTHORS", (r.authors ?? []).join(", ")], ["LICENSE", r.license],
    ["MADE FOR", (r.made_for ?? []).map((m) => made[m] ?? m).join(", ")], ["RELEASED", r.released ? longDate(r.released) : ""],
    ["SIZE", r.size ? kb(r.size) : ""]].filter(([, x]) => x);
  return `<div class="plugin-detail" data-stop><p class="desc ${r.description ? "" : "muted"}">${esc(r.description || "No description.")}</p>
    <div class="strip">${facts.map(([k, x]) => `<span><b>${k}</b>${esc(x)}</span>`).join("")}</div>
    ${r.notes ? `<div class="said"><b>WHAT CHANGED</b>${esc(r.notes)}</div>` : ""}${extra ?? ""}
    ${r.homepage ? `<div class="btns"><button class="btn" data-url="${esc(r.homepage)}">Homepage</button></div>` : ""}</div>`;
}

// One art pack's row; open, its facts under it.
function artRow(key, r, sourceName, line, buttons, extra) {
  const open = ui.art.open === key;
  const row = `<div class="row plugin-row" data-art-row="${esc(key)}"><div class="grow">
      <div class="name">${esc(r.name)} ${esc(r.version)} <span class="muted small">${esc(sourceName)}</span></div>
      ${r.description && !open ? `<div class="sub">${esc(r.description.split("\n")[0])}</div>` : ""}${line}</div>
      <div class="btns" data-stop>${buttons}</div></div>`;
  return open ? `<div class="plugin open">${row}${artDetail(r, extra)}</div>` : row;
}

// The Asheron's Call 2 art pack: Asheron's Call 2's ground, trees, rocks and sky, and its creatures,
// built here from the player's own Asheron's Call 2 data set, with the parts and creatures they tick.
// The creatures fold away under their own heading, folded at first.
function ac2Look() {
  const l = ui.snap.ac2_look;
  if (!l) return "";
  const going = !!l.progress;
  const busy = going || !!ui.art.busy;
  const ticks = l.parts.map((p) => `<label class="check small"><input type="checkbox" data-look-part="${esc(p.id)}" ${p.on ? "checked" : ""} ${busy ? "disabled" : ""}>${esc(p.label)}</label>`).join("");
  const creatures = l.creatures ?? [];
  const creaturesOpen = libOpen("art.ac2look.creatures", true);
  const creatureTicks = creatures.map((c) => `<label class="check small"><input type="checkbox" data-look-creature="${esc(c.id)}" ${c.on ? "checked" : ""} ${busy ? "disabled" : ""}>${esc(c.label)}</label>`).join("");
  const creatureFold = creatures.length
    ? `<div class="look-fold" data-lib-fold="art.ac2look.creatures" data-lib-closed="1"><span class="fold">${creaturesOpen ? "▾" : "▸"}</span>Creatures</div>`
      + (creaturesOpen ? `<div class="look-creatures">${creatureTicks}</div>` : "")
    : "";
  const from = l.install
    ? `<div class="sub muted small path" title="${esc(l.install)}">${esc(l.install)}</div>${l.install_ok ? "" : `<div class="sub bad">These files do not check.</div>`}`
    : `<div class="sub warn">No Asheron's Call 2 data set yet.</div>`;
  const said = going ? `${esc(l.progress.doing)}…` : l.stale ? "A newer version is ready." : l.built ? `Built ${esc(l.built)}.` : "Not built yet.";
  const can = l.tool && l.install_ok && (l.parts.some((p) => p.on) || creatures.some((c) => c.on)) && !busy;
  return libFold("art.ac2look", "ASHERON'S CALL 2 ART",
    `<p class="muted small">Create an art pack bringing Asheron's Call 2 art into Dereth from your own Asheron's Call 2 data files.</p>
    <div class="list"><div class="row static"><div class="grow"><div class="name">Asheron's Call 2 data set</div>${from}</div>
      <div class="btns"><button class="btn" data-act="ac2-look-folder" ${busy ? "disabled" : ""}>Choose folder…</button></div></div></div>
    <div class="plugin-line look-parts">${ticks}</div>
    ${creatureFold}
    <div class="plugin-line add"><span class="muted small">${said}</span>
      <button class="btn" data-act="ac2-look-build" ${can ? "" : "disabled"}>${l.built ? "Rebuild" : "Build"}</button></div>
    ${l.tool ? "" : `<p class="muted small">This Dereth has no art tool.</p>`}`, { sub: true, closed: true });
}

// Choose the Asheron's Call 2 folder the art pack is built from; cancelling changes nothing.
async function pickAc2LookFolder() {
  try {
    const said = await api("pick_ac2_look_folder");
    if (said) toast(said);
  } catch (e) {
    toast(String(e), true);
  }
  await pull();
  render();
}

// ----- the New Dereth data set ----------------------------------------------------------------------

// The New Dereth data set: the data files a New Dereth world is played on, converted on this
// computer from the player's own Asheron's Call 2 files. Those are Auberean's Library's, which Add
// Folder or Download here fills as Auberean's own does; once they are there, Build makes the set,
// and Rebuild makes it again when it is out of date.
function newDereth() {
  const n = ui.snap.newdereth;
  const caption = `<p class="muted small">The data files for a New Dereth world, converted from Asheron's Call 2.</p>`;
  if (!n.ac2) {
    return `${caption}<div class="list"><p class="muted">No new dereth data files yet.</p></div>${setButtons("auberean", { game: "auberean", plain: true })}`;
  }
  const p = n.progress;
  const said = p ? `Step ${p.steps}: ${esc(p.doing)}…`
    : n.stale ? "New Dereth's land has changed since this was built."
    : n.built ? "" : "Not built yet.";
  // A built set goes by its land's number; the release its recipe is from, on hovering.
  const setTitle = n.built ? `New Dereth ${n.built.generation}` : "New Dereth data set";
  const from = n.built && n.world_from ? ` title="${esc(`From ${n.world_from}`)}"` : "";
  // AC2's files by the name the Auberean Library gives them, the game said: the rows above are
  // Asheron's Call's own sets.
  const ac2Set = librarySets("auberean").find((s) => s.path === n.ac2);
  const ac2Name = ac2Set ? `Asheron's Call 2 ${setName(ac2Set)}` : "Asheron's Call 2 data files";
  const why = !n.tool ? "This Dereth has no art tool." : !n.ac1 ? "Add your Asheron's Call data files first." : "";
  // Each file the land needs that either game's files lack, with where it comes from.
  const missing = (n.missing ?? []).map((m) => `<div class="sub warn">${esc(m)}</div>`).join("");
  // Dereth's newest release makes a newer land than this Dereth's art tool: updating Dereth brings
  // the tool that makes it.
  const newer = n.newer_land ? `<div class="sub warn">A newer land is available: update Dereth, then ${n.built ? "Rebuild" : "Build"}.</div>` : "";
  const label = !n.built ? "Build Data Set" : n.stale ? "Rebuild" : "";
  const button = label ? `<button class="btn" data-act="newdereth-build" ${p || why || missing || !n.ac2_ok ? "disabled" : ""}>${label}</button>` : "";
  const bar = p ? `<div class="get-bar">${stepBar(p)}</div>` : "";
  return `${caption}<div class="list">
      <div class="row static"><div class="grow"><div class="name">${esc(ac2Name)}</div>
        <div class="sub muted small path" title="${esc(n.ac2)}">${esc(n.ac2)}</div>${n.ac2_ok ? "" : `<div class="sub bad">These files do not check.</div>`}</div></div>
      <div class="row static"><div class="grow"><div class="name"${from}>${setTitle}${said ? ` <span class="muted small">${said}</span>` : ""}</div>
        ${n.built ? `<div class="sub muted small path" title="${esc(n.built.overlay)}">${esc(n.built.overlay)}</div>` : ""}${bar}
        ${why ? `<div class="sub warn">${why}</div>` : missing}${newer}
        ${n.failed && !p ? `<div class="sub bad small said">The last build failed: ${esc(n.failed)}</div>` : ""}</div>
        <div class="btns">${button}</div></div></div>${setBelow("auberean")}`;
}

// How far a build has got: its steps against those the last build took, or a sweep before any
// build has said; the step itself is named on the line above.
function stepBar(p) {
  const frac = p.of ? Math.min(1, p.steps / p.of) : null;
  return `<div class="bar ${frac == null ? "sweep" : ""}"><i style="width:${frac == null ? 33 : (frac * 100).toFixed(1)}%"></i></div>`;
}

// Build the New Dereth data set; how it went is said when it ends.
async function buildNewDereth() {
  try {
    const said = await api("build_newdereth");
    if (said) toast(said);
  } catch (e) {
    toast(String(e), true);
  }
  await pull();
  render();
}

// Build the New Dereth data set again for a new land revision, from a hosted world's row: the
// worlds playing it stop for the build and start again after.
async function rebuildForHosts() {
  try {
    const said = await api("rebuild_newdereth_for_hosts");
    if (said) toast(said);
  } catch (e) {
    toast(String(e), true);
  }
  await pull();
  render();
}

// The Library's art packs: those installed, the first winning where two replace the same thing,
// each on or off; those the sources list; and the sources.
function artPacks() {
  const a = ui.snap.art;
  const st = ui.art;
  const busy = !!st.busy || !!ui.snap.art_progress;
  const n = a.installed.length;
  const installed = a.installed.map((p, i) => {
    const u = p.update;
    const line = (u ? `<div class="sub">Update ${esc(u.to)} is ready.</div>` : "")
      + (p.source_removed ? `<div class="sub warn">You removed its source, so it gets no updates.</div>` : "")
      + (p.file ? `<div class="sub muted small path" title="${esc(p.file)}">${esc(p.file)}</div>` : "")
      + (p.missing ? `<div class="sub bad">File not found</div>` : "");
    const buttons = `<label class="check small" title="Use it in the game"><input type="checkbox" data-art-on="${esc(p.id)}" ${p.on ? "checked" : ""}>On</label>
      <button class="btn mini-btn" data-art-move="${esc(p.id)}" data-art-up="1" title="Move up" ${i === 0 ? "disabled" : ""}>▲</button>
      <button class="btn mini-btn" data-art-move="${esc(p.id)}" data-art-up="0" title="Move down" ${i === n - 1 ? "disabled" : ""}>▼</button>
      ${u ? `<button class="btn" data-art-update="${esc(p.id)}" ${busy ? "disabled" : ""}>Update</button>` : ""}
      <button class="btn" data-art-remove="${esc(p.id)}" ${busy ? "disabled" : ""}>Remove</button>`;
    return artRow(`i:${p.id}`, p.release, p.source_name, line, buttons);
  }).join("") || `<p class="muted empty">No art packs installed.</p>`;
  // A packed pack on this computer, chosen with the system's picker and added at once.
  const addFile = `<div class="plugin-line add"><button class="btn" data-act="art-file-add" ${busy ? "disabled" : ""}>Add a pack file…</button></div>`;
  const available = a.available.map((p) => {
    const button = p.installable
      ? `<button class="btn" data-art-install="${esc(p.source)}" data-art-id="${esc(p.id)}" ${busy ? "disabled" : ""}>Install</button>`
      : `<span class="muted small">Only from Dereth</span>`;
    return artRow(`a:${p.source} ${p.id}`, p.release, p.source_name, `<div class="sub muted small">${esc(kb(p.release.size))}</div>`, button);
  }).join("") || `<p class="muted empty">${a.sources.some((x) => x.packs > 0) ? "Every art pack the sources list is installed." : "No art packs listed yet. Refresh to read the sources."}</p>`;
  const sources = a.sources.map((x) => {
    const skipped = x.skipped?.length ? ` · <span class="warn" title="${esc(x.skipped.join("\n"))}">${x.skipped.length} could not be read</span>` : "";
    return `<div class="row static source-row"><div class="grow">
        <div class="line"><span class="name">${esc(x.name)}</span>${x.github ? `<span class="tag" title="Its releases are one art pack's versions.">GITHUB REPOSITORY</span>` : ""}<span class="muted small">${x.packs} pack${x.packs === 1 ? "" : "s"}${skipped}</span><span class="muted small addr" title="${esc(x.url)}">${esc(x.url)}</span></div>
        ${x.error ? `<div class="sub warn" title="${esc(x.error)}">Could not be read: ${esc(x.error)}</div>` : ""}</div>
        ${x.first_party ? "" : `<div class="btns"><button class="btn" data-art-source-remove="${esc(x.url)}">Remove</button></div>`}</div>`;
  }).join("");
  const add = `<div class="plugin-line add"><input id="art-source" class="field mini-field" type="text" placeholder="https://…/art.json or https://github.com/owner/repo" spellcheck="false" autocomplete="off" aria-label="An art pack source's address" value="${esc(st.add)}">
      <button class="btn" data-act="art-source-add" ${busy || !st.add.trim() ? "disabled" : ""}>Add source</button></div>
    ${st.confirm ? `<div class="plugin-confirm"><span>Dereth does not review art packs from other sources.</span>
      <button class="btn mini-btn" data-act="art-source-confirm" ${busy ? "disabled" : ""}>Add</button><button class="btn mini-btn" data-act="art-source-cancel">Cancel</button></div>` : ""}`;
  const refresh = `<button class="btn mini-btn" data-act="art-refresh" ${busy ? "disabled" : ""}>Refresh</button>`;
  return libFold("art", "ART PACKS",
    `<div class="lib-explain"><p class="muted small">Art packs replace Dereth's visuals (only while Remaster is enabled). You can layer and combine packs as you see fit to dial in your perfect vision of Dereth.</p>${refresh}</div>`
    + ac2Look()
    + libFold("art.installed", `INSTALLED<span class="muted small">${a.installed.length}</span>`, `<div class="list">${installed}</div>${addFile}`, { sub: true, closed: true })
    + libFold("art.available", `AVAILABLE<span class="muted small">${a.available.length}</span>`, `<div class="list">${available}</div>`, { sub: true, closed: true })
    + libFold("art.sources", `SOURCES<span class="muted small">${a.sources.length}</span>`, `<div class="list">${sources}</div>${add}`, { sub: true, closed: true }),
    { closed: true },
  );
}

// One of the art packs' slow calls (it fetches), with the section busy, and how it went said.
async function artFetch(cmd, args) {
  ui.art.busy = cmd;
  render();
  let ok = false;
  try {
    const said = await api(cmd, args);
    toast(String(said || (cmd === "refresh_art" ? "Nothing new." : "Done.")).replace(/\n/g, " "));
    ok = true;
  } catch (e) {
    toast(String(e), true);
  }
  ui.art.busy = null;
  await pull();
  render();
  return ok;
}

async function addArtSource(confirmed) {
  const url = ui.art.add.trim();
  if (!url) return;
  if (!confirmed) {
    ui.art.confirm = true;
    render();
    return;
  }
  ui.art.confirm = false;
  if (await artFetch("add_art_source", { url })) ui.art.add = "";
  render();
}

// Add a pack file: choose a packed art pack on this computer with the system's picker, and it is
// added at once, last in the stack; cancelling the picker changes nothing.
async function addArtFile() {
  if (ui.art.busy) return;
  let file = null;
  try {
    file = await api("pick_art_file");
  } catch (e) {
    toast(String(e), true);
  }
  if (file) await artFetch("add_art_file", { file });
}

// What a folder holds. `purpose` says what it was chosen for: the retail client, or data files (in
// which case any client in it is not taken).
// ----- the Library's downloads ---------------------------------------------------------------------

// The data sets the Library can download from the community's archive, and how the last download
// went (`ui.snap.downloads`, from either backend), with the explainer a Download button folds out.
const GETTING = ["asking", "downloading", "checking", "unpacking"];
const downloads = () => ui.snap.downloads ?? { offers: [], status: null, guide: GUIDE };
const downloadGoing = () => GETTING.includes(downloads().status?.stage);

// How a download is going, in words.
function downloadSaid(s) {
  const part = s.archives > 1 ? ` (part ${s.archive} of ${s.archives})` : "";
  switch (s.stage) {
    case "asking": return `Finding ${s.label}${part}...`;
    case "downloading": return `Downloading ${s.label}${part}...`;
    case "checking": return `Checking ${s.label}${part}...`;
    case "unpacking": return `Unpacking ${s.label}${part}...`;
    case "done": return `${s.label} is downloaded and checked.${s.message ? ` ${s.message}` : ""}`;
    case "cancelled": return "Stopped. What was downloaded is kept for next time.";
    default: return `Couldn't download ${s.label}${s.message ? `: ${s.message.replace(/[.!?]?$/, ".")}` : "."}`;
  }
}

// A kind's buttons under its sets, right-aligned: Add Folder, and Download for each set on offer
// of that kind that wasn't downloaded yet. Under them, in line, the explainer a Download folds out, or how its download goes.
// `game` is the Library Add Folder adds to, when it is not the realm's; `plain` says Download
// alone, not which set.
function setButtons(kind, { game = null, plain = false } = {}) {
  const offers = downloads().offers.filter((o) => o.kind === kind);
  const going = downloadGoing();
  const buttons = `<div class="btns end set-btns"><button class="btn" data-act="add-dats" ${game ? `data-game="${esc(game)}"` : ""}>${say("library.add", "Add Folder")}</button>`
    + offers.filter((o) => !o.held).map((o) => `<button class="btn" data-get-ask="${esc(o.id)}" title="${esc(mb(o.download))}" ${going ? "disabled" : ""}>Download${plain ? "" : ` ${esc(o.label)}`}</button>`).join("")
    + `</div>`;
  return buttons + setBelow(kind);
}

// Under the Retail row: a checkbox for each of the client fixes Dereth's host brings, or why the
// chosen client starts without them.
function retailFixes() {
  const f = ui.snap.retail_fixes;
  if (!f) return "";
  if (!f.hosted) return `<div class="set-explain"><p class="muted">Starts without Dereth's plugins and fixes: not acclient 00.00.11.6096.</p></div>`;
  const ticks = f.fixes.map((x) => `<label class="check small"><input type="checkbox" data-retail-fix="${esc(x.name)}" ${x.on ? "checked" : ""}>${esc(x.label)}</label>`).join("");
  return `<div class="set-explain"><p class="muted">Starts with Dereth's plugins and these fixes:</p><div class="fix-list">${ticks}</div></div>`;
}

// Under a kind's buttons: how the download of one of its sets goes, or the explainer a Download
// folds out.
function setBelow(kind) {
  return getBelow(downloads().offers.filter((o) => o.kind === kind),
    "Dereth Network will try to fetch a community archive of the requested data files and verify them.");
}

// Under a Download: how the download of one of `offers` goes, or, when one was asked for, the
// explainer `explain` with Download and Nevermind; no explainer when it is null.
function getBelow(offers, explain) {
  const going = downloadGoing();
  const s = downloads().status;
  const mine = s && offers.some((o) => o.id === s.id) ? s : null;
  const asked = offers.find((o) => o.id === ui.libGet && !o.held);
  let below = "";
  if (mine) {
    const live = GETTING.includes(mine.stage);
    const bar = live ? `<div class="get-bar">${progressBar([mine.done, mine.total])}</div>` : "";
    const btns = live ? `<button class="btn" data-get-cancel>Cancel</button>`
      : mine.stage === "failed" ? `<button class="btn" data-get-start="${esc(mine.id)}" ${going ? "disabled" : ""}>Try Again</button><button class="btn" data-url="${esc(downloads().guide || GUIDE)}">Open Community Guide</button><button class="btn" data-get-clear>Dismiss</button>`
      : `<button class="btn" data-get-clear>OK</button>`;
    below = `<div class="set-explain" ${live ? `data-get-live="${esc(mine.id)}"` : ""}><p class="${mine.stage === "failed" ? "warn" : "muted"}">${esc(downloadSaid(mine))}</p>${bar}<div class="btns end">${btns}</div></div>`;
  } else if (asked && explain) {
    below = `<div class="set-explain"><p class="muted">${esc(explain)}</p>
      <div class="btns end"><button class="btn" data-get-start="${esc(asked.id)}" ${going ? "disabled" : ""}>Download</button><button class="btn" data-get-never>Nevermind</button></div></div>`;
  }
  return below;
}

// The line of the download that is going, brought up to date in place: its words and its bar.
function paintDownload() {
  const s = downloads().status;
  if (!s || !GETTING.includes(s.stage)) return;
  const line = [...document.querySelectorAll("[data-get-live]")].find((el) => el.dataset.getLive === s.id);
  if (!line) return;
  const said = line.querySelector("p");
  if (said && said.textContent !== downloadSaid(s)) said.textContent = downloadSaid(s);
  const bar = line.querySelector(".get-bar");
  const drawn = progressBar([s.done, s.total]);
  if (bar && bar.dataset.drawn !== drawn) {
    bar.innerHTML = drawn;
    bar.dataset.drawn = drawn;
  }
}

function findSummary(f, purpose) {
  if (!retailHere()) purpose = "dats";
  const ac2Find = f.game === "auberean";
  const lines = [];
  if (f.error) lines.push(`<p class="bad">${esc(f.error)}</p>`);
  if (purpose !== "dats") {
    if (f.retail) {
      const known = f.retail.client_id !== "unknown";
      lines.push(`<p><span class="${known ? "good" : "warn"}">${known ? "IDENTIFIED" : "UNKNOWN BUILD"}</span> — ${esc(installName(f.retail))}${f.retail.modifications.length ? ` <span class="muted">(modified: ${esc(f.retail.modifications.join(", "))})</span>` : ""}</p>`);
    } else if (purpose === "retail") {
      // Only the retail client needs acclient.exe; a folder of data files never does.
      lines.push(`<p class="warn">No ${ac2Find ? "AC2client.exe" : "acclient.exe"} in this folder.</p>`);
    }
  }
  if (f.dats && ac2Find) {
    const it = setIterations(f.dats);
    const eor = isAc2EndOfRetail(it);
    lines.push(`<p><span class="${eor ? "good" : "warn"}">${eor ? "END OF RETAIL" : "OLDER"}</span> — portal ${it.portal ?? "-"}, cell ${it.cell ?? "-"}, local ${it.local ?? "-"}, highres ${it.highres ?? "-"}${eor ? "" : " (not the end of retail's files)"}</p>`);
    for (const x of f.dats.files.filter((x) => x.error)) lines.push(`<p class="bad">${esc(x.file_name)} ${esc(x.error)}</p>`);
  } else if (f.dats) {
    const it = setIterations(f.dats);
    lines.push(`<p><span class="${isEndOfRetail(it) ? "good" : "warn"}">${isEndOfRetail(it) ? "MODERN" : "MODERN, OLDER"}</span> — portal ${it.portal ?? "-"}, cell ${it.cell ?? "-"}, local ${it.local ?? "-"}, highres ${it.highres ?? "-"}${isEndOfRetail(it) ? "" : " (from before the final patch)"}</p>`);
  }
  if (f.classic) {
    const it = setIterations(f.classic);
    lines.push(`<p><span class="good">CLASSIC</span> — ${esc(pairWord(f.classic))}, portal ${it.portal ?? "-"}, cell ${it.cell ?? "-"}</p>`);
  }
  if (!f.dats && !f.classic && !f.error) {
    lines.push(`<p class="warn">${say("find.none", "No data files in this folder.")}</p>`);
  }
  return lines.join("");
}

// ----- accounts ------------------------------------------------------------------------------------

// The page itself is `sessions.js`'s: the accounts by world, with the characters playing on them.
function accounts() {
  return '<div class="column wide sess-page" data-sess></div>';
}

// An account nobody plays on now: playing on it, and forgetting it. In Auberean's realm its kept
// password is shown when asked: earlier launchers made some up, and the player needs theirs to
// play the account anywhere else.
function accountPane(r) {
  const ac2Realm = realmGame() === "auberean";
  const shown = ui.shownPasswords[`${r.slug}/${r.account}`];
  const password = shown === undefined ? ""
    : shown === null ? `<div class="sub muted">No password is saved for it.</div>`
    : `<div class="sub"><span class="addr">${esc(shown)}</span> <button class="btn mini-btn" data-copy="${esc(shown)}">Copy</button></div>`;
  const show = ac2Realm && offered("kept_passwords") ? `<button class="btn" data-show-password="${r.i}">${shown === undefined ? "Show password" : "Hide password"}</button>` : "";
  const w = worldBy(r.slug);
  const e = comboOf(r);
  const played = playedWords(r);
  // Dereth's client writes down how a character was when it was last in the world.
  const seen = lastSeen(r);
  const said = ac2Realm ? [played && `${played}${e ? ` in ${clientShort(e.client)}` : ""}`, w && eraFact(w)].filter(Boolean).join(" · ")
    : seen ? `Level ${seen.level} · ${seen.place || "Indoors"} · Not playing` : "Not playing";
  const online = w && w.state !== "offline" && w.players != null ? ` · ${playersCount(w, `${w.players} online`)}` : w?.state === "offline" ? " · offline" : "";
  return `<div class="sess-head"><div class="grow"><div class="name big account">${esc(r.account)}</div><div class="sub">${esc(r.world)}${online}<br><span ${seen ? `title="${esc(`${seen.character}, ${whenWords(seen.at)}`)}"` : ""}>${esc(said)}</span></div></div>
      <div class="btns"><button class="btn" data-play-account="${r.i}" ${w?.endpoint ? "" : "disabled"}>Play</button><button class="btn" data-open-account="${r.i}" ${w ? "" : "disabled"}>World</button></div></div>
    ${password}<div class="grow"></div>
    <div class="btns end">${show}<button class="btn" data-act="forget-all-accounts">Forget all accounts</button><button class="btn" data-forget-account="${r.i}">Forget</button></div>`;
}

// Asks over the page before what can't be taken back. Answers whether to go on.
function confirmed(title, text, yes) {
  const asks = document.createElement("dialog");
  asks.className = "panel asks";
  asks.innerHTML = `<h1>${esc(title)}</h1><p>${esc(text)}</p><div class="btns end"><button class="btn" value="">Cancel</button><button class="btn" value="yes">${esc(yes)}</button></div>`;
  for (const b of asks.querySelectorAll("button")) b.onclick = () => asks.close(b.value);
  document.body.append(asks);
  asks.showModal();
  return new Promise((answer) => asks.addEventListener("close", () => { asks.remove(); answer(asks.returnValue === "yes"); }));
}
async function forgetAccount(a) {
  const w = worldBy(a.world_slug);
  if (!await confirmed(`Forget ${a.username}?`, `The launcher forgets this account and its saved password. Its characters stay on ${w?.name ?? a.world_slug}.`, "Forget")) return;
  if (w?.endpoint) await api("forget_last_seen", { account: a.username, server: `${w.endpoint.address}:${w.endpoint.port}` });
  await act("forget_account", { slug: a.world_slug, username: a.username });
}
async function forgetAllAccounts() {
  const all = ui.snap.state.accounts;
  // The other realm's go with them.
  const others = all.filter((a) => !inRealm(worldBy(a.world_slug) ?? { game: "dereth" })).length;
  const which = `${all.length === 1 ? "the one account" : `all ${all.length} accounts`}${others ? `, ${ui.realm === "dereth" ? "Auberean" : "Dereth"}'s ${others} included,` : ""}`;
  if (!await confirmed("Forget all accounts?", `The launcher forgets ${which} and the saved passwords. The characters stay on their worlds.`, "Forget all")) return;
  await api("forget_last_seen", {});
  await act("forget_all_accounts");
}

// ----- plugins -------------------------------------------------------------------------------------

// Plugins for the Dereth client, from plugin sources: each source is a list (`plugins.json`) of
// plugins at their latest release. Dereth's own source is there from the start; others are added
// by their list's address, once the player confirms it. Above its sections, a line on what
// plugins are. The page has four sections, each folding
// as the Worlds list's do: the plugins installed, the ones the sources offer that are not, the
// sources, and Make Your Own, which makes a new plugin. A plugin's row opens in place, one at a
// time, to everything known about it. An
// installed plugin updates only from its own source. An installed plugin is off in the client
// until the player turns it on there. Installed also lists the plugins in
// folders on this computer, marked Local: the client loads them as they are on disk, never updated,
// in place of an installed plugin of the same id. A folder is a plugin's own or a plugin repository
// (the folders directly in it hold plugins), added in one step; taking it off the list deletes
// nothing.

// Which plugins update on their own, in the order the page offers them.
const PLUGIN_UPDATES = [["none", "None"], ["all", "All"], ["first_party", "Only Dereth"]];

// A plugin's zip's size in words.
const kb = (n) => (n >= 1048576 ? mb(n) : `${Math.max(1, Math.round(n / 1024))} KB`);

// What a release says it uses, its permissions and the web domains it reaches; empty when none.
const pluginUses = (permissions, domains) => [...permissions, ...domains].join(", ");

// A section of the page: its heading, which folds and unfolds it with how many it holds, and what
// it holds while it is open.
function pluginSection(key, label, count, body) {
  const open = !ui.plugin.folded[key];
  return `<h2 class="fold-head" data-plugin-fold="${key}"><span class="fold">${open ? "▾" : "▸"}</span>${label}<span class="muted small">${count}</span></h2>`
    + (open ? body : "");
}

// A plugin's row: its name, version and source, and the first line of what it does, with `extra`
// under it and its `buttons`, if any; open, `detail` under the row in place of that first line.
function pluginRow(key, p, buttons, extra, detail) {
  const open = ui.plugin.open === key;
  const row = `<div class="row plugin-row" data-plugin-row="${esc(key)}"><div class="grow">
      <div class="name">${esc(p.name)} ${esc(p.version)} <span class="muted small">${esc(p.source_name)}</span>${p.program ? ` <span class="tag">Runs as a program</span>` : ""}</div>
      ${p.description && !open ? `<div class="sub">${esc(p.description.split("\n")[0])}</div>` : ""}${extra}</div>
      ${buttons ? `<div class="btns">${buttons}</div>` : ""}</div>`;
  return open ? `<div class="plugin open">${row}<div class="plugin-detail" data-stop>${detail}</div></div>` : row;
}

// Everything known of a release, for an open row: what it does in full, its facts, what it uses
// and what changed in it, and its homepage.
function pluginDetail(p) {
  const facts = [["ID", p.id], ["VERSION", p.version], ["SOURCE", p.source_name], ["AUTHORS", (p.authors ?? []).join(", ")],
    ["RELEASED", p.released ? longDate(p.released) : ""], ["SIZE", p.size != null ? kb(p.size) : ""]].filter(([, x]) => x);
  return `<p class="desc ${p.description ? "" : "muted"}">${esc(p.description || "No description.")}</p>
    <div class="strip">${facts.map(([k, x]) => `<span><b>${k}</b>${esc(x)}</span>`).join("")}</div>
    <div class="said"><b>USES</b>${esc(pluginUses(p.permissions, p.domains) || "no permissions")}</div>
    ${p.notes ? `<div class="said"><b>WHAT CHANGED</b>${esc(p.notes)}</div>` : ""}
    ${p.homepage ? `<div class="btns"><button class="btn" data-url="${esc(p.homepage)}">Homepage</button></div>` : ""}`;
}

// An installed plugin's update, on its row: the version, and what it asks for that the installed
// one did not.
function updateLine(u) {
  if (u.needs_newer_dereth) return `<div class="sub warn">${esc(u.to)} needs a newer Dereth.</div>`;
  const asks = [...u.new_permissions, ...u.new_domains];
  return `<div class="sub">Update ${esc(u.to)} is ready.${asks.length ? ` <span class="warn">It also asks for ${esc(asks.join(", "))}.</span>` : ""}</div>`;
}

// The player's files a plugin offers to import into its data folder, each with the folder they
// would come from and its Import button; `folder` names a local plugin's own folder.
function importLines(x, busy, folder) {
  return (x.imports || []).map((i) => `<div class="plugin-location"><b>IMPORT</b><span class="path">${esc(i.name)}: ${esc(i.from)}</span>
      <span class="btns"><button class="btn" data-plugin-import="${esc(x.id)}" data-plugin-import-index="${i.index}" data-plugin-import-folder="${esc(folder || "")}" ${busy ? "disabled" : ""}>Import</button></span></div>`).join("");
}

function installedRow(x, busy) {
  const u = x.update;
  const local = (x.local_in_its_place ? `<div class="sub">The local one is loaded in its place.</div>` : "")
    + (x.waits_for_the_client ? `<div class="sub">The new version takes effect once Dereth is closed.</div>` : "");
  // A plugin only the desktop launcher can fetch says so in place of its button.
  const buttons = `${u && !u.needs_newer_dereth ? (x.desktop_only && host.desktopOnly) || `<button class="btn" data-plugin-update="${esc(x.id)}" ${busy ? "disabled" : ""}>Update</button>` : ""}
    <button class="btn" data-plugin-remove="${esc(x.id)}">Remove</button>`;
  let detail = pluginDetail(x) + importLines(x, busy);
  if (x.source_removed) detail += `<p class="small warn">You removed its source, so it gets no updates.</p>`;
  if (u) {
    const facts = [["UPDATE", u.to], ["RELEASED", u.released ? longDate(u.released) : ""], ["SIZE", u.size != null ? kb(u.size) : ""]].filter(([, v]) => v);
    const asks = [...u.new_permissions, ...u.new_domains];
    detail += `<div class="plugin-update"><div class="strip">${facts.map(([k, v]) => `<span><b>${k}</b>${esc(v)}</span>`).join("")}</div>
      ${asks.length ? `<div class="said warn"><b>ALSO ASKS FOR</b>${esc(asks.join(", "))}</div>` : ""}
      ${u.notes ? `<div class="said"><b>WHAT CHANGED</b>${esc(u.notes)}</div>` : ""}</div>`;
  }
  return pluginRow(`i:${x.id}`, x, buttons, (u ? updateLine(u) : "") + local, detail);
}

// A plugin in a folder on this computer, marked Local, or a folder on the list that holds none,
// saying so. Its row has no buttons. Open, its location's line ends with Open, which shows the
// folder, and Remove, which takes it off the list and deletes nothing.
function localPluginRow(x) {
  const own = host.localPluginRow?.(x);
  if (own) return own;
  const p = { ...x, source_name: "Local" };
  const line = x.problem ? `<div class="sub warn">${esc(x.problem)}</div>`
    : x.id_taken ? `<div class="sub warn">Not loaded: a plugin above has the same id.</div>`
    : x.needs_newer_dereth ? `<div class="sub warn">Needs a newer Dereth.</div>`
    : x.in_place_of_installed ? `<div class="sub">Loaded in place of the installed one.</div>` : "";
  // A folder Make Your Own wrote in, whose copy of dereth-plugin could not be brought up to date.
  const tool = x.tool_problem ? `<div class="sub warn">${esc(x.tool_problem)}</div>` : "";
  const location = `<div class="plugin-location"><b>LOCATION</b><span class="path">${esc(x.folder)}</span>
      <span class="btns"><button class="btn" data-plugin-open="${esc(x.folder)}">Open</button><button class="btn" data-plugin-folder-remove="${esc(x.listed)}">Remove</button></span></div>`;
  const detail = (x.problem ? "" : pluginDetail(p) + importLines(x, ui.plugin.busy, x.folder)) + location;
  return pluginRow(`l:${x.folder}`, p, "", line + tool, detail);
}

function availableRow(a, busy) {
  const button = a.state === "install" ? (a.desktop_only && host.desktopOnly) || `<button class="btn" data-plugin-install="${esc(a.source)}" data-plugin-id="${esc(a.id)}" ${busy ? "disabled" : ""}>Install</button>`
    : a.state === "needs_newer_dereth" ? `<span class="muted small">Needs a newer Dereth</span>`
    : a.state === "other_platform" ? `<span class="muted small">${esc(a.platforms)} only</span>`
    : `<span class="muted small">Only from Dereth</span>`;
  return pluginRow(`a:${a.source} ${a.id}`, a, button, "", pluginDetail(a));
}

function plugins() {
  const p = ui.plugin;
  const v = ui.snap.plugins;
  const busy = !!p.busy;
  const installed = v.installed.map((x) => installedRow(x, busy)).join("") + v.local.map(localPluginRow).join("")
    || `<p class="muted empty">No plugins installed. Install one from the list below.</p>`;
  // A folder on this computer, chosen with the system's picker and added at once.
  const addFolder = `<div class="plugin-line add"><button class="btn" data-act="plugin-folder-add" ${busy ? "disabled" : ""}>Add Plugin Folder</button>${host.pluginAddButtons?.(v, busy) ?? ""}</div>`;
  const updateOpts = PLUGIN_UPDATES.map(([val, l]) => `<option value="${val}" ${v.auto_update === val ? "selected" : ""}>${l}</option>`).join("");
  const setting = `<div class="row static plugin-setting"><div class="grow"><div class="name">Automatically update plugins</div>
      <div class="sub">Plugin updates that ask for additional permissions will never automatically install.</div></div>
      <div class="btns"><select id="plugin-updates" class="field mini" aria-label="Automatically update plugins">${updateOpts}</select></div></div>`;

  const q = p.search.trim().toLowerCase();
  const shown = v.available.filter((a) => !q || [a.name, a.id, a.description, a.source_name].some((t) => String(t ?? "").toLowerCase().includes(q)));
  const listed = v.sources.some((s) => s.plugins > 0);
  const available = shown.map((a) => availableRow(a, busy)).join("")
    || `<p class="muted empty">${q ? "No plugin matches." : listed ? "Every plugin the sources list is installed." : "No plugins listed yet. Refresh to read the sources."}</p>`;
  const search = `<div class="plugin-line"><input id="plugin-search" class="field mini-field" type="text" placeholder="Search" spellcheck="false" autocomplete="off" value="${esc(p.search)}"></div>`;

  // A source on one line: its name, how many plugins it lists and its address; Dereth's own stays.
  const sources = v.sources.map((s) => {
    const skipped = s.skipped?.length ? ` · <span class="warn" title="${esc(s.skipped.join("\n"))}">${s.skipped.length} could not be read</span>` : "";
    const problem = s.problem ?? (s.error ? `Could not be read: ${s.error}` : null);
    return `<div class="row static source-row"><div class="grow">
        <div class="line"><span class="name">${esc(s.name)}</span><span class="muted small">${s.plugins} plugin${s.plugins === 1 ? "" : "s"}${skipped}</span><span class="muted small addr" title="${esc(s.url)}">${esc(s.url)}</span></div>
        ${problem ? `<div class="sub warn" title="${esc(s.problem ?? s.error)}">${esc(problem)}</div>` : ""}</div>
        ${s.first_party ? "" : `<div class="btns"><button class="btn" data-plugin-source-remove="${esc(s.url)}">Remove</button></div>`}</div>`;
  }).join("");
  const add = `<div class="plugin-line add"><input id="plugin-source" class="field mini-field" type="text" placeholder="https://…/plugins.json" spellcheck="false" autocomplete="off" aria-label="A source's address" value="${esc(p.add)}">
      <button class="btn" data-act="plugin-source-add" ${busy || !p.add.trim() ? "disabled" : ""}>Add source</button></div>
    ${p.confirm ? `<div class="plugin-confirm"><span>Dereth does not review plugins from other sources.</span>
      <button class="btn mini-btn" data-act="plugin-source-confirm" ${busy ? "disabled" : ""}>Add</button><button class="btn mini-btn" data-act="plugin-source-cancel">Cancel</button></div>` : ""}`;

  // A new plugin: its name and, for the links and workflows, its GitHub repository. Create asks
  // for an empty folder, where it writes the repository the author's tool writes, or a plugin
  // repository, which gets the new plugin's folder; the line under it says what the last one made.
  const m = p.make;
  const build = `<div class="plugin-line"><input id="plugin-make-name" class="field mini-field" type="text" placeholder="Name" spellcheck="false" autocomplete="off" aria-label="The plugin's name" value="${esc(m.name)}">
      <input id="plugin-make-github" class="field mini-field" type="text" placeholder="GitHub username/repo (optional)" spellcheck="false" autocomplete="off" aria-label="Its GitHub repository" value="${esc(m.github)}">
      <button class="btn" data-act="plugin-create" ${busy || !m.name.trim() ? "disabled" : ""}>Create</button></div>
    ${m.made ? `<div class="plugin-made"><span title="${esc(m.made.folder)}">${esc(m.made.said)}</span>
      <button class="btn mini-btn" data-act="plugin-open-made">Open folder</button></div>` : ""}`;

  return `<div class="column wide" style="height:100%">
      <section class="panel grow"><header><h1>PLUGINS</h1><button class="btn" data-act="plugins-refresh" ${busy ? "disabled" : ""}>Refresh</button></header>
        <div class="scroll plugins-page">
          <p class="muted">Plugins are like Decal for Dereth. You can build your own on our robust luau API, add others (from GitHub or elsewhere), or install any of the officially published Dereth Network plugins. Plugins are compatible with both <b>Dereth</b> and <b>Retail</b> clients.</p>
          ${pluginSection("installed", "INSTALLED", v.installed.length + v.local.length, `<div class="list">${installed}</div>${addFolder}${setting}`)}
          ${pluginSection("available", "AVAILABLE", shown.length, `${search}<div class="list">${available}</div>`)}
          ${pluginSection("sources", "SOURCES", v.sources.length, `<div class="list">${sources}</div>${add}`)}
          ${offered("make_plugin") ? `${pluginSection("build", "MAKE YOUR OWN", "", build)}` : ""}
        </div>
      </section>
    </div>`;
}

// One of the Plugins page's slow calls (it fetches), with the page busy, and how it went said.
// Answers whether it went through.
async function pluginFetch(cmd, args) {
  ui.plugin.busy = cmd;
  render();
  let ok = false;
  try {
    const said = await api(cmd, args);
    toast(String(said || (cmd === "refresh_plugins" ? "Nothing new." : "Done.")).replace(/\n/g, " "));
    ok = true;
  } catch (e) {
    toast(String(e), true);
  }
  ui.plugin.busy = null;
  await pull();
  render();
  return ok;
}

// Make a new plugin from the name and the repository typed in: the launcher checks them, asks for
// an empty folder or a plugin repository and writes the template there. Cancelling the folder
// changes nothing.
async function createPlugin() {
  const m = ui.plugin.make;
  const name = m.name.trim();
  if (!name || ui.plugin.busy) return;
  ui.plugin.busy = "create_plugin";
  render();
  try {
    const made = await api("create_plugin", { name, github: m.github.trim() || null });
    if (made) Object.assign(m, { name: "", github: "", made });
  } catch (e) {
    toast(String(e), true);
  }
  ui.plugin.busy = null;
  render();
}

// Add Plugin Folder: choose a folder on this computer with the system's picker, and it is added at
// once, the line saying what it added or why it could not; cancelling the picker changes nothing.
async function addPluginFolder() {
  if (ui.plugin.busy) return;
  let folder = null;
  try {
    folder = await api("pick_plugin_folder");
  } catch (e) {
    toast(String(e), true);
  }
  if (folder) await pluginFetch("add_plugin_folder", { folder });
}

// Add the source typed in. One other than Dereth's is added once the player confirms it, on the
// line under the address.
async function addPluginSource(confirmed) {
  const url = ui.plugin.add.trim();
  if (!url) return;
  if (!confirmed && url !== ui.snap.plugins.first_party) {
    ui.plugin.confirm = true;
    render();
    return;
  }
  ui.plugin.confirm = false;
  if (await pluginFetch("add_plugin_source", { url })) ui.plugin.add = "";
  render();
}

// ----- first run -----------------------------------------------------------------------------------

// The first start of a game's realm with no data files: what the client loads, and the way to the
// Library, which gets them.
function firstRun() {
  const ac2Realm = realmGame() === "auberean";
  const game = ac2Realm ? "Auberean" : "Dereth";
  return `<div class="column wide"><section class="panel"><header><h1>WELCOME TO ${game.toUpperCase()}</h1></header>
      <p style="font-size:21px">${game} loads original Asheron's Call${ac2Realm ? " 2" : ""} data files. Let's get you set up...</p>
      <div class="btns" style="margin:12px 0"><button class="btn" data-act="fr-library">Open Library</button></div></section></div>`;
}

// ----- the interface ------------------------------------------------------------------------------

// Whether the first start's question is open: the Dereth client keeps preferences here, they name
// no interface yet, and the question was not set aside this session.
function interfaceAsked() {
  const i = ui.snap?.interface;
  return !!i && !i.chosen && !ui.iface.dismissed;
}

// A picture of each interface: the screen in miniature on a 64 by 40 grid, drawn as pixel art like
// the rest of the chrome, with each part where that interface puts it over the world.
const px = (x, y, w, h, fill) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}"/>`;
const PIC = {
  gold: "#b58a3c", bright: "#e9c77a", dark: "#6b4e22", ink: "#0c0a10", stone: "#211c29", glass: "rgba(12,10,16,0.74)",
  bronze: "#3a2f22", parchment: "#7d6a48", line: "#a99f8b", health: "#d8584a", stamina: "#e3b344", mana: "#4f7fd0", friend: "#5fcf55",
};
// A round dial (a radar or a minimap) centred on (cx, cy): a gold ring around a dark face, the
// player a bright dot in the middle.
function dial(cx, cy, face) {
  const rows = [[-5, 2], [-4, 4], [-3, 5], [-2, 5], [-1, 5], [0, 5], [1, 5], [2, 5], [3, 5], [4, 4], [5, 2]];
  const disc = (inset, fill) => rows.filter(([dy]) => Math.abs(dy) <= 5 - inset)
    .map(([dy, half]) => px(cx - Math.max(0, half - inset), cy + dy, Math.max(0, half - inset) * 2 + 1, 1, fill)).join("");
  return disc(0, PIC.gold) + disc(1, face) + px(cx, cy, 1, 1, PIC.bright);
}
// A window: a gold line around a filled body.
const pane = (x, y, w, h, fill) => px(x, y, w, h, PIC.gold) + px(x + 1, y + 1, w - 2, h - 2, fill);
// Lines of text in a window.
const textLines = (x, y, widths, fill, last = fill) => widths.map((w, i) => px(x, y + i * 2, w, 1, i === widths.length - 1 ? last : fill)).join("");
// The world every picture stands over: sky, hills and ground, and the character in the middle.
const WORLD = px(0, 0, 64, 14, "#2a3a52") + px(0, 14, 64, 10, "#38506a")
  + px(0, 19, 15, 5, "#2f4a3a") + px(4, 17, 8, 2, "#2f4a3a") + px(40, 20, 24, 4, "#2f4a3a") + px(47, 18, 10, 2, "#2f4a3a")
  + px(0, 24, 64, 8, "#3b5a34") + px(0, 32, 64, 8, "#2e4829") + px(31, 21, 2, 7, PIC.ink);
const INTERFACE_PICTURES = {
  // Horizon: the target bar at the top, the minimap at the top right, the party list at the left,
  // the log window at the bottom left, the parameter bar over two hotbars of twelve and the EXP bar
  // along the foot, the main menu at the bottom right, and nameplates over the creatures.
  Horizon: px(22, 2, 20, 3, PIC.gold) + px(23, 3, 18, 1, PIC.health)
    + px(45, 2, 2, 2, PIC.mana) + px(48, 2, 2, 2, PIC.friend)
    + dial(57, 7, "#16222c")
    + [8, 6, 7].map((w, i) => px(2, 10 + i * 4, 10, 3, PIC.glass) + px(3, 11 + i * 4, w, 1, PIC.friend)).join("")
    + px(2, 27, 12, 11, PIC.glass) + px(2, 27, 12, 1, PIC.dark) + textLines(3, 30, [9, 6, 10, 5], PIC.line, PIC.bright)
    + px(42, 23, 3, 3, PIC.ink) + px(40, 21, 7, 1, PIC.stamina)
    + px(17, 29, 10, 1, PIC.health) + px(28, 29, 10, 1, PIC.mana) + px(39, 29, 10, 1, PIC.stamina)
    + [31, 34].map((y) => Array.from({ length: 12 }, (_, i) => px(15 + i * 3, y, 2, 2, PIC.gold)).join("")).join("")
    + px(15, 38, 35, 1, PIC.dark) + px(15, 38, 22, 1, PIC.bright)
    + px(53, 35, 9, 3, PIC.ink) + [54, 56, 58, 60].map((x) => px(x, 36, 1, 1, PIC.bright)).join(""),
  // Modern: windows over the whole world: the vitals at the top left, the radar at the top right,
  // the chat at the bottom left, an open panel at the right and the toolbar under it.
  Modern: pane(1, 1, 15, 9, PIC.stone) + px(3, 3, 11, 1, PIC.health) + px(3, 5, 9, 1, PIC.stamina) + px(3, 7, 10, 1, PIC.mana)
    + dial(57, 7, "#1d4a25")
    + pane(1, 27, 26, 12, PIC.stone) + textLines(3, 29, [20, 14, 18, 11], PIC.line, PIC.bright)
    + pane(46, 14, 17, 19, PIC.stone)
    + [17, 20, 23, 26, 29].map((y) => [48, 51, 54, 57].map((x) => px(x, y, 2, 2, PIC.dark)).join("")).join("")
    + pane(40, 34, 23, 5, PIC.stone) + Array.from({ length: 7 }, (_, i) => px(42 + i * 3, 36, 2, 1, PIC.bright)).join(""),
  // Fixed: the world in what the panels leave: the vitals along the top, the radar over the open
  // panel in the column at the right, and the chat and the toolbar along the foot.
  Fixed: px(0, 0, 64, 3, PIC.stone) + px(1, 1, 11, 1, PIC.health) + px(13, 1, 11, 1, PIC.stamina) + px(25, 1, 11, 1, PIC.mana)
    + px(44, 3, 20, 29, PIC.stone) + px(44, 3, 1, 29, PIC.dark) + dial(54, 9, "#1d4a25")
    + [17, 20, 23, 26, 29].map((y) => [47, 50, 53, 56, 59].map((x) => px(x, y, 2, 2, PIC.dark)).join("")).join("")
    + px(0, 32, 40, 8, PIC.parchment) + textLines(2, 34, [30, 22, 26], PIC.ink)
    + px(40, 32, 24, 8, PIC.bronze) + Array.from({ length: 7 }, (_, i) => px(42 + i * 3, 34, 2, 2, PIC.gold)).join(""),
  // Classic: the world in a frame: the vitals along the top, the radar and the side panel in the
  // column at the right, the chat under the world and the toolbar under the column.
  Classic: px(0, 0, 64, 2, PIC.ink) + px(1, 0, 12, 2, PIC.health) + px(14, 0, 12, 2, PIC.stamina) + px(27, 0, 12, 2, PIC.mana)
    + [55, 58, 61].map((x) => px(x, 0, 2, 2, PIC.gold)).join("")
    + px(40, 2, 24, 32, PIC.bronze) + dial(51, 7, "#1d4a25")
    + px(41, 14, 22, 19, PIC.parchment) + textLines(43, 16, [16, 12, 15, 9, 14, 11, 13, 8], PIC.ink)
    + px(0, 33, 40, 7, PIC.ink) + textLines(2, 34, [30, 22, 26], PIC.line, PIC.bright)
    + px(40, 34, 24, 6, PIC.bronze) + Array.from({ length: 7 }, (_, i) => px(42 + i * 3, 36, 2, 2, PIC.gold)).join(""),
};
function interfacePicture(name) {
  return `<svg class="pic" viewBox="0 0 64 40" shape-rendering="crispEdges" aria-hidden="true">${WORLD}${INTERFACE_PICTURES[name] ?? ""}</svg>`;
}

// The interface picked on the question: the player's pick, else the one saved, else the first
// offered (Horizon).
function pickedInterface() {
  const i = ui.snap.interface;
  return ui.iface.pick ?? i?.chosen ?? i?.offers[0]?.name ?? null;
}

// The question: which interface the Dereth client plays in. On the first start it opens by itself;
// from the Library it changes the one saved.
function interfacePage() {
  const i = ui.snap.interface;
  if (!i) return home();
  const pick = pickedInterface();
  const fromLibrary = ui.iface.fromLibrary;
  const cards = i.offers.map((o) => `<button class="iface ${o.name === pick ? "on" : ""}" data-iface="${esc(o.name)}" role="radio" aria-checked="${o.name === pick}">
      ${interfacePicture(o.name)}<span class="iname">${esc(o.name.toUpperCase())}</span><span class="iline">${esc(o.line)}</span></button>`).join("");
  const noClassic = pick === "Classic" && !ui.snap.state.dat_sets.some((d) => d.kind === "classic");
  const back = fromLibrary ? `<button class="btn icon-btn back" data-act="iface-cancel" title="Back to the library">${CHEVRON_LEFT}</button>` : "";
  return `<div class="column wide"><section class="panel">
      <header>${back}<h1>${fromLibrary ? "INTERFACE" : "CHOOSE YOUR INTERFACE"}</h1></header>
      <p style="font-size:21px">Which interface would you like to play Dereth in?</p>
      <div class="ifaces" role="radiogroup" aria-label="Interface">${cards}</div>
      ${noClassic ? `<p class="small warn">There are no Classic data files yet. Add them in the Library to enable the classic interface.</p>` : ""}
      <p class="muted small">Every world starts in it. Change it for one world in the game's options, or under Settings in the Library.</p>
      <div class="btns end" style="margin-top:12px">${fromLibrary ? `<button class="btn" data-act="iface-cancel">Cancel</button>` : ""}
        <button class="btn" data-act="iface-save">${fromLibrary ? "Save" : "Continue"}</button></div>
    </section></div>`;
}

// The Library's setting for the interface every world starts in, with the way to change it.
function interfaceRow() {
  const i = ui.snap.interface;
  if (!i) return "";
  return `<div class="row static"><div class="grow"><div class="name">Interface: ${esc(i.chosen ?? "not chosen yet")}</div>
      <div class="sub">Every world starts in it. A change in game is kept for that world only.</div></div>
      <div class="btns"><button class="btn" data-act="iface-change">Change</button></div></div>`;
}

// Save the interface picked, and go back where the question came from. On the first start, an
// answer that could not be saved is not asked again until the launcher starts again.
async function saveInterface() {
  const name = pickedInterface();
  const fromLibrary = ui.iface.fromLibrary;
  try {
    await api("set_interface", { name });
  } catch (e) {
    toast(String(e), true);
    if (fromLibrary) return;
    ui.iface.dismissed = true;
  }
  ui.iface = { ...ui.iface, pick: null, fromLibrary: false };
  ui.screen = fromLibrary ? "library" : "home";
  lastSnap = "";
  await pull();
}

// ----- events -------------------------------------------------------------------------------------

document.addEventListener("click", async (ev) => {
  const t = ev.target.closest("[data-ath-open],[data-ath-export],[data-ath-publish],[data-ath-row],[data-ath-confirm-delete],[data-ath-delete],[data-srv-start],[data-srv-stop],[data-srv-backup],[data-confirm-restore],[data-srv-restore],[data-srv-prepare],[data-srv-prepare-ace],[data-month-era],[data-month-step],[data-month-cancel],[data-world-take],[data-world-cancel],[data-world-undo],[data-world-move],[data-srv-play],[data-srv-open],[data-srv-publish],[data-srv-republish],[data-srv-unpublish],[data-srv-service],[data-srv-config],[data-srv-folder],[data-srv-delete],[data-confirm-delete],[data-srv-export],[data-local-open],[data-local-start],[data-local-stop],[data-local-play],[data-local-forget],[data-reveal-local],[data-reveal-host],[data-copy],[data-copy-link],[data-check-outside],[data-allow-service],[data-send],[data-shutdown-cancel],[data-ly-row],[data-ly-export],[data-ly-publish],[data-ly-confirm-delete],[data-ly-delete],[data-srv-check],[data-srv-approve],[data-srv-cancel-update],[data-srv-rollback],[data-lyceum-world],[data-ly-start],[data-lyceum-upgrade],[data-ly-fetch],[data-ly-update],[data-get],[data-remove],[data-dismiss-update],[data-go],[data-act],[data-url],[data-home],[data-world],[data-filter],[data-unfav],[data-fav],[data-client],[data-default-set],[data-reset-set],[data-delete-set],[data-get-ask],[data-get-never],[data-get-start],[data-get-cancel],[data-get-clear],[data-remember],[data-forget-account],[data-play-account],[data-open-account],[data-show-password],[data-section],[data-open-world],[data-trash],[data-iface],[data-stop],[data-lib-fold],[data-art-row],[data-art-move],[data-art-update],[data-art-remove],[data-art-install],[data-art-source-remove],[data-plugin-install],[data-plugin-import],[data-plugin-update],[data-plugin-remove],[data-plugin-source-remove],[data-plugin-open],[data-plugin-folder-remove],[data-plugin-row],[data-plugin-fold],[data-realm-pick],[data-world-fav],[data-ace]");
  if (!t) return;
  if (t.dataset.stop !== undefined && !ev.target.closest("[data-act]")) return;
  // A form's own submit button submits it (below).
  if (t.type === "submit" && t.form) return;
  const d = t.dataset;
  if (d.realmPick) {
    const portal = t.querySelector(".portal")?.getBoundingClientRect();
    setRealm(d.realmPick, portal ? { x: portal.left + portal.width / 2, y: portal.top + portal.height / 2 } : null);
    return;
  }
  if (d.ace) { await aceClick(d); return; }
  if (d.athOpen) { ev.stopPropagation(); await act("open_athenaeum", { world: d.athOpen }); return; }
  if (d.athExport) { await act("export_athenaeum_world", { world: d.athExport }); return; }
  if (d.athPublish) {
    const hosts = (ui.snap.hosts ?? []).filter((h) => h.game === "auberean");
    const id = hosts.some((h) => h.id === ui.athPublish[d.athPublish]) ? ui.athPublish[d.athPublish] : hosts[0]?.id;
    if (id) await act("publish_host_world", { id, world: d.athPublish });
    return;
  }
  if (d.athRow) { ui.athOpen = ui.athOpen === d.athRow ? null : d.athRow; ui.athDelete = null; render(); return; }
  if (d.athConfirmDelete) { ui.athDelete = d.athConfirmDelete; render(); return; }
  if (d.athDelete) {
    ui.athDelete = null;
    await act("delete_athenaeum_world", { world: d.athDelete });
    if (!(ac2().worlds ?? []).some((w) => w.path === d.athDelete)) { ui.athOpen = null; render(); }
    return;
  }
  if (d.unfav) { ev.stopPropagation(); await act("remove_favourite", { id: d.unfav }); return; }
  if (d.worldFav) {
    ev.stopPropagation();
    await act("set_world_favorite", { slug: d.worldFav, favorite: !worldBy(d.worldFav)?.favorite });
    return;
  }
  if (d.fav) {
    ev.stopPropagation();
    const e = homeEntries()[Number(d.fav)];
    if (e) await act("save_favourite", { favourite: { id: "", world_slug: e.world_slug, account: e.account, client: e.client, dat_set_id: ["dereth", "auberean"].includes(e.client) ? e.dat_set_id ?? null : null, classic_set_id: e.client === "dereth" ? e.classic_set_id ?? null : null } });
    return;
  }
  if (d.go) {
    ui.screen = d.go;
    ui.shownPasswords = {};
    if (d.go === "home") {
      const kept = (realmGame() === "auberean" ? ui.snap.state.auberean?.dat_sets ?? [] : ui.snap.state.dat_sets).length > 0;
      ui.firstRun.dismissed[realmGame()] ||= kept;
    }
    if (d.go === "server" || d.go === "make" || (d.go === "home" && ui.realm !== "dereth")) checkComponents(false);
    if (d.go === "server") lastLook = 0;
    render();
    return;
  }
  // Host a world: a world's row opens its page; its buttons act on it.
  if (d.srvOpen) { ui.serverId = d.srvOpen; ui.serverEdit = null; ui.keyDraft = null; ui.confirmDelete = null; ui.confirmRestore = null; ui.screen = "server-page"; lastLook = 0; render(); return; }
  // The other worlds on this computer.
  if (d.localOpen) { ui.localKey = d.localOpen; ui.screen = "local-page"; lastLook = 0; render(); return; }
  if (d.localStart) { await act("start_local_world", { key: d.localStart }); return; }
  if (d.localStop) { await act("stop_local_world", { key: d.localStop, now: d.now === "1" }); return; }
  if (d.localPlay) { const slug = await act("open_local_world", { key: d.localPlay }); if (slug) await openWorld(slug); return; }
  if (d.localForget) { await act("forget_local_world", { key: d.localForget }); ui.screen = "server"; render(); return; }
  if (d.revealLocal) { await act("reveal_local_world", { key: d.revealLocal, place: d.place }); return; }
  if (d.revealHost) { await act("reveal_host", { id: d.revealHost, place: d.place }); return; }
  // Connecting: an address, the link, and a check from outside.
  if (d.copy) { await copyText(d.copy); return; }
  if (d.copyLink) { await copyText(d.copyLink); return; }
  if (d.checkOutside) { await act("check_from_outside", { port: Number(d.checkOutside) }); return; }
  if (d.allowService) { await act("allow_service_control", { key: d.allowService }); return; }
  // The console of a world that takes commands.
  if (d.send) { await submitCommand(d.send); return; }
  if (d.shutdownCancel) { if ((await sendCommand(d.shutdownCancel, "cancel-shutdown")) !== undefined) { delete ui.shutdownAt[d.shutdownCancel]; render(); } return; }
  // Build a world: a world's row opens and shuts in place, one at a time.
  if (d.lyRow) { ui.lyOpen = ui.lyOpen === d.lyRow ? null : d.lyRow; ui.lyDelete = null; render(); return; }
  if (d.lyConfirmDelete) { ui.lyDelete = d.lyConfirmDelete; render(); return; }
  if (d.lyDelete) {
    ui.lyDelete = null;
    const told = (comp("lyceum")?.worlds ?? []).find((w) => w.path === d.lyDelete)?.starts ?? [];
    await act("delete_lyceum_world", { world: d.lyDelete, told });
    if (!(comp("lyceum")?.worlds ?? []).some((w) => w.path === d.lyDelete)) { ui.lyOpen = null; render(); }
    return;
  }
  if (d.lyExport) { await act("export_lyceum_world", { world: d.lyExport, target: ui.lyExport[d.lyExport] ?? "empyrean", dats: defaultDats(), classic: defaultClassicDats() }); return; }
  if (d.lyPublish) {
    const hosts = ui.snap.hosts ?? [];
    const id = hosts.some((h) => h.id === ui.lyPublish[d.lyPublish]) ? ui.lyPublish[d.lyPublish] : hosts[0]?.id;
    if (id) await act("publish_host_world", { id, world: d.lyPublish });
    return;
  }
  if (d.srvStart) { await act("start_host", { id: d.srvStart }); return; }
  if (d.srvStop) { await act("stop_host", { id: d.srvStop }); return; }
  if (d.srvPrepare) { await act("prepare_host", { id: d.srvPrepare }); return; }
  if (d.srvPrepareAce) { await act("prepare_host", { id: d.srvPrepareAce, source: "ace" }); return; }
  // The month picker: an era goes to the month last picked in it, else its first.
  if (d.monthEra) {
    const pick = pickOpen();
    const here = pick ? monthsFor(pick, ui.months.eras.find((e) => e.name === d.monthEra)) : [];
    if (here.length) await pickMonth(pick, here.includes(pick.last[d.monthEra]) ? pick.last[d.monthEra] : here[0]);
    return;
  }
  if (d.monthStep) {
    const pick = pickOpen();
    const here = pick ? monthsFor(pick, eraWith(pick.month)) : [];
    const picked = pickMonth(pick, here[here.indexOf(pick?.month) + Number(d.monthStep)]);
    // An arrow at its end can't keep the focus: the slider beside it takes it.
    if (document.getElementById(t.id)?.disabled) document.getElementById("month-slider")?.focus();
    await picked;
    return;
  }
  if (d.monthCancel) { await act("cancel_host_month", { id: d.monthCancel }); return; }
  if (d.srvPlay) { const slug = await act("open_host_world", { id: d.srvPlay }); if (slug) await openWorld(slug); return; }
  if (d.srvConfig) { await act("open_host_config", { id: d.srvConfig }); return; }
  if (d.srvFolder) { await act("open_host_folder", { id: d.srvFolder }); return; }
  if (d.srvExport) { await act("export_host_logs", { id: d.srvExport }); return; }
  if (d.srvCheck) { await act("check_host_update", { id: d.srvCheck }); return; }
  if (d.srvCancelUpdate) { await act("cancel_host_update", { id: d.srvCancelUpdate }); return; }
  if (d.srvApprove) { await act("approve_host_update", { id: d.srvApprove, version: d.version }); return; }
  if (d.srvRollback) { await act("rollback_host_update", { id: d.srvRollback }); return; }
  if (d.worldTake) { await act("take_world_update", { id: d.worldTake, release: d.release }); return; }
  if (d.worldCancel) { await act("cancel_world_update", { id: d.worldCancel }); return; }
  if (d.worldUndo) { await act("undo_world_update", { id: d.worldUndo }); return; }
  if (d.worldMove) { await act("move_world", { id: d.worldMove }); return; }
  if (d.confirmDelete) { ui.confirmDelete = d.confirmDelete; render(); return; }
  if (d.srvBackup) {
    const h = serverBy(d.srvBackup);
    ui.backupAsked[h.id] = { at: Date.now(), last: lastBackup(h)?.id, failed: noBackups(h) };
    render();
    await sendCommand(`host:${h.id}`, "backup-world");
    return;
  }
  if (d.confirmRestore) { ui.backupPick[d.confirmRestore] = d.backup; ui.confirmRestore = d.confirmRestore; render(); return; }
  if (d.srvRestore) {
    ui.confirmRestore = null;
    delete ui.backupPick[d.srvRestore];
    await act("restore_host_backup", { id: d.srvRestore, backup: d.backup });
    return;
  }
  if (d.srvDelete) {
    ui.confirmDelete = null;
    await act("remove_host", { id: d.srvDelete });
    if (!serverBy(d.srvDelete)) { ui.screen = "server"; ui.serverId = null; render(); }
    return;
  }
  if (d.srvPublish) {
    // The Lyceum (or Athenaeum) world chosen beside the button; Other... asks for one.
    const h = serverBy(d.srvPublish);
    const pick = ui.publishPick[d.srvPublish] ?? (h ? builderWorlds(h)[0]?.path : null) ?? "";
    await act("publish_host_world", { id: d.srvPublish, world: pick || null });
    return;
  }
  if (d.srvService) { await act("set_host_service", { id: d.srvService, enabled: d.enabled === "1" }); return; }
  if (d.srvUnpublish) { await act("unpublish_host_world", { id: d.srvUnpublish }); return; }
  if (d.srvRepublish) { await act("publish_host_world", { id: d.srvRepublish, world: serverBy(d.srvRepublish)?.publication?.source ?? null }); return; }
  // Build a world.
  if (d.lyStart && ui.lyceumDraft) { ui.lyceumDraft.start = d.lyStart; render(); readLyMonths(); return; }
  if (d.lyceumWorld) { await openLyceum(d.lyceumWorld, d.edit ?? null); return; }
  if (d.lyFetch) {
    ui.lyFetching = d.lyFetch; render();
    await act("fetch_world_repository", { name: d.lyFetch });
    ui.lyFetching = null; render();
    return;
  }
  if (d.lyUpdate) { await updateLyceumWorld(d.lyUpdate, d.overwrite === "1"); return; }
  if (d.lyceumUpgrade) { await act("upgrade_lyceum_world", { world: d.lyceumUpgrade }); return; }
  if (d.get) { await act("get_component", { product: d.get }); return; }
  if (d.remove) { await act("remove_component", { product: d.remove }); return; }
  if (d.dismissUpdate) { await act("dismiss_component_update", { product: d.dismissUpdate }); return; }
  if (d.libFold) {
    // Drawn the new way at once; the launcher keeps it.
    const key = `${realmGame()}.${d.libFold}`;
    const open = !libOpen(d.libFold, d.libClosed === "1");
    ui.snap.state.settings.library_open = { ...(ui.snap.state.settings.library_open ?? {}), [key]: open };
    render();
    await act("set_library_open", { key, open });
    return;
  }
  if (d.artRow !== undefined) { ui.art.open = ui.art.open === d.artRow ? null : d.artRow; render(); return; }
  if (d.artMove) { await act("move_art_pack", { id: d.artMove, up: d.artUp === "1" }); return; }
  if (d.artUpdate) { await artFetch("update_art_pack", { id: d.artUpdate }); return; }
  if (d.artRemove) { await act("remove_art_pack", { id: d.artRemove }); return; }
  if (d.artInstall) { await artFetch("install_art_pack", { source: d.artInstall, id: d.artId }); return; }
  if (d.artSourceRemove) { await act("remove_art_source", { url: d.artSourceRemove }); return; }
  if (d.url) { ev.preventDefault(); await act("open_url", { url: d.url }); return; }
  if (d.home) { ui.homeSel = Number(d.home); render(); return; }
  // A row opens in place, one at a time; its ">" goes to the world's page.
  if (d.world) { ui.expanded = ui.expanded === d.world ? null : d.world; if (ui.expanded) api("probe_world", { slug: d.world }).catch(() => {}); render(); return; }
  if (d.openWorld) { await openWorld(d.openWorld); return; }
  if (d.section) { ui.folded[d.section] = !ui.folded[d.section]; render(); return; }
  if (d.trash) { if (ui.expanded === d.trash) ui.expanded = null; await act("remove_custom_world", { slug: d.trash }); return; }
  if (d.filter) { ui.filter = ui.filter === d.filter ? null : d.filter; render(); return; }
  if (d.client && ui.world) { ui.world.form.client = d.client; render(); return; }
  if (d.defaultSet) { await act("set_default_set", { id: d.defaultSet }); return; }
  if (d.resetSet) { await act("reset_set", { id: d.resetSet }); return; }
  if (d.deleteSet) { await act("delete_set", { id: d.deleteSet }); return; }
  // The Library's downloads: a Download folds out its explainer, which Nevermind folds back.
  if (d.getAsk !== undefined) { ui.libGet = ui.libGet === d.getAsk ? null : d.getAsk; render(); return; }
  if (d.getNever !== undefined) { ui.libGet = null; render(); return; }
  if (d.getStart) { ui.libGet = null; await act("get_dats", { id: d.getStart }); return; }
  if (d.getCancel !== undefined) { await act("cancel_get_dats"); return; }
  if (d.getClear !== undefined) { await act("clear_get_dats"); return; }
  if (d.pluginInstall) { await pluginFetch("install_plugin", { source: d.pluginInstall, id: d.pluginId }); return; }
  if (d.pluginImport) { await pluginFetch("import_plugin_files", { id: d.pluginImport, index: Number(d.pluginImportIndex), folder: d.pluginImportFolder || null }); return; }
  if (d.pluginUpdate) { await pluginFetch("update_plugin", { id: d.pluginUpdate }); return; }
  if (d.pluginRemove) { await act("remove_plugin", { id: d.pluginRemove }); return; }
  if (d.pluginSourceRemove) { await act("remove_plugin_source", { url: d.pluginSourceRemove }); return; }
  if (d.pluginOpen) { await act("open_plugin_folder", { folder: d.pluginOpen }); return; }
  if (d.pluginFolderRemove) { await act("remove_plugin_folder", { folder: d.pluginFolderRemove }); return; }
  // A plugin's row opens and shuts in place, one at a time; a section's heading folds it.
  if (d.pluginRow) { ui.plugin.open = ui.plugin.open === d.pluginRow ? null : d.pluginRow; render(); return; }
  if (d.pluginFold) { ui.plugin.folded[d.pluginFold] = !ui.plugin.folded[d.pluginFold]; render(); return; }
  if (d.showPassword) {
    const a = ui.snap.state.accounts[Number(d.showPassword)];
    const key = `${a.world_slug}/${a.username}`;
    if (key in ui.shownPasswords) delete ui.shownPasswords[key];
    else ui.shownPasswords[key] = await api("kept_password", { slug: a.world_slug, username: a.username });
    render();
    return;
  }
  if (d.forgetAccount) { const a = ui.snap.state.accounts[Number(d.forgetAccount)]; await forgetAccount(a); return; }
  if (d.playAccount || d.openAccount) {
    const a = ui.snap.state.accounts[Number(d.playAccount ?? d.openAccount)];
    const e = d.playAccount && comboOf({ slug: a.world_slug, account: a.username });
    if (e) await play(choiceOf(e), "accounts");
    else await openWorld(a.world_slug, null, { account: a.username });
    return;
  }
  if (d.iface) { ui.iface.pick = d.iface; render(); return; }

  switch (d.act) {
    case "a-install": await act("choose_auberean_install"); break;
    case "ath-new": ui.ac2.draft = { name: "", parent: null }; render(); focusSoon("ath-name"); break;
    case "ath-parent": { const where = await act("choose_athenaeum_parent"); if (where && ui.ac2.draft) { ui.ac2.draft.parent = where; render(); } break; }
    case "ath-cancel": ui.ac2.draft = null; render(); break;
    case "ath-create": {
      ui.ac2.making = true;
      render();
      if ((await act("new_athenaeum_world", { name: ui.ac2.draft?.name ?? "", parent: ui.ac2.draft?.parent ?? null })) !== undefined) ui.ac2.draft = null;
      ui.ac2.making = false;
      render();
      break;
    }
    case "ath-choose": await act("choose_athenaeum_world"); break;
    case "ath-folder": await act("open_athenaeum_folder"); break;
    case "ath-delete-cancel": ui.athDelete = null; render(); break;
    case "srv-new": newWorld(); focusSoon("new-name"); break;
    case "months-again": await readMonths(); break;
    case "srv-settings": {
      const h = serverBy(ui.serverId);
      if (h) { ui.serverEdit = { id: h.id, settings: editCopy(h) }; ui.screen = "server-settings"; }
      if (h && (h.game ?? "dereth") === "dereth") await readMoves(h.id);
      render();
      break;
    }
    // A move to another month, from Settings: picked, asked once, then told on the world's page.
    case "moves-again": await readMoves(ui.serverId); break;
    case "month-move": {
      const { moves } = ui.move;
      const to = moves.to.map((m) => m.id);
      // The next month, or the last when it stands on that one.
      const order = ui.months.months.map((m) => m.id);
      const next = to.find((id) => order.indexOf(id) > order.indexOf(moves.on?.id)) ?? to[to.length - 1];
      ui.move.pick = { id: ui.move.id, to, month: null };
      await pickMonth(ui.move.pick, next);
      break;
    }
    // Its steps and what comes of them are told at the top of the page.
    case "month-again": document.querySelector("main .scroll")?.scrollTo(0, 0); await act("remake_host_month", { id: ui.serverId }); break;
    case "month-close": ui.move.pick = null; render(); break;
    case "month-ask": ui.move.asking = true; render(); break;
    case "month-keep": ui.move.asking = false; render(); break;
    case "month-go": {
      const { id, pick } = ui.move;
      ui.move = null;
      ui.serverEdit = null;
      ui.keyDraft = null;
      ui.screen = "server-page";
      await act("move_host_month", { id, month: pick.month });
      render();
      break;
    }
    case "set-close": ui.serverEdit = null; ui.keyDraft = null; ui.screen = "server-page"; render(); break;
    case "set-cancel": { const h = serverBy(ui.serverId); if (h) ui.serverEdit = { id: h.id, settings: editCopy(h) }; ui.keyDraft = null; render(); break; }
    case "key-replace": ui.keyDraft = { id: ui.serverId, text: "", replacing: true }; render(); focusSoon("set-fed-key"); break;
    case "key-cancel": ui.keyDraft = null; render(); break;
    case "key-save": await saveKey(); break;
    case "delete-cancel": ui.confirmDelete = null; render(); break;
    case "restore-cancel": ui.confirmRestore = null; render(); break;
    case "ly-delete-cancel": ui.lyDelete = null; render(); break;
    case "ly-land-cancel": ui.lyNoLand = null; render(); break;
    case "ly-land-choose": await openLyceum(d.path, "land", true); break;
    case "ly-land-build":
      ui.lyNoLand = null;
      ui.screen = "library";
      await api("set_library_open", { key: `${realmGame()}.sets.newdereth`, open: true });
      await pull();
      render();
      document.querySelector('[data-lib-fold="sets.newdereth"]')?.scrollIntoView();
      break;
    case "ly-update-cancel": ui.lyUpdateAsk = null; render(); break;
    case "ly-new": ui.lyceumDraft = lyceumDraft("month"); render(); focusSoon("ly-name"); readLyMonths(); break;
    case "ly-copy": ui.lyceumDraft = lyceumDraft("copy"); render(); focusSoon("ly-name"); break;
    case "dereth-get": {
      const said = await act("fetch_dereth");
      if (said) toast(said);
      if (ui.lyceumDraft) readLyMonths();
      break;
    }
    // The new world's form on the Empyrean page, for a month of Dereth.
    case "dereth-host":
      ui.screen = "server";
      newWorld();
      focusSoon("new-name");
      break;
    // The same for a month of this one.
    case "ly-host": {
      const w = comp("lyceum")?.worlds?.find((x) => x.path === d.path);
      if (!w) break;
      ui.screen = "server";
      newWorld({ path: w.path, title: w.title ?? worldName(w.path) });
      focusSoon("new-name");
      break;
    }
    case "ly-cancel": ui.lyceumDraft = null; render(); break;
    case "ly-parent": { const where = await act("choose_lyceum_parent"); if (where) { ui.lyceumDraft.parent = where; render(); } break; }
    case "ly-create": {
      const draft = ui.lyceumDraft;
      if (ui.lyMaking) break;
      ui.lyMaking = true;
      render();
      try {
        const era = { empty: draft.era, copy: "months", newdereth: "newdereth" }[draft.start] ?? null;
        const opened = await api("new_lyceum_world", { name: draft.name, parent: draft.parent, empty: true, era, month: draft.start === "month" ? draft.month : null, sample: draft.start === "sample", dats: defaultDats(), classic: defaultClassicDats() });
        ui.lyceumDraft = null;
        ui.lyMaking = false;
        await pull();
        render();
        noLand(opened);
      } catch (error) { ui.lyMaking = false; toast(String(error), true); await pull(); render(); }
      break;
    }
    case "srv-new-cancel": ui.serverDraft = null; render(); break;
    case "srv-create": {
      try {
        const { settings, pick, world } = ui.serverDraft;
        const id = pick?.month ? await api("create_month_host", { settings, month: pick.month, world: world?.path ?? null })
          : await api(realmGame() === "auberean" ? "create_yalain_host" : "create_host", { settings });
        ui.serverDraft = null;
        ui.serverId = id;
        ui.screen = "server-page";
        await pull();
        render();
      } catch (error) { toast(String(error), true); }
      break;
    }
    case "srv-save": {
      const edit = ui.serverEdit;
      if (!edit) break;
      await act(serverBy(edit.id)?.game === "auberean" ? "save_yalain_host" : "save_host", { id: edit.id, settings: cleanSettings(edit.settings) });
      const said = serverBy(edit.id)?.message;
      // What stopped the save, said where the person is looking; the changes stay to be fixed.
      if (!said?.startsWith("Saved")) { if (said) toast(said, true); break; }
      ui.serverEdit = { id: edit.id, settings: editCopy(serverBy(edit.id)) };
      render();
      break;
    }
    case "set-systems-reset": { const s = srvSettings(); s.systems = {}; render(); break; }
    case "components-retry": checkComponents(true); break;
    case "lyceum-folder": await act("open_worlds_folder"); break;
    case "choose-lyceum-world": await act("choose_lyceum_world", { dats: defaultDats(), classic: defaultClassicDats() }); break;
    case "dismiss": localToast = null; await act("dismiss_message"); break;
    case "refresh": await act("refresh"); break;
    case "home-play": {
      const e = homeEntries()[ui.homeSel];
      if (e) await play(choiceOf(e));
      break;
    }
    case "world-play": { const c = formChoice(); if (c) await play(c); break; }
    case "job-cancel": await act("cancel_job"); break;
    case "add-account": ui.world.form = { ...ui.world.form, adding: true, account: "", password: "", remembered: false }; render(); focusSoon("acct-name"); break;
    case "known-accounts": { const a = ui.world.view.accounts[0]; ui.world.form = { ...ui.world.form, adding: false, account: a.username, password: "", remember: a.remember }; await recallPassword(); render(); break; }
    case "choose-retail": {
      const game = realmGame();
      const f = await act("pick_folder", { title: game === "auberean" ? "Choose the folder that holds AC2client.exe" : "Choose the folder that holds acclient.exe", game });
      if (f) { ui.addFind = { purpose: "retail", find: f }; render(); }
      break;
    }
    // No data sets yet: the Library, adding one.
    case "fix-dats":
      ui.screen = "library";
      render();
    // falls through
    case "add-dats": {
      const game = d.game ?? realmGame();
      const f = await act("pick_folder", { title: game === "auberean" ? "Choose a folder of Asheron's Call 2 data files: portal.dat, cell_1.dat and local_English.dat" : "Choose a folder of data files: the client_*.dat files, or portal.dat and cell.dat", game });
      // Files a backend kept as they were chosen leave nothing to confirm.
      if (f && !f.kept) { ui.addFind = { purpose: "dats", find: f, realm: realmGame() }; render(); }
      break;
    }
    case "add-cancel": ui.addFind = null; render(); break;
    case "add-confirm": {
      const { purpose, find } = ui.addFind;
      ui.addFind = null;
      // Data files chosen as data files never make their folder's client the retail one.
      await act("add_folder", { find: purpose === "dats" ? { ...find, retail: null } : find });
      break;
    }
    case "verify-retail": await act("verify_retail", { game: realmGame() }); break;
    case "forget-retail": {
      const r = realmGame() === "auberean" ? ui.snap.state.auberean?.retail : ui.snap.state.retail;
      // A downloaded client is deleted, so its Remove asks first; a chosen one is only forgotten.
      if (r?.downloaded) { ui.retailDelete = (await act("retail_frees", { game: realmGame() })) ?? 0; render(); break; }
      await act("forget_retail", { game: realmGame() });
      break;
    }
    case "retail-delete": ui.retailDelete = null; await act("forget_retail", { game: realmGame(), delete: true }); break;
    case "retail-delete-cancel": ui.retailDelete = null; render(); break;
    case "forget-all-accounts": await forgetAllAccounts(); break;
    case "plugins-refresh": await pluginFetch("refresh_plugins", {}); break;
    case "art-refresh": await artFetch("refresh_art", {}); break;
    case "art-source-add": await addArtSource(false); break;
    case "art-source-confirm": await addArtSource(true); break;
    case "art-source-cancel": ui.art.confirm = false; render(); break;
    case "art-file-add": await addArtFile(); break;
    case "ac2-look-build": await artFetch("build_ac2_look", {}); break;
    case "ac2-look-folder": await pickAc2LookFolder(); break;
    case "newdereth-build": await buildNewDereth(); break;
    case "newdereth-rebuild-now": await rebuildForHosts(); break;
    case "newdereth-rebuild-later": await api("put_off_newdereth_rebuild"); await pull(); render(); break;
    case "plugin-source-add": await addPluginSource(false); break;
    case "plugin-source-confirm": await addPluginSource(true); break;
    case "plugin-source-cancel": ui.plugin.confirm = false; render(); break;
    case "plugin-folder-add": await addPluginFolder(); break;
    case "plugin-create": await createPlugin(); break;
    case "plugin-open-made": await act("open_plugin_folder", { folder: ui.plugin.make.made.folder }); break;
    case "restart-update": await act("restart_to_update"); break;
    case "shortcut": { const where = await act("create_desktop_shortcut"); if (where) toast("Desktop shortcut created."); break; }
    case "server-open": ui.addServer = { name: "", host: "", port: "9000", emulator: "unknown", ruleset: "", error: null }; render(); focusSoon("srv-host"); break;
    case "server-cancel": ui.addServer = null; render(); break;
    case "server-add": await addServer(); break;
    case "server-remove": {
      const slug = ui.world.view.world.slug;
      await act("remove_custom_world", { slug });
      ui.world = null;
      ui.screen = "worlds";
      render();
      break;
    }

    case "iface-change": ui.iface = { ...ui.iface, pick: null, fromLibrary: true }; ui.screen = "interface"; render(); break;
    case "iface-cancel": ui.iface = { ...ui.iface, pick: null, fromLibrary: false }; ui.screen = "library"; render(); break;
    case "iface-save": await saveInterface(); break;
    case "fr-library": ui.firstRun.dismissed[realmGame()] = true; ui.screen = "library"; render(); break;
  }
});

// Send what the world's command line holds, as its kind says: a command as typed, an account made
// (its password hidden in the log), a message to everyone, a save, or a shutdown with a warning.
async function submitCommand(target) {
  const c = ui.cmd[target] ?? { kind: "command", text: "", account: "", password: "" };
  const done = () => { ui.cmd[target] = { ...c, text: "", account: "", password: "" }; render(); };
  switch (c.kind) {
    case "account": {
      const account = c.account.trim();
      if (!/^\S{1,50}$/.test(account) || !/^\S{1,100}$/.test(c.password)) { toast("An account name and a password, each without spaces.", true); return; }
      if ((await sendCommand(target, `accountcreate ${account} ${c.password}`)) !== undefined) done();
      return;
    }
    case "message": {
      const text = c.text.trim();
      if (!text) { toast("Type the message first.", true); return; }
      if ((await sendCommand(target, `gamecast ${text}`)) !== undefined) done();
      return;
    }
    case "save": await sendCommand(target, "save-world"); return;
    case "shutdown": {
      if ((await sendCommand(target, "set-shutdown-interval 300")) === undefined) return;
      if ((await sendCommand(target, "shutdown")) !== undefined) { ui.shutdownAt[target] = Date.now() + 300000; render(); }
      return;
    }
    default: {
      const line = c.text.trim();
      if (!line) return;
      if ((await sendCommand(target, line)) !== undefined) done();
    }
  }
}

// Keep the network key pasted into a world's Settings. Once kept it is dropped from the page, which
// says only that it is kept; a paste that is not a key is refused in plain words and stays to be
// fixed.
async function saveKey() {
  const draft = ui.keyDraft;
  if (!draft?.text?.trim()) return;
  try {
    await api("save_host_key", { id: draft.id, key: draft.text });
    ui.keyDraft = null;
  } catch (error) { toast(String(error), true); }
  await pull();
  render();
}

// Add the server in the form, and open its page.
async function addServer() {
  const a = ui.addServer;
  try {
    const slug = await api("add_custom_world", { server: { name: a.name, host: a.host, port: a.port, emulator: a.emulator || "unknown", ruleset: a.ruleset || null, game: a.game ?? REALMS[ui.realm].game, era: a.era || null } });
    ui.addServer = null;
    await pull();
    await openWorld(slug);
  } catch (e) {
    a.error = String(e);
    render();
  }
}

// PLAY on a world's page that is a form submits it, so what watches the form sees the sign-in go.
document.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  if (ev.target.id !== "world-form" || !ui.world) return;
  const c = formChoice();
  if (c && worldCanPlay()) await play(c);
});

document.addEventListener("dblclick", async (ev) => {
  const row = ev.target.closest("[data-dbl-home]");
  const e = row && homeEntries()[Number(row.dataset.dblHome)];
  if (e) await openWorld(e.world_slug, null, { account: e.account, client: e.client, dat_set_id: e.dat_set_id, classic_set_id: e.classic_set_id });
});

document.addEventListener("input", (ev) => {
  const t = ev.target;
  if (t.id === "month-slider") { slideMonth(t); return; }
  if (t.id === "search") { ui.search = t.value; render(); return; }
  if (ui.addServer && t.id.startsWith("srv-")) { ui.addServer[t.id.slice(4)] = t.value; return; }
  if (t.id === "art-source") {
    const was = !ui.art.add.trim();
    const confirming = ui.art.confirm;
    ui.art.add = t.value;
    ui.art.confirm = false;
    if (confirming || was !== !ui.art.add.trim()) render();
    return;
  }
  if (t.id === "plugin-source") {
    const was = !ui.plugin.add.trim();
    const confirming = ui.plugin.confirm;
    ui.plugin.add = t.value;
    ui.plugin.confirm = false;
    if (confirming || was !== !ui.plugin.add.trim()) render();
    return;
  }
  if (t.id === "plugin-search") { ui.plugin.search = t.value; render(); return; }
  if (t.id === "ath-name" && ui.ac2.draft) { const was = !folderName(ui.ac2.draft.name); ui.ac2.draft.name = t.value; if (was !== !folderName(t.value)) render(); return; }
  if (t.id === "ath-parent" && ui.ac2.draft) { ui.ac2.draft.parent = t.value.trim() || null; return; }
  if (t.id === "plugin-make-name" || t.id === "plugin-make-github") {
    const m = ui.plugin.make;
    const was = !m.name.trim();
    m[t.id === "plugin-make-name" ? "name" : "github"] = t.value;
    if (was !== !m.name.trim()) render();
    return;
  }
  if (!ui.world) return;
  const f = ui.world.form;
  // Where the backend keeps no passwords, what keeps them is asked at the launch, whatever the name.
  if (t.id === "acct-name") { f.account = t.value; f.remembered = !offered("kept_passwords"); syncWorld(); }
  if (t.id === "password") { f.password = t.value; syncWorld(); }
});

document.addEventListener("change", async (ev) => {
  const t = ev.target;
  if (t.id === "month-slider") { const pick = pickOpen(); if (pick) await pickMonth(pick, monthsFor(pick, eraWith(pick.month))[Number(t.value)]); return; }
  if (t.dataset?.srvAutomatic) { await act("set_host_automatic_updates", { id: t.dataset.srvAutomatic, on: t.checked }); return; }
  if (t.dataset?.cmdKind) {
    const target = t.dataset.cmdKind;
    ui.cmd[target] = { ...(ui.cmd[target] ?? { text: "", account: "", password: "" }), kind: t.value };
    render();
    return;
  }
  if (t.tagName === "SELECT" && t.dataset?.srvField) {
    const s = srvSettings();
    setField(s, t.dataset.srvField, t.value);
    if (t.dataset.srvField === "era") eraChanged(s);
    render();
    return;
  }
  if (ui.addServer && (t.id === "srv-ruleset" || t.id === "srv-emulator" || t.id === "srv-era")) { ui.addServer[t.id.slice(4)] = t.value; return; }
  if (t.id === "world-era") { await act("set_custom_world_era", { slug: t.dataset.slug, era: t.value || null }); return; }
  if (t.id === "discord-presence") { await act("set_discord_presence", { on: t.checked }); return; }
  if (t.dataset?.retailFix) { await act("set_retail_fix", { name: t.dataset.retailFix, on: t.checked }); return; }
  if (t.id === "update-components") { await act("set_update_components", { on: t.checked }); return; }
  if (t.dataset.artOn) { await act("set_art_pack_on", { id: t.dataset.artOn, on: t.checked }); return; }
  if (t.dataset.lookPart) { await act("set_ac2_look_part", { part: t.dataset.lookPart, on: t.checked }); return; }
  if (t.dataset.lookCreature) { await act("set_ac2_look_creature", { creature: t.dataset.lookCreature, on: t.checked }); return; }
  if (t.id === "plugin-updates") { await act("set_plugin_updates", { setting: t.value }); return; }
  if (t.tagName === "SELECT" && t.dataset.lyField && ui.lyceumDraft) { ui.lyceumDraft[t.dataset.lyField] = t.value; render(); return; }
  if (t.dataset.backupPick) { ui.backupPick[t.dataset.backupPick] = t.value; render(); return; }
  if (t.dataset.publishPick) { ui.publishPick[t.dataset.publishPick] = t.value; render(); return; }
  if (t.dataset.lyExportPick) { ui.lyExport[t.dataset.lyExportPick] = t.value; return; }
  if (t.dataset.lyPublishPick) { ui.lyPublish[t.dataset.lyPublishPick] = t.value; render(); return; }
  if (t.dataset.athPublishPick) { ui.athPublish[t.dataset.athPublishPick] = t.value; render(); return; }
  if (!ui.world) return;
  const f = ui.world.form;
  switch (t.id) {
    case "account": {
      const a = ui.world.view.accounts.find((x) => x.username === t.value);
      Object.assign(f, { account: t.value, password: "", remembered: false, remember: a?.remember ?? true });
      await recallPassword();
      break;
    }
    case "remember": f.remember = t.checked; return;
    default: return;
    case "dats":
      if (host.datsChosen?.(t, f)) return;
      if (t.value === "__private") { await act("create_private_copy", { slug: ui.world.view.world.slug }); ui.world.notice = "Copying data files for this world. PLAY when it is done."; }
      else if (t.value === "__custom") { if (await act("add_custom_dats", { slug: ui.world.view.world.slug })) await openWorld(ui.world.view.world.slug, null, formChoice() ?? undefined); return; }
      else f.dat_set_id = t.value || null;
      break;
    case "classic":
      f.classic_set_id = t.value || null;
      break;
  }
  render();
});

// The web view's own right-click menu (Back, Reload, Inspect) is not the launcher's, so a release
// build swallows every right-click outside a text box. A debug build, whose snapshot says
// `devtools`, keeps it everywhere for Inspect, and so does the demo page in an ordinary browser.
document.addEventListener("contextmenu", (ev) => {
  // A text box keeps its own menu (cut, copy, paste); without devtools it offers no Inspect.
  const editable = ev.target.closest?.("input, textarea, [contenteditable='true']");
  if (window.__TAURI__ && !ui.snap?.devtools && !editable) ev.preventDefault();
});

// The web view's own page shortcuts do nothing in a release build either: reloading would throw
// away the launcher's state for nothing, and there is nothing to print or search. F5, Ctrl+R
// (with or without Shift), Ctrl+P and Ctrl+F; on macOS the same with Cmd.
document.addEventListener("keydown", (ev) => {
  if (!window.__TAURI__ || ui.snap?.devtools) return;
  const mod = ev.ctrlKey || ev.metaKey;
  const key = ev.key.toLowerCase();
  if (ev.key === "F5" || (mod && (key === "r" || key === "p" || key === "f"))) {
    ev.preventDefault();
    ev.stopImmediatePropagation();
  }
}, true);

document.addEventListener("keydown", async (ev) => {
  if (ev.key === "Escape") {
    if (ui.screen === "world") { ui.screen = "worlds"; render(); }
    if (ui.screen === "server-settings") { ui.screen = "server-page"; ui.serverEdit = null; ui.keyDraft = null; render(); return; }
    if (ui.screen === "server-page") { ui.screen = "server"; ui.serverEdit = null; ui.confirmDelete = null; ui.confirmRestore = null; render(); }
    if (ui.screen === "local-page" || ui.screen === "ace") { ui.screen = "server"; render(); }
    if (ui.screen === "interface" && ui.iface.fromLibrary) { ui.iface = { ...ui.iface, pick: null, fromLibrary: false }; ui.screen = "library"; render(); }
  }
  if (ev.key === "Enter" && ui.addServer && ev.target.id?.startsWith("srv-")) { await addServer(); return; }
  if (ev.key === "Enter" && ev.target.id === "plugin-source") { await addPluginSource(false); return; }
  if (ev.key === "Enter" && ev.target.id === "art-source") { await addArtSource(false); return; }
  if (ev.key === "Enter" && (ev.target.id === "plugin-make-name" || ev.target.id === "plugin-make-github")) { await createPlugin(); return; }
  if (ev.key === "Enter" && ev.target.dataset?.cmd) { await submitCommand(ev.target.dataset.cmd); return; }
  if (ev.key === "Enter" && ev.target.dataset?.keyField !== undefined) { await saveKey(); return; }
  if (ev.key === "Enter" && ui.screen === "world" && (ev.target.id === "password" || ev.target.id === "acct-name")) {
    if (ev.target.id === "acct-name" && !ui.world.form.password) { ev.preventDefault(); focusSoon("password"); return; }
    // In a form, Enter submits it.
    if (ev.target.form) return;
    const c = formChoice();
    if (c && ui.world.view.world.endpoint) await play(c);
  }
});

// ----- the pad ------------------------------------------------------------------------------------
//
// A pad moves about the page as the keyboard's Tab and Enter would, and more: the launcher reads it
// and sends each move as a `pad` event, and the page asks it which control a move reaches. The
// d-pad or the left stick moves the focus, the bottom face button presses the focused control, the
// right one steps back, the shoulder buttons step through the rail's pages, and
// the right stick scrolls the list under the focus. While the pad is in use the focus is drawn on
// every control, rows included; the pointer moving puts the page back as it was.

// Every control a click acts on, in the page's order: a row is one, and so is a button on it.
const PAD_CONTROLS = "button, a[href], input:not([type=hidden]), select, textarea, [data-go], [data-act], [data-url], [data-home], [data-world], [data-filter], [data-section], [data-open-world], [data-iface], [data-srv-open], [data-local-open], [data-plugin-row], [data-plugin-fold], [data-sess-open]";

// The sections the shoulder buttons step through, as the rail lists them: Plugins only in Dereth's
// realm.
const PAD_SECTIONS = ["home", "worlds", "accounts", "plugins", "server", "make", "library"];
const padSections = () => PAD_SECTIONS.filter((s) => s !== "plugins" || ui.realm === "dereth");

// The controls a pad may reach: drawn, and not disabled. The screen's own come first, so a move
// with nothing focused starts on the screen rather than on the rail.
function padControls() {
  const drawn = (el) => {
    if (el.disabled || getComputedStyle(el).visibility === "hidden") return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const main = document.getElementById("main");
  const all = [...(document.querySelector("dialog[open]") ?? document).querySelectorAll(PAD_CONTROLS)].filter(drawn);
  return [...all.filter((el) => main.contains(el)), ...all.filter((el) => !main.contains(el))];
}

// Focuses a control (a row too, which takes the focus only when asked), marks it so the focus is
// drawn whether or not the window is in front, and brings it into view.
function padFocus(el, show = true) {
  if (!el) return;
  if (el.tabIndex < 0 && !el.hasAttribute("tabindex")) el.setAttribute("tabindex", "-1");
  document.querySelectorAll(".pad-focus").forEach((x) => x.classList.remove("pad-focus"));
  el.classList.add("pad-focus");
  el.focus({ preventScroll: true });
  if (show) el.scrollIntoView({ block: "nearest", inline: "nearest" });
}

// Where a control is found again once the page is drawn anew: its tag and data attributes, and
// which of the controls alike it is.
function controlKey(el) {
  if (!el || el === document.body || !el.tagName) return null;
  const attrs = [...el.attributes].filter((a) => a.name.startsWith("data-")).map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join("");
  const sel = el.tagName.toLowerCase() + attrs;
  return { sel, index: [...document.querySelectorAll(sel)].indexOf(el) };
}

function controlByKey(key) {
  const all = document.querySelectorAll(key.sel);
  return all[key.index] ?? all[0] ?? null;
}

// One of a list's choices to the side: the next or the previous, as the list itself would change.
function padChoose(el, by) {
  const i = el.selectedIndex + by;
  if (i < 0 || i >= el.options.length) return;
  el.selectedIndex = i;
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

// The slider a step to the side, as its own arrow keys move it.
function padSlide(el, by) {
  if (by > 0) el.stepUp(); else el.stepDown();
  for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
}

async function padMove(step) {
  const el = document.activeElement;
  if (el?.type === "range" && (step === "left" || step === "right")) {
    padSlide(el, step === "right" ? 1 : -1);
    return;
  }
  if (el?.tagName === "SELECT" && (step === "left" || step === "right")) {
    padChoose(el, step === "right" ? 1 : -1);
    return;
  }
  const controls = padControls();
  const from = controls.indexOf(el);
  const rects = controls.map((c) => {
    const r = c.getBoundingClientRect();
    return { x: r.left, y: r.top, width: r.width, height: r.height };
  });
  const to = await api("pad_target", { rects, from: from < 0 ? null : from, step });
  if (to != null) padFocus(controls[to]);
}

// The focused control, pressed: a button or a row is clicked, a text box takes Enter as from the
// keyboard, and a list moves on to its next choice, the first after the last.
function padPress() {
  const el = document.activeElement;
  if (!el || el === document.body) return;
  if (el.tagName === "SELECT") {
    padChoose(el, el.selectedIndex + 1 < el.options.length ? 1 : -el.selectedIndex);
  } else if (el.matches("input:not([type=checkbox]):not([type=radio]), textarea")) {
    el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  } else {
    el.click();
  }
}

// A step back: as Escape does where it does anything, else what is open is closed, else Worlds,
// Library, Accounts and Plugins go back to Play.
function padBack() {
  const before = ui.screen;
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  if (ui.screen !== before) return;
  if (ui.addFind) { ui.addFind = null; render(); return; }
  if (ui.addServer) { ui.addServer = null; render(); return; }
  if (ui.serverDraft || ui.lyceumDraft) { ui.serverDraft = null; ui.lyceumDraft = null; render(); return; }
  if (ui.screen === "worlds" && ui.expanded) {
    const row = ui.expanded;
    ui.expanded = null;
    render();
    padFocus(document.querySelector(`[data-world="${CSS.escape(row)}"]`));
    return;
  }
  if (ui.screen === "plugins" && ui.plugin.confirm) { ui.plugin.confirm = false; render(); return; }
  if (ui.screen === "plugins" && ui.plugin.open) {
    const row = ui.plugin.open;
    ui.plugin.open = null;
    render();
    padFocus(document.querySelector(`[data-plugin-row="${CSS.escape(row)}"]`));
    return;
  }
  if (PAD_SECTIONS.includes(ui.screen) && ui.screen !== "home") { ui.screen = "home"; render(); }
}

// The next or previous section, as its rail button opens it, with the focus on its first control.
// The first start's screens keep to themselves.
function padSection(by) {
  const sections = padSections();
  const at = sections.indexOf({ world: "worlds", "server-page": "server", "server-settings": "server", "local-page": "server", ace: "server" }[ui.screen] ?? ui.screen);
  if (at < 0) return;
  const go = sections[(at + by + sections.length) % sections.length];
  document.querySelector(`#rail [data-go="${go}"]`)?.click();
  const first = padControls()[0];
  if (first) padFocus(first);
}

function padScroll(pixels) {
  const list = document.activeElement?.closest?.(".scroll") ?? document.querySelector("#main .scroll");
  list?.scrollBy(0, pixels);
}

function onPad(move) {
  document.body.classList.add("pad");
  switch (move.kind) {
    case "move": padMove(move.step); break;
    case "press": padPress(); break;
    case "back": padBack(); break;
    case "next_section": padSection(1); break;
    case "previous_section": padSection(-1); break;
    case "scroll": padScroll(move.pixels); break;
  }
}

document.addEventListener("mousemove", () => document.body.classList.remove("pad"));
// While the pad is in use, whatever takes the focus is drawn as focused: a control the page itself
// focuses (a world page's password box), or one focused again after the page is drawn anew.
document.addEventListener("focusin", (ev) => {
  if (!document.body.classList.contains("pad")) return;
  document.querySelectorAll(".pad-focus").forEach((x) => x.classList.remove("pad-focus"));
  ev.target.classList?.add("pad-focus");
});
if (window.__TAURI__?.event) window.__TAURI__.event.listen("pad", (e) => onPad(e.payload));

// A world page whose world's library changed underneath it (a private copy finished), or whose
// world has since said its era, reads its options again, so the sets it may play appear without the
// player having to reopen the page.
let lastSets = "";
async function watchLibrary() {
  const sets = JSON.stringify(ui.snap?.state.dat_sets.map((d) => d.id) ?? []);
  const shown = ui.screen === "world" ? ui.world?.view.world : null;
  const eraSaid = shown && (worldBy(shown.slug)?.era ?? null) !== (shown.era ?? null);
  if ((sets !== lastSets || eraSaid) && ui.screen === "world" && ui.world) {
    lastSets = sets;
    const view = await api("world_view", { slug: ui.world.view.world.slug }).catch(() => null);
    if (view) {
      ui.world.view = view;
      const more = host.moreSets?.(view.world) ?? [];
      if (![...view.dat_sets, ...more].some((s) => s.id === ui.world.form.dat_set_id)) {
        ui.world.form.dat_set_id = (view.dat_sets.find((s) => s.origin.kind === "shared") ?? view.dat_sets[0])?.id ?? null;
      }
      if (!view.classic_sets.some((s) => s.id === ui.world.form.classic_set_id)) {
        ui.world.form.classic_set_id = (view.classic_sets.find((s) => s.origin.kind === "shared")
          ?? (requiredKind(view.world) === "classic" ? view.classic_sets[0] : null))?.id ?? null;
      }
      render();
    }
  }
  lastSets = sets;
}

// ----- Auberean's realm ---------------------------------------------------------------------------
//
// Asheron's Call 2: the player's own install, which the launcher checks and never copies; the
// Auberean client and Yalain, each downloaded when asked; a world on this computer, which Play
// starts and waits for before the client logs in; listed worlds, played with an account and a
// password; and Athenaeum, the world builder, with the worlds it made or opened.

const ac2 = () => ui.snap.auberean ?? {};

// The game files' line, where a page needs them: the Library's default data set and what its check
// said, with the Library a click away; with no set yet, the button that adds an install's folder
// (its retail client and its data files) at once.
function installLine() {
  const set = defaultAc2Set();
  if (!set) {
    return `<div class="program-line first"><span class="muted">No data sets.</span>
      <span class="btns"><button class="btn" data-act="fix-dats">Fix it</button></span></div>`;
  }
  const check = ac2().check;
  const said = check && !check.ok ? `<span class="bad">${esc(check.summary)}</span>` : "";
  return `<div class="program-line"><span title="${esc(set.path)}">${esc(setName(set))} <span class="muted small">${esc(set.path)}</span></span>${said}
      <span class="btns"><button class="btn mini-btn" data-go="library">Library</button></span></div>`;
}

// Whether the client of `kind` can start an Asheron's Call 2 world: Auberean downloaded, or the
// retail client of September 2013 in the player's install (on Windows).
function ac2Ready(kind) {
  return kind === "retail" ? !!ac2().retail?.september_2013 : ready("auberean") || !!ac2().here;
}

// What the realm's last action said.
function ac2Said() {
  const a = ac2();
  return a.message ? `<p class="small ${a.error ? "bad" : "muted"}">${esc(a.message)}</p>` : "";
}

// What an Athenaeum world changes, counted, as `athenaeum facts` says, in words: its own rows of
// each kind it has at all, and the world database's rows it takes away.
const ATH_FACT_WORDS = [
  ["object", "person or object", "people and objects"],
  ["camp", "camp", "camps"],
  ["route", "route", "routes"],
  ["place", "place", "places"],
  ["talk", "line of talk", "lines of talk"],
  ["keeper", "storekeeper", "storekeepers"],
  ["sale", "store listing", "store listings"],
  ["loot", "loot table", "loot tables"],
  ["quest", "quest", "quests"],
  ["step", "quest step", "quest steps"],
  ["craft", "craft", "crafts"],
  ["butchery", "butchery yield", "butchery yields"],
  ["scene", "story scene", "story scenes"],
  ["shard", "story shard", "story shards"],
  ["weapon", "weapon", "weapons"],
  ["area", "area", "areas"],
];
function athFactsText(facts) {
  const rows = facts?.rows ?? {};
  const said = ATH_FACT_WORDS.filter(([k]) => rows[k] > 0).map(([k, one, many]) => `${rows[k]} ${rows[k] === 1 ? one : many}`);
  if (facts?.removed > 0) said.push(`${facts.removed} taken away`);
  if (facts?.problems > 0) said.push(`${facts.problems} ${facts.problems === 1 ? "problem" : "problems"}`);
  return said.length ? said.join(" · ") : "Nothing changed yet.";
}

// An Athenaeum world's row, as a Lyceum world's: its name with where it is under it, and Open;
// opened, when it was saved, what it changes, the ways to export it for Yalain and to publish it
// to a Yalain world you host, and Delete.
function athenaeumRow(w, canOpen, busy) {
  const open = ui.athOpen === w.path;
  const row = `<div class="row ly-row" data-ath-row="${esc(w.path)}"><span class="fold-mark">${open ? "▾" : "▸"}</span>
      <div class="grow"><div class="name">${esc(worldName(`${w.path}/world.toml`))}</div><div class="sub" title="${esc(w.path)}">${esc(w.path)}</div></div>
      <div class="btns"><button class="btn" data-ath-open="${esc(w.path)}" ${canOpen && !busy ? "" : "disabled"}>Open</button></div></div>`;
  if (!open) return row;
  // An Athenaeum world is published to the Yalain worlds you host.
  const hosts = (ui.snap.hosts ?? []).filter((h) => h.game === "auberean");
  const hostId = hosts.some((h) => h.id === ui.athPublish[w.path]) ? ui.athPublish[w.path] : hosts[0]?.id;
  const host = hosts.find((h) => h.id === hostId);
  const hostOpts = hosts.map((h) => `<option value="${esc(h.id)}" ${h.id === hostId ? "selected" : ""}>${esc(h.settings.name)}</option>`).join("");
  const why = !hosts.length ? "Make a world in Yalain first." : host && isRunning(host) ? `Stop ${host.settings.name} first.` : "";
  const facts = [["ERA", eraLabel("eor")], ["SAVED", w.saved ? dateOf(w.saved) : "never"]];
  return `<div class="ly-world open">${row}<div class="ly-detail" data-stop>
      <div class="strip">${facts.map(([k, v]) => `<span><b>${k}</b>${esc(v)}</span>`).join("")}</div>
      ${w.facts ? `<p class="small">${esc(athFactsText(w.facts))}</p>` : ""}
      <div class="ly-actions"><div class="share-row"><button class="btn mini-btn" data-ath-export="${esc(w.path)}" ${busy ? "disabled" : ""}>Export For</button>
        <select class="field mini" aria-label="The server to export for"><option>Yalain</option></select></div>
      <div class="share-row"><button class="btn mini-btn" data-ath-publish="${esc(w.path)}" ${hosts.length && !(host && isRunning(host)) && !host?.busy && !busy ? "" : "disabled"} title="${esc(why)}">Publish To</button>
        ${hosts.length ? `<select class="field mini" data-ath-publish-pick="${esc(w.path)}" aria-label="The world you host to publish it to">${hostOpts}</select>` : `<span class="muted small">You host no worlds yet.</span>`}</div>
      ${athenaeumDeleteRow(w, busy, ac2().editing)}</div>
    </div></div>`;
}

// An Athenaeum world's Delete, confirmed in place, as a Lyceum world's.
function athenaeumDeleteRow(w, busy, editing) {
  if (ui.athDelete === w.path) {
    return `<div class="share-row confirm"><span class="warn">Delete the Athenaeum world ${esc(worldName(`${w.path}/world.toml`))}?</span>
      <button class="btn mini-btn" data-ath-delete="${esc(w.path)}">Delete</button><button class="btn mini-btn" data-act="ath-delete-cancel">Cancel</button></div>`;
  }
  return `<div class="share-row"><button class="btn mini-btn" data-ath-confirm-delete="${esc(w.path)}" ${busy || editing ? "disabled" : ""} title="${editing ? "Cannot delete while Athenaeum is open" : ""}">Delete</button></div>`;
}

// Athenaeum's page: the download, a new world, the worlds in its folder, and those opened
// elsewhere.
function athenaeumPage() {
  const a = ac2();
  const on = ready("athenaeum");
  const c = comp("athenaeum");
  const busy = c?.busy || ui.ac2.making || a.busy;
  const canOpen = on && a.check?.ok;
  const worlds = a.worlds ?? [];
  const rows = worlds.filter((w) => w.home).map((w) => athenaeumRow(w, canOpen, busy)).join("")
    || `<p class="muted">${on ? "No worlds yet." : "Download Athenaeum to build a world."}</p>`;
  const elsewhere = worlds.filter((w) => !w.home);
  const others = elsewhere.length
    ? `<h2>OTHER WORLDS</h2><div class="list">${elsewhere.map((w) => athenaeumRow(w, canOpen, busy)).join("")}</div>` : "";
  const d = ui.ac2.draft;
  const pending = d ? `<section class="panel pending"><header><h1>NEW WORLD</h1></header>
      <div class="form"><label class="lab" for="ath-name">NAME</label><input id="ath-name" class="field" autocomplete="off" value="${esc(d.name)}">
        <label class="lab" for="ath-parent">FOLDER</label>
        <div class="pair"><input id="ath-parent" class="field" value="${esc(d.parent ?? a.home ?? "")}"><button class="btn" data-act="ath-parent">Choose</button></div></div>
      <div class="btns end" style="margin-top:12px"><button class="btn" data-act="ath-cancel">Cancel</button><button class="btn" data-act="ath-create" ${folderName(d.name) && !busy ? "" : "disabled"}>Start Building</button></div></section>` : "";
  return `<div class="column wide" style="height:100%">${pending}
      <section class="panel grow"><header>${brand("lyceum")}<h1>ATHENAEUM: BUILD A WORLD</h1>
          ${on && !d ? `<button class="btn" data-act="ath-new" ${busy || !a.check?.ok ? "disabled" : ""}>+ New world</button>` : ""}
          ${on ? `<button class="btn" data-act="ath-choose" ${busy || !a.check?.ok ? "disabled" : ""} title="Open any world, by its folder">Open World</button>` : ""}</header>
        <div class="scroll">
          ${programLine("athenaeum")}
          ${a.check?.ok ? "" : installLine()}
          ${ac2Said()}
          <div class="h2-row"><h2>YOUR WORLDS</h2>${a.home ? `<button class="btn mini-btn" data-act="ath-folder" title="${esc(a.home)}">Open Folder</button>` : ""}</div>
          <div class="list">${rows}</div>${others}</div>
      </section>
    </div>`;
}

// ----- the realm ------------------------------------------------------------------------------------
//
// The launcher has two realms. Dereth's worlds are hosted with Empyrean and built with Lyceum,
// Auberean's with Yalain and Athenaeum. A portal for each above the rail picks which realm's
// worlds, tools and paintings the page shows, and its accent, teal for Dereth and violet for
// Auberean. The golds are both realms'. A first start opens in Dereth.

const REALMS = {
  dereth: { game: "dereth", name: "DERETH" },
  auberean: { game: "auberean", name: "AUBEREAN" },
};

// A world of the realm's game, as the hub's list names it; a world that names no game is Asheron's
// Call's (`dereth`).
const inRealm = (w) => (w?.game ?? "dereth") === REALMS[ui.realm].game;
// The realms the backend offers, in the page's order.
const realmsOffered = (snap) => Object.keys(REALMS).filter((r) => snap.offers?.realms?.includes(r) ?? true);
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

// The first snapshot: the page opens in the realm it last showed, without easing into it, wearing
// the network's crest, of both games, with the portals and both sets of paintings. A backend that
// offers one realm opens in it, wearing that game's own emblem, with no portals.
function openRealm(snap) {
  const realms = realmsOffered(snap);
  const saved = snap.state.settings.realm;
  ui.realm = realms.includes(saved) ? saved : realms[0];
  const root = document.documentElement;
  root.dataset.realm = ui.realm;
  document.querySelector(".lockup .emblem").src = `assets/emblem/${realms.length > 1 ? "network" : ui.realm}.webp`;
  if (realms.length > 1) {
    root.dataset.realms = "";
    document.getElementById("realm").innerHTML = realms.map((id) =>
      `<button class="pick" role="radio" aria-checked="${ui.realm === id}" data-realm-pick="${id}" data-realm-of="${id}">
        <span class="portal"><img class="vortex" src="assets/portal/${id}-vortex.webp" alt=""><img src="assets/portal/${id}-ring.webp" alt=""></span><span>${REALMS[id].name}</span></button>`).join("");
  }
  requestAnimationFrame(() => requestAnimationFrame(() => root.classList.remove("still")));
  vista(realms);
}

// Changing realm: the accent eases over, the rail's tools pass to the other game's and Plugins,
// Dereth's alone, folds away or comes back, the new realm's first painting opens out from the
// portal picked, and the screen fades to the new realm's worlds. The launcher keeps the realm.
async function setRealm(realm, from) {
  if (realm === ui.realm || !realmsOffered(ui.snap).includes(realm)) return;
  ui.realm = realm;
  api("set_realm", { realm }).catch((e) => console.error(e));
  document.documentElement.dataset.realm = realm;
  document.querySelectorAll("[data-realm-pick]").forEach((b) => b.setAttribute("aria-checked", String(b.dataset.realmPick === realm)));
  hangPaintings(realm);
  turnPainting(from);
  ui.homeSel = 0;
  ui.expanded = null;
  ui.addServer = null;
  ui.serverDraft = null;
  ui.filter = null;
  // What is the other game's: a world's page goes back to the realm's list, a world server's to
  // the realm's server, and Plugins, Dereth's alone, to Play.
  if (ui.screen === "world") ui.screen = "worlds";
  if (["server-page", "server-settings", "local-page", "ace"].includes(ui.screen)) ui.screen = "server";
  // Dereth's first start asks about Dereth's game files and interface; Auberean's realm opens on Play.
  if (realm !== "dereth" && ui.screen === "interface") ui.screen = "home";
  if (realm !== "dereth" && ui.screen === "plugins") ui.screen = "home";
  const main = document.getElementById("main");
  if (still()) { render(); return; }
  const out = main.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 180, easing: "ease-in", fill: "forwards" });
  await out.finished;
  render();
  out.cancel();
  main.animate([{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], { duration: 320, easing: "ease-out" });
}

// ----- the painting ---------------------------------------------------------------------------------

// The paintings, a set for each realm: the realm's own turn over every ten seconds, from where it
// last was. A realm with none shows the dark behind them.
const paintings = {};
const paintingAt = {};
let paintingSets = {};

// The realm's paintings, in place behind the page.
function hangPaintings(realm) {
  if (paintings[realm]) return;
  const vistaEl = document.getElementById("vista");
  paintings[realm] = (paintingSets[realm] ?? []).map((n) => {
    const i = document.createElement("img");
    i.src = `assets/background/${n}`;
    i.alt = "";
    vistaEl.appendChild(i);
    return i;
  });
  paintingAt[realm] = 0;
}

async function vista(realms) {
  let sets = {};
  try {
    sets = await (await fetch("assets/backgrounds.json")).json();
  } catch (_) {
    return;
  }
  paintingSets = sets;
  for (const realm of realms) {
    // A host that pays for each file fetches another realm's only once that realm is shown.
    if (!window.launcherHost?.paintingsWhenShown || realm === ui.realm) hangPaintings(realm);
  }
  paintings[ui.realm]?.[0]?.classList.add("on");
  setInterval(() => {
    const imgs = paintings[ui.realm] ?? [];
    if (imgs.length < 2 || turning) return;
    let at = paintingAt[ui.realm];
    imgs[at].classList.remove("on");
    at = (at + 1) % imgs.length;
    imgs[at].classList.add("on");
    paintingAt[ui.realm] = at;
  }, 10000);
}

// How long changing realm takes, as the page's `--swap` says.
const swapMs = () => {
  const v = getComputedStyle(document.documentElement).getPropertyValue("--swap").trim();
  return v.endsWith("ms") ? parseFloat(v) : parseFloat(v) * 1000 || 0;
};

// The realm changed: straight to its first painting. It comes in over the painting shown, by a
// quick dissolve, or opening out from `from` (a point on the page) as through a portal, and the
// old one goes once it is covered.
let turning = null;
function turnPainting(from) {
  const host = document.getElementById("vista");
  const next = paintings[ui.realm]?.[0] ?? null;
  paintingAt[ui.realm] = 0;
  turning?.cancel();
  turning = null;
  // Every other painting goes at once, under the one now shown.
  const settle = () => {
    for (const i of host.querySelectorAll("img")) {
      if (i === next) continue;
      i.style.transition = "none";
      i.classList.remove("on", "coming");
    }
    host.offsetWidth;
    for (const i of host.querySelectorAll("img")) i.style.transition = "";
    next?.classList.remove("coming");
  };
  const ms = swapMs();
  if (!next) {
    // A realm with no paintings: the one shown fades to the dark.
    for (const i of host.querySelectorAll("img.on")) i.animate([{ opacity: 1 }, { opacity: 0 }], { duration: ms, easing: "ease" });
    settle();
    return;
  }
  next.classList.add("coming", "on");
  if (ms === 0) { settle(); return; }
  turning = from
    ? next.animate([{ clipPath: `circle(0 at ${from.x}px ${from.y}px)` }, { clipPath: `circle(150vmax at ${from.x}px ${from.y}px)` }], { duration: ms + 120, easing: "cubic-bezier(0.55, 0, 0.25, 1)" })
    : next.animate([{ opacity: 0 }, { opacity: 1 }], { duration: ms, easing: "ease" });
  const mine = turning;
  mine.finished.then(() => {
    if (turning !== mine) return;
    turning = null;
    settle();
  }, () => {});
}

// ----- start --------------------------------------------------------------------------------------

// In the browser demo, `#world=eulmore`, `#worlds`, `#worlds=add`, `#worlds=<slug>` (that row
// open), `#ac2=home|playing|accounts|accounts-shown|library|server|servers|settings|<slug>`
// (Auberean's realm),
// `#library`, `#library=add`,
// `#accounts`, `#first-run` and `#interface` (the first start's question) open that
// screen directly, for looking at designs.
async function demoJump() {
  const [what, arg] = location.hash.slice(1).split("=");
  if (!what) return;
  await pull();
  // `#accounts=<world>/<account>` one of them opened, and `#accounts=several` a line for several.
  if (what === "accounts" && arg) {
    if (arg === "several") ses.picked = sessions().slice(0, 3).map((x) => x.key); else ses.open = arg;
    ui.screen = "accounts";
    render();
    return;
  }
  if (what === "server" || what === "make") {
    // `#server` and `#make` as a first-time player sees them; `=ready` with the program
    // downloaded; `#server=new` the new server's form; `#server=running` and `#server=update` a
    // server's page, `#server=settings` with its settings open and `#server=console` with a
    // message being written; `#server=others` the list with the other worlds on this computer, and
    // `#server=service` and `#server=folder` one of their pages; `#server=lyceum` a world's page with
    // its Lyceum section open, and `#server=published` one that plays a Lyceum world saved since;
    // `#make=new` a new Lyceum world's form before Dereth is here, `#make=month` once it is,
    // `#make=empty` and `#make=copy` its other starts, `#make=every` a list with every kind of world,
    // `#make=host` the form that hosts one that starts from a month, and `#make=open` a Lyceum
    // world's row open;
    // `#server=backups` a stopped world's backups;
    // `#server=making` a world whose month is being made, `#server=move` one being moved to another
    // from its settings, and `#server=offline` the new world's form with no months to be read;
    // `#server=ace` the page that imports an ACE server, and `#server=ace-...` its steps (`ace.js`).
    await api("check_components", { force: false });
    if (arg) await api("get_component", { product: what === "server" ? "empyrean" : "lyceum" });
    if (["lyceum", "published"].includes(arg)) await api("get_component", { product: "lyceum" });
    if (what === "make" && arg === "open") await api("get_component", { product: "empyrean" });
    // `#server=settings-published` a published world's settings, `#server=settings-infiltration`
    // one being changed to Infiltration, `#server=settings-open` one with every section open and
    // some of each filled in, and `#server=settings-plain` every section open and nothing filled.
    const settingsShot = arg?.startsWith("settings-");
    if (["running", "update", "published", "lyceum", "settings", "console", "others", "advanced", "delete", "backups"].includes(arg) || settingsShot || (what === "make" && arg === "open")) {
      const id = await api("create_host", { settings: newServerDraft().settings });
      await api("prepare_host", { id });
      if (arg === "published" || arg === "settings-published") await api("publish_host_world", { id, world: "C:\\Users\\you\\Documents\\Lyceum\\holtburg-hills\\world.toml" });
      if (!["published", "lyceum", "open"].includes(arg) && !settingsShot) await api("start_host", { id });
      if (arg === "update") await api("check_host_update", { id });
      if (arg === "advanced") { await api("check_host_update", { id, latest: true }); await window.demoBackend("demo_list", { id }); }
      ui.serverId = id;
    }
    // `#server=landrebuild`: a running New Dereth world on the list, asked to build its land again.
    if (arg === "landrebuild") {
      const id = await api("create_host", { settings: newServerDraft().settings });
      await api("prepare_host", { id });
      await window.demoBackend("demo_plays_data_set", { id });
      await api("start_host", { id });
      window.demoRebuildOffer = 5;
    }
    if (["others", "service", "folder", "channel"].includes(arg)) await api("scan_local_worlds", { force: true });
    await api("check_sharing", { ports: [9000], force: false });
    if (arg === "running") await api("check_from_outside", { port: 9000 });
    await pull();
    ui.screen = what;
    if (["running", "update", "published", "lyceum", "console", "advanced", "delete", "backups"].includes(arg)) ui.screen = "server-page";
    if (arg === "backups") {
      for (const part of ["connect", "console"]) ui.folds[`fold-${part}-${ui.serverId}`] = false;
      ui.folds[`fold-backups-${ui.serverId}`] = true;
      await window.demoBackend("demo_backups", { id: ui.serverId });
      await api("stop_host", { id: ui.serverId });
      await pull();
    }
    if (["published", "lyceum"].includes(arg)) { ui.folds[`fold-connect-${ui.serverId}`] = false; ui.folds[`fold-console-${ui.serverId}`] = false; ui.folds[`fold-lyceum-${ui.serverId}`] = true; }
    // Saved in Lyceum since it was published: there is a newer version to publish.
    if (arg === "published") { await window.demoBackend("demo_saved", { id: ui.serverId }); await pull(); }
    if (what === "make" && arg === "open") { ui.screen = "make"; ui.lyOpen = comp("lyceum").worlds[0].path; }
    if (arg === "settings" || settingsShot) { ui.serverEdit = { id: ui.serverId, settings: editCopy(serverBy(ui.serverId)) }; ui.screen = "server-settings"; }
    if (arg === "settings-infiltration") { ui.serverEdit.settings.era = "infiltration"; eraChanged(ui.serverEdit.settings); }
    if (arg === "settings-open") {
      // A made-up key, kept as a pasted one is.
      await api("save_host_key", { id: ui.serverId, key: `drth_${"0".repeat(43)}` });
      await pull();
      const s = ui.serverEdit.settings;
      Object.assign(s, { welcome: "Welcome to My world!\nBe kind, and have fun.\nThe Holtburg lifestone is where we meet.\nEvents most Saturdays.", systems: { aetheria: false, spell_research: true } });
      Object.assign(s.websocket, { enabled: true, behind_tls_proxy: true, allowed_origins: [PLAY_PAGE, "https://play.example.org"] });
      Object.assign(s.federation, { enabled: true, slug: "my-world" });
    }
    if (arg === "settings-open" || arg === "settings-plain") {
      for (const part of ["world", "players", "systems", "websocket", "network", "lyceum", "advanced"]) ui.folds[`set-${part}-${ui.serverId}`] = true;
    }
    if (arg === "console") { const t = `host:${ui.serverId}`; ui.cmd[t] = { kind: "account", text: "", account: "aerbax", password: "hunter22" }; ui.folds[`fold-connect-${ui.serverId}`] = false; }
    if (arg === "advanced" || arg === "delete" || arg === "update") { ui.folds[`fold-connect-${ui.serverId}`] = false; ui.folds[`fold-console-${ui.serverId}`] = false; ui.folds[`fold-advanced-${ui.serverId}`] = true; }
    if (arg === "delete") ui.confirmDelete = ui.serverId;
    if (["service", "folder", "channel"].includes(arg)) { ui.localKey = (ui.snap.local ?? [])[{ service: 0, folder: 1, channel: 2 }[arg]]?.key; ui.screen = "local-page"; }
    if (arg === "offline") window.demoOffline = true;
    if (arg?.startsWith("ace")) { await demoAce(arg); return; }
    if (arg === "new" || arg === "offline") await newWorld();
    if (arg === "making" || arg === "move") {
      const id = await api("create_month_host", { settings: newServerDraft().settings, month: "2002-09-verdict" });
      if (arg === "move") await window.demoBackend("demo_month_made", { id });
      await pull();
      ui.serverId = id;
      ui.screen = "server-page";
      render();
      if (arg === "move") {
        document.querySelector('[data-act="srv-settings"]').click();
        await new Promise((done) => setTimeout(done, 200));
        document.querySelector('[data-act="month-move"]').click();
      }
    }
    if (what === "make" && ["new", "month", "empty", "copy", "sample"].includes(arg)) ui.lyceumDraft = { ...lyceumDraft({ empty: "empty", copy: "copy", sample: "sample" }[arg] ?? "month"), name: "Winter Event" };
    if (what === "make" && ["month", "every", "host"].includes(arg)) { await api("fetch_dereth"); await pull(); }
    if (what === "make" && arg === "month") { await readLyMonths(); ui.lyceumDraft.month = ui.lyMonths.months.find((m) => m.written && m.date >= "2003")?.id ?? ""; }
    if (what === "make" && ["every", "host"].includes(arg)) {
      await api("fetch_world_repository", { name: "New Dereth" });
      for (const [name, era, month] of [["Ashen Coast", "newdereth", null], ["Winter Event", null, "2003-06-heart-of-woe"]]) await api("new_lyceum_world", { name, era, month });
      await api("dismiss_message", {});
      await pull();
      const begun = comp("lyceum").worlds.find((w) => w.begins);
      ui.lyOpen = begun.path;
      await api("get_component", { product: "empyrean" });
      await pull();
      if (arg === "host") {
        ui.screen = "server";
        await newWorld({ path: begun.path, title: begun.title });
      }
    }
    if (what === "make" && arg === "notes") { render(); document.getElementById("notes-lyceum")?.setAttribute("open", ""); }
  }
  else if (what === "world") await openWorld(arg || "eulmore");
  else if (what === "ac2") {
    // In Auberean's realm, with an install holding the retail client: `#ac2=home` Play with a world
    // played before, `#ac2=playing` with both clients running, `#ac2=server` a Yalain world's page,
    // `#ac2=library` (and `-add`, `-two`, below), `#ac2=accounts`, and `#ac2=<slug>` an Asheron's
    // Call 2 world's page.
    await api("choose_auberean_install", {});
    await api("check_components", { force: false });
    await api("get_component", { product: "auberean" });
    await api("get_component", { product: "yalain" });
    if (["home", "playing", "accounts", "accounts-shown"].includes(arg)) {
      await api("launch", { choice: { world_slug: "shardfall", account: "player", password: null, remember: true, client: "retail", dat_set_id: null, classic_set_id: null } });
      if (arg === "playing") await api("launch", { choice: { world_slug: "duskmere", account: "alt1", password: null, remember: true, client: "auberean", dat_set_id: null, classic_set_id: null } });
      ui.screen = arg.startsWith("accounts") ? "accounts" : "home";
      // `#ac2=accounts-shown`: an account's kept password shown.
      ses.open = "shardfall/player";
      if (arg === "accounts-shown") ui.shownPasswords["shardfall/player"] = await api("kept_password", { slug: "shardfall", username: "player" });
    } else if (["server", "servers", "settings", "publish", "published", "settings-published", "athenaeum"].includes(arg)) {
      // A Yalain world running; `#ac2=servers` the list, `#ac2=settings` its settings;
      // `#ac2=publish` one stopped with Athenaeum open to publish, `#ac2=published` one that plays
      // an Athenaeum world saved since (and `#ac2=settings-published` its settings), and
      // `#ac2=athenaeum` Athenaeum's page with a world's row open to Publish To.
      await pull();
      const id = await api("create_yalain_host", { settings: newServerDraft().settings });
      await api("prepare_host", { id });
      const publishing = ["publish", "published", "settings-published", "athenaeum"].includes(arg);
      if (["published", "settings-published"].includes(arg)) {
        await api("publish_host_world", { id, world: ac2().worlds?.[0]?.path ?? null });
        await api("publish_host_world", { id, world: ac2().worlds?.[0]?.path ?? null });
        await window.demoBackend("demo_saved", { id });
      }
      if (!publishing) await api("start_host", { id });
      await api("get_component", { product: "athenaeum" });
      await pull();
      ui.serverId = id;
      ui.screen = { server: "server-page", servers: "server", settings: "server-settings", publish: "server-page", published: "server-page", "settings-published": "server-settings", athenaeum: "make" }[arg];
      if (arg.startsWith("settings")) ui.serverEdit = { id, settings: editCopy(serverBy(id)) };
      if (["publish", "published"].includes(arg)) { ui.folds[`fold-connect-${id}`] = false; ui.folds[`fold-console-${id}`] = false; ui.folds[`fold-lyceum-${id}`] = true; }
      if (arg === "athenaeum") ui.athOpen = ac2().worlds?.[0]?.path ?? null;
    } else if (arg === "library") ui.screen = "library";
    else if (arg === "library-add" || arg === "library-two") {
      // `#ac2=library-add` the 2005 install's data files read, waiting to be added; `#ac2=library-two`
      // with them added beside the end of retail's, and verified.
      const f = await api("pick_folder", { game: "auberean" });
      if (arg === "library-two") { await api("add_folder", { find: f }); await api("verify_retail", { game: "auberean" }); }
      else ui.addFind = { purpose: "dats", find: f };
      ui.screen = "library";
    } else await openWorld(arg || "shardfall");
    await pull();
  }
  else if (what === "worlds" && arg === "add") {
    ui.addServer = { name: "", host: "play.example.org", port: "9000", ruleset: "PvE", error: null };
    ui.filter = "pve";
    ui.screen = "worlds";
  }
  else if (what === "join") {
    // `#join`: a join link waiting, as the system hands one to the launcher; taking it opened
    // Worlds with Add world filled in.
  }
  else if (what === "worlds" && arg) {
    // `#worlds=<slug>`: the list with that world's row open.
    ui.expanded = arg;
    ui.screen = "worlds";
  }
  else if (what === "library" && arg === "add") {
    // The "change the retail client" panel, over a folder whose dats predate the final patch.
    const f = await api("pick_folder", {});
    for (const x of f.dats.files) if (x.role === "portal") x.iterations = 2000;
    ui.addFind = { purpose: "retail", find: f };
    ui.screen = "library";
  }
  // `#library=ask-<set>` a Download's explainer folded out, `#library=get-<set>` that set downloading.
  else if (what === "library" && arg === "newdereth-newer") {
    // The New Dereth set opened, its line saying Dereth's newest release makes a newer land.
    window.demoNewerLand = 5;
    await api("set_library_open", { key: `${realmGame()}.sets.newdereth`, open: true });
    await pull();
    ui.screen = "library";
  }
  else if (what === "library" && arg === "newdereth-refused") { ui.screen = "library"; window.demoNewDerethRefused = true; await buildNewDereth(); }
  else if (what === "library" && arg?.startsWith("ask-")) { ui.libGet = arg.slice(4); ui.screen = "library"; }
  else if (what === "library" && arg?.startsWith("get-")) { await api("get_dats", { id: arg.slice(4) }); ui.screen = "library"; }
  else if (what === "interface") ui.screen = "interface";
  else if (what === "first-run") ui.screen = "first-run";
  else if (what === "notice") { await api("create_private_copy", { slug: "coldeve" }); toast("Launching Eulmore...", false); }
  else ui.screen = what;
  render();
}

if (window.demoBackend) {
  document.body.insertAdjacentHTML("beforeend", `<div class="demo-flag">DEMO DATA — NOT CONNECTED</div>`);
  demoJump();
}
// What the host may do with the page, before its first look at the backend.
host.attach?.({ ui, render, pull, toast, openWorld, reopenWorld });
let drawnMinute = 0;
(async function loop() {
  await pull();
  await watchLibrary();
  lookAround();
  // A world's page says how long it has been up, which changes by the minute.
  const minute = Math.floor(Date.now() / 60000);
  if (minute !== drawnMinute && (ui.screen === "server-page" || ui.screen === "local-page")) render();
  drawnMinute = minute;
  setTimeout(loop, 1000);
})();

// The new world's form and a world's Settings, its log's search and command line, and the new
// Lyceum world's form.
document.addEventListener("input", (event) => {
  const t = event.target;
  const field = t.dataset?.srvField;
  if (field === "others") {
    srvSettings().bind = t.checked ? "0.0.0.0" : "127.0.0.1";
    render();
  } else if (field === "max_per_address") {
    srvSettings().max_per_address = t.value.trim() === "" ? -1 : Number(t.value);
    render();
  } else if (field === "websocket.allowed_origins") {
    // A page a line, kept as typed until the settings are saved.
    srvSettings().websocket.allowed_origins = t.value.split("\n");
    render();
  } else if (field === "websocket.behind_tls_proxy") {
    // Behind a proxy the world serves no certificate of its own: its boxes go, and come back as
    // they were if the box is unchecked again.
    const edit = ui.serverEdit;
    const ws = edit.settings.websocket;
    ws.behind_tls_proxy = t.checked;
    if (t.checked) {
      edit.tls = { tls_certificate: ws.tls_certificate, tls_private_key: ws.tls_private_key };
      ws.tls_certificate = "";
      ws.tls_private_key = "";
    } else if (edit.tls) {
      Object.assign(ws, edit.tls);
      edit.tls = null;
    }
    render();
  } else if (field && t.tagName !== "SELECT") {
    const v = t.type === "checkbox" ? t.checked : t.type === "number" ? Number(t.value) : t.value;
    setField(srvSettings(), field, v);
    if (ui.screen === "server-settings" || t.type === "checkbox" || field === "port") render();
  }
  if (t.dataset?.keyField !== undefined) { ui.keyDraft = { ...(ui.keyDraft ?? {}), id: ui.serverId, text: t.value }; render(); }
  // An era system turned on or off: named in the world's settings while it differs from what
  // the era would give it.
  const system = t.dataset?.srvSystem;
  if (system) {
    const s = srvSettings();
    const said = { ...(s.systems ?? {}), [system]: t.checked };
    const without = { ...said };
    delete without[system];
    if (systemsOver(ownSystems(serverBy(ui.serverId), s), without)[system] === t.checked) delete said[system];
    s.systems = said;
    render();
  }
  const log = t.dataset?.logFilter;
  if (log) { ui.logFilter[log] = t.value; render(); }
  if (t.dataset?.cmd && t.dataset.cmdField) {
    const target = t.dataset.cmd;
    ui.cmd[target] = { ...(ui.cmd[target] ?? { kind: "command", text: "", account: "", password: "" }), [t.dataset.cmdField]: t.value };
  }
  if (t.dataset?.lyField && ui.lyceumDraft) { ui.lyceumDraft[t.dataset.lyField] = t.value; if (t.dataset.lyField === "name") render(); }
});
