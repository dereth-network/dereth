// Import from ACE: an ACE server made into a world of its own, in three steps. Choose where its
// data is, read what moves and what doesn't, and make the world, which then gets ready on its own
// page as any other does.
//
// What was chosen stays while the person looks at other pages, and when making the world fails or
// is canceled: the page comes back with it.

"use strict";

const ACE_STEPS = ["1. CHOOSE", "2. CHECK", "3. MAKE"];
// A list's first lines are always there; the others when asked.
const ACE_LINES = 6;

// { step, by, folder, files, checking, why, report, ok, shown, settings, making }: the step shown
// (0 to 2), what is chosen, whether it is being read and why that failed, what the check found and
// whether the person agreed to what it costs, the lists opened, the new world's settings, and its
// id while it is made.
const newAce = () => ({
  step: 0, by: "folder", folder: "", files: { accounts: "", characters: "", world: "", settings: "" },
  checking: false, why: null, report: null, ok: false, shown: {}, settings: null, making: null,
});

// The sources as the backend takes them, or null while one is missing.
function aceFrom(a) {
  const said = (v) => v.trim();
  if (a.by === "folder") return said(a.folder) ? { by: "folder", folder: said(a.folder) } : null;
  const { accounts, characters, world, settings } = a.files;
  if (!said(accounts) || !said(characters) || !said(world)) return null;
  return { by: "files", accounts: said(accounts), characters: said(characters), world: said(world), settings: said(settings) || null };
}

function acePage() {
  const a = ui.ace ??= newAce();
  const body = [aceChoose, aceCheck, aceMake][a.step](a);
  const steps = ACE_STEPS.map((s, i) => `<span class="${i === a.step ? "on" : ""}">${s}</span>`).join("");
  return `<div class="column wide" style="height:100%">
      <section class="panel grow"><header><button class="btn icon-btn back" data-go="server" title="Back to your world servers">${CHEVRON_LEFT}</button><h1>IMPORT FROM ACE</h1></header>
        <div class="scroll"><div class="ace-steps">${steps}</div>${body}</div>
      </section>
    </div>`;
}

const aceButtons = (...buttons) => `<div class="btns end ace-end">${buttons.join("")}</div>`;
const aceWhy = (a) => (a.why ? `<p class="bad">${esc(a.why)}</p>` : "");

// Step 1: ACE's folder, or dumps of its databases.
function aceChoose(a) {
  const off = a.checking ? "disabled" : "";
  const kind = (by, label) => `<button class="btn seg ${a.by === by ? "on" : ""}" data-ace="by" data-by="${by}" ${off}>${label}</button>`;
  const file = (what, label, value, hint = "") => formRow(`ace-${what}`, label, `<div class="pair"><input id="ace-${what}" class="field" data-ace-field="${what}" value="${esc(value)}" placeholder="${esc(hint)}" spellcheck="false" ${off}><button class="btn" data-ace="choose" data-what="${what}" ${off}>Choose...</button></div>`);
  const sources = a.by === "folder"
    ? `${file("folder", "ACE FOLDER", a.folder)}
      <p class="note muted">The folder with Config.js. MySQL has to be running.</p>`
    : `${file("accounts", "ACCOUNTS", a.files.accounts, "A dump of ace_auth")}
      ${file("characters", "CHARACTERS", a.files.characters, "A dump of ace_shard")}
      ${file("world", "WORLD", a.files.world, "A dump of ace_world")}
      ${file("settings", "SETTINGS", a.files.settings, "Config.js, if you have it")}`;
  const dats = defaultDats();
  const needs = dats ? "" : `<span class="lab">GAME DATA</span><div class="pair"><span class="warn small">You have no end-of-retail game files yet. Add them in the Library.</span><button class="btn" data-go="library">Library</button></div>`;
  return `<div class="form ace-form">
      <span class="lab">READ FROM</span><div class="pair">${kind("folder", "ACE Folder")}${kind("files", "Files")}</div>
      ${sources}
      ${needs}
      <p class="note muted">Your ACE server is only read. Nothing on it changes.</p>
    </div>
    ${a.checking ? `<div class="making">${aceStep(ui.snap.ace?.checking)}</div>` : aceWhy(a)}
    ${aceButtons(`<button class="btn" data-ace="cancel">Cancel</button>`, `<button class="btn" data-ace="check" ${aceFrom(a) && dats && !a.checking ? "" : "disabled"}>Check</button>`)}`;
}

