// The accounts of the realm's worlds and the characters playing on this computer, on one page, which
// Dereth's realm calls Sessions: at the left every account by its world, with the character that plays on it now; at the
// right the one picked: its chat and what can be asked of it while it plays, else the account.
//
// How the characters do changes every second, so `paintSessions` changes what is drawn in place: a
// row under the pointer stays the same row, and a press on it is never lost.

"use strict";

// This file is read before the page's own.
const pageUp = () => typeof ui !== "undefined" && !!ui.snap;

const ses = {
  open: null,      // the row picked, by its id
  picked: [],      // the characters a line goes to, besides the one open, by their keys
  line: "",        // the line being typed
  sent: [], back: -1,   // the lines sent before, for the up key
  chat: {},        // each one's latest chat, by its key
  busy: null,      // { key, ask, at }: what one was asked and has not done yet
  off: null,       // the one whose Log off waits to be confirmed
};
const sessions = () => (ui.realm === "dereth" ? ui.snap?.sessions?.running ?? [] : []);

// Under Play Again's heading while characters play without a window, which nothing else on the
// computer shows.
function sessionsNote() {
  const n = sessions().length;
  if (!sessions().some((x) => x.detached)) return "";
  return `<div class="sess-note"><span>${n === 1 ? "There is 1 session" : `There are ${n} sessions`} currently active.</span><button class="btn mini-btn" data-go="accounts">Show</button></div>`;
}

// The world a character plays on, by its server's address: one the player has the account on first.
function worldOf(x) {
  const at = String(x.server ?? "").toLowerCase();
  const there = ui.snap.worlds.filter((w) => w.endpoint && `${w.endpoint.address}:${w.endpoint.port}`.toLowerCase() === at);
  return there.find((w) => accountAt(w.slug, x.account) >= 0) ?? there[0] ?? null;
}
const accountAt = (slug, name) => ui.snap.state.accounts.findIndex((a) => a.world_slug === slug && a.username.toLowerCase() === String(name ?? "").toLowerCase());

// The page's rows: every account of the realm, and every character playing here on one the launcher
// doesn't keep. `x` is the character's session, `i` the account's place in the launcher's list.
function accountRows() {
  const rows = ui.snap.state.accounts
    .map((a, i) => ({ id: `${a.world_slug}/${a.username}`.toLowerCase(), i, slug: a.world_slug, account: a.username, world: worldBy(a.world_slug)?.name ?? a.world_slug, x: null }))
    .filter((r) => inRealm(worldBy(r.slug) ?? { game: "dereth" }));
  for (const x of sessions()) {
    const w = worldOf(x);
    const own = w && rows.find((r) => !r.x && r.i != null && r.id === `${w.slug}/${x.account}`.toLowerCase());
    if (own) own.x = x;
    else rows.push({ id: x.key, i: null, slug: w?.slug ?? null, account: x.account, world: w?.name ?? (x.world || "Another world"), x });
  }
  return rows;
}
// How the account was last seen in the world, as its client wrote it down.
function lastSeen(r) {
  const at = worldBy(r.slug)?.endpoint;
  const server = at && `${at.address}:${at.port}`.toLowerCase();
  return (ui.snap.sessions?.last ?? []).find((l) => l.account.toLowerCase() === r.account.toLowerCase() && l.server.toLowerCase() === server) ?? null;
}
const playedAt = (r) => Math.max(lastSeen(r)?.at ?? 0, lastPlayed(r)?.last_played ?? 0);
// Those who play by their names, so that nothing they do moves a row; then the rest, the one who
// played last first.
function inOrder(a, b) {
  if (!a.x !== !b.x) return a.x ? -1 : 1;
  if (a.x) return (a.x.character || "~").localeCompare(b.x.character || "~");
  return playedAt(b) - playedAt(a) || a.account.localeCompare(b.account);
}
// The rows by world: the worlds somebody plays on first, then by name.
function accountGroups() {
  const by = new Map();
  for (const r of accountRows()) by.set(r.world, [...(by.get(r.world) ?? []), r]);
  const plays = (rows) => rows.some((r) => r.x);
  for (const rows of by.values()) rows.sort(inOrder);
  return [...by].sort(([a, m], [b, n]) => plays(n) - plays(m) || a.localeCompare(b));
}
// The row picked, at first the first one that plays. When the one picked is gone none is, so that
// a line typed for one character never goes to another.
function openRow() {
  const rows = accountGroups().flatMap(([, r]) => r);
  if (ses.open != null) return rows.find((r) => r.id === ses.open) ?? null;
  return rows.find((r) => r.x) ?? rows[0] ?? null;
}

