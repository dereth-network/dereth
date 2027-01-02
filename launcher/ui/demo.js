// A stand-in backend, for opening the page in a browser without the app around it.
//
// It answers the same commands with the worlds and the library of the spec's wireframes, and a
// small copy of the pre-launch check. It exists for designing the page; the app never loads it
// when the real backend is there.

"use strict";

(function () {
  if (window.__TAURI__) return;

  // `?platform=macos` or `?platform=linux` shows the page as it is off Windows: Dereth only.
  const platform = new URLSearchParams(location.search).get("platform") ?? "windows";
  // `?realm=auberean` opens the page in Auberean's realm, as one last left there does.
  const realm = new URLSearchParams(location.search).get("realm") === "auberean" ? "auberean" : "dereth";
  const EOR = { portal: 2072, cell: 982, local: 994, highres: 497 };
  const files = (it, ro, size = 360 * 1048576) =>
    ["portal", "cell", "local", "highres"].map((role) => ({ role, file_name: `client_${role}.dat`, size, modified: 0, read_only: ro, iterations: it[role] }));
  const classicFiles = (ro) => [
    { role: "portal", file_name: "portal.dat", size: 420 * 1048576, modified: 0, read_only: ro, iterations: 2112 },
    { role: "cell", file_name: "cell.dat", size: 480 * 1048576, modified: 0, read_only: ro, iterations: 1593 },
  ];
  // Asheron's Call 2's files at the end of retail, and as the 2005 install has them.
  const AC2_EOR = { portal: 137, cell: 7, local: 9, highres: 7 };
  const AC2_2005 = { portal: 5085, cell: 612, local: 1605, highres: 2165 };
  const ac2Files = (it) => [["portal", "portal.dat"], ["cell", "cell_1.dat"], ["local", "local_English.dat"], ["highres", "highres.dat"]]
    .map(([role, file_name]) => ({ role, file_name, size: 512 * 1048576, modified: 0, read_only: false, iterations: it[role] }));

  const demoAgo = (hours) => Math.floor(Date.now() / 1000) - hours * 3600;

  // The characters running here, and what their chat says.
  const demoSessions = [
    ["Torvald", 48, [212, 240], [180, 260], [60, 60], "24.1N, 61.3W", true, true], ["Selwyn", 51, [130, 165], [140, 150], [90, 310], "", true, true],
    ["Maelis", 126, [228, 228], [300, 300], [512, 540], "33.6S, 72.9E", false, true], ["Zahira", 20, [73, 73], [91, 91], [76, 76], "21.5S, 1.8W", false, false],
    ["Odran", 15, [60, 60], [85, 85], [54, 54], "33.3N, 56.6E", false, true],
  ].map(([character, level, health, stamina, mana, place, fighting, detached], i) => ({ key: `4120-${i + 1}`, pid: 4120, character, world: i < 2 ? "Eulmore" : i < 4 ? "AChard" : "Lakeside", account: ["player", "alt1", "player2", "buffs", "odran"][i], server: i < 2 ? "eulmore.dereth.network:9000" : i < 4 ? "achard.dereth.network:9000" : "127.0.0.1:9350", level, health, stamina, mana, place, fighting, detached, watching: false }));
  const demoChat = {
    "4120-1": [[6, "You hit Auroch Bull for 41 points with your attack."], [6, "Auroch Bull evaded your attack."], [6, "You killed Auroch Bull!"], [0, "You've earned 2,310 experience."]],
    "4120-2": [[17, "You cast Frost Bolt IV on Drudge Ravener"], [6, "You scarred Drudge Ravener for 38 points with Frost Bolt IV."]],
    "4120-3": [[3, "Bryn tells you, \"buffs please\""], [17, "You cast Strength Other VI on Bryn"], [17, "You cast Endurance Other VI on Bryn"], [4, "You tell Bryn, \"All done, good hunting!\""]],
  };
  const moveDemoSessions = () => {
    for (const x of demoSessions) if (x.fighting) { x.health[0] = Math.max(40, Math.min(x.health[1], x.health[0] + Math.round(Math.random() * 30 - 14))); x.stamina[0] = Math.max(20, Math.min(x.stamina[1], x.stamina[0] + Math.round(Math.random() * 20 - 9))); }
    return structuredClone(demoSessions);
  };
  const demoSessionsNow = () => ({ running: moveDemoSessions(), last: [{ account: "player", server: "leafcull.dereth.network:9000", character: "Packrat", level: 21, place: "42.1N, 33.6E", at: demoAgo(5) }] });
  if (new URLSearchParams(location.search).get("characters") === "none") demoSessions.length = 0;

  // The client's era table, as the backend sends it.
  const NAMES = ["ratings", "consolidated_weapon_skills", "item_spell_auras", "assessed_armor_and_ratings", "swear_to_lower_level", "pre_order_items_and_rares", "dual_wield", "weapon_masteries", "innate_augmentations", "aetheria", "luminance", "contracts", "titles", "cloaks", "trinkets", "journal", "trade", "housing", "apartments", "tinkering", "cantrips", "spell_research", "chess", "swear_xp_cost", "lifestone_protection", "creation_credit_carry_over", "skill_alteration", "augmentations", "pk_lite", "marketplace_recall", "endurance_benefits", "lifestone_recall", "pk_arena_recalls", "player_corpse_hour_minimum", "component_burn_skill_discount", "war_and_life_projectile_criticals", "war_magic_skill_damage_bonus", "transfer_overflow_reduces_source", "item_enchantment_redirection", "spell_tabs", "fellowship_options", "corpse_permissions", "corpse_location_notices", "chat_log", "corpse_command", "allegiance_messages", "allegiance_oath_confirmation", "allegiance_boot", "appraisal_without_skills", "trade_notes_cash_anywhere", "allegiance_officers_and_bans", "allegiance_name", "fellowship_share_loot", "fellowship_auto_accept", "fellowship_open", "allegiance_chat", "creation_skill_bonus_as_experience", "global_chat_rooms", "spell_charge", "spell_economy", "allegiance_titles_and_lock", "allegiance_house_commands", "heritage_viamontian", "heritage_umbraen", "heritage_gear_knight", "heritage_tumerok", "heritage_lugian", "heritage_empyrean", "heritage_penumbraen", "heritage_undead", "heritage_olthoi", "heritage_olthoi_spitter", "character_restore", "squelch_filters", "multi_strike_attacks", "salvaging", "two_handed_combat", "void_magic", "shield_skill", "recklessness", "sneak_attack", "dirty_fighting", "summoning", "mansion_recall", "house_available", "allegiance_storage", "still_creatures_on_radar", "fellowship_bonus", "seven_spell_tabs", "eighth_spell_tab", "level_eight_filter", "enlightenment"];
  const SECOND = NAMES.slice(24, 62);
  const SEVENTH = NAMES.slice(72, 76);
  const table = (on) => Object.fromEntries(NAMES.map((n) => [n, on(n)]));
  const eras = [
    { name: "eor", label: "End of Retail", needs: "modern", offered: true, features: table((n) => n !== "spell_research" && n !== "swear_xp_cost" && n !== "creation_skill_bonus_as_experience") },
    { name: "infiltration", label: "Infiltration (February 2005)", needs: "classic", offered: true, features: table((n) => (SECOND.includes(n) && n !== "creation_skill_bonus_as_experience") || SEVENTH.includes(n) || ["trade", "housing", "apartments", "tinkering", "cantrips", "chess", "swear_xp_cost", "mansion_recall", "house_available", "allegiance_storage", "still_creatures_on_radar", "fellowship_bonus", "seven_spell_tabs"].includes(n)) },
    { name: "launch", label: "Launch (1999)", needs: "classic", offered: true, pair: { portal: [2021, 4294967295], cell: [1537, 4294967295] }, features: table((n) => n === "spell_research" || n === "swear_xp_cost" || n === "still_creatures_on_radar" || n === "fellowship_bonus" || n === "creation_skill_bonus_as_experience") },
  ];
  eras[1].pair = { portal: [2021, 4294967295], cell: [1537, 4294967295] };
  const classic_pairs = [
    { name: "february-2005", label: "Infiltration", iterations: { portal: [2021, 4294967295], cell: [1537, 4294967295] } },
    { name: "1999", label: "AC1999", iterations: { portal: [102, 123], cell: [67, 107] } },
  ];
  const features = NAMES.map((name) => {
    const special = { pre_order_items_and_rares: "Pre-order items and rares", swear_xp_cost: "Swearing costs experience", assessed_armor_and_ratings: "Assessing shows armor and ratings", creation_credit_carry_over: "Unspent skill credits kept", pk_lite: "PK Lite", lifestone_recall: "Lifestone recall and @die", pk_arena_recalls: "PK arena recalls", player_corpse_hour_minimum: "Player corpses last an hour", component_burn_skill_discount: "Skill lowers component burn", war_and_life_projectile_criticals: "War and Life Magic criticals", war_magic_skill_damage_bonus: "War Magic skill damage bonus", transfer_overflow_reduces_source: "Transfers cost less on overflow", item_enchantment_redirection: "Item spells on worn items", corpse_permissions: "Corpse permits", corpse_location_notices: "Corpse location on death", chat_log: "@log", corpse_command: "@corpse", allegiance_messages: "Allegiance MOTD and broadcasts", allegiance_oath_confirmation: "Oaths need the patron's yes", appraisal_without_skills: "Appraising needs no skill", allegiance_officers_and_bans: "Allegiance officers and bans", multi_strike_attacks: "Multi-strike attacks" }[name];
    const words = name.replace(/_/g, " ");
    const dated = { trade: "2000", housing: "2001", cantrips: "2002", apartments: "2002", spell_research: "until 2002", tinkering: "2002", chess: "2002", titles: "2006", journal: "2009", trinkets: "2009", ratings: "2009", aetheria: "2010", luminance: "2010", contracts: "2011", cloaks: "2011", dual_wield: "2012", weapon_masteries: "2012" }[name] ?? null;
    return { name, label: special ?? words[0].toUpperCase() + words.slice(1), dated };
  });

  // The rules filter a world falls under, as the backend gives each world its `rules`.
  const rulesOf = (ruleset, game) => {
    const r = (ruleset ?? "").toLowerCase();
    if (game === "auberean") return { standard: "standard", pve: "standard", kvk: "kvk", ffa: "ffa" }[r] ?? null;
    return r.includes("pve") ? "pve" : r.includes("pvp") || r.includes("pk") ? "pvp" : null;
  };
  const world = (slug, name, emulator, state, players, ruleset, extra = {}) => ({
    slug, name, description: null, ruleset, rules: rulesOf(ruleset, extra.game), emulator, state, players,
    era: null, era_features: null, era_source: null, features_source: null,
    emulator_version: null, list_id: null, development_status: "Stable",
    endpoint: { address: `${slug}.dereth.network`, port: 9000, transport: null },
    accepted_clients: [], preferred_client: null,
    dats: { expected: EOR, patches_over_wire: null, custom: null, highres_required: null },
    account_model: "auto_create_on_first_login", signup_url: null, reset_url: null,
    status_method: "none", status_url: null, links: { website: null, discord: null, rules: null, guide: null },
    operator: null, updated_at: null, schema: 2, ...extra,
  });

  const worlds = [
    world("eulmore", "Eulmore", "empyrean", "online", 12, "PvE", {
      description: "Internal dereth.network testbed world.",
      accepted_clients: ["dereth", "acclient-6096", "acclient-4186"], preferred_client: "dereth",
      links: { website: "https://dereth.network", discord: null, rules: null, guide: null },
      emulator_version: "0.1.2", development_status: "Development",
      era: "infiltration", era_source: "world", features_source: "world",
      era_features: "ratings=false,trade=true,aetheria=true,housing=true,apartments=true,tinkering=true,cantrips=true,chess=true,swear_xp_cost=true",
    }),
    world("longroad", "The Long Road", "empyrean", "online", 64, "PvE", {
      description: "Launch to the end, a month of the game at a time.", emulator_version: "0.6.3", development_status: "Stable",
      era: "launch", era_source: "world", features_source: "world", month: { id: "2002-11-the-iron-coast", title: "The Iron Coast", date: "2002-11-12" },
    }),
    world("harvestgain", "Harvestgain", "ace", "high", 342, "PvE", {
      description: "End of retail, as it was. Free buff bot at the Holtburg lifestone.",
      links: { website: "https://harvestgain.example", discord: "https://discord.gg/example", rules: null, guide: null },
      emulator_version: "1.77.4778",
    }),
    world("leafcull", "Leafcull", "ace", "online", 87, "PvE", { development_status: "Experimental" }),
    world("achard", "AChard", "ace", "unknown", null, "PvP", { description: "ACE EOR PVP Server/Custom PK Content/PK Kill Rankings", links: { website: "http://a-chard.ddns.net/", discord: "https://discord.gg/example", rules: null, guide: null } }),
    world("frostfell", "Frostfell", "ace", "unknown", null, "PvE", {
      dats: { expected: null, patches_over_wire: false, highres_required: null, custom: { url: "https://frostfell.example/data", sha256: null, size: null, iterations: { ...EOR, portal: 2090 }, license_note: null } },
    }),
    world("coldeve", "Coldeve", "gdle", "offline", null, "PvE", { dats: { expected: EOR, patches_over_wire: true, custom: null, highres_required: null } }),
    world("morningthaw", "Morningthaw", "ace", "unknown", null, "PvE"),
    world("darktide", "Darktide", "ace", "unknown", null, "PK"),
    // Auberean's worlds, served by Yalain.
    world("lumenvale", "Lumenvale", "yalain", "online", 9, "Standard", {
      game: "auberean", description: "Internal dereth.network testbed world for Auberean.",
      emulator_version: "0.1.0", development_status: "Development",
      links: { website: "https://dereth.network", discord: null, rules: null, guide: null },
    }),
    world("shardfall", "Shardfall", "yalain", "high", 186, "Standard", { game: "auberean", description: "As it was at the end. Events every weekend.", emulator_version: "0.1.0" }),
    world("duskmere", "Duskmere", "yalain", "online", 41, "KvK", { game: "auberean", description: "Faction war, every night." }),
    world("emberreach", "Emberreach", "yalain", "unknown", null, "FFA", { game: "auberean", development_status: "Experimental" }),
    world("tidecall", "Tidecall", "yalain", "offline", null, "Standard", { game: "auberean" }),
  ];

  const inst = (id, kind, client_id, version, date, path, extra = {}) => ({
    id, path, exe: kind === "dereth" ? "dereth-client" : "acclient.exe", kind, client_id, version, build_date: date,
    net_version: "1802", identified_by: "exe_sha256", modifications: [], multi_instance: true, ...extra,
  });
  const dereth = inst("dereth", "dereth", "dereth-0.4.0", "0.4.0", null, "C:\\Users\\you\\Games\\Dereth");

  const state = {
    schema: 1,
    retail: inst("retail", "retail", "acclient-6096", "00.00.11.6096", "2015-06-12", "C:\\Turbine\\Asheron's Call", { modifications: ["single-instance check removed"] }),
    dat_sets: [
      { id: "eor", kind: "modern", path: "C:\\Turbine\\Asheron's Call", origin: { kind: "shared" }, files: files(EOR, true), created_by_launcher: false },
      { id: "d2", kind: "modern", path: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\datsets\\d2", origin: { kind: "world", slug: "coldeve" }, files: files(EOR, false), created_by_launcher: true, last_patched_by_server: 1 },
      { id: "c1", kind: "classic", path: "C:\\Games\\AC February 2005", origin: { kind: "shared" }, files: classicFiles(true), created_by_launcher: false },
    ],
    accounts: [
      { world_slug: "eulmore", username: "player", remember: true, created_by_launcher: false },
      { world_slug: "eulmore", username: "alt1", remember: false, created_by_launcher: false },
      { world_slug: "achard", username: "player2", remember: true, created_by_launcher: false },
      { world_slug: "leafcull", username: "player", remember: true, created_by_launcher: false },
      { world_slug: "harvestgain", username: "alt1", remember: true, created_by_launcher: false },
      { world_slug: "lumenvale", username: "player", remember: true, created_by_launcher: false },
      { world_slug: "shardfall", username: "alt1", remember: true, created_by_launcher: false },
    ],
    favourites: [
      { id: "f1", world_slug: "eulmore", account: "player", client: "dereth", dat_set_id: "eor" },
      { id: "f2", world_slug: "achard", account: "player2", client: "retail", dat_set_id: null },
      { id: "f3", world_slug: "coldeve", account: "player", client: "dereth", dat_set_id: "d2" },
      { id: "f4", world_slug: "lumenvale", account: "player", client: "auberean", dat_set_id: null },
    ],
    world_prefs: {
      leafcull: { account: "player", client: "dereth", dat_set_id: "eor", last_played: demoAgo(3) },
      harvestgain: { account: "alt1", client: "retail", last_played: demoAgo(200) },
    },
    recent: [
      { world_slug: "leafcull", account: "player", client: "dereth", dat_set_id: "eor", last_played: demoAgo(3) },
      { world_slug: "eulmore", account: "player", client: "dereth", dat_set_id: "eor", last_played: demoAgo(30) },
      { world_slug: "harvestgain", account: "alt1", client: "retail", last_played: demoAgo(200) },
      { world_slug: "shardfall", account: "alt1", client: "auberean", last_played: demoAgo(20) },
      { world_slug: "duskmere", account: "player", client: "auberean", last_played: demoAgo(60) },
    ],
    settings: { allow_play_anyway: false, auto_update: true, discord_presence: true, update_components: true, realm },
    custom_worlds: [{ slug: "custom-1", name: "My test world", host: "127.0.0.1", port: 9000, ruleset: "PvE" }],
  };
  // `?fresh` starts as a first run does: no retail client and no data files in either realm.
  const freshLibrary = new URLSearchParams(location.search).has("fresh");
  if (freshLibrary) {
    state.retail = null;
    state.dat_sets = [];
    state.favourites = [];
    state.recent = [];
    state.world_prefs = {};
    state.auberean = { dat_sets: [], retail: null };
  }
  // The Library's downloads, as the backend's: the sets the community's archive offers, and one
  // download at a time that goes through its stages and adds its set when it is done.
  const OFFERS = [
    { id: "end-of-retail", label: "End of Retail", game: "dereth", kind: "modern", download: 507898112, size: 1276116992, peak: 1784015104 },
    { id: "infiltration", label: "Infiltration", game: "dereth", kind: "classic", download: 141726734, size: 492830720, peak: 600990759 },
    { id: "launch", label: "AC1999", game: "dereth", kind: "classic", download: 45109438, size: 144703488, peak: 152399320 },
    { id: "auberean-end-of-retail", label: "End of Retail", game: "auberean", kind: "auberean", download: 2304333839, size: 3524263936, peak: 5828597775 },
  ];
  // The retail client's install, which the Library's Retail row downloads (`?fresh` shows it).
  const RETAIL_OFFER = { id: "acclient-6096", label: "acclient 00.00.11.6096", download: 409983186, size: 1442465134, peak: 1852448320 };
  // The retail host's client fixes, as the backend lists them, and the demo player's switches.
  const RETAIL_FIXES = [
    { name: "palette-leak", label: "Fix the palette memory leak", on: true },
    { name: "large-address", label: "Fix memory use above 2 GB", on: true },
    { name: "shared-data", label: "Allow more than one client", on: true },
    { name: "close-on-disconnect", label: "Close when the server is gone", on: false },
    { name: "full-screen-fallback", label: "Use a window when full screen fails", on: true },
    { name: "view-fit", label: "Keep the 3D view's size", on: true },
    { name: "fellowship-withdrawal", label: "Close expired fellowship invitations", on: true },
  ];
  const retailFixes = {};
  let download = null;
  const getDats = (id) => {
    if (download && !["done", "failed", "cancelled"].includes(download.stage)) throw "Another download is still going.";
    const o = OFFERS.find((x) => x.id === id) ?? (id === RETAIL_OFFER.id ? { ...RETAIL_OFFER, kind: "retail" } : null);
    const archives = o.kind === "classic" ? 2 : 1;
    download = { id, label: o.label, stage: "asking", archive: 1, archives, done: 0, total: 0 };
    // `?download=slow` keeps it going long enough to look at.
    const step = new URLSearchParams(location.search).get("download") === "slow" ? o.download / 400 : o.download / 12;
    const t = setInterval(() => {
      const d = download;
      if (d.stage === "cancelled") { clearInterval(t); return; }
      // `?download=fail` meets the archive's download limit, as a busy day can.
      if (new URLSearchParams(location.search).get("download") === "fail") {
        clearInterval(t);
        Object.assign(d, { stage: "failed", message: "the archive's download limit for this connection is spent; try again in a few hours" });
        return;
      }
      if (d.stage === "asking") { d.stage = "downloading"; d.total = o.download; return; }
      if (d.stage === "downloading") { d.done = Math.min(d.total, d.done + step); if (d.done >= d.total) { d.stage = "checking"; d.done = 0; } return; }
      if (d.stage === "checking") { d.stage = "unpacking"; return; }
      clearInterval(t);
      d.stage = "done";
      const path = `C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\${id}`;
      // The retail client, checked, with the data files beside it as a set the player chose.
      if (o.kind === "retail") {
        state.retail = inst("retail", "retail", "acclient-6096", "00.00.11.6096", "2015-06-12", path, { modifications: ["single-instance check removed", "window resize limits raised"], identified_by: "manifest_full", manifest_result: { total: 205, matched: 205, differing: [], missing: [] } });
        state.dat_sets.push({ id: `d-${id}`, kind: "modern", path, origin: { kind: state.dat_sets.some((s) => s.kind === "modern" && s.origin.kind === "shared") ? "unassigned" : "shared" }, files: files(EOR, false), created_by_launcher: false });
        return;
      }
      const pair = id === "launch" ? [105, 67] : [2112, 1593];
      const set = o.kind === "modern" ? { id: `d-${id}`, kind: "modern", path, origin: { kind: state.dat_sets.some((s) => s.kind === "modern" && s.origin.kind === "shared") ? "unassigned" : "shared" }, files: files(EOR, false), created_by_launcher: true }
        : o.kind === "classic" ? { id: `c-${id}`, kind: "classic", path, origin: { kind: state.dat_sets.some((s) => s.kind === "classic" && s.origin.kind === "shared") ? "unassigned" : "shared" }, files: classicFiles(false).map((f) => ({ ...f, iterations: f.role === "portal" ? pair[0] : pair[1] })), created_by_launcher: true }
        : null;
      if (set) state.dat_sets.push(set);
      else addFind({ game: "auberean", dats: { id: `a-${id}`, kind: "auberean", path, origin: { kind: "unassigned" }, files: ac2Files(AC2_EOR), created_by_launcher: true } });
    }, 500);
  };
  // The kept passwords, by world and account; shardfall's player's is one an earlier launcher made up.
  const vault = new Map([["eulmore/player", "hunter2"], ["achard/player2", "hunter2"], ["lumenvale/player", "hunter2"], ["shardfall/player", "Vx3kQ9-rT2mLpZ8aWc4bNd"], ["shardfall/alt1", "hunter2"]]);
  // The interface every world starts in; `#interface` shows the first start, with none chosen.
  let chosenInterface = location.hash === "#interface" ? null : "Horizon";
  const interfaceOffers = [
    { name: "Horizon", line: "Dereth's own interface, with hotbars, a minimap and nameplates." },
    { name: "Modern", line: "The interface the game had from 2013 to the end of retail, with windows you can move." },
    { name: "Fixed", line: "The interface the game had from its 2005 redesign until 2013, with panels in fixed places." },
    { name: "Classic", line: "The interface the game had before its 2005 redesign; it needs Classic data files." },
  ];
  let message = null;
  let job = null;

  // The Plugins page: Dereth's own source and one other, with what each lists. One plugin is
  // installed from Dereth's and two from the other, each with an update: Hunter's asks for more,
  // so it always waits, and Prices' waits because only Dereth's plugins update on their own.
  // `?plugins=new` starts as a new launcher does: Dereth's source alone, nothing installed.
  const FIRST_PARTY = "https://plugins.dereth.network/plugins.json";
  const OTHER_SOURCE = "https://someone.github.io/plugins/plugins.json";
  const fresh = new URLSearchParams(location.search).get("plugins") === "new";
  // The plugin repository Make Your Own made, and the plugins' folders in it.
  let madeRepo = null;
  const listed = (id, name, version, description, extra = {}) => ({ id, name, version, api: "0.7", description, permissions: [], domains: [], authors: [], homepage: "", notes: "", released: "2026-10-26", size: 18234, ...extra });
  const pluginSources = [
    {
      url: FIRST_PARTY, name: "Dereth", error: null, skipped: [],
      entries: [
        listed("network.dereth.xpmeter", "XP Meter", "0.1.0", "Experience earned this session and per hour, in a small window and on /xp.\nLuminance is counted too, once you earn it.", { authors: ["Dereth"], homepage: "https://dereth.network/plugins/xp-meter", notes: "The first release.", released: "2026-10-20", size: 9120 }),
        listed("network.dereth.trackers", "Trackers", "0.3.0", "The trackers of Mag-Tools: combat by creature and element, experience and luminance per hour, the mana left in what you wear.", { authors: ["Dereth"], notes: "Mana tracking counts the items on your back.\nThe combat tracker keeps the last fight when you log out." }),
        listed("network.dereth.looter", "Looter", "0.2.0", "Loots the open corpse or chest by your loot profile when you click Loot, or on its own where you allow it.", { permissions: ["act.interactive", "auto.loot", "plugins.call"], authors: ["Dereth"], homepage: "https://dereth.network/plugins/looter", notes: "Loot profiles can name an item's material.\nSalvage is kept apart from the rest.", released: "2026-10-22", size: 27310 }),
        listed("network.dereth.navigator", "Navigator", "0.5.0", "Points the way, in the manner of GoArrow.", { permissions: ["act.interactive", "auto.nav"], api: "0.9", authors: ["Dereth"] }),
      ],
    },
    {
      url: OTHER_SOURCE, name: "Someone's plugins", error: null, skipped: ["an entry with no id"],
      entries: [
        listed("io.github.someone.hunter", "Hunter", "2.1.0", "Hunts, loots and buffs by your profiles.\nStops when your pack is full or someone talks to you.", { permissions: ["act.interactive", "auto.combat", "auto.loot", "auto.nav"], authors: ["Someone", "A friend"], homepage: "https://someone.github.io/hunter", notes: "Loots what it kills, by your loot profile.\nA new profile setting: how long to wait at a corpse.", released: "2026-10-24", size: 41870 }),
        listed("io.github.someone.prices", "Prices", "1.0.4", "What an item sells for, from a price list on the web.", { permissions: ["net.http"], domains: ["prices.example.org"], authors: ["Someone"], notes: "Prices for the new salvage.", released: "2026-10-25", size: 12044 }),
        listed("io.github.someone.buffs", "Buffs", "1.3.0", "Keeps your buffs up: casts the ones that run out, and tells you which have under a minute left.", { permissions: ["act.interactive", "auto.buff", "chat.print"], authors: ["Someone"] }),
      ],
    },
  ];
  // What an installed plugin's record keeps of the release installed.
  const kept = (source, id, version, extra = {}) => {
    const e = pluginSources.find((s) => s.url === source).entries.find((x) => x.id === id);
    return { id, source, name: e.name, version, api: e.api, description: e.description, authors: e.authors, homepage: e.homepage, permissions: e.permissions, domains: e.domains, released: e.released, notes: e.notes, size: e.size, ...extra };
  };
  const pluginsState = {
    auto_update: "first_party",
    installed: [
      kept(FIRST_PARTY, "network.dereth.xpmeter", "0.1.0"),
      kept(OTHER_SOURCE, "io.github.someone.hunter", "2.0.0", { permissions: ["act.interactive", "auto.combat", "auto.nav"], released: "2026-10-02", notes: "Buffs before each fight.", size: 39950,
        imports: [{ index: 0, name: "Hunting profiles", from: "C:\\Users\\you\\AppData\\Roaming\\OldHunter\\profiles" }] }),
      kept(OTHER_SOURCE, "io.github.someone.prices", "1.0.3", { released: "2026-10-11", notes: "", size: 11980 }),
    ],
  };
  // The folders on this computer: a repository with one plugin, a copy of Dereth's XP Meter being
  // worked on, which is loaded in place of the installed one, and a folder whose plugin was moved
  // away.
  const localPlugin = (folder, id, name, version, description, extra = {}) => ({ folder, id, name, version, api: "0.7", description, authors: [], homepage: "", permissions: [], domains: [], problem: null, needs_newer_dereth: false, in_place_of_installed: false, id_taken: false, ...extra });
  const pluginFolders = [
    { listed: "C:\\Users\\you\\Documents\\my-plugins", plugins: [localPlugin("C:\\Users\\you\\Documents\\my-plugins\\hello-world", "io.github.you.hello-world", "Hello World", "0.1.0", "Says hi", { authors: ["you"] })] },
    { listed: "C:\\Users\\you\\code\\xp-meter", plugins: [localPlugin("C:\\Users\\you\\code\\xp-meter", "network.dereth.xpmeter", "XP Meter", "0.2.0-dev", "Experience earned this session and per hour, in a small window and on /xp.", { authors: ["Dereth"] })] },
    { listed: "C:\\Users\\you\\Downloads\\old-plugin", plugins: [] },
  ];
  // The folders the demo's picker offers, in turn, and the plugins the backend would find in each:
  // a plugin's own folder, and a folder whose plugins are all further down, which is refused.
  const pickable = [
    { folder: "C:\\Users\\you\\Documents\\loot-rules", plugins: [localPlugin("C:\\Users\\you\\Documents\\loot-rules", "io.github.you.loot-rules", "Loot Rules", "0.1.0", "Says hi")] },
    { folder: "C:\\Users\\you\\code", plugins: [] },
  ];
  let picks = 0;
  if (fresh) {
    pluginSources.splice(1);
    pluginsState.installed = [];
    pluginFolders.splice(0);
  }
  // As the backend: each folder's plugins, or the folder saying it holds none.
  const localView = () => pluginFolders.flatMap((f) => f.plugins.length
    ? f.plugins.map((p) => ({ ...p, listed: f.listed, in_place_of_installed: pluginsState.installed.some((x) => x.id === p.id) }))
    : [{ ...localPlugin(f.listed, "", f.listed.split("\\").pop(), "", ""), listed: f.listed, problem: "This folder no longer holds a plugin." }]);
  const newer = (a, b) => {
    const [x, y] = [a, b].map((v) => v.split("-")[0].split(".").map(Number));
    for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i];
    return false;
  };
  const runsHere = (api) => api === "0.7" || Number(api.split(".")[1]) <= 7;
  const sourceOf = (url) => pluginSources.find((s) => s.url === url);
  // As the backend: an update applies on its own when the setting lets it and it asks for nothing
  // more.
  const pending = (p) => {
    const e = sourceOf(p.source)?.entries.find((x) => x.id === p.id);
    if (!e || !newer(e.version, p.version)) return null;
    const new_permissions = e.permissions.filter((x) => !p.permissions.includes(x));
    const new_domains = e.domains.filter((x) => !p.domains.includes(x));
    const needs_newer_dereth = !runsHere(e.api);
    const allowed = pluginsState.auto_update === "all" || (pluginsState.auto_update === "first_party" && p.source === FIRST_PARTY);
    const automatic = allowed && !needs_newer_dereth && !new_permissions.length && !new_domains.length;
    return { id: p.id, name: e.name, from: p.version, to: e.version, notes: e.notes, released: e.released, size: e.size, needs_newer_dereth, new_permissions, new_domains, automatic };
  };
  // The art packs, as the backend keeps them: the sources' lists, and what is installed in the
  // stack's order, the last winning.
  const ART_FIRST_PARTY = "https://art.dereth.network/art.json";
  const artRelease = (name, version, size, description) => ({ name, version, sha256: "0".repeat(64), size, hash: "", description, authors: ["Dereth"], license: "CC-BY-4.0", homepage: "", made_for: ["end-of-retail", "1999"], released: "2026-11-08", notes: "" });
  const artSources = [{ url: ART_FIRST_PARTY, name: "Dereth", first_party: true, github: false, error: null, skipped: [],
    packs: { "network.dereth.remastered": artRelease("Remastered", "1.0.0", 1176519680, "Trees, plants and rocks made again."),
      "network.dereth.holtburg": artRelease("Holtburg Houses", "0.2.0", 48234496, "Holtburg's houses with new roofs and walls.") } }];
  const artInstalled = [];
  // The packed packs the demo's file picker offers, in turn, as the backend would read each: a
  // pack, and a file that is not one, which is refused.
  const artPickable = [
    { file: "C:\\Users\\you\\art\\brighter-grass.dat", id: "io.github.you.brighter-grass", release: artRelease("Brighter Grass", "0.1.0", 31457280, "Greener, brighter grass everywhere.") },
    { file: "C:\\Users\\you\\Downloads\\portal.dat", id: null, why: "not a packed art pack" },
  ];
  let artPicks = 0;
  // `?art=files` starts with packs on this computer: one there, and one whose file is gone.
  if (new URLSearchParams(location.search).get("art") === "files") {
    artInstalled.push({ id: "network.dereth.remastered", source: ART_FIRST_PARTY, release: artSources[0].packs["network.dereth.remastered"], on: true },
      { id: "io.github.you.holtburg-flowers", source: "", file: "C:\\Users\\you\\art\\holtburg-flowers.dat", release: artRelease("Holtburg Flowers", "0.3.0", 8388608, "Flowers along Holtburg's roads."), on: true },
      { id: "io.github.you.old-rocks", source: "", file: "D:\\packs\\old-rocks.dat", missing: true, release: artRelease("Old Rocks", "0.1.0", 20971520, "Rocks from an earlier try."), on: true });
  }
  const artView = () => ({
    sources: artSources.map((x) => ({ url: x.url, name: x.name, first_party: x.first_party, github: x.github, packs: Object.keys(x.packs).length, error: x.error, skipped: x.skipped })),
    installed: [...artInstalled].reverse().map((p) => ({ file: null, missing: false, ...p, source_name: p.file ? "local" : artSources.find((x) => x.url === p.source)?.name ?? "removed",
      source_removed: !p.file && !artSources.some((x) => x.url === p.source), update: null })),
    available: artSources.flatMap((x) => Object.entries(x.packs).filter(([id]) => !artInstalled.some((p) => p.id === id))
      .map(([id, release]) => ({ id, source: x.url, source_name: x.name, installable: !id.startsWith("network.dereth.") || x.first_party, release }))),
  });
  // The Asheron's Call 2 art pack, as the backend's: every part and creature ticked, not built until
  // Build.
  const ac2Look = {
    tool: true, install: "C:\\Games\\Asheron's Call 2", install_ok: true, ac1: true,
    parts: [["terrain", "Terrain"], ["red-desert", "Red Desert"], ["trees", "Trees and Ground Cover"], ["rocks", "Rocks"], ["sky", "Sky"]]
      .map(([id, label]) => ({ id, label, on: true })),
    creatures: ["armoredillo", "banderling", "burun", "drudge", "golem", "grievver", "moarsman", "monouga", "mosswart",
      "niffis", "olthoi", "olthoi-grub", "rabbit", "reedshark", "shreth", "skeleton", "virindi", "wasp"]
      .map((id) => ({ id, label: id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join(" "), on: true })),
    built: null, stale: false, progress: null,
  };
  const artDemo = () => ({
    // Built, it joins the packs on this computer, or is read again where it stands.
    build_ac2_look: () => {
      ac2Look.built = "0.1.4";
      const labels = [...ac2Look.parts.filter((p) => p.on).map((p) => p.label),
        ...(ac2Look.creatures.some((c) => c.on) ? ["Creatures"] : [])].join(", ");
      const release = { ...artRelease("Asheron's Call 2 Art Pack", "0.1.4", 268435456,
        `Asheron's Call 2 art pack generated from your own data set.\nIncludes: ${labels}`), authors: [], license: "", made_for: ["end-of-retail", "1999"], released: "" };
      const had = artInstalled.find((p) => p.id === "local.ac2-look");
      if (had) had.release = release;
      else artInstalled.push({ id: "local.ac2-look", source: "", file: "C:\\Users\\you\\AppData\\Roaming\\Dereth\\art\\ac2-look\\ac2-look.dat", release, on: true });
      return "Built the Asheron's Call 2 Art Pack 0.1.4.";
    },
    set_ac2_look_part: ({ part, on }) => { const p = ac2Look.parts.find((x) => x.id === part); if (p) p.on = on; },
    set_ac2_look_creature: ({ creature, on }) => { const c = ac2Look.creatures.find((x) => x.id === creature); if (c) c.on = on; },
    pick_ac2_look_folder: () => null,
    refresh_art: () => "",
    set_library_open: ({ key, open }) => { state.settings.library_open = { ...(state.settings.library_open ?? {}), [key]: open }; },
    add_art_source: ({ url }) => {
      url = url.trim();
      if (!/^https:\/\/[^/\s]+/i.test(url)) throw `${url} is not an https:// address`;
      if (artSources.some((x) => x.url === url)) throw `${url} is a source already`;
      const gh = url.match(/^https:\/\/github\.com\/([^/]+)\/([^/]+?)(?:\.git)?\/?$/i);
      artSources.push({ url, name: gh ? `${gh[1]}/${gh[2]}` : new URL(url).host, first_party: false, github: !!gh, error: null, skipped: [], packs: { "org.example.bushes": artRelease("Bushes", "1.0.0", 9437184, "Just the bushes.") } });
      return gh ? `Added the GitHub repository ${gh[1]}/${gh[2]}.` : `Added ${new URL(url).host}: 1 art pack.`;
    },
    remove_art_source: ({ url }) => {
      if (url === ART_FIRST_PARTY) throw "Dereth's own source can't be removed";
      artSources.splice(artSources.findIndex((x) => x.url === url), 1);
    },
    install_art_pack: ({ source, id }) => {
      const release = artSources.find((x) => x.url === source).packs[id];
      artInstalled.push({ id, source, release, on: true });
      return `Installed ${release.name} ${release.version}.`;
    },
    update_art_pack: ({ id }) => { throw `${artInstalled.find((p) => p.id === id)?.release.name ?? id} is up to date`; },
    remove_art_pack: ({ id }) => { artInstalled.splice(artInstalled.findIndex((p) => p.id === id), 1); },
    set_art_pack_on: ({ id, on }) => { artInstalled.find((p) => p.id === id).on = on; },
    move_art_pack: ({ id, up }) => {
      const at = artInstalled.findIndex((p) => p.id === id);
      const to = up ? Math.min(at + 1, artInstalled.length - 1) : Math.max(at - 1, 0);
      [artInstalled[at], artInstalled[to]] = [artInstalled[to], artInstalled[at]];
    },
    // The system's file picker, standing in: each time the next of the files it offers.
    pick_art_file: () => artPickable[artPicks++ % artPickable.length].file,
    // As the backend: a pack joins the stack last and on, where it is; anything else is refused.
    add_art_file: ({ file }) => {
      if (artInstalled.some((p) => p.file === file)) throw `${file} is on the list already`;
      const f = artPickable.find((x) => x.file === file);
      if (!f?.id) throw `${file} is not an art pack: ${f?.why ?? "no such file"}`;
      if (artInstalled.some((p) => p.id === f.id)) throw `${f.id} is installed from ${artInstalled.find((p) => p.id === f.id).file ?? "a source"} already; remove it first`;
      artInstalled.push({ id: f.id, source: "", file, release: f.release, on: true });
      return `Added ${f.release.name} ${f.release.version}.`;
    },
  });

  const pluginsView = () => ({
    sources: pluginSources.map((s) => ({ url: s.url, name: s.name, first_party: s.url === FIRST_PARTY, error: s.error, plugins: s.entries.length, skipped: s.skipped })),
    // As the backend: an installed plugin is not offered again, by any source.
    available: pluginSources.flatMap((s) => s.entries.filter((e) => !pluginsState.installed.some((p) => p.id === e.id)).map((e) => {
      const state = e.id.startsWith("network.dereth.") && s.url !== FIRST_PARTY ? "first_party_only" : runsHere(e.api) ? "install" : "needs_newer_dereth";
      return { ...e, source: s.url, source_name: s.name, state };
    })),
    installed: pluginsState.installed.map((p) => ({ ...p, source_name: sourceOf(p.source)?.name ?? new URL(p.source).host, source_removed: !sourceOf(p.source), update: pending(p), local_in_its_place: pluginFolders.some((f) => f.plugins.some((x) => x.id === p.id)) })),
    local: localView(),
    auto_update: pluginsState.auto_update,
    first_party: FIRST_PARTY,
  });
  const installFrom = (source, id) => {
    const e = sourceOf(source)?.entries.find((x) => x.id === id);
    if (!e) throw `${source} does not list ${id}`;
    if (!runsHere(e.api)) throw `${e.name} needs a newer Dereth (plugin API ${e.api})`;
    const now = kept(source, id, e.version);
    const p = pluginsState.installed.find((x) => x.id === id);
    if (p) Object.assign(p, now);
    else pluginsState.installed.push(now);
    return e;
  };

  const accepts = (w, i) =>
    w.accepted_clients.length
      ? w.accepted_clients.some((c) => c === i.client_id || (c === "dereth" && i.client_id.startsWith("dereth-")))
      : i.client_id.startsWith("dereth") || (i.client_id.startsWith("acclient-") && i.net_version === "1802");
  const needsPrivate = (w) => !!w.dats.patches_over_wire || !!w.dats.custom;
  const setsFor = (w) => state.dat_sets.filter((s) => s.kind !== "classic").filter((s) => (s.origin.kind === "world" ? s.origin.slug === w.slug : s.origin.kind === "custom" ? !!w.dats.custom : !needsPrivate(w)));

  // What a world the player added says of itself when asked, by its address: the Empyrean world on
  // this computer says its era, which wins over any the player set.
  const answers = { "127.0.0.1:9000": { emulator: "empyrean", state: "online", players: 2, era: "eor", era_source: "world", era_state: "known" } };
  // Every world, each marked a favorite when the player starred it, as the launcher marks them.
  const allWorlds = () => [...worlds, ...state.custom_worlds.map((c) => ({
    ...world(c.slug, c.name, c.emulator ?? "unknown", "unknown", null, c.ruleset ?? null, { game: c.game ?? "dereth" }),
    endpoint: { address: c.host, port: c.port, transport: null },
    description: `Added by you: ${c.host}:${c.port}`, development_status: null, game: c.game ?? "dereth",
    ...(c.era ? { era: c.era, era_source: "player", era_state: "known" } : {}),
    ...(answers[`${c.host}:${c.port}`] ?? {}),
  }))].map((w) => ({ ...w, favorite: (state.favorite_worlds ?? []).includes(w.slug) }));

  // Empyrean and Lyceum as GitHub lists them, and what is here. `?dev=1` is a development build with
  // its checkout's own builds.
  const development = new URLSearchParams(location.search).has("dev");
  const RELEASES = {
    dereth: { version: "0.4.9", size: 61203456, notes: "The launcher is now Dereth Network, with its own icon." },
    auberean: { version: "0.1.0", size: 7917896, notes: "The first release: walk Asheron's Call 2's world with your own game files." },
    yalain: { version: "0.1.0", size: 4950329, notes: "The first release: a world on your computer, with creatures, loot, quests and the start area." },
    athenaeum: { version: "0.1.0", size: 19701370, notes: "The first release: place people, creatures and things, and play them on Yalain." },
    empyrean: { version: "0.3.3", size: 16352529, notes: "Worlds keep running through a lost connection to the hub.\n\nFixed corpses sometimes landing under the floor." },
    lyceum: { version: "0.1.0", size: 13587452, notes: "The first release: open a world over your own data files, edit it in place, and play it.\n\nRead [the guide](https://dereth.network/lyceum/) first, or the notes at https://dereth.network/changes." },
  };
  const checkout = { empyrean: "C:\\code\\dereth\\target\\release\\empyrean-server.exe", lyceum: "C:\\code\\dereth\\target\\release\\lyceum-editor.exe" };
  // Dereth's package: the Dereth client beside the launcher, Auberean's fetched when asked.
  const packaged = { dereth: { version: "0.4.9", executable: "C:\\Games\\Dereth\\dereth-client.exe", notes: "" } };
  const components = ["empyrean", "lyceum", "dereth", "auberean", "yalain", "athenaeum"].map((product) => ({
    product, installed: packaged[product] ?? null, bundled: !!packaged[product], checkout: development ? checkout[product] : null, checkout_version: development ? { empyrean: "0.4.0", lyceum: "0.1.1" }[product] : null,
    latest: null, latest_notes: "", latest_size: null,
    offer: { kind: "none" }, checking: false, busy: false, progress: null, message: null, error: false, running: false, auto: null, worlds: [],
    home: product === "lyceum" ? "C:\\Users\\you\\Documents\\Lyceum" : null,
    offered: product === "lyceum" ? [{ name: "Dereth", folder: "empyrean-world", about: "Asheron's Call from 1999 to 2014, month by month.", owner: "dereth-network", repo: "empyrean-world", branch: "main", copied: true }, { name: "New Dereth", folder: "New Dereth", about: "The official New Dereth world database. Open and edit with Lyceum and contribute your changes back to the community!", owner: "dereth-network", repo: "empyrean-world-newdereth", branch: "main", copied: false }] : [],
  }));
  // The fetched official worlds Lyceum has opened, whose files the demo counts as changed.
  const lyChanged = new Set();
  // A Lyceum world as the backend lists it.
  const lyWorld = (path, home, extra = {}) => ({ path, home, key: path.split("\\").slice(-2, -1)[0], title: null, era: "eor", saved: Math.floor(Date.now() / 1000) - 3 * 86400, outdated: false, facts: null, fetched: null, months: false, content: false, land: true, made_from: null, begins: null, starts: [], ...extra });
  // Dereth in the Library, once it is downloaded.
  let derethHere = null;
  // The ACE world each era's world database is made from, as Get world database records it.
  const BASES = { eor: { era: "eor", version: "v0.9.295" }, infiltration: { era: "infiltration", version: "v0.8.8" }, launch: { era: "launch", version: "v0.1.0" } };
  const offerOf = (c) => c.checkout || !c.latest ? { kind: "none" } : !c.installed ? { kind: "download", version: c.latest } : c.installed.version !== c.latest ? { kind: "update", version: c.latest } : { kind: "none" };
  // Auberean's realm, as the backend shows it.
  const AC2_CHECK = {
    dir: "C:\\Games\\Asheron's Call 2", ok: true, summary: "Your Asheron's Call 2 files are ready.",
    files: ["portal.dat", "cell_1.dat", "local_English.dat", "highres.dat"].map((name) => ({ name, required: name !== "highres.dat", found: true, problem: null })),
  };
  const auberean = {
    check: null, editing: false, busy: false, home: "C:\\Users\\you\\Documents\\Athenaeum", message: null, error: false,
    worlds: [
      { path: "C:\\Users\\you\\Documents\\Athenaeum\\frontier-camp", home: true, saved: Math.floor(Date.now() / 1000) - 600,
        facts: { rows: { object: 12, camp: 2, talk: 5, place: 1 }, removed: 1, problems: 0 } },
      { path: "D:\\Builds\\arwic-markets", home: false, saved: Math.floor(Date.now() / 1000) - 5 * 86400, facts: { rows: {}, removed: 0, problems: 0 } },
    ],
    retail: null, client: "auberean",
  };
  // The folder the page chooses holds the retail client of September 2013 and its data files.
  const AC2_DIR = "C:\\Games\\Asheron's Call 2";
  const AC2_RETAIL = { exe: `${AC2_DIR}\\AC2client.exe`, september_2013: true };
  const ac2Retail = () => inst("retail", "retail", "ac2client-0930", "00.00.00.0930", "2013-09-30", AC2_DIR, { exe: "AC2client.exe", net_version: null, multi_instance: false });
  // What a folder holds, read for Auberean's realm: the install, or the 2005 one with no client.
  const ac2Find = (dir = AC2_DIR, it = AC2_EOR, retail = true) => ({
    game: "auberean", folder: dir, retail: retail ? { ...ac2Retail(), path: dir } : null, classic: null, error: null,
    dats: { id: `a${(state.auberean?.dat_sets ?? []).length + 1}`, kind: "auberean", path: dir, origin: { kind: "unassigned" }, files: ac2Files(it), created_by_launcher: false },
  });
  // The realm's view follows its library: the default set's check, and the retail client.
  const ac2Sync = () => {
    const lib = state.auberean ?? {};
    const set = (lib.dat_sets ?? []).find((d) => d.origin.kind === "shared");
    auberean.check = set ? { ...AC2_CHECK, dir: set.path } : null;
    auberean.retail = lib.retail ? { exe: `${lib.retail.path}\\AC2client.exe`, september_2013: true } : null;
  };
  // Add what a folder held to its game's library, as the backend does.
  const addFind = (find) => {
    if (find.game !== "auberean") { if (find.retail) state.retail = find.retail; return; }
    state.auberean = { dat_sets: [], ...(state.auberean ?? {}) };
    const lib = state.auberean;
    if (find.retail) lib.retail = find.retail;
    if (find.dats) {
      const had = lib.dat_sets.find((d) => d.path === find.dats.path);
      const set = { ...find.dats, id: had?.id ?? find.dats.id, origin: had?.origin ?? (lib.dat_sets.some((d) => d.origin.kind === "shared") ? { kind: "unassigned" } : { kind: "shared" }) };
      lib.dat_sets = [...lib.dat_sets.filter((d) => d.path !== set.path), set];
    }
    ac2Sync();
  };
  const setsWith = (id) => (state.dat_sets.some((d) => d.id === id) ? state.dat_sets : state.auberean?.dat_sets ?? []);
  // The New Dereth data set, as the backend's: built from Auberean's library's default set, not
  // built until Build.
  let newDerethBuilt = null;
  let newDerethFailed = null;
  const newDerethView = () => {
    const set = (state.auberean?.dat_sets ?? []).find((d) => d.origin.kind === "shared");
    return {
      // `#library=newdereth-newer` plays with Asheron's Call 2's files and a land built.
      tool: true, ac2: set?.path ?? (window.demoNewerLand ? "C:\\Games\\Asheron's Call 2" : null), ac2_ok: !!set || !!window.demoNewerLand, ac1: state.dat_sets.some((d) => d.kind === "modern"), missing: [],
      world: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\newdereth-release\\world.toml", world_from: "New Dereth v0.1.0", built: newDerethBuilt ?? (window.demoNewerLand ? { generation: 4002, converter: "0123456789abcdef", overlay: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\newdereth\\overlay" } : null), stale: false, progress: null,
      // `#library=newdereth-newer`: Dereth's newest release makes a newer land than this one's tool.
      newer_land: window.demoNewerLand ?? null,
      // `#server=landrebuild`: the converter makes a later land revision than the set holds.
      rebuild_offer: window.demoRebuildOffer ?? null,
      failed: newDerethFailed,
    };
  };
  const hosts = [];
  // A few of the game's months, one not finished, and a hosted world put on one.
  const month = (id, title, date, era, written = true) => {
    const [y, m] = date.split("-").map(Number);
    return { id, era, written, title, date, when: `${["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][m - 1]} ${y}` };
  };
  const months = [
    month("base", "Launch", "1999-11-23", "launch"),
    month("2000-01-dark-thaw", "Dark Thaw", "2000-01-20", "launch"),
    month("2001-06-chains-of-command", "Chains of Command", "2001-06-19", "launch"),
    month("2001-10-dark-majesty", "Dark Majesty", "2001-10-23", "launch"),
    month("2002-09-verdict", "Verdict", "2002-09-10", "launch"),
    month("2002-10-festivus", "Festivus", "2002-10-15", "launch", false),
    month("2002-11-the-iron-coast", "The Iron Coast", "2002-11-12", "launch"),
    month("2002-12-the-hall-of-the-tusker-king", "The Hall of the Tusker King", "2002-12-10", "launch"),
    month("2003-06-heart-of-woe", "Heart of Woe", "2003-06-19", "launch"),
    month("2003-07-a-swelling-tide", "A Swelling Tide", "2003-07-15", "launch"),
    month("2005-02-infiltration", "Infiltration", "2005-02-15", "infiltration"),
    month("2005-07-throne-of-destiny", "Throne of Destiny", "2005-07-17", "eor"),
    month("2005-08-friend-and-foe", "Friend and Foe", "2005-08-16", "eor"),
    month("2014-03-spring-2014", "Spring 2014", "2014-03-11", "eor"),
    month("2014-05-may-patch", "May Patch", "2014-05-08", "eor"),
  ];
  // The first update of a world that starts from a month, and the month it starts from.
  const firstUpdate = month("2003-07-first-update", "First Update", "2003-07-01", "launch");
  const starts = (world) => components.find((c) => c.product === "lyceum").worlds.find((w) => w.path === world)?.starts;
  const makeMonth = (h, id) => {
    const { title, date } = [...months, firstUpdate].find((m) => m.id === id);
    Object.assign(h, { busy: "Getting its month ready...", making: { step: "downloading", what: "the game, month by month", done: 48e6, total: 592e6 },
      plays: { ...h.plays, month_systems: { ...eras.find((e) => e.name === h.settings.era)?.features, squelch_filters: true } },
      world_release: { name: "Dereth", layer: id, release: "v0.3.0", month: id, named: { id, title, date }, notes: "", offered: null, offered_notes: "", pending: null, undo: null, movable: null, movable_notes: "", moved_from: null, message: null, checked: null, releases_from: null } });
  };
  const hostBy = (id) => hosts.find((h) => h.id === id);
  // The other worlds on this computer, once the page has looked: an ACE world a Windows service
  // runs, an Empyrean world the launcher has seen run from a folder, stopped now, and an Empyrean
  // world a Windows service runs, whose admin channel the launcher is connected to.
  let looked = false;
  const local = [
    { key: "ace:c:\\ace\\config.js", software: "ace", name: "Frostfell", running: true, pid: 4120, state: "online", version: null, players: null, host: "0.0.0.0", port: 9050,
      started: Math.floor(Date.now() / 1000) - 3 * 86400 - 7200, manager: { kind: "windows_service", name: "ACEmulator" }, ours: false, stopping: false, cannot_start: null,
      folder: "C:\\ACE", config: "C:\\ACE\\Config.js", data: null, dats: "C:\\ACE\\Dats", log: "C:\\ACE\\ACE_Log.txt", open_accounts: true, message: null,
      channel: false, federation_slug: null, listed: false, control: { can_control: false, can_grant: true, start_command: "sc start ACEmulator", stop_command: "sc stop ACEmulator" },
      logs: ["2026-10-21 20:14:02 [INFO] Server is now online.", "2026-10-21 21:02:11 [INFO] Player Dalton logged in.", "2026-10-21 21:40:55 [INFO] Player Dalton logged off."] },
    { key: "empyrean:c:\\worlds\\lakeside\\empyrean.toml", software: "empyrean", name: "Lakeside", running: false, pid: null, state: "offline", version: null, players: null, host: "0.0.0.0", port: 9010,
      started: null, manager: null, ours: false, stopping: false, cannot_start: null,
      folder: "C:\\Worlds\\Lakeside", config: "C:\\Worlds\\Lakeside\\empyrean.toml", data: "C:\\Worlds\\Lakeside", dats: "C:\\Turbine\\Asheron's Call", log: null, open_accounts: false, message: null, logs: [],
      channel: false, federation_slug: null, listed: false, control: null },
    { key: "empyrean:c:\\worlds\\coldeve\\empyrean.toml", software: "empyrean", name: "Coldeve", running: true, pid: 5212, state: "online", version: "0.3.3", players: 4, host: "0.0.0.0", port: 9020,
      started: Math.floor(Date.now() / 1000) - 26 * 3600, manager: { kind: "windows_service", name: "Empyrean" }, ours: false, stopping: false, cannot_start: null,
      folder: "C:\\Worlds\\Coldeve", config: "C:\\Worlds\\Coldeve\\empyrean.toml", data: "C:\\Worlds\\Coldeve", dats: "C:\\Turbine\\Asheron's Call", log: null, open_accounts: true, message: null,
      channel: true, federation_slug: "coldeve", listed: true, control: { can_control: false, can_grant: true, start_command: "sc start Empyrean", stop_command: "sc stop Empyrean" },
      logs: ["2026-10-22 09:00:01.204 INFO  [World Manager] Dereth Network: linked to the hub as \"coldeve\"", "2026-10-22 09:14:37.881 INFO  [World Manager] Login: player Mirelle entered the world.", "2026-10-22 09:20:02.017 INFO  [World Manager] Login: player Torvald entered the world."] },
  ];
  const localBy = (key) => local.find((w) => w.key === key);
  // This computer's address, and a router that answers with documentation addresses.
  let sharing = { lan: null, router: false, public: null, shared_address: false, forwards: [], checking: false, outside: {} };
  // `#join`: a join link waiting, as the system hands one to the launcher.
  let join = location.hash === "#join" ? { host: "203.0.113.7", port: 9000, name: "Kazin's world", game: "dereth" }
    : location.hash === "#join-auberean" ? { host: "203.0.113.7", port: 9200, name: "A friend's Auberean world", game: "auberean" } : null;
  // How far the check of an ACE server is, what stops it, and the last import that left no world.
  let aceChecking = null;
  let aceStop = null;
  let aceFailed = null;
  const handlers = {
    choose_host_dats: () => "C:\\Turbine\\Asheron's Call",
    // A hosted world that plays the Library's New Dereth data set.
    demo_plays_data_set: ({ id }) => {
      const h = hostBy(id);
      h.settings.era = "newdereth";
      Object.assign(h.plays, { data_set: true, dat_overlay: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\newdereth\\overlay" });
    },
    put_off_newdereth_rebuild: () => { window.demoRebuildOffer = null; },
    rebuild_newdereth_for_hosts: () => { window.demoRebuildOffer = null; return "Built the New Dereth data set, generation 5004."; },
    create_host: ({ settings }) => {
      const id = `host-${hosts.length + 1}`;
      const c = components[0];
      hosts.push({ id, settings: { era: "eor", welcome: "", max_players: 128, max_per_address: -1, shutdown_warning: 60, log_level: "info", systems: {},
        websocket: { enabled: false, listen: "0.0.0.0:9443", tls_certificate: "", tls_private_key: "", behind_tls_proxy: false, allowed_origins: [], public_url: "" },
        federation: { enabled: false, slug: "" }, patching: { enabled: true, records_per_minute: 60000, bytes_per_second: 1048576 }, ...settings },
        version: c.installed?.version ?? "0.3.3", checkout: !!c.checkout, status: { phase: "stopped", players: null, started: null }, logs: [], prepared: false, service: false, update: {}, publication: null, folder: `C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\hosts\\${id}`, busy: null, message: null, federation_slug: null, listed: false,
        plays: { database: "era", pack: "world.pack", dat_overlay: null, content_overlay: null, published: null, network_key: false, base: null, era_bases: [] }, unpublished_changes: null, backups: [], game: "dereth" });
      return id;
    },
    // As the backend: the months of the newest release, some of them here, by the eras players name.
    // `#server=offline`: they can't be read.
    world_months: ({ world }) => {
      if (window.demoOffline) throw "Could not reach GitHub. Check your internet connection and try again.";
      // One that starts from a month has those up to it and then its own update.
      const last = months.findIndex((m) => m.id === starts(world));
      const there = last < 0 ? months : [...months.slice(0, last + 1), firstUpdate];
      const own = (from, to) => there.filter((m) => m.date >= from && m.date < to && m.written).map((m) => m.id);
      return { release: "v0.3.0", months: there, open: last >= 0 ? firstUpdate.id : world ? months.find((m) => m.written && m.date >= "2003")?.id ?? null : null, eras: [
        { name: "Launch", span: "Nov 1999 to Oct 2001", months: own("1999", "2001-10-23") },
        { name: "Dark Majesty", span: "Oct 2001 to Feb 2005", months: own("2001-10-23", "2005-07") },
        { name: "Throne of Destiny", span: "Jul 2005 to Mar 2014", months: own("2005-07", "2014-05") },
        { name: "End of Retail", span: "May 2014", months: own("2014-05", "2020") }]
        .filter((e) => last < 0 || e.months.length)
        .map((e) => (last >= 0 && e.months.includes(firstUpdate.id) ? { ...e, span: `${e.span.split(" to ")[0]} to Jul 2003` } : e)) };
    },
    month_needs: ({ month, world }) => {
      const m = [...months, firstUpdate].find((x) => x.id === month);
      const own = month === "2014-05-may-patch";
      const downloads = world ? [{ kind: "data-files", what: "Infiltration data files", bytes: 283e6 }] : own ? [{ kind: "world", what: "End of Retail's world", bytes: 49e6 }]
        : [{ kind: "months", what: "the game, month by month", bytes: 131e6 }, { kind: "capture", what: "cell-2001-03-26", bytes: 44e6 }, { kind: "capture", what: "portal-2001-04-02", bytes: 51e6 }];
      return { month: m, data_files: m.era === "eor" ? "End of Retail" : "Infiltration", dats: m.era === "eor" ? "C:\\Turbine\\Asheron's Call" : null, downloads,
        bytes: downloads.reduce((sum, d) => sum + d.bytes, 0), disk: 14e8, free: 213e9, fits: true };
    },
    create_month_host: ({ settings, month, world }) => {
      const id = handlers.create_host({ settings: { ...settings, era: [...months, firstUpdate].find((m) => m.id === month).era } });
      makeMonth(hostBy(id), month);
      const own = components.find((c) => c.product === "lyceum").worlds.find((w) => w.path === world);
      if (own) hostBy(id).world_release.made_of = { world, title: own.title ?? own.key };
      return id;
    },
    host_moves: ({ id }) => {
      const named = hostBy(id).world_release?.named ?? months[months.length - 1];
      return { on: months.find((m) => m.id === named.id), to: months.filter((m) => m.written && m.date > named.date), characters: true, why: null };
    },
    move_host_month: ({ id, month }) => makeMonth(hostBy(id), month),
    remake_host_month: ({ id }) => { const { made_of, month } = hostBy(id).world_release; makeMonth(hostBy(id), month); hostBy(id).world_release.made_of = made_of; },
    // An ACE server, made up. `#server=ace-clean`: one with nothing to say yes to.
    choose_ace: ({ what }) => (what === "folder" ? "C:\\ACE\\Server" : what === "settings" ? "C:\\ACE\\Server\\Config.js" : `D:\\backup\\ace_${{ accounts: "auth", characters: "shard", world: "world" }[what]}.sql`),
    check_ace: ({ from }) => {
      if (window.demoAceChecking) { aceChecking = { step: "reading-characters", what: null, done: 212e6, total: 590e6 }; return new Promise((done, stop) => { aceStop = () => { aceChecking = null; stop("Stopped."); }; }); }
      if (/nothing/i.test(from.folder ?? "")) throw `There is no Config.js in ${from.folder}. Choose the folder your ACE server runs from.`;
      const files = from.by === "files";
      const config = !files || !!from.settings;
      return {
        counts: { accounts: 1204, characters: 3871, items: 412906, houses: 388, allegiances: 57, deleted_characters: 212 },
        world: window.demoAceOffline ? { release: "ACE-World v0.9.281", changes: null, changes_unknown: "that release couldn't be downloaded" } : { release: "ACE-World v0.9.281", changes: 143, changes_unknown: null },
        settings: config ? [["xp_modifier", 2.5, 1], ["luminance_modifier", 2, 1], ["quest_mindelta_rate", 0.5, 1], ["player_receive_immediate_save", true, false]].map(([name, value, d]) => ({ name, value, default: d })) : [],
        new_defaults: config ? [{ name: "chess_enabled", value: false, default: true }] : [],
        stays_behind: { mods: files ? null : ["Bank", "AutoLoot"], mods_sought: null, tables: [{ name: "custom_votes", rows: 812 }], other: [] },
        needs: window.demoAceClean ? [] : [
          { kind: "house", what: "1 house isn't in your world", then: "Tamsin loses it", who: "Tamsin" },
          { kind: "character-name", what: "Two characters are named Strauß", then: "The later one is renamed", was: "Strauß", is: "Strauß II" },
          { kind: "account-name", what: "Two accounts are named zoe", then: "The later one is renamed", was: "zoe", is: "zoe-2" }],
        warnings: ["ACE is running, so the last minutes of play may be missing"], loose_ends: ["37 items belong to nobody and are left out"],
        port: config ? 9000 : null, world_name: config ? "Frostfell" : null, folder: null, text: "ACE-World v0.9.281\n",
      };
    },
    cancel_ace_check: () => aceStop?.(),
    import_ace: ({ settings }) => {
      aceFailed = null;
      const id = handlers.create_host({ settings });
      Object.assign(hostBy(id), { busy: "Importing from ACE...", making: { step: "reading-characters", what: null, done: 212e6, total: 590e6 } });
      return id;
    },
    // The world being imported is ready, or couldn't be made.
    demo_ace_made: ({ id }) => { const h = hostBy(id); Object.assign(h, { busy: null, making: null, prepared: true, message: "Imported from your ACE server.", world_release: { name: "End of Retail", layer: null, release: null, from_ace: "ACE-World v0.9.281", notes: "", offered: null, offered_notes: "", pending: null, undo: null, movable: null, movable_notes: "", moved_from: null, message: null, checked: null, releases_from: null } }); },
    demo_ace_failed: ({ id, why }) => { hosts.splice(hosts.indexOf(hostBy(id)), 1); aceFailed = { id, why }; },
    save_ace_report: () => {},
    cancel_host_month: ({ id }) => { if (hostBy(id).busy.startsWith("Importing")) return handlers.demo_ace_failed({ id, why: null }); Object.assign(hostBy(id), { busy: null, making: null, message: "Stopped." }); },
    // The month being made is ready.
    demo_month_made: ({ id }) => { const h = hostBy(id); Object.assign(h, { busy: null, making: null, prepared: true, message: `This world plays ${h.world_release.named.title}.` }); },
    // A Yalain world, kept as an Empyrean one: its settings are the hosted world's own.
    create_yalain_host: ({ settings }) => {
      const id = handlers.create_host({ settings });
      const h = hostBy(id);
      const c = components.find((x) => x.product === "yalain");
      Object.assign(h, { game: "auberean", backups: null, version: c.installed?.version ?? "0.1.0", checkout: !!c.checkout, plays: { database: "era", pack: "", published: null, base: { era: "eor", version: "v0.21.0" } },
        // It follows the world database's releases, and a newer one is out.
        world_release: { name: "World database", layer: null, release: "v0.21.0", notes: "", offered: "v0.22.0", offered_notes: "- The Deru Tree opens.", pending: null, undo: null,
          movable: null, movable_notes: "", moved_from: null, message: "World database v0.22.0 is out.", checked: null, releases_from: null } });
      return id;
    },
    save_yalain_host: ({ id, settings }) => {
      const h = hostBy(id);
      h.settings = { ...h.settings, ...settings };
      h.message = h.status.phase === "running" ? "Saved. Restart the world to use the new settings." : "Saved.";
    },
    save_host: ({ id, settings }) => {
      const h = hostBy(id);
      // As the backend: the game data is the kind the era plays, and a published world keeps its
      // era and game data.
      const needs = eras.find((e) => e.name === settings.era)?.needs ?? "modern";
      if (h.plays.dat_overlay && (settings.era !== h.settings.era || settings.dats !== h.settings.dats)) { h.message = "The Lyceum world this world plays was built for its era and game data, so those stay as they are."; return; }
      if (settings.federation?.enabled && !h.plays.network_key) { h.message = "Save the world's key before linking it to the Dereth Network."; return; }
      if (!state.dat_sets.some((s) => s.path === settings.dats && s.kind === needs)) { h.message = settings.era === "launch" ? "Launch (1999) is drawn from the Infiltration data files (February 2005) or the AC1999 ones: choose a folder holding either, which the Library offers." : needs === "classic" ? `${eras.find((e) => e.name === settings.era)?.label} is drawn from the Infiltration data files (February 2005): choose a folder whose portal.dat and cell.dat are those, which the Library offers.` : "End of Retail plays the Modern data files (client_portal.dat and the rest): choose those for it."; return; }
      if (settings.era !== h.settings.era && h.plays.database === "era") {
        h.plays.pack = { infiltration: "world.pack.infiltration", launch: "world.pack.launch" }[settings.era] ?? "world.pack";
        h.plays.base = h.plays.era_bases.find((b) => b.era === settings.era) ?? null;
        h.prepared = !!h.plays.base;
      }
      // A published Lyceum world sends its data to Dereth players.
      if (h.plays.published) settings = { ...settings, patching: { ...settings.patching, enabled: true } };
      h.settings = settings;
      h.message = h.status.phase === "running" ? "Saved. Restart the world to use the new settings." : "Saved.";
    },
    // As the backend: a key of the shape Empyrean reads is kept, and never sent back.
    save_host_key: ({ id, key }) => {
      const k = String(key ?? "").trim();
      if (!k) throw "Paste the world's key from the Dereth Network first.";
      if (!/^drth_[A-Za-z0-9_-]{43}$/.test(k)) throw "That is not a Dereth Network key. Paste the whole key the network gave you: it starts with drth_ and is 48 characters long.";
      hostBy(id).plays.network_key = true;
    },
    prepare_host: ({ id }) => {
      const h = hostBy(id);
      h.prepared = true;
      if (h.game === "auberean") { h.message = "The world database is ready."; return; }
      h.plays.base = BASES[h.settings.era];
      h.plays.era_bases = [...h.plays.era_bases.filter((b) => b.era !== h.settings.era), h.plays.base];
      h.message = "The world database is ready.";
    },
    start_host: ({ id }) => {
      const h = hostBy(id);
      h.message = null;
      if (h.game === "auberean") {
        // Yalain counts no players for the launcher.
        h.status = { phase: "running", players: null, started: Math.floor(Date.now() / 1000) - 1260 };
        h.logs.push("yalain: start areas and starting skills read areas=5 races=5", "yalain: the level table read levels=150", `yalain: listening on 0.0.0.0:${h.settings.port}/${h.settings.port + 1} (login) and 0.0.0.0:${h.settings.port + 2}/${h.settings.port + 3} (world)`, `yalain::friends: friends service listening on TCP 0.0.0.0:${h.settings.port}`, "yalain_world::login: logged in account=player", "yalain_world::world: in the world");
        return;
      }
      h.status = { phase: "running", players: 2, started: Math.floor(Date.now() / 1000) - 3840 };
      h.logs.push("Empyrean 0.3.3 starting.", "Loaded 7,421 landblocks.", "World ready: My world on port 9000.", "Login: player Aerbax entered the world.", "Login: player Kazin entered the world.");
    },
    stop_host: ({ id }) => { const h = hostBy(id); h.status = { phase: "stopped", players: null, started: null }; h.logs.push("Saving characters...", "World saved and stopped."); },
    open_host_config: () => {},
    // A week of them, and the demo's stand-ins for making one and restoring one.
    demo_backups: ({ id }) => {
      const at = new Date(); at.setHours(4, 0, 0, 0);
      hostBy(id).backups = [0, 1, 2, 3, 4, 5, 6].map((d) => ({ id: `daily-${d}`, at: Math.floor(at / 1000) - d * 86400, bytes: 212e6 - d * 2e6, before_restore: false }));
    },
    restore_host_backup: ({ id }) => {
      const h = hostBy(id);
      const at = Math.floor(Date.now() / 1000);
      h.backups.unshift({ id: `before-restore-${at}`, at, bytes: 212e6, before_restore: true });
      h.message = "Restored the backup.";
    },
    host_command: ({ id, line }) => {
      const h = hostBy(id);
      if (line === "backup-world") {
        const at = Math.floor(Date.now() / 1000);
        setTimeout(() => h.backups.unshift({ id: `daily-${at}`, at, bytes: 212e6, before_restore: false }), 1500);
      }
      if (h.status.phase !== "running") throw "Start the world first.";
      const said = line.startsWith("pop") ? ["Current world population: 2"] : line === "save-world" ? ["Saving 2 players and 41 landblocks...", "Saved."] : ["Done."];
      h.logs.push(`> ${line.replace(/^(accountcreate \S+) \S+/, "$1 ***")}`, ...said);
    },
    reveal_host: () => {},
    scan_local_worlds: ({ force }) => { if (force) looked = true; },
    start_local_world: ({ key }) => { const w = localBy(key); Object.assign(w, { running: true, ours: true, state: "online", players: 0, version: "0.3.3", started: Math.floor(Date.now() / 1000), manager: { kind: "launcher" }, logs: ["Empyrean 0.3.3 starting.", "World ready: Lakeside on port 9010."] }); },
    stop_local_world: ({ key, now }) => {
      const w = localBy(key);
      // A service the launcher may control is stopped by its service manager; any other world
      // with a channel is asked over it.
      if (w.control?.can_control && !w.ours) { w.stopping = true; w.logs.push("Shutting down..."); return; }
      if (w.channel && !w.ours) { w.stopping = true; w.logs.push("> exit", "Shutting down..."); return; }
      if (!w.ours) throw "The launcher did not start this world, so it leaves it alone. Stop it where it was started.";
      if (w.stopping && now) Object.assign(w, { running: false, ours: false, stopping: false, state: "offline", manager: null }); else w.stopping = true;
    },
    local_command: ({ key, line }) => { const w = localBy(key); if (!w.ours && !w.channel) throw "This world takes no commands from here."; w.logs.push(`> ${line}`, line === "save-world" ? "Saved." : "Done."); },
    allow_service_control: ({ key }) => { const w = localBy(key); w.control = { can_control: true, can_grant: false, start_command: null, stop_command: null }; },
    check_from_outside: ({ port }) => { sharing.outside[port] = { checking: false, outcome: { kind: "answered", address: "203.0.113.7", port, reached: true, world: { name: "My world", players: 2 } } }; },
    take_join: () => { const j = join; join = null; return j; },
    forget_local_world: ({ key }) => { local.splice(local.findIndex((w) => w.key === key), 1); },
    reveal_local_world: () => {},
    open_local_world: () => "custom-1",
    check_sharing: () => { sharing = { lan: "192.168.1.20", router: true, public: "203.0.113.7", shared_address: false, forwards: [[9000, null]], checking: false, outside: sharing.outside ?? {} }; },
    choose_lyceum_parent: () => "D:\\Worlds",
    fetch_dereth: () => { derethHere = { version: "v0.3.0", world: "C:\\Users\\you\\AppData\\Local\\Dereth\\library\\worlds\\releases\\empyrean-world-v0.3.0-0123456789\\world.toml" }; return "Dereth v0.3.0 is downloaded."; },
    dereth_months: () => { const all = handlers.world_months({}); return { ...all, open: null }; },
    new_lyceum_world: ({ name, era, month, sample }) => { if (sample) month = months.at(-1).id; const c = components.find((c) => c.product === "lyceum"); c.worlds.unshift(lyWorld(`C:\\Users\\you\\Documents\\Lyceum\\${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}\\world.toml`, true, month ? { title: name, saved: null, months: true, content: true, starts: month, begins: `Dereth, ${months.find((m) => m.id === month).when}` } : era === "months" ? { title: name, era: "launch", saved: null, months: true, content: true, land: false, made_from: "v0.3.0" } : { era, content: era === "newdereth", saved: Math.floor(Date.now() / 1000), facts: {} })); message = { kind: "info", text: "The app opens Lyceum here." }; },
    open_host_folder: () => {},
    remove_host: ({ id }) => { hosts.splice(hosts.findIndex((h) => h.id === id), 1); },
    set_host_service: ({ id, enabled }) => { const h = hostBy(id); h.service = enabled; h.message = enabled ? "Runs in the background from now on." : "Runs only while the launcher is open from now on."; },
    export_host_logs: () => {},
    publish_host_world: ({ id, world }) => {
      const h = hostBy(id);
      if (h.game === "auberean") {
        // An Athenaeum world: each publish of the same world is the next version.
        const source = `${world ?? "C:\\Users\\you\\Documents\\Athenaeum\\frontier-camp"}\\world.toml`.replace(/\\world\.toml\\world\.toml$/, "\\world.toml");
        const key = source.split("\\").slice(-2, -1)[0];
        const revision = h.publication?.key === key ? h.publication.revision + 1 : 1;
        h.publication = { source, key, packs: [`fill-${key}`], build: "0123456789abcdef", revision, sources: "fedcba", base: null };
        h.unpublished_changes = false;
        h.plays = { ...h.plays, database: "athenaeum", pack: `${h.folder}\\published\\snapshot-${revision - 1}\\world`, published: Math.floor(Date.now() / 1000) - 3600 };
        h.prepared = true;
        h.message = null;
        return;
      }
      const source = world ?? "C:\\Users\\you\\Documents\\Lyceum\\holtburg-hills\\world.toml";
      const key = source.split("\\").slice(-2, -1)[0];
      // As the backend: each publish of the same Lyceum world is the next version.
      const revision = h.publication?.key === key ? h.publication.revision + 1 : 3;
      h.publication = { source, key, packs: ["holtburg"], build: "0123456789abcdef", revision, sources: "fedcba", base: "ACE-World-Database-v0.9.295.sql" };
      h.unpublished_changes = false;
      h.plays.base = BASES[h.settings.era];
      h.plays = { ...h.plays, database: "lyceum", pack: `${h.folder}\\published\\snapshot-0\\world.pack`, dat_overlay: `${h.folder}\\published\\snapshot-0\\overlay`, published: Math.floor(Date.now() / 1000) - 2 * 86400 };
      // As the backend: publishing turns patching on.
      h.settings.patching = { ...h.settings.patching, enabled: true };
      h.prepared = true;
      h.message = null;
    },
    unpublish_host_world: ({ id }) => {
      const h = hostBy(id);
      if (h.game === "auberean") {
        h.publication = null;
        h.plays = { ...h.plays, database: "era", pack: "", published: null };
        h.unpublished_changes = null;
        h.message = null;
        return;
      }
      h.publication = null;
      h.plays = { ...h.plays, database: "era", pack: "world.pack", dat_overlay: null, published: null, base: BASES[h.settings.era] };
      h.unpublished_changes = null;
      h.message = null;
    },
    open_host_world: ({ id }) => (hostBy(id)?.game === "auberean" ? "shardfall" : "eulmore"),
    set_host_automatic_updates: ({ id, on }) => { hostBy(id).automatic_updates = on; },
    // `latest`: the demo's check finds nothing newer.
    check_host_update: ({ id, latest }) => {
      const h = hostBy(id);
      h.update = latest ? { latest: h.version, message: `Empyrean ${h.version} is the newest.`, pending: false, rollback: false }
        : { version: "0.4.0", notes: "Housing and allegiance houses.\n\nThe databases gain two tables, which the update adds.", message: "Empyrean 0.4.0 is out. Read what changed, then update.", pending: false, rollback: false };
    },
    // The demo's stand-in for saving the published Lyceum world in Lyceum.
    demo_saved: ({ id }) => { hostBy(id).unpublished_changes = true; },
    // The demo's stand-in for the hub listing a world.
    demo_list: ({ id }) => { const h = hostBy(id); h.listed = true; h.federation_slug = "my-world"; h.settings.federation = { enabled: true, slug: "my-world" }; },
    cancel_host_update: ({ id }) => { const h = hostBy(id); h.update.pending = false; h.update.message = "Update canceled."; },
    approve_host_update: ({ id }) => { const h = hostBy(id); h.update.pending = true; h.update.message = `Empyrean ${h.update.version} is downloaded. It goes in the next time this world stops or starts.`; },
    rollback_host_update: ({ id }) => { hostBy(id).update = { message: "Back on Empyrean 0.3.3, with the databases as they were before the update." }; },
    take_world_update: ({ id, release }) => { const w = hostBy(id).world_release; if (w) { w.offered = null; w.pending = release; w.message = `${w.name} ${release} is downloaded. It goes in the next time this world stops or starts.`; } },
    cancel_world_update: ({ id }) => { const w = hostBy(id).world_release; if (w) { w.offered = w.pending; w.pending = null; w.message = "World update canceled."; } },
    undo_world_update: ({ id }) => { const w = hostBy(id).world_release; if (!w) return; if (!w.undo && w.moved_from) { w.movable = w.release; w.release = null; w.layer = null; w.message = `Back on ${w.moved_from}.`; w.moved_from = null; return; } w.release = w.undo; w.undo = null; w.message = `Back on ${w.release}.`; },
    move_world: ({ id }) => { const w = hostBy(id).world_release; if (w?.movable) { w.moved_from = "ACE's world database"; w.release = w.movable; w.movable = null; w.message = `Moved the world to ${w.name} ${w.release}.`; } },
    check_components: () => {
      for (const c of components) { const r = RELEASES[c.product]; c.latest = r.version; c.latest_notes = r.notes; c.latest_size = r.size; c.offer = offerOf(c); }
    },
    get_component: ({ product }) => {
      const c = components.find((c) => c.product === product);
      const r = RELEASES[product];
      c.latest = r.version;
      // Each download is in the launcher's data folder, by its version.
      c.installed = { version: r.version, notes: r.notes, executable: `C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\components\\${product}\\${r.version}\\${product}.exe` };
      c.message = `${product[0].toUpperCase()}${product.slice(1)} ${r.version} is ready.`;
      c.offer = offerOf(c);
      if (product === "lyceum") {
        // Two in Lyceum's folder, one made with an older Lyceum, which Upgrade brings up to date;
        // and the sample, opened from a checkout.
        c.worlds = [
          lyWorld("C:\\Users\\you\\Documents\\Lyceum\\holtburg-hills\\world.toml", true, { facts: { terrain: 4, statics: 23, buildings: 2, dungeons: 1, rooms: 14, spawns: 6, weenies: 3, textures: 1, models: 0 } }),
          lyWorld("C:\\Users\\you\\Documents\\Lyceum\\arwic-markets\\world.toml", true, { outdated: true, era: "infiltration", facts: { terrain: 0, statics: 0 } }),
          lyWorld("C:\\code\\dereth\\lyceum\\sample\\world.toml", false, { key: "sample-world", facts: { terrain: 1, statics: 6, spawns: 1, weenies: 1, textures: 1 } }),
        ];
      }
    },
    remove_component: ({ product }) => { const c = components.find((c) => c.product === product); c.installed = null; c.offer = offerOf(c); c.message = product === "auberean" ? "Removed Auberean." : `Removed ${product[0].toUpperCase()}${product.slice(1)}. Your worlds are kept.`; },
    open_lyceum: ({ world }) => { if (world) lyChanged.add(world); message = { kind: "info", text: "The app opens Lyceum here." }; },
    open_worlds_folder: () => {},
    choose_lyceum_world: () => {},
    upgrade_lyceum_world: ({ world }) => { const c = components.find((c) => c.product === "lyceum"); c.worlds.find((w) => w.path === world).outdated = false; c.message = "2 source file(s) upgraded; world.lock is unchanged."; },
    fetch_world_repository: ({ name }) => { const c = components.find((c) => c.product === "lyceum"); const path = `${c.home}\\${name}\\world.toml`; c.worlds.unshift(lyWorld(path, true, { era: "newdereth", content: true, fetched: "v0.1.0" })); return path; },
    update_world_repository: ({ world, overwrite }) => {
      if (lyChanged.has(world) && !overwrite) return { kind: "changed" };
      lyChanged.delete(world);
      return { kind: "done", said: `${world.split("\\").slice(-2, -1)[0]} is up to date.` };
    },
    delete_lyceum_world: ({ world }) => { const c = components.find((c) => c.product === "lyceum"); c.worlds = c.worlds.filter((w) => w.path !== world); },
    export_lyceum_world: ({ world, target }) => {
      const c = components.find((c) => c.product === "lyceum");
      const name = world.split("\\").slice(-2, -1)[0];
      const server = { empyrean: "Empyrean", ace: "ACE", gdle: "GDLE" }[target];
      c.message = `Exported ${name} for ${server} to C:\\Users\\you\\Documents\\${name}-${target}.`;
      c.error = false;
    },
    // Auberean's realm: the install, as the backend checks it, and the world on this computer.
    choose_auberean_install: () => { const f = ac2Find(); addFind(f); return f; },
    // Shardfall serves its friends service; the others do not.
    new_athenaeum_world: ({ name, parent }) => {
      const where = parent ?? auberean.home;
      auberean.worlds.unshift({ path: `${where}\\${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`, home: where === auberean.home, saved: Math.floor(Date.now() / 1000), facts: { rows: {}, removed: 0, problems: 0 } });
    },
    choose_athenaeum_parent: () => "D:\\Builds",
    delete_athenaeum_world: ({ world }) => { auberean.worlds = auberean.worlds.filter((w) => w.path !== world); },
    export_athenaeum_world: ({ world }) => { auberean.error = false; auberean.message = `Exported ${world.split(/[\\/]/).pop()} for Yalain, over the world database v0.23.0, to D:\\Exports.`; },
    open_athenaeum: () => { message = { kind: "info", text: "The app opens Athenaeum here." }; },
    choose_athenaeum_world: () => {},
    open_athenaeum_folder: () => {},
    // As the backend's art packs: Dereth's own source lists two, nothing is installed at first,
    // and an install lands at the top of the stack.
    ...artDemo(),
    sessions_now: demoSessionsNow,
    forget_last_seen: () => {},
    session_ask: ({ key, ask }) => { if (ask === "front") return; const x = demoSessions.find((q) => q.key === key); if (ask === "quit") demoSessions.splice(demoSessions.indexOf(x), 1); else Object.assign(x, { detached: ask === "detach", watching: ask === "watch" }); },
    session_say: ({ keys, text }) => { for (const key of keys) (demoChat[key] ??= []).push([2, text.startsWith("/") || text.startsWith("@") ? text : `You say, "${text}"`]); },
    session_chat: ({ key }) => demoChat[key] ?? [],
    snapshot: () => ({
      sessions: demoSessionsNow(),
      hosts, components, local: looked ? local : [], sharing, join_waiting: !!join, worlds: allWorlds(), list_state: "loaded", list_error: null, list_fetched_at: Math.floor(Date.now() / 1000) - 3600, eras, classic_pairs, features,
      state: structuredClone(state), dereth, auberean, running: [], job, message,
      vault_name: "Windows Credential Manager", platform, library_dir: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library",
      update: { kind: "none" }, version: "0.1.0", shortcut: platform !== "macos", development,
      interface: { chosen: chosenInterface, offers: interfaceOffers },
      plugins: pluginsView(),
      art: artView(),
      art_progress: null,
      ac2_look: structuredClone(ac2Look),
      newdereth: newDerethView(),
      new_dereth: true,
      dereth_here: derethHere,
      ace: { checking: aceChecking, failed: aceFailed },
      downloads: { offers: OFFERS.map((o) => ({ ...o, held: [...state.dat_sets, ...(state.auberean?.dat_sets ?? [])].some((s) => s.path.endsWith(`library\\${o.id}`)) })), retail: RETAIL_OFFER, status: download && { ...download }, guide: "https://www.accpp.net/manual-installation" },
      retail_fixes: state.retail && platform === "windows"
        ? { hosted: state.retail.client_id === "acclient-6096", fixes: RETAIL_FIXES.map((f) => ({ ...f, on: retailFixes[f.name] ?? f.on })) }
        : null,
    }),
    set_retail_fix: ({ name, on }) => { retailFixes[name] = on; },
    retail_frees: () => (state.retail?.downloaded ? RETAIL_OFFER.size : null),
    get_dats: ({ id }) => { getDats(id); },
    build_newdereth: () => {
      // `#library=newdereth-refused`: the newest release needs a newer land than this launcher builds.
      if (window.demoNewDerethRefused) {
        newDerethFailed = "New Dereth's newest release needs a newer land (format 2) than this launcher builds (format 1). Update Dereth. Everything it said is in C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\newdereth-build.log.";
        throw newDerethFailed;
      }
      newDerethFailed = null;
      newDerethBuilt = { generation: 1002, converter: "0123456789abcdef", overlay: "C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\newdereth\\overlay" };
      return "Built the New Dereth data set, generation 1002.";
    },
    cancel_get_dats: () => { if (download) download.stage = "cancelled"; },
    cancel_job: () => { job = null; },
    clear_get_dats: () => { if (download && ["done", "failed", "cancelled"].includes(download.stage)) download = null; },
    refresh: () => {},
    // As the backend: the updates the setting lets apply are applied, and the rest are told.
    refresh_plugins: () => {
      const lines = [];
      for (const p of pluginsState.installed) {
        const u = pending(p);
        if (u?.automatic) lines.push(`Updated ${installFrom(p.source, p.id).name} to ${u.to}.`);
      }
      const waiting = pluginsState.installed.filter(pending).length;
      if (waiting) lines.push(`${waiting} plugin update${waiting === 1 ? " is" : "s are"} waiting.`);
      return lines.join("\n");
    },
    add_plugin_source: ({ url }) => {
      url = url.trim();
      if (!/^https:\/\/[^/\s]+/i.test(url)) throw `${url} is not an https:// address`;
      if (sourceOf(url)) throw `${url} is already a source`;
      pluginSources.push({ url, name: new URL(url).host, error: null, skipped: [], entries: [listed("org.example.hello", "Hello", "0.1.0", "Says hello in a small window and on /hello.")] });
      return `Added ${new URL(url).host}: 1 plugin.`;
    },
    remove_plugin_source: ({ url }) => {
      if (url === FIRST_PARTY) throw "Dereth's own source cannot be removed";
      pluginSources.splice(pluginSources.findIndex((s) => s.url === url), 1);
    },
    install_plugin: ({ source, id }) => { const e = installFrom(source, id); return `Installed ${e.name} ${e.version}.`; },
    update_plugin: ({ id }) => { const p = pluginsState.installed.find((x) => x.id === id); const e = installFrom(p.source, id); return `Updated ${e.name} to ${e.version}.`; },
    import_plugin_files: () => "Hunting profiles: copied 12 files; 3 files already up to date.",
    remove_plugin: ({ id }) => { pluginsState.installed = pluginsState.installed.filter((p) => p.id !== id); },
    set_plugin_updates: ({ setting }) => { pluginsState.auto_update = setting; },
    // The system's folder picker, standing in: each time the next of the folders it offers.
    pick_plugin_folder: () => pickable[picks++ % pickable.length].folder,
    // As the backend: a plugin's own folder or a plugin repository is added, anything else refused.
    add_plugin_folder: ({ folder }) => {
      if (pluginFolders.some((f) => f.listed === folder)) throw "That folder is on the list already.";
      const found = pickable.find((f) => f.folder === folder)?.plugins ?? [];
      if (!found.length) throw "That folder has no plugin.toml, and neither do the folders in it.";
      pluginFolders.push({ listed: folder, plugins: structuredClone(found) });
      return `Added ${found.length} plugin${found.length === 1 ? "" : "s"} from ${folder}.`;
    },
    remove_plugin_folder: ({ folder }) => { pluginFolders.splice(pluginFolders.findIndex((f) => f.listed === folder), 1); },
    // As the backend, with the folder chosen standing in for the dialog: the name needs a letter
    // first, a repository is owner/repo. The first plugin made goes in a new repository named
    // after it; each one after is added to that repository, as if the player chose it again.
    create_plugin: ({ name, github }) => {
      const folder = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
      if (/["\\]/.test(name)) throw "A plugin's name can't have quotes or backslashes.";
      if (!/^[a-z]/.test(folder)) throw "Start the name with a letter.";
      if (github && !/^[^/]+\/[^/]+$/.test(github)) throw "Give the GitHub repository as username/repo.";
      // As the backend, the repository goes on the folders on this computer.
      const made = (repo) => {
        let listed = pluginFolders.find((f) => f.listed === repo.folder);
        if (!listed) pluginFolders.push(listed = { listed: repo.folder, plugins: [] });
        listed.plugins.push(localPlugin(`${repo.folder}\\${folder}`, `example.${folder}`, name, "0.1.0", "Says hi"));
      };
      if (!madeRepo) {
        madeRepo = { folder: `C:\\Users\\you\\Documents\\${folder}`, plugins: [folder] };
        made(madeRepo);
        return { folder: madeRepo.folder, plugin: folder, said: `Added ${folder}/ to plugin repository at ${madeRepo.folder}.` };
      }
      if (madeRepo.plugins.includes(folder)) throw `The repository has a ${folder} folder already. Give the plugin another name.`;
      madeRepo.plugins.push(folder);
      made(madeRepo);
      return { folder: madeRepo.folder, plugin: folder, said: `Added ${folder}/ to plugin repository at ${madeRepo.folder}.` };
    },
    open_plugin_folder: () => {},
    world_view: ({ slug }) => {
      const w = allWorlds().find((x) => x.slug === slug);
      if (!w) throw "That world is no longer listed.";
      // An Asheron's Call 2 world is played with that game's clients, which the realm's view says.
      if (w.game === "auberean") {
        return { world: w, clients: [], dat_sets: [], classic_sets: [], requires: "modern", default_client: state.world_prefs[slug]?.client ?? null, offers_private_copy: false, copies_retail: false,
          accounts: state.accounts.filter((a) => a.world_slug === slug), prefs: state.world_prefs[slug] ?? {}, live: null };
      }
      const retailCanPlay = !["launch", "newdereth"].includes(w.era) && !(w.month && w.month.date < "2014-05");
      const clients = [dereth, platform === "windows" && retailCanPlay ? state.retail : null].filter(Boolean).map((i) => ({ kind: i.kind, install: i, accepted: accepts(w, i), runnable: true }));
      const last = state.world_prefs[slug]?.client;
      return {
        world: w, clients, retail_can_play: retailCanPlay, dat_sets: setsFor(w),
        classic_sets: state.dat_sets.filter((s) => s.kind === "classic" && (s.files.find((f) => f.role === "portal")?.iterations < 2000) === (w.era === "launch")),
        requires: eras.find((e) => e.name === w.era)?.needs ?? "modern",
        default_client: (last && clients.some((c) => c.kind === last) ? last : (clients.find((c) => c.accepted) ?? clients[0])?.kind) ?? null,
        offers_private_copy: needsPrivate(w) && !w.dats.custom && !state.dat_sets.some((s) => s.origin.kind === "world" && s.origin.slug === slug),
        copies_retail: needsPrivate(w) && !w.dats.custom && !state.retail_copies?.[slug],
        accounts: state.accounts.filter((a) => a.world_slug === slug), prefs: state.world_prefs[slug] ?? {},
        live: null,
      };
    },
    has_password: ({ slug, username }) => vault.has(`${slug}/${username}`),
    kept_password: ({ slug, username }) => vault.get(`${slug}/${username}`) ?? null,
    launch: ({ choice }) => {
      const key = `${choice.world_slug}/${choice.account}`;
      const password = choice.password || vault.get(key);
      if (!password) return { kind: "need_password", message: `Enter the password for ${choice.account}.` };
      if (choice.remember) vault.set(key, password); else vault.delete(key);
      if (!state.accounts.some((a) => a.world_slug === choice.world_slug && a.username === choice.account)) state.accounts.push({ world_slug: choice.world_slug, username: choice.account, remember: true, created_by_launcher: false });
      state.world_prefs[choice.world_slug] = { account: choice.account, client: choice.client, dat_set_id: choice.dat_set_id, last_played: Math.floor(Date.now() / 1000) };
      const same = (r) => r.world_slug === choice.world_slug && r.account === choice.account && r.client === choice.client && (r.dat_set_id ?? null) === (choice.dat_set_id ?? null);
      state.recent = [{ world_slug: choice.world_slug, account: choice.account, client: choice.client, dat_set_id: choice.dat_set_id, last_played: Math.floor(Date.now() / 1000) }, ...state.recent.filter((r) => !same(r))].slice(0, 5);
      return { kind: "launched", world: choice.world_slug, account: choice.account };
    },
    // `game` auberean reads the folder for Auberean's realm: the install with its client, or (once
    // the library has it) the 2005 one's data files.
    pick_folder: ({ game } = {}) => (game === "auberean"
      ? (state.auberean?.dat_sets ?? []).some((d) => d.path === AC2_DIR) ? ac2Find("D:\\Games\\AC2 August 2005", AC2_2005, false) : ac2Find()
      : {
      folder: "C:\\Turbine\\Asheron's Call",
      retail: state.retail ?? inst("retail", "retail", "acclient-6096", "00.00.11.6096", "2015-06-12", "C:\\Turbine\\Asheron's Call"),
      dats: { id: "d9", kind: "modern", path: "C:\\Turbine\\Asheron's Call", origin: { kind: "unassigned" }, files: files(EOR, true), created_by_launcher: false },
      classic: { id: "c9", kind: "classic", path: "C:\\Turbine\\Asheron's Call", origin: { kind: "unassigned" }, files: classicFiles(true), created_by_launcher: false },
      error: null,
    }),
    add_folder: ({ find }) => addFind(find),
    set_default_set: ({ id }) => {
      const sets = setsWith(id);
      const kind = sets.find((s) => s.id === id)?.kind;
      for (const s of sets) {
        if (s.kind === kind && s.origin.kind === "shared") s.origin = { kind: "unassigned" };
        if (s.id === id) s.origin = { kind: "shared" };
      }
      ac2Sync();
    },
    add_custom_dats: () => false,
    create_private_copy: ({ slug }) => {
      job = { what: `Copying data files for ${slug}`, done: 0, total: 1400 };
      const t = setInterval(() => {
        job.done += 140;
        if (job.done >= job.total) {
          clearInterval(t);
          job = null;
          state.dat_sets.push({ id: `p-${slug}`, kind: "modern", path: `C:\\Users\\you\\AppData\\Local\\Dereth\\launcher\\library\\datsets\\p-${slug}`, origin: { kind: "world", slug }, files: files(EOR, false), created_by_launcher: true });
        }
      }, 300);
    },
    reset_set: () => {},
    delete_set: ({ id }) => {
      state.dat_sets = state.dat_sets.filter((s) => s.id !== id);
      if (state.auberean) state.auberean.dat_sets = (state.auberean.dat_sets ?? []).filter((s) => s.id !== id);
      ac2Sync();
    },
    forget_retail: ({ game, delete: confirmed } = {}) => {
      if (game !== "auberean" && state.retail?.downloaded && !confirmed) throw "Deleting the downloaded retail client needs your confirmation.";
      if (game === "auberean") { if (state.auberean) state.auberean.retail = null; ac2Sync(); } else state.retail = null;
    },
    verify_retail: ({ game } = {}) => {
      const total = game === "auberean" ? 264 : 205;
      const r = game === "auberean" ? state.auberean?.retail : state.retail;
      if (r) r.manifest_result = { total, matched: total, differing: [], missing: [] };
      message = { text: `${total} of ${total} files match`, error: false };
    },
    save_favourite: ({ favourite }) => { state.favourites.push({ ...favourite, id: `f${Date.now()}` }); },
    remove_favourite: ({ id }) => { state.favourites = state.favourites.filter((f) => f.id !== id); },
    set_world_favorite: ({ slug, favorite }) => {
      state.favorite_worlds = (state.favorite_worlds ?? []).filter((s) => s !== slug);
      if (favorite) state.favorite_worlds.push(slug);
    },
    forget_account: ({ slug, username }) => { state.accounts = state.accounts.filter((a) => !(a.world_slug === slug && a.username === username)); vault.delete(`${slug}/${username}`); },
    set_remember: ({ slug, username, remember }) => { const a = state.accounts.find((x) => x.world_slug === slug && x.username === username); if (a) a.remember = remember; if (!remember) vault.delete(`${slug}/${username}`); },
    forget_all_passwords: () => { vault.clear(); state.accounts.forEach((a) => (a.remember = false)); },
    forget_all_accounts: () => { vault.clear(); state.accounts = []; state.favourites = []; state.recent = []; },
    add_custom_world: ({ server: { name, host, port, ruleset, emulator, game, era } }) => {
      if (!host.trim()) throw "Enter the world's host name or address.";
      const p = Number(port);
      if (!(p >= 1 && p <= 65535)) throw "The port must be a number from 1 to 65535.";
      const slug = `custom-${state.custom_worlds.length + 1}`;
      state.custom_worlds.push({ slug, name: name.trim() || host.trim(), host: host.trim(), port: p, ruleset: ruleset ?? null, emulator: emulator ?? "unknown", game: game ?? "dereth", era: (game ?? "dereth") === "dereth" ? era ?? null : null });
      return slug;
    },
    set_custom_world_era: ({ slug, era }) => {
      const c = state.custom_worlds.find((x) => x.slug === slug && (x.game ?? "dereth") === "dereth");
      if (!c) throw "Choose launch, infiltration or end of retail.";
      c.era = era ?? null;
    },
    probe_world: () => {},
    worlds_shown: () => {},
    remove_custom_world: ({ slug }) => { state.custom_worlds = state.custom_worlds.filter((c) => c.slug !== slug); },
    set_interface: ({ name }) => {
      const offer = interfaceOffers.find((o) => o.name.toLowerCase() === String(name).toLowerCase());
      if (!offer) throw `${name} is not an interface the Dereth client has.`;
      chosenInterface = offer.name;
    },
    set_discord_presence: ({ on }) => { state.settings.discord_presence = on; },
    set_update_components: ({ on }) => { state.settings.update_components = on; },
    dismiss_component_update: ({ product }) => { const c = components.find((c) => c.product === product); if (c) c.auto = null; },
    set_realm: ({ realm }) => { state.settings.realm = realm; },
    dismiss_message: () => { message = null; },
    open_url: ({ url }) => { window.open(url, "_blank"); },
    create_desktop_shortcut: () => "C:\\Users\\you\\Desktop\\Dereth.lnk",
    restart_to_update: () => {},
    // No pad moves about the demo page.
    pad_target: () => null,
  };

  // Every command the page sends, in order, for the page's own tests to read.
  window.demoCalls = [];
  window.demoBackend = async (cmd, args = {}) => {
    window.demoCalls.push([cmd, structuredClone(args)]);
    const h = handlers[cmd];
    if (!h) throw `demo: no ${cmd}`;
    return structuredClone(await h(args));
  };
})();