// How far the check is, as a world that is being made says it.
const aceStep = (step) => `<div class="sub">${esc(makingWords(step ?? { step: "starting" }))}…</div><div data-ace-live>${makingBar(step)}</div>`;
function paintAce() {
  for (const el of document.querySelectorAll("[data-ace-live]")) {
    const drawn = makingBar(ui.snap.ace?.checking);
    if (el.dataset.drawn !== drawn) { el.innerHTML = drawn; el.dataset.drawn = drawn; }
  }
}

const aceCount = (n, one, many) => `${Number(n).toLocaleString()} ${n === 1 ? one : many}`;
// The command's sentences have no full stop.
const aceSentence = (s) => { const said = String(s ?? "").trim(); return said && !/[.!?]$/.test(said) ? `${said}.` : said; };

// The command's sentences name its guide; here that name opens it.
const ACE_GUIDE = "https://github.com/dereth-network/dereth/blob/main/empyrean/SETUP.md#71-dump-aces-databases";
const aceLine = (line) => esc(line).replace("SETUP.md", `<a href="#" data-url="${ACE_GUIDE}" title="${ACE_GUIDE}">SETUP.md</a>`);

// Lines under each other, the first few of a long list and a button for the others.
function aceList(a, key, lines) {
  const all = a.shown[key] || lines.length <= ACE_LINES;
  const shown = all ? lines : lines.slice(0, ACE_LINES);
  return `<ul>${shown.map((l) => `<li>${aceLine(l)}</li>`).join("")}</ul>${all ? "" : aceShow(key, `Show All ${lines.length.toLocaleString()}`)}`;
}
const aceShow = (key, label) => `<button class="btn mini-btn" data-ace="show" data-key="${key}">${label}</button>`;

// What becomes of something a player would lose or find changed.
function aceNeed(n) {
  if (n.kind === "character-name" && n.was && n.is) return `${n.was} is renamed to ${n.is}. Another character has that name.`;
  if (n.kind === "account-name" && n.was && n.is) return `The account ${n.was} logs in as ${n.is} from now on. Another account has that name. Tell whoever plays on it.`;
  return [n.what, n.then].map(aceSentence).filter(Boolean).join(" ");
}

function aceWorld(w) {
  const name = w.release ?? "Your own world";
  if (w.changes != null) return w.changes ? `${name}, with your ${aceCount(w.changes, "change", "changes")}` : `${name}, unchanged`;
  return `${aceSentence(name)} Your changes weren't counted${w.changes_unknown ? `: ${aceSentence(w.changes_unknown)}` : "."} They move all the same.`;
}

const aceValue = (v) => (v === true ? "on" : v === false ? "off" : v === "" || v == null ? "empty" : String(v));
// Settings in a line, and each of them when asked.
function aceSettings(a, key, line, settings, words) {
  const open = a.shown[key];
  return `<div>${esc(line)} ${open ? "" : aceShow(key, "Show")}</div>${open ? `<ul>${settings.map((s) => `<li>${esc(words(s))}</li>`).join("")}</ul>` : ""}`;
}

// What doesn't move, or nothing when everything does.
function aceStays(s) {
  const parts = [];
  if (s.mods == null) parts.push(s.mods_sought ? `Mods weren't looked for: ${s.mods_sought} isn't on this computer. ACE mods don't run on Empyrean.` : "Mods weren't looked for. ACE mods don't run on Empyrean.");
  else if (s.mods.length) parts.push(`${aceCount(s.mods.length, "mod", "mods")}: ${s.mods.join(", ")}. ACE mods don't run on Empyrean.`);
  if (s.tables.length) parts.push(`${aceCount(s.tables.length, "table", "tables")} ACE doesn't have: ${s.tables.map((t) => `${t.name} (${aceCount(t.rows, "row", "rows")})`).join(", ")}.`);
  return [...parts, ...s.other.map(aceSentence)];
}