const vital = (kind, [now, max] = [0, 0]) => `<span class="vital ${kind}" title="${kind[0].toUpperCase()}${kind.slice(1)} ${now} of ${max}"><i style="width:${max ? Math.round((100 * now) / max) : 0}%"></i></span>`;
const vitals = (x) => `<span class="vitals">${vital("health", x.health)}${vital("stamina", x.stamina)}${vital("mana", x.mana)}</span>`;
// Whether it has a window, and what for; a window comes to the front when that is clicked.
function windowWord(x) {
  if (x.detached) return "Headless";
  return `<button class="sess-window" data-sess-ask="front" data-key="${x.key}" title="Show ${charName(x)}'s window">${x.watching ? "Observed" : "Playing"}</button>`;
}
// How far one is that isn't in the world.
const entering = (x) => (x.reconnecting ? "Reconnecting" : "Entering the world");
const facts = (x) => [x.level != null ? `Level ${x.level}` : entering(x), x.fighting ? "In combat" : null, x.place || (x.level != null ? "Indoors" : null)].filter(Boolean).join(" · ");
const charName = (x) => esc(x.character || "Logging in");

// Whether the character does what it was asked by now.
const DONE = { watch: (x) => !x.detached && x.watching, attach: (x) => !x.detached && !x.watching, detach: (x) => x.detached };
function askButtons(x) {
  const who = x.character ? esc(x.character) : "the character";
  if (x.reconnecting) return "";
  const waits = ses.busy?.key === x.key;
  const b = (ask, label, tip) => `<button class="btn" data-k="${ask}" data-sess-ask="${ask}" data-key="${x.key}" title="${tip}" ${waits ? "disabled" : ""}>${waits && ses.busy.ask === ask ? (ask === "detach" ? "Closing..." : "Opening...") : label}</button>`;
  const observe = b("watch", "Observe", `Opens a Dereth window to observe ${who} in the world.`);
  const play = b("attach", "Play", `Opens a Dereth window to play ${who} in the world.`);
  const detach = b("detach", "Detach", `Closes the Dereth window but leaves ${who} in-game.`);
  return x.detached ? observe + play : x.watching ? detach + play : detach;
}
function offButton(x) {
  return ses.off === x.key
    ? `<span class="small">Log ${charName(x)} off?</span><button class="btn" data-sess-ask="quit" data-key="${x.key}">Log off</button><button class="btn" data-sess-off="">Keep</button>`
    : `<button class="btn" data-sess-off="${x.key}">Log off</button>`;
}

const KINDS = { 2: "say", 3: "tell", 4: "told", 6: "fight", 21: "fight", 22: "fight", 7: "magic", 17: "magic" };
function chatBlock(x, to) {
  if (x.reconnecting) return `<p class="muted">The connection was lost. ${charName(x)} will log in again when the server is back.</p>`;
  const lines = (ses.chat[x.key] ?? null)?.map(([kind, text]) => `<div class="k-${KINDS[kind] ?? "other"}">${esc(text)}</div>`).join("") ?? '<div class="muted">Loading...</div>';
  return `<div class="sess-chat" data-k="chat ${x.key}">${lines}</div>
    <form class="sess-line" data-k="line" data-sess-line="${x.key}"><input class="field" id="sess-line" autocomplete="off" spellcheck="false" placeholder="${esc(to ?? `Say or command as ${x.character}`)}" value="${esc(ses.line)}"><button class="btn" type="submit">Send</button></form>`;
}

// What an account was last played with, and when: a favorite or a recent game on it.
const lastPlayed = (r) => ui.snap.state.recent.filter((e) => e.world_slug === r.slug && e.account.toLowerCase() === r.account.toLowerCase()).sort((a, b) => b.last_played - a.last_played)[0] ?? null;
const comboOf = (r) => homeEntries().find((e) => e.world_slug === r.slug && e.account.toLowerCase() === r.account.toLowerCase()) ?? null;
function playedWords(r) {
  const last = lastPlayed(r);
  if (!last) return "";
  return `Played ${whenWords(last.last_played)}`;
}
function whenWords(at) {
  const ago = Math.max(0, Date.now() / 1000 - at);
  const days = Math.floor(ago / 86400);
  return ago < 86400 ? agoWords(ago) : days < 2 ? "yesterday" : `${days} days ago`;
}
// A client that plays on the account without telling how its character does: the retail client's.
const otherClient = (r) => ui.snap.running.find((c) => c.world_slug === r.slug && c.account.toLowerCase() === r.account.toLowerCase()) ?? null;

function accountRow(r, on, to) {
  const x = r.x;
  const open = `data-k="${esc(r.id)}" data-sess-open="${esc(r.id)}"`;
  if (!x) {
    const other = otherClient(r);
    return `<div class="row ${on ? "sel" : ""}" ${open}><div class="grow"><div class="name idle">${esc(r.account)}</div><div class="sub">${other ? `<span class="good">Playing (${esc(clientShort(other.kind))})</span>` : esc(playedWords(r) || "Not playing")}</div></div></div>`;
  }
  const sub = [x.level != null ? `Level ${x.level}` : entering(x), x.fighting ? "Fighting" : null, x.account || null].filter(Boolean).join(" · ");
  const pick = sessions().length > 1 ? `<label class="check sess-pick" title="Send to ${charName(x)} too"><input type="checkbox" data-sess-pick="${x.key}" ${to.includes(x) ? "checked" : ""} ${on || x.reconnecting ? "disabled" : ""}></label>` : "";
  return `<div class="row ${on ? "sel" : ""}" ${open}>
    <div class="grow"><div class="name">${charName(x)}</div><div class="sub">${esc(sub)}</div></div>${vitals(x)}${pick}</div>`;
}

function characterPane(r, to) {
  const x = r.x;
  return `<div class="sess-head"><div class="grow"><div class="name big">${charName(x)}</div><div class="sub">${esc([r.world, x.account || null].filter(Boolean).join(" · "))}<br>${esc(facts(x))} · ${windowWord(x)}</div></div><div class="btns">${askButtons(x)}</div></div>
    ${x.level == null ? "" : `<div class="sess-nums">${[["health", x.health], ["stamina", x.stamina], ["mana", x.mana]].map(([k, v]) => `<div>${vital(k, v)}<span class="small">${(v ?? [0, 0]).join(" / ")}</span></div>`).join("")}</div>`}
    ${chatBlock(x, to.length > 1 ? `Say or command as ${to.length} characters` : null)}
    <div class="btns end">${offButton(x)}</div>`;
}

function accountsBody() {
  const groups = accountGroups();
  const title = ui.realm === "dereth" ? "SESSIONS" : "ACCOUNTS";
  const note = host.words?.["accounts.note"] ? `<p class="small muted">${esc(host.words["accounts.note"])}</p>` : "";
  if (!groups.length) return `<section class="panel grow"><header><h1>${title}</h1></header><p class="muted">No accounts yet. They are added the first time you sign in to a world.</p>${note}</section>`;
  const r = openRow();
  const all = sessions();
  const to = all.filter((y) => !y.reconnecting && (y === r?.x || ses.picked.includes(y.key)));
  const world = ([name, rows]) => {
    const id = `sess-world-${name}`;
    return `<details class="fold sess-fold" id="${esc(id)}" data-k="${esc(id)}" ${ui.folds[id] ?? true ? "open" : ""}><summary>${bead(worldBy(rows[0].slug)?.state ?? "unknown")}<h2>${esc(name)}</h2></summary>${rows.map((y) => accountRow(y, y.id === r?.id, to)).join("")}</details>`;
  };
  return `<section class="panel grow"><header><h1>${title}</h1>${all.length ? `<span class="muted small">${all.length} playing</span>` : ""}</header><div class="sess-two">
    <div class="sess-roster"><div class="scroll">${groups.map(world).join("")}</div>
      ${all.length > 1 ? `<div class="sess-picks"><button class="btn mini-btn" data-sess-all="1" ${to.length === all.length ? "disabled" : ""}>Select All</button><button class="btn mini-btn" data-sess-all="" ${ses.picked.length ? "" : "disabled"}>Clear Selection</button></div>` : ""}</div>
    <div class="sess-one" data-k="${esc(r?.id ?? "none")}">${!r ? '<p class="muted">Select a character or an account.</p>' : r.x ? characterPane(r, to) : accountPane(r)}</div></div>${note}</section>`;
}

// ----- drawing in place

// Make what `old` holds what `now` holds, keeping every element that is still there: what is
// pressed, focused, hovered, scrolled or typed into stays as it is. An element with a `data-k` is the
// same one wherever it goes; any other is the one in its place.
function patch(old, now) {
  const keyed = new Map([...old.children].filter((e) => e.dataset.k).map((e) => [e.dataset.k, e]));
  let at = old.firstChild;
  for (const n of [...now.childNodes]) {
    const key = n.dataset?.k;
    const o = key ? keyed.get(key) : at && !at.dataset?.k ? at : null;
    if (!o || o.nodeName !== n.nodeName) { old.insertBefore(n, at); continue; }
    if (o === at) at = at.nextSibling; else old.insertBefore(o, at);
    if (o.nodeType !== Node.ELEMENT_NODE) { if (o.data !== n.data) o.data = n.data; continue; }
    // Whether a fold is open is the player's, who has just clicked it.
    for (const a of [...o.attributes]) if (!n.hasAttribute(a.name) && !(a.name === "open" && o.tagName === "DETAILS")) o.removeAttribute(a.name);
    for (const a of n.attributes) if (o.getAttribute(a.name) !== a.value && !(a.name === "open" && o.tagName === "DETAILS")) o.setAttribute(a.name, a.value);
    if (o.type === "checkbox") o.checked = n.hasAttribute("checked");
    patch(o, n);
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next; }
}