// Step 2: what the check found.
function aceCheck(a) {
  const r = a.report;
  const c = r.counts;
  const row = (label, body, warn = false) => `<span class="lab ${warn ? "warn" : ""}">${label}</span><div>${body}</div>`;
  const number = (n, one, many) => `<div><b>${Number(n).toLocaleString()}</b><span>${n === 1 ? one : many}</span></div>`;
  const moves = `<div class="ace-nums">${number(c.accounts, "account", "accounts")}${number(c.characters, "character", "characters")}${number(c.items, "item", "items")}${number(c.houses, "house", "houses")}${number(c.allegiances, "allegiance", "allegiances")}</div>
    ${c.deleted_characters ? `<div class="muted small">And ${aceCount(c.deleted_characters, "deleted character", "deleted characters")}.</div>` : ""}`;
  // Without Config.js nothing is known of the server's settings.
  const config = r.port != null || r.world_name != null;
  const settings = [
    r.settings.length ? aceSettings(a, "settings", `The ${r.settings.length === 1 ? "one" : r.settings.length} you changed`, r.settings, (s) => `${s.name}: ${aceValue(s.value)} (default: ${aceValue(s.default)})`)
      : `<div>${config ? "You changed none." : "No Config.js, so its settings are Empyrean's own."}</div>`,
    r.new_defaults.length ? aceSettings(a, "defaults", `${aceCount(r.new_defaults.length, "setting is", "settings are")} different in Empyrean`, r.new_defaults, (s) => `${s.name}: ${aceValue(s.default)} (ACE: ${aceValue(s.value)})`) : "",
  ].join("");
  const stays = aceStays(r.stays_behind);
  const notes = [...r.warnings, ...r.loose_ends].map(aceSentence);
  const needs = r.needs.map(aceNeed);
  return `<div class="ace-report">
      ${row("MOVES", moves)}
      ${row("WORLD", esc(aceWorld(r.world)))}
      ${row("SETTINGS", settings)}
      ${stays.length ? row("STAYS BEHIND", aceList(a, "stays", stays)) : ""}
      ${notes.length ? row("GOOD TO KNOW", aceList(a, "notes", notes)) : ""}
      ${needs.length ? row("NEEDS YOUR OK", `${aceList(a, "needs", needs)}<label class="check"><input type="checkbox" id="ace-ok" ${a.ok ? "checked" : ""}>Make the world anyway</label>`, true) : ""}
    </div>
    ${aceButtons(`<button class="btn" data-ace="save">Save Report</button>`, `<button class="btn" data-ace="back">Back</button>`, `<button class="btn" data-ace="next" ${needs.length && !a.ok ? "disabled" : ""}>Next</button>`)}`;
}

// Step 3: what the new world is called and where players reach it.
function aceMake(a) {
  const s = a.settings;
  const theirs = a.report.port;
  return `<div class="form long-labels">
      ${formRow("ace-name", "NAME", `<input id="ace-name" class="field" data-srv-field="name" value="${esc(s.name)}">`)}
      ${portRow("ace-port", s)}
      ${theirs ? `<p class="note muted">Your ACE server uses ${theirs}.</p>` : ""}
      ${checkRow("ace-others", "ALLOW OTHER PLAYERS", "others", othersAllowed(s), { tip: TIP_OTHERS })}
    </div>
    ${a.by === "folder" ? `<p class="ace-stop">Stop your ACE server first, or the last minutes of play are missing.</p>` : ""}
    ${aceWhy(a)}
    ${aceButtons(`<button class="btn" data-ace="back">Back</button>`, `<button class="btn" data-ace="make" ${s.name.trim() && !a.sent ? "" : "disabled"}>Make World</button>`)}`;
}

// The new world's settings as the third step starts with them: ACE's name, and a port that nothing
// here has and ACE doesn't either.
function aceDraft(report) {
  const { settings } = newServerDraft(report.world_name?.trim() || undefined);
  return { ...settings, ...freePorts("dereth", report.port) };
}

// What a button of the page does.
async function aceClick(d) {
  const a = ui.ace ??= newAce();
  a.why = null;
  switch (d.ace) {
    case "open": ui.screen = "ace"; break;
    case "by": a.by = d.by; break;
    case "choose": {
      const path = await act("choose_ace", { what: d.what });
      if (path) { if (d.what === "folder") a.folder = path; else a.files[d.what] = path; }
      break;
    }
    case "cancel":
      if (a.checking) { await api("cancel_ace_check"); return; }
      ui.ace = null;
      ui.screen = "server";
      break;
    case "check": await aceRead(a); return;
    case "show": a.shown[d.key] = true; break;
    case "save": await act("save_ace_report", { text: a.report.text }); break;
    case "back": a.step -= 1; break;
    case "next": a.step = 2; a.settings ??= aceDraft(a.report); break;
    case "make": await aceSend(a); return;
    default: return;
  }
  render();
}

async function aceRead(a) {
  Object.assign(a, { checking: true, report: null, ok: false, shown: {}, settings: null });
  render();
  try {
    a.report = await api("check_ace", { from: aceFrom(a), dats: defaultDats() });
    a.step = 1;
  } catch (e) {
    // A check that was canceled has nothing to say.
    if (String(e) !== "Stopped.") a.why = String(e);
  }
  a.checking = false;
  await pull();
  render();
}

async function aceSend(a) {
  a.sent = true;
  render();
  try {
    a.making = await api("import_ace", { from: aceFrom(a), settings: a.settings, yes: a.report.needs.length > 0 });
    ui.serverId = a.making;
    ui.screen = "server-page";
  } catch (e) { a.why = String(e); }
  a.sent = false;
  await pull();
  render();
}

// Called with each look at the launcher's state, before it is drawn: a world that was being
// imported is there, or it is gone and the page comes back with why.
function aceEnded() {
  const a = ui.ace;
  if (!a?.making) return;
  const failed = ui.snap.ace?.failed;
  const h = serverBy(a.making);
  if (failed?.id === a.making) {
    const there = ui.screen === "server-page" && ui.serverId === a.making;
    Object.assign(a, { making: null, why: failed.why });
    if (there || ui.screen === "server") ui.screen = "ace";
    else if (failed.why) toast(failed.why, true);
  } else if (h && !h.making && !h.busy) ui.ace = null;
}

document.addEventListener("input", (ev) => {
  const what = ev.target.dataset?.aceField;
  const a = ui.ace;
  if (!what || !a) return;
  const was = !aceFrom(a);
  if (what === "folder") a.folder = ev.target.value; else a.files[what] = ev.target.value;
  if (was !== !aceFrom(a) || a.why) { a.why = null; render(); }
});
document.addEventListener("change", (ev) => {
  if (ev.target.id === "ace-ok" && ui.ace) { ui.ace.ok = ev.target.checked; render(); }
});

// In the browser demo: `ace` the first step, `ace-files` it with files, `ace-checking` and
// `ace-refused` it while and after the check, `ace-check` the second step and `ace-clean` it with
// nothing to agree to, `ace-make` the third, `ace-making` the world's page, and `ace-made` that once
// the world is ready.
async function demoAce(arg) {
  const then = arg.split("-")[1];
  window.demoAceClean = ["clean", "make", "making", "made"].includes(then);
  window.demoAceChecking = then === "checking";
  await aceClick({ ace: "open" });
  await aceClick({ ace: "by", by: then === "files" ? "files" : "folder" });
  if (then === "files") for (const what of ["accounts", "characters", "world"]) await aceClick({ ace: "choose", what });
  else if (then) await aceClick({ ace: "choose", what: "folder" });
  if (then === "refused") ui.ace.folder = "C:\\Nothing";
  if (then === "checking") { aceRead(ui.ace); await pull(); }
  else if (["refused", "check", "clean", "make", "making", "made"].includes(then)) await aceRead(ui.ace);
  if (["make", "making", "made"].includes(then)) await aceClick({ ace: "next" });
  if (["making", "made"].includes(then)) await aceSend(ui.ace);
  if (then === "made") { await window.demoBackend("demo_ace_made", { id: ui.serverId }); await pull(); }
  render();
}