// Draw the page's rows and the one picked. A chat at its end stays at its end.
const DRAWN = new WeakMap();
function paintSessions() {
  const el = document.querySelector("[data-sess]");
  if (!ui.snap || !el) return;
  const row = openRow();
  if (row) ses.open = row.id; else ses.line = "";
  ses.picked = ses.picked.filter((k) => sessions().some((x) => x.key === k));
  const asked = ses.busy && sessions().find((x) => x.key === ses.busy.key);
  if (ses.busy && (!asked || DONE[ses.busy.ask]?.(asked) || Date.now() - ses.busy.at > 15000)) ses.busy = null;
  const html = accountsBody();
  if (DRAWN.get(el) !== html) {
    DRAWN.set(el, html);
    const was = el.querySelector(".sess-chat");
    const end = !was || was.scrollHeight - was.scrollTop - was.clientHeight < 8;
    const now = document.createElement("template");
    now.innerHTML = html;
    patch(el, now.content);
    const chat = el.querySelector(".sess-chat");
    if (chat && (end || chat !== was)) chat.scrollTop = chat.scrollHeight;
  }
  readChat();
}

// The chat of the one open. Its client starts writing it when it is first asked for, a moment later.
let reading = null;
async function readChat() {
  const key = document.querySelector("[data-sess]") && openRow()?.x?.key;
  if (!key || reading === key) return;
  reading = key;
  let lines = null;
  try { lines = await api("session_chat", { key }); } catch (_) { lines = []; /* it ended */ }
  if (reading === key) reading = null;
  if (!lines) setTimeout(readChat, 50);
  else if (JSON.stringify(lines) !== JSON.stringify(ses.chat[key] ?? null)) { ses.chat[key] = lines; paintSessions(); }
}

// While the page is shown, how the characters do and what is said is read a few times a second.
(async function watchSessions() {
  if (pageUp() && ui.realm === "dereth" && !document.hidden && document.querySelector("[data-sess]") && ui.snap.sessions) {
    try { ui.snap.sessions = await api("sessions_now"); } catch (_) { /* the next look brings it */ }
    paintSessions();
  }
  setTimeout(watchSessions, 250);
})();

document.addEventListener("click", async (ev) => {
  const t = ev.target.closest("[data-sess-ask],[data-sess-off],[data-sess-all],[data-sess-pick],[data-sess-line],[data-sess-open]");
  // The room around a check box is the box's, not its row's.
  if (!t || (ev.target.closest(".sess-pick") && ev.target.type !== "checkbox")) return;
  const d = t.dataset;
  if (d.sessAsk) {
    if (d.sessAsk !== "front") ses.busy = { key: d.key, ask: d.sessAsk, at: Date.now() };
    ses.off = null;
    paintSessions();
    try { await api("session_ask", { key: d.key, ask: d.sessAsk }); } catch (e) { ses.busy = null; toast(String(e), true); paintSessions(); }
  } else if (d.sessOff !== undefined) { ses.off = d.sessOff || null; paintSessions(); }
  else if (d.sessAll !== undefined) { ses.picked = d.sessAll ? sessions().map((x) => x.key) : []; paintSessions(); }
  else if (d.sessPick) { ses.picked = t.checked ? [...ses.picked, d.sessPick] : ses.picked.filter((k) => k !== d.sessPick); paintSessions(); }
  else if (d.sessOpen) { ses.open = d.sessOpen; ses.off = null; paintSessions(); }
});
document.addEventListener("input", (ev) => { if (ev.target.id === "sess-line") ses.line = ev.target.value; });
document.addEventListener("submit", async (ev) => {
  const key = ev.target.dataset?.sessLine;
  if (!key) return;
  ev.preventDefault();
  const text = ses.line.trim();
  if (!text) return;
  const keys = sessions().filter((x) => !x.reconnecting).map((x) => x.key).filter((k) => k === key || ses.picked.includes(k));
  ses.line = ""; ses.back = -1; ses.sent = [text, ...ses.sent.filter((s) => s !== text)].slice(0, 30);
  const input = document.getElementById("sess-line");
  if (input) input.value = "";
  try { await api("session_say", { keys, text }); } catch (e) { toast(String(e), true); }
  setTimeout(readChat, 250);
});
document.addEventListener("keydown", (ev) => {
  if (ev.target.id !== "sess-line" || !["ArrowUp", "ArrowDown"].includes(ev.key)) return;
  ev.preventDefault();
  ses.back = Math.max(-1, Math.min(ses.sent.length - 1, ses.back + (ev.key === "ArrowUp" ? 1 : -1)));
  ses.line = ses.sent[ses.back] ?? "";
  ev.target.value = ses.line;
});
