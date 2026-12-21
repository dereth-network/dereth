//! The Tank sample's windows and profiles against VTank: its meta editor and the meta state set by
//! hand and by key, its hotkeys, its remote control, its Items page (the combat items and the
//! consumables) and Buffs page, and VTank settings profiles' items, consumables and buffs, each
//! run from `dereth/plugins/tank` in a scripted world, as VTank's public documentation and its
//! players' published profiles say VTank has each.

use dereth_plugin_api::Value;
use dereth_plugin_host::PluginFiles;
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{PluginRun, ScriptedObject, SCRIPTED_PLAYER, START_EW, START_NS};

use super::samples;
use super::tank::{held, int, logged, met, tank, tank_in, text, Rule, NEVER, NONE, TANK};
use super::SharedFiles;

dereth_testkit::scenarios! {
    scenario_the_tanks_meta_page_edits_a_metas_rules_and_the_running_meta_follows => the_tanks_meta_page_edits_a_metas_rules_and_the_running_meta_follows ["plugins.samples.the-tanks-meta-page-edits-a-metas-rules-and-the-running-meta-follows"],
    scenario_the_tanks_hotkeys_run_and_pause_it_set_the_attack_height_loot_the_open_container_and_enter_meta_states => the_tanks_hotkeys_run_and_pause_it_set_the_attack_height_loot_the_open_container_and_enter_meta_states ["plugins.samples.the-tanks-hotkeys-run-and-pause-it-set-the-attack-height-loot-the-open-container-and-enter-meta-states"],
    scenario_the_tanks_remote_control_force_buffs_follows_and_switches_corners_and_target_lock => the_tanks_remote_control_force_buffs_follows_and_switches_corners_and_target_lock ["plugins.samples.the-tanks-remote-control-force-buffs-follows-and-switches-corners-and-target-lock"],
    scenario_the_tanks_items_page_keeps_combat_items_and_consumables_from_the_selection => the_tanks_items_page_keeps_combat_items_and_consumables_from_the_selection ["plugins.samples.the-tanks-items-page-keeps-combat-items-and-consumables-from-the-selection"],
    scenario_the_tanks_buffs_page_lists_its_buffs_and_adds_or_leaves_out_one => the_tanks_buffs_page_lists_its_buffs_and_adds_or_leaves_out_one ["plugins.samples.the-tanks-buffs-page-lists-its-buffs-and-adds-or-leaves-out-one"],
    scenario_the_tank_reads_and_writes_a_vtank_profiles_items_consumables_and_buffs => the_tank_reads_and_writes_a_vtank_profiles_items_consumables_and_buffs ["plugins.samples.the-tank-reads-and-writes-a-vtank-profiles-items-consumables-and-buffs"],
    scenario_the_tanks_settings_page_loads_this_characters_own_profiles_from_a_list => the_tanks_settings_page_loads_this_characters_own_profiles_from_a_list ["plugins.samples.the-tanks-settings-page-loads-this-characters-own-profiles-from-a-list"],
    scenario_the_tanks_settings_page_finds_a_setting_by_part_of_its_name => the_tanks_settings_page_finds_a_setting_by_part_of_its_name ["plugins.samples.the-tanks-settings-page-finds-a-setting-by-part-of-its-name"],
    scenario_the_tank_loads_a_meta_of_hundreds_of_rules_and_shows_it_within_its_budget => the_tank_loads_a_meta_of_hundreds_of_rules_and_shows_it_within_its_budget ["plugins.samples.the-tank-loads-a-meta-of-hundreds-of-rules-and-shows-it-within-its-budget"],
    scenario_the_tank_sets_settings_for_a_character_of_many_buffs_within_its_budget => the_tank_sets_settings_for_a_character_of_many_buffs_within_its_budget ["plugins.samples.the-tank-sets-settings-for-a-character-of-many-buffs-within-its-budget"],
    scenario_the_tank_builds_its_window_for_a_pack_of_a_thousand_items_within_its_budget => the_tank_builds_its_window_for_a_pack_of_a_thousand_items_within_its_budget ["plugins.samples.the-tank-builds-its-window-for-a-pack-of-a-thousand-items-within-its-budget"],
}

/// The meta's set-state action, by the number the file stores.
const SET_STATE: i32 = 1;

/// The Tank's pages, by their place among the window's tabs.
const BUFFS_PAGE: i64 = 7;
const META_PAGE: i64 = 3;

/// The line of a window dump that shows node `id`.
fn node_line(dump: &str, id: &str) -> String {
    let tag = format!("#{id} ");
    dump.lines()
        .find(|l| l.contains(&tag) || l.trim_end().ends_with(&format!("#{id}")))
        .unwrap_or_default()
        .to_owned()
}

/// The player chooses row `row` of list (or page `row` of tabs) `node` in the Tank's window.
fn select(run: &mut PluginRun, node: &str, row: i64) {
    run.host()
        .ui_input(
            TANK,
            if matches!(node, "editor_pages" | "meta_rules" | "all") {
                "editor"
            } else {
                "setup"
            },
            dereth_plugin_host::UiInput::Select {
                node: node.into(),
                rows: vec![row],
                column: None,
            },
        )
        .unwrap_or_else(|e| panic!("{node}: {e}"));
    run.frame();
}

/// A file of the Tank's data folder, as text.
fn read(files: &SharedFiles, path: &str) -> Option<String> {
    files
        .clone()
        .read(TANK, path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The macro's value of setting `name`, as `/vt opt get` answers it.
fn setting(run: &mut PluginRun, name: &str) -> String {
    let from = run.printed().len();
    run.type_line(&format!("/tank vt opt get {name}"));
    let prefix = format!("[Tank] {name} = ");
    run.printed()[from..]
        .iter()
        .find_map(|l| l.strip_prefix(&prefix).map(str::to_owned))
        .unwrap_or_else(|| panic!("no {name}: {:?}", &run.printed()[from..]))
}

/// The meta editor: a rule chosen fills the editor; changed and saved, it is the running meta's
/// at once (its state moves on by it) and its file's, which reads back as a VTank meta; a new rule
/// with an All of two conditions, its parts edited a part at a time, is added; one that embeds a
/// route file is added and runs (red in the list), and stays run when another rule changes; rules
/// move and are removed; and a new meta is made.
fn the_tanks_meta_page_edits_a_metas_rules_and_the_running_meta_follows() {
    let (mut run, files) = tank(Vec::new());
    let mut put = files.clone();
    let meta = met(&[
        (NEVER, int(0), SET_STATE, text("Hunt"), "Default"),
        (NEVER, int(0), NONE, int(0), "Hunt"),
    ]);
    put.write(TANK, "metas/m.met", meta.as_bytes())
        .expect("in memory");
    let route = std::fs::read(samples().join("tank/routes/holtburg-loop.nav")).expect("a route");
    put.write(TANK, "routes/r.nav", &route).expect("in memory");
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
    ] {
        run.type_line(line);
    }
    run.set(TANK, "editor.s:Meta", Value::from("m.met"));
    run.type_line("/tank start");
    run.advance(1.0);
    // Rule 1 chosen: the editor holds it.
    select(&mut run, "meta_rules", 1);
    let dump = run.ui_dump();
    assert!(
        node_line(&dump, "mr_ckind").contains(r#"value="Never""#)
            && node_line(&dump, "mr_akind").contains(r#"value="Set Meta State""#)
            && node_line(&dump, "mr_a1").contains(r#"value="Hunt""#),
        "{dump}"
    );
    // Its condition made Always and saved: the running meta moves on by it.
    run.set(TANK, "editor.mr_ckind", Value::from("Always"));
    run.click(TANK, "editor.mr_save");
    run.advance(1.0);
    assert!(
        logged(&run, "rule 1 saved; saved metas/m.met") && logged(&run, "meta: Default -> Hunt"),
        "{:#?}",
        run.console(TANK)
    );
    let saved = dereth_plugin_host::metfile::parse(&read(&files, "metas/m.met").expect("saved"))
        .expect("it reads as a VTank meta");
    let rules = saved.get("rules").as_list().expect("rules").to_vec();
    assert_eq!(
        rules[0].get("condition").get("kind").as_str(),
        Some("always")
    );
    assert_eq!(rules[0].get("action").get("data").as_str(), Some("Hunt"));
    // A new rule in Hunt: All of Character Death and an item count, each part edited in turn.
    run.click(TANK, "editor.mr_new");
    run.set(TANK, "editor.mr_state", Value::from("Hunt"));
    run.set(TANK, "editor.mr_ckind", Value::from("All"));
    run.click(TANK, "editor.mr_cpart_add");
    run.click(TANK, "editor.mr_cpart_open");
    run.set(TANK, "editor.mr_ckind", Value::from("Character Death"));
    run.click(TANK, "editor.mr_cback");
    run.click(TANK, "editor.mr_cpart_add");
    run.click(TANK, "editor.mr_cpart_open");
    run.set(
        TANK,
        "editor.mr_ckind",
        Value::from("Inventory Item Count <="),
    );
    run.set(TANK, "editor.mr_c1", Value::from("Mana Scarab"));
    run.set(TANK, "editor.mr_c2", Value::from("5"));
    run.click(TANK, "editor.mr_cback");
    run.set(TANK, "editor.mr_akind", Value::from("Chat Command"));
    run.set(TANK, "editor.mr_a1", Value::from("/vt echo low on scarabs"));
    run.click(TANK, "editor.mr_add");
    let rows = node_line(&run.ui_dump(), "meta_rules");
    assert!(
        rows.contains(r#"[3,"Hunt","All { Character Death; Inventory Item Count <=: \"Mana Scarab\", 5 }","Chat Command: \"/vt echo low on scarabs\""]"#),
        "{rows}"
    );
    let saved = dereth_plugin_host::metfile::parse(&read(&files, "metas/m.met").expect("saved"))
        .expect("it reads as a VTank meta");
    let all = saved.get("rules").as_list().expect("rules")[2]
        .get("condition")
        .clone();
    assert_eq!(all.get("kind").as_str(), Some("all"));
    let parts = all.get("data").as_list().expect("parts").to_vec();
    assert_eq!(parts[0].get("kind").as_str(), Some("died"));
    assert_eq!(parts[1].get("data").get("n").as_str(), Some("Mana Scarab"));
    assert_eq!(parts[1].get("data").get("c").as_i64(), Some(5));
    // A rule in Hunt that embeds a route file: added, it runs, red in the list.
    run.click(TANK, "editor.mr_new");
    run.set(TANK, "editor.mr_state", Value::from("Hunt"));
    run.set(TANK, "editor.mr_ckind", Value::from("Always"));
    run.set(
        TANK,
        "editor.mr_akind",
        Value::from("Load Embedded Navroute"),
    );
    run.set(TANK, "editor.mr_a1", Value::from("r.nav"));
    run.click(TANK, "editor.mr_add");
    run.advance(1.0);
    let set_route =
        |run: &PluginRun| logged_count(run, "route from the meta: circular, 4 waypoints");
    assert_eq!(set_route(&run), 1, "{:#?}", run.console(TANK));
    select(&mut run, "editor_pages", META_PAGE);
    let rows = node_line(&run.ui_dump(), "meta_rules");
    assert!(
        rows.contains(r##"[{"color":"#FF6060","text":"4"}"##),
        "the embedding rule ran: {rows}"
    );
    // Another rule changed: the rule that ran stays run, and does not run again.
    select(&mut run, "meta_rules", 2);
    run.set(TANK, "editor.mr_akind", Value::from("Chat Command"));
    run.set(TANK, "editor.mr_a1", Value::from("/vt echo hunting"));
    run.click(TANK, "editor.mr_save");
    run.advance(1.0);
    assert_eq!(set_route(&run), 1, "{:#?}", run.console(TANK));
    let saved = dereth_plugin_host::metfile::parse(&read(&files, "metas/m.met").expect("saved"))
        .expect("it reads as a VTank meta");
    let walk = saved.get("rules").as_list().expect("rules")[3]
        .get("action")
        .clone();
    assert_eq!(walk.get("kind").as_str(), Some("walk"));
    assert_eq!(
        walk.get("data").get("route").get("kind").as_str(),
        Some("circular")
    );
    // Moved up, then removed.
    select(&mut run, "meta_rules", 3);
    run.click(TANK, "editor.mr_up");
    let rows = node_line(&run.ui_dump(), "meta_rules");
    assert!(rows.contains(r#"[2,"Hunt","All { "#), "{rows}");
    run.click(TANK, "editor.mr_remove");
    let rows = node_line(&run.ui_dump(), "meta_rules");
    assert!(!rows.contains("All { "), "{rows}");
    // A new meta, with no rules, run from now.
    run.set(TANK, "editor.meta_save_name", Value::from("fresh"));
    run.click(TANK, "editor.meta_new");
    let dump = run.ui_dump();
    assert!(
        logged(&run, "a new meta, metas/fresh.met")
            && node_line(&dump, "s:Meta").contains(r#"value="fresh.met""#)
            && node_line(&dump, "meta_rules").contains("rows=[]"),
        "{dump}"
    );
    assert!(read(&files, "metas/fresh.met").is_some());
    run.type_line("/tank stop");
    note_asserted(
        "plugins.samples.the-tanks-meta-page-edits-a-metas-rules-and-the-running-meta-follows",
    );
}

/// How many console lines contain `s`.
fn logged_count(run: &PluginRun, s: &str) -> usize {
    run.console(TANK).iter().filter(|l| l.contains(s)).count()
}

/// VTank's hotkeys, each a key set in the Settings page: the run hotkey starts the macro and
/// pauses it; an attack height's sets the height; "Loot this Container" takes from the open chest
/// what the loot profile keeps (as the Loot page's button does); a key that does not read is not
/// bound; and a meta state bound to a key on the Meta page is entered at it, until unbound.
fn the_tanks_hotkeys_run_and_pause_it_set_the_attack_height_loot_the_open_container_and_enter_meta_states(
) {
    const CHEST: u32 = 0x8000_0400;
    const GEM: u32 = 0x8000_0401;
    let (mut run, files) = tank(vec![
        ScriptedObject {
            id: CHEST,
            name: "Chest".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::OPENABLE | bitfield::STUCK,
            place: Some((START_NS, START_EW + 1.0 / 240.0)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: GEM,
            name: "Black Garnet".into(),
            obj_type: item_type::GEM,
            container: Some(CHEST),
            value: 3000,
            ..ScriptedObject::default()
        },
    ]);
    let mut put = files.clone();
    let meta = met(&[
        (NEVER, int(0), NONE, int(0), "Default"),
        (NEVER, int(0), NONE, int(0), "Hunt"),
    ]);
    put.write(TANK, "metas/m.met", meta.as_bytes())
        .expect("in memory");
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
    ] {
        run.type_line(line);
    }
    run.set(TANK, "editor.s:HotkeyRun", Value::from("ctrl+shift+r"));
    run.set(TANK, "editor.s:HotkeyLow", Value::from("Alt+3"));
    run.set(TANK, "editor.s:HotkeyLootContainer", Value::from("Ctrl+L"));
    run.set(TANK, "editor.s:HotkeyHigh", Value::from("Shift+Q"));
    run.click(TANK, "editor.hk_apply");
    let dump = run.ui_dump();
    assert!(
        node_line(&dump, "hk:HotkeyRun").contains(r#"key="Ctrl+Shift+R""#)
            && node_line(&dump, "hk:HotkeyRun").contains(r#"command="tank toggle""#)
            && node_line(&dump, "hk:HotkeyHigh").is_empty(),
        "{dump}"
    );
    assert!(
        logged(&run, "not keys a hotkey takes: Attack high (Shift+Q)"),
        "{:#?}",
        run.console(TANK)
    );
    // Run, then pause, at the one key.
    run.press_hotkey(TANK, "hk:HotkeyRun");
    run.advance(0.5);
    assert_eq!(run.status(TANK), "running");
    assert!(logged(&run, "started"), "{:#?}", run.console(TANK));
    run.press_hotkey(TANK, "hk:HotkeyRun");
    assert!(logged(&run, "paused: by you"), "{:#?}", run.console(TANK));
    run.press_hotkey(TANK, "hk:HotkeyLow");
    assert_eq!(setting(&mut run, "DefaultMeleeAttackHeight"), "3");
    run.type_line("/tank stop");
    // Loot this Container: the chest the player opened, by the loot profile.
    run.type_line("/tank profile basic.utl");
    run.player_uses(CHEST);
    run.advance(0.5);
    run.press_hotkey(TANK, "hk:HotkeyLootContainer");
    run.advance(3.0);
    assert_eq!(
        run.container_of(GEM),
        Some(SCRIPTED_PLAYER),
        "the gem taken: {:?} {:#?}",
        run.sent(),
        run.console(TANK)
    );
    // A meta state bound to a key, entered at it, and unbound.
    run.set(TANK, "editor.s:Meta", Value::from("m.met"));
    run.set(TANK, "editor.meta_state", Value::from("Hunt"));
    run.set(TANK, "editor.meta_key", Value::from("Ctrl+1"));
    run.click(TANK, "editor.meta_bind");
    assert!(
        node_line(&run.ui_dump(), "hk:state:1").contains(r#"command="tank vt setmetastate Hunt""#),
        "{}",
        run.ui_dump()
    );
    run.press_hotkey(TANK, "hk:state:1");
    assert!(
        run.printed().iter().any(|l| l == "[Tank] meta state Hunt"),
        "{:#?}",
        run.printed()
    );
    run.click(TANK, "editor.meta_unbind:1");
    assert!(node_line(&run.ui_dump(), "hk:state:1").is_empty());
    note_asserted("plugins.samples.the-tanks-hotkeys-run-and-pause-it-set-the-attack-height-loot-the-open-container-and-enter-meta-states");
}

/// VTank's remote control, a bar on the screen while MiniRemote is on: F casts every buff again,
/// CF cancels that, FC follows the selected character, C switches following around corners and
/// the lock target lock, each switch showing its setting however it was set; off, the bar goes.
fn the_tanks_remote_control_force_buffs_follows_and_switches_corners_and_target_lock() {
    const BOB: u32 = 0x5000_0002;
    let (mut run, _) = tank(vec![ScriptedObject {
        id: BOB,
        name: "Bob".into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::PLAYER,
        place: Some((START_NS + 5.0 / 240.0, START_EW)),
        ..ScriptedObject::default()
    }]);
    run.type_line("/tank set EnableNav false");
    run.set(TANK, "setup.s:MiniRemote", Value::Bool(true));
    assert!(
        run.ui_dump()
            .contains("window network.dereth.tank remote open=true"),
        "{}",
        run.ui_dump()
    );
    run.click(TANK, "remote.F");
    run.click(TANK, "remote.CF");
    assert!(
        logged(&run, "force buff: every buff is cast again")
            && logged(&run, "force buff cancelled"),
        "{:#?}",
        run.console(TANK)
    );
    run.select(BOB);
    run.click(TANK, "remote.FC");
    assert!(
        node_line(&run.ui_dump(), "r_title").contains("following Bob"),
        "{}",
        run.ui_dump()
    );
    run.set(TANK, "remote.C", Value::Bool(true));
    run.set(TANK, "remote.lock", Value::Bool(true));
    assert_eq!(setting(&mut run, "FollowAroundCorners"), "true");
    assert_eq!(setting(&mut run, "TargetLock"), "true");
    assert!(
        node_line(&run.ui_dump(), "s:FollowAroundCorners").contains("value=true"),
        "the Nav page shows it: {}",
        run.ui_dump()
    );
    run.type_line("/tank set TargetLock false");
    assert!(
        node_line(&run.ui_dump(), "lock").contains("value=false"),
        "the lock shows the setting: {}",
        run.ui_dump()
    );
    run.set(TANK, "setup.s:MiniRemote", Value::Bool(false));
    assert!(
        run.ui_dump()
            .contains("window network.dereth.tank remote open=false"),
        "{}",
        run.ui_dump()
    );
    note_asserted("plugins.samples.the-tanks-remote-control-force-buffs-follows-and-switches-corners-and-target-lock");
}

/// VTank's Items and Consumables tabs, on the Items page: the selected weapon and caster are
/// added as combat items (the caster never buffed), the selected pet as a pet, a kit refused; a
/// combat item chosen is switched to never buffed, another removed; the selected kit and an item
/// named become consumables, each with its kind and how many the pack holds, and one is removed.
/// The monster list takes the selected monster's name, and offers the combat items as a row's
/// weapon; the Vitals page switches refilling while stopped.
fn the_tanks_items_page_keeps_combat_items_and_consumables_from_the_selection() {
    const SWORD: u32 = 0x8000_0500;
    const WAND: u32 = 0x8000_0501;
    const ESSENCE: u32 = 0x8000_0502;
    const KIT: u32 = 0x8000_0503;
    const MONSTER: u32 = 0x8000_0504;
    let (mut run, _) = tank(vec![
        held(SWORD, "Sword", item_type::MELEE_WEAPON),
        held(WAND, "Wand", item_type::CASTER),
        held(ESSENCE, "Drudge Essence", item_type::MISC),
        ScriptedObject {
            bitfield: bitfield::HEALER,
            stack: Some(3),
            ..held(KIT, "Handy Healing Kit", item_type::MISC)
        },
        super::tank::monster(MONSTER, "Drudge Skulker", START_NS + 10.0 / 240.0, START_EW),
    ]);
    run.click(TANK, "main.setup");
    run.select(SWORD);
    run.click(TANK, "setup.item_add");
    run.select(WAND);
    run.click(TANK, "setup.item_add_nobuff");
    run.select(ESSENCE);
    run.click(TANK, "setup.item_add");
    run.select(KIT);
    run.click(TANK, "setup.item_add");
    let items = node_line(&run.ui_dump(), "items");
    assert!(
        items.contains(r#"rows=[["Sword","melee weapon","yes"],["Wand","caster","no"],["Drudge Essence","pet","yes"]]"#),
        "{items}"
    );
    assert!(
        logged(
            &run,
            "Handy Healing Kit is not a weapon, caster, shield or pet"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert_eq!(setting(&mut run, "Weapons"), "Sword, Wand");
    assert_eq!(setting(&mut run, "Pets"), "Drudge Essence");
    select(&mut run, "items", 1);
    run.click(TANK, "setup.item_buff");
    select(&mut run, "items", 2);
    run.click(TANK, "setup.item_remove");
    assert_eq!(setting(&mut run, "Weapons"), "Sword");
    assert_eq!(setting(&mut run, "NoBuffItems"), "Sword");
    // Consumables: the selected kit, and an item named.
    run.click(TANK, "setup.cons_add");
    run.set(TANK, "setup.cons_name", Value::from("Mana Scarab"));
    run.click(TANK, "setup.cons_add");
    let cons = node_line(&run.ui_dump(), "consumables");
    assert!(
        cons.contains(
            r#"rows=[["Handy Healing Kit","kit",3],["Mana Scarab","not in the pack",0]]"#
        ),
        "{cons}"
    );
    select(&mut run, "consumables", 2);
    run.click(TANK, "setup.cons_remove");
    assert_eq!(setting(&mut run, "Consumables"), "Handy Healing Kit");
    // The monster list: the selected monster's name, and the combat items as its weapon.
    run.click(TANK, "main.editor");
    run.select(MONSTER);
    run.click(TANK, "editor.monster_selected");
    let dump = run.ui_dump();
    assert!(
        node_line(&dump, "monster_name").contains(r#"value="Drudge Skulker""#)
            && node_line(&dump, "monster_weapon").contains(r#"options=["","auto","Sword","Wand"]"#),
        "{dump}"
    );
    run.set(TANK, "setup.s:ManaChargesWhenOff", Value::Bool(true));
    assert_eq!(setting(&mut run, "ManaChargesWhenOff"), "true");
    note_asserted("plugins.samples.the-tanks-items-page-keeps-combat-items-and-consumables-from-the-selection");
}

/// VTank's Buffs tab, on the Buffs page: opened, it lists the buffs the Tank keeps up with the spell
/// each is cast with (the spell book read for it); a buff named is added (as VTank's tab adds a
/// skill not trained), a buff chosen left out and cast again, and the one added taken off.
fn the_tanks_buffs_page_lists_its_buffs_and_adds_or_leaves_out_one() {
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(256, "Impregnability Self I", 4)], true),
        &files,
        Vec::new(),
    );
    select(&mut run, "setup_pages", BUFFS_PAGE);
    run.advance(1.0);
    let rows = node_line(&run.ui_dump(), "buffs");
    assert!(
        rows.contains(r#"["Strength Self","Might of the Lugians","default"]"#)
            && rows.contains(r#"["Armor Self","Armor Self I","default"]"#),
        "{rows}"
    );
    run.set(TANK, "setup.buff_name", Value::from("Impregnability Self"));
    run.click(TANK, "setup.buff_add");
    let rows = node_line(&run.ui_dump(), "buffs");
    assert!(
        rows.contains(r#"["Impregnability Self","Impregnability Self I","added"]"#),
        "{rows}"
    );
    assert_eq!(setting(&mut run, "AddedBuffs"), "Impregnability Self");
    let names: Vec<String> = rows
        .split_once("rows=")
        .map_or("", |(_, r)| r)
        .split("[\"")
        .skip(1)
        .filter_map(|s| s.split('"').next().map(str::to_owned))
        .collect();
    let row_of = |name: &str| {
        i64::try_from(names.iter().position(|n| n == name).expect("listed") + 1).expect("small")
    };
    select(&mut run, "buffs", row_of("Armor Self"));
    run.click(TANK, "setup.buff_exclude");
    assert!(
        node_line(&run.ui_dump(), "buffs").contains(r#"["Armor Self","Armor Self I","excluded"]"#),
        "{}",
        run.ui_dump()
    );
    assert_eq!(setting(&mut run, "ExcludedBuffs"), "Armor Self");
    run.click(TANK, "setup.buff_include");
    assert_eq!(setting(&mut run, "ExcludedBuffs"), "");
    select(&mut run, "buffs", row_of("Impregnability Self"));
    run.click(TANK, "setup.buff_remove");
    assert!(
        !node_line(&run.ui_dump(), "buffs").contains("Impregnability Self"),
        "{}",
        run.ui_dump()
    );
    note_asserted(
        "plugins.samples.the-tanks-buffs-page-lists-its-buffs-and-adds-or-leaves-out-one",
    );
}

/// A table of a VTank settings profile, as the published profiles write it: its name, its
/// columns, a flag a column, its rows' count and each row's typed cells.
fn usd_table(name: &str, columns: &[&str], rows: &[Vec<(&str, String)>]) -> Vec<String> {
    let mut out = vec![name.to_owned(), columns.len().to_string()];
    out.extend(columns.iter().map(|c| (*c).to_owned()));
    out.extend(
        columns
            .iter()
            .enumerate()
            .map(|(i, _)| if i == 0 { "y" } else { "n" }.to_owned()),
    );
    out.push(rows.len().to_string());
    for row in rows {
        for (ty, v) in row {
            out.push((*ty).to_owned());
            out.push(v.clone());
        }
    }
    out
}

fn s(v: &str) -> (&'static str, String) {
    ("s", v.to_owned())
}
fn i(v: i64) -> (&'static str, String) {
    ("i", v.to_string())
}
fn b(v: bool) -> (&'static str, String) {
    ("b", if v { "True" } else { "False" }.to_owned())
}

/// An item's id as a profile writes it.
fn signed(id: u32) -> i64 {
    i64::from(i32::from_ne_bytes(id.to_ne_bytes()))
}

/// A VTank settings profile's other tables, as the profiles its players published hold them: its
/// kits, stones and buff items become the consumables; its buffs added and left out (by their
/// families' first spells) the buffs added and left out; its combat items (by the item's id, with
/// their item buffs, or none) the combat items, one of another character's counted; a monster
/// row's rings, streaks, void curses and weapon (by the item's id) the row's, its damage type at
/// VTank's default read as auto. Saved again, the Tank writes each table as the published ones
/// are written, its items by their ids and its buffs by their families' first spells.
fn the_tank_reads_and_writes_a_vtank_profiles_items_consumables_and_buffs() {
    const SWORD: u32 = 0x8000_0600;
    const WAND: u32 = 0x8000_0601;
    const KIT: u32 = 0x8000_0602;
    const STONE: u32 = 0x8000_0603;
    const GEM: u32 = 0x8000_0604;
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_spells(
            &[
                (256, "Impregnability Self I", 4),
                (467, "Missile Weapon Mastery Self I", 4),
                (35, "Blood Drinker I", 3),
                (49, "Swift Killer I", 3),
                (1587, "Heart Seeker I", 3),
                (1599, "Defender I", 3),
                (1475, "Hermetic Link I", 3),
                (3253, "Spirit Drinker I", 3),
                (3810, "Asheron's Benediction", 2),
            ],
            true,
        ),
        &files,
        vec![
            held(SWORD, "Sword", item_type::MELEE_WEAPON),
            held(WAND, "Wand", item_type::CASTER),
            ScriptedObject {
                bitfield: bitfield::HEALER,
                ..held(KIT, "Handy Healing Kit", item_type::MISC)
            },
            held(STONE, "Major Mana Stone", item_type::MANASTONE),
            ScriptedObject {
                spell_id: Some(3810),
                ..held(GEM, "Asheron's Benediction", item_type::GEM)
            },
        ],
    );
    let mut usd: Vec<String> = vec!["8".into()];
    usd.extend(usd_table(
        "AntiExtraBuffSpells",
        &["ExemplarId"],
        &[vec![i(467)]],
    ));
    usd.extend(usd_table(
        "AssistItems",
        &["Object", "Type"],
        &[
            vec![s("Handy Healing Kit"), i(0)],
            vec![s("Major Mana Stone"), i(8)],
        ],
    ));
    usd.extend(usd_table(
        "BuffedItems",
        &["Object", "Spell"],
        &[
            vec![i(signed(SWORD)), i(35)],
            vec![i(signed(SWORD)), i(49)],
            vec![i(signed(WAND)), i(-1)],
            vec![i(-1_903_554_490), i(1599)],
        ],
    ));
    usd.extend(usd_table(
        "ExtraBuffSpells",
        &["ExemplarId"],
        &[vec![i(256)]],
    ));
    usd.extend(usd_table(
        "GemFoodItems",
        &["Name", "Spell"],
        &[vec![s("Asheron's Benediction"), i(3810)]],
    ));
    usd.extend(usd_table("ItemUseSpecifiers", &["Object", "Uses"], &[]));
    let mut monster = vec![s("Drudge Skulker"), i(3), i(8), i(signed(SWORD))];
    // Imperil, Vuln, Yield, GravityW, Attack, Ring, Broadside, Fester, WeakeningCurse,
    // FesteringCurse, Corruption, DestructiveCurse, Corrosion, Streak.
    for on in [
        true, false, false, false, true, true, false, false, false, true, true, false, false, true,
    ] {
        monster.push(b(on));
    }
    monster.extend([i(98), i(0), i(101)]);
    usd.extend(usd_table(
        "MyMonsters",
        &[
            "MonsterName",
            "AttackPriority",
            "DamageType",
            "WeaponToUse",
            "Imperil",
            "Vuln",
            "Yield",
            "GravityW",
            "Attack",
            "Ring",
            "Broadside",
            "Fester",
            "WeakeningCurse",
            "FesteringCurse",
            "Corruption",
            "DestructiveCurse",
            "Corrosion",
            "Streak",
            "SecondaryVuln",
            "SecondaryEquip",
            "PetDamageType",
        ],
        &[monster],
    ));
    usd.extend(usd_table(
        "Settings",
        &["Setting", "Value"],
        &[vec![s("EnableNav"), b(false)]],
    ));
    let mut put = files.clone();
    put.write(TANK, "vt.usd", (usd.join("\r\n") + "\r\n").as_bytes())
        .expect("in memory");
    run.type_line("/tank import vt.usd");
    run.type_line("/tank monsters");
    run.advance(0.5);
    let printed = run.printed();
    let said = |s: &str| printed.iter().any(|l| l.contains(s));
    assert!(
        said("1 settings and 1 monster rows read; 2 combat items (1 of another character's), 3 consumables, 1 buffs added, 1 left out; 0 settings this macro does not have"),
        "{printed:#?}"
    );
    assert!(
        said("Drudge Skulker: priority 3, attack, rings, streaks, damage auto, weapon Sword, debuffs corruption festering imperil"),
        "{printed:#?}"
    );
    assert_eq!(
        setting(&mut run, "Consumables"),
        "Handy Healing Kit, Major Mana Stone, Asheron's Benediction"
    );
    assert_eq!(setting(&mut run, "AddedBuffs"), "Impregnability Self");
    assert_eq!(
        setting(&mut run, "ExcludedBuffs"),
        "Missile Weapon Mastery Self"
    );
    assert_eq!(setting(&mut run, "Weapons"), "Sword, Wand");
    assert_eq!(setting(&mut run, "NoBuffItems"), "Wand");
    // Saved again: each table as the published profiles write it.
    run.type_line("/tank export again.usd");
    run.advance(1.0);
    let text = read(&files, "again.usd").expect("saved");
    let saved = dereth_plugin_host::usdfile::parse(&text).expect("it reads as a VTank profile");
    let column = |table: &str, col: &str| -> Vec<Value> {
        saved
            .get(table)
            .as_list()
            .unwrap_or_else(|| panic!("no {table}: {text}"))
            .iter()
            .map(|r| r.get(col).clone())
            .collect()
    };
    assert_eq!(
        column("AssistItems", "Type"),
        vec![Value::Int(0), Value::Int(8)],
        "{text}"
    );
    assert_eq!(
        column("GemFoodItems", "Spell"),
        vec![Value::Int(3810)],
        "{text}"
    );
    assert_eq!(
        column("ExtraBuffSpells", "ExemplarId"),
        vec![Value::Int(256)]
    );
    assert_eq!(
        column("AntiExtraBuffSpells", "ExemplarId"),
        vec![Value::Int(467)]
    );
    let sword: Vec<Value> = saved
        .get("BuffedItems")
        .as_list()
        .expect("BuffedItems")
        .iter()
        .filter(|r| r.get("Object").as_i64() == Some(signed(SWORD)))
        .map(|r| r.get("Spell").clone())
        .collect();
    assert_eq!(
        sword,
        [35, 49, 1587, 1599].map(Value::Int).to_vec(),
        "the sword's weapon buffs: {text}"
    );
    let wand: Vec<Value> = saved
        .get("BuffedItems")
        .as_list()
        .expect("BuffedItems")
        .iter()
        .filter(|r| r.get("Object").as_i64() == Some(signed(WAND)))
        .map(|r| r.get("Spell").clone())
        .collect();
    assert_eq!(wand, vec![Value::Int(-1)], "the wand never buffed: {text}");
    let row = &saved.get("MyMonsters").as_list().expect("MyMonsters")[0];
    assert_eq!(row.get("DamageType").as_i64(), Some(8));
    assert_eq!(row.get("WeaponToUse").as_i64(), Some(signed(SWORD)));
    assert_eq!(row.get("Ring").as_bool(), Some(true));
    assert_eq!(row.get("FesteringCurse").as_bool(), Some(true));
    note_asserted(
        "plugins.samples.the-tank-reads-and-writes-a-vtank-profiles-items-consumables-and-buffs",
    );
}

/// VTank's [Char] profiles: a profile this character saves is listed on the Settings page among its
/// own, and chosen there it loads.
fn the_tanks_settings_page_loads_this_characters_own_profiles_from_a_list() {
    let (mut run, _) = tank(Vec::new());
    run.type_line("/tank set AttackPower 70");
    run.set(TANK, "editor.char_profile", Value::from("hunter"));
    run.click(TANK, "editor.savechar");
    run.advance(1.0);
    assert!(
        node_line(&run.ui_dump(), "char_pick").contains(r#"options=["","hunter"]"#),
        "{}",
        run.ui_dump()
    );
    run.type_line("/tank set AttackPower 40");
    run.set(TANK, "editor.char_pick", Value::from("hunter"));
    run.click(TANK, "editor.loadchar");
    assert_eq!(setting(&mut run, "AttackPower"), "70");
    note_asserted(
        "plugins.samples.the-tanks-settings-page-loads-this-characters-own-profiles-from-a-list",
    );
}

/// VTank's advanced options panel is filterable: the Settings page's list of every setting narrows
/// to those whose name holds what is typed, without case, and a setting picked from the narrowed
/// list is the one set.
fn the_tanks_settings_page_finds_a_setting_by_part_of_its_name() {
    let (mut run, _) = tank(Vec::new());
    run.set(TANK, "editor.all_filter", Value::from("corpseapproach"));
    let rows = node_line(&run.ui_dump(), "all");
    let names: Vec<String> = rows
        .split_once("rows=")
        .map_or("", |(_, r)| r)
        .split("[\"")
        .skip(1)
        .filter_map(|s| s.split('"').next().map(str::to_owned))
        .collect();
    assert_eq!(
        names,
        ["CorpseApproachRange-Max", "CorpseApproachRange-Min"],
        "{rows}"
    );
    select(&mut run, "all", 2);
    run.set(TANK, "editor.all_value", Value::from("0.01"));
    run.click(TANK, "editor.all_set");
    assert_eq!(setting(&mut run, "CorpseApproachRange-Min"), "0.01");
    assert_eq!(
        setting(&mut run, "CorpseApproachRange-Max"),
        "0.08333333333333333"
    );
    note_asserted("plugins.samples.the-tanks-settings-page-finds-a-setting-by-part-of-its-name");
}

/// A nested table of a meta's file: a list of typed entries (`K`/`V`), each a kind and its data.
fn entries(items: &[(i32, Vec<String>)]) -> Vec<String> {
    let mut out: Vec<String> = ["TABLE", "2", "K", "V", "n", "n"]
        .map(str::to_owned)
        .to_vec();
    out.push(items.len().to_string());
    for (kind, data) in items {
        out.extend(int(i64::from(*kind)));
        out.extend(data.iter().cloned());
    }
    out
}

/// A nested table of a meta's file: named fields (`k`/`v`), each a text.
fn fields(pairs: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = ["TABLE", "2", "k", "v", "n", "n"]
        .map(str::to_owned)
        .to_vec();
    out.push(pairs.len().to_string());
    for (k, v) in pairs {
        out.extend(text(k));
        out.extend(text(v));
    }
    out
}

/// The rules of the large meta of [`the_tank_loads_a_meta_of_hundreds_of_rules_and_shows_it_within_its_budget`].
const LARGE_META_RULES: usize = 400;

/// The Tank, on a 4 ms budget of its script's work (a work clock: the same on any machine), given a
/// meta of four hundred rules in seventeen states, each "all of an expression and a chat line"
/// then "say a line and set the state": it loads the meta over as many entries as it needs, its
/// Meta page lists the rules a hundred at a time (a rule chosen on a later page is that rule),
/// and no entry of its runs past its budget, the page's refreshes as the meta moves on included.
fn the_tank_loads_a_meta_of_hundreds_of_rules_and_shows_it_within_its_budget() {
    // VTank's kinds, by the numbers the file stores.
    const ALL: i32 = 2;
    const CHAT_MATCH: i32 = 4;
    const EXPR: i32 = 26;
    const DO_ALL: i32 = 3;
    const CHAT: i32 = 2;
    let states: Vec<String> = (0..17).map(|i| format!("State{i}")).collect();
    let mut rules: Vec<Rule<'_>> = Vec::new();
    for i in 0..LARGE_META_RULES {
        let expr = format!("getvar[n]=={i}");
        let said = format!("You say, \"go {i}\"");
        let line = format!("/say rule {i}");
        rules.push((
            ALL,
            entries(&[(EXPR, fields(&[("e", &expr)])), (CHAT_MATCH, text(&said))]),
            DO_ALL,
            entries(&[
                (CHAT, text(&line)),
                (SET_STATE, text(&states[(i + 1) % 17])),
            ]),
            &states[i % 17],
        ));
    }
    let files = SharedFiles::default();
    files
        .clone()
        .write(TANK, "metas/big.met", met(&rules).as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::on_a_work_clock(4.0), &files, Vec::new());
    select(&mut run, "editor_pages", META_PAGE);
    run.type_line("/tank meta big.met");
    run.advance(10.0);
    let dump = run.ui_dump();
    assert!(
        logged(&run, "meta big.met: 17 states"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        node_line(&dump, "meta_now").contains("big.met, in state"),
        "{}",
        node_line(&dump, "meta_now")
    );
    assert!(
        node_line(&dump, "meta_rules_page").contains("Rules 1 to 100 of 400")
            && node_line(&dump, "meta_rules").contains(r#"/say rule 99\""#)
            && !node_line(&dump, "meta_rules").contains(r#"/say rule 100\""#),
        "{}",
        node_line(&dump, "meta_rules")
            .chars()
            .take(600)
            .collect::<String>()
    );
    run.click(TANK, "editor.mr_later");
    run.frame();
    select(&mut run, "meta_rules", 2);
    let dump = run.ui_dump();
    assert!(
        node_line(&dump, "meta_rules_page").contains("Rules 101 to 200 of 400")
            && node_line(&dump, "mr_which").contains("rule 102"),
        "{}\n{}",
        node_line(&dump, "meta_rules_page"),
        node_line(&dump, "mr_which")
    );
    run.advance(2.0);
    assert!(
        !run.console(TANK).iter().any(|l| l.contains("time budget")),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-loads-a-meta-of-hundreds-of-rules-and-shows-it-within-its-budget",
    );
}

/// The skills whose buffs the Tank keeps up by default, each trained.
const BUFFED_SKILLS: [&str; 24] = [
    "Heavy Weapons",
    "Light Weapons",
    "Finesse Weapons",
    "Two Handed Combat",
    "Missile Weapons",
    "Melee Defense",
    "Missile Defense",
    "Magic Defense",
    "War Magic",
    "Void Magic",
    "Life Magic",
    "Creature Enchantment",
    "Item Enchantment",
    "Mana Conversion",
    "Healing",
    "Arcane Lore",
    "Run",
    "Jump",
    "Shield",
    "Dual Wield",
    "Recklessness",
    "Sneak Attack",
    "Dirty Fighting",
    "Summoning",
];

/// The character's other skills, as a character's list holds them all: untrained.
const OTHER_SKILLS: [&str; 28] = [
    "Axe",
    "Bow",
    "Crossbow",
    "Dagger",
    "Mace",
    "Spear",
    "Staff",
    "Sword",
    "Thrown Weapon",
    "Unarmed Combat",
    "Sling",
    "Spellcraft",
    "Awareness",
    "Alchemy",
    "Cooking",
    "Fletching",
    "Lockpick",
    "Assess Creature",
    "Assess Person",
    "Deception",
    "Leadership",
    "Loyalty",
    "Salvaging",
    "Armor Tinkering",
    "Weapon Tinkering",
    "Magic Item Tinkering",
    "Item Tinkering",
    "Gearcraft",
];

/// Every buff family the Tank keeps up by default for a character with [`BUFFED_SKILLS`].
const BUFF_FAMILIES: [&str; 41] = [
    "Strength Self",
    "Endurance Self",
    "Coordination Self",
    "Quickness Self",
    "Focus Self",
    "Willpower Self",
    "Armor Self",
    "Blade Protection Self",
    "Piercing Protection Self",
    "Bludgeoning Protection Self",
    "Fire Protection Self",
    "Cold Protection Self",
    "Acid Protection Self",
    "Lightning Protection Self",
    "Regeneration Self",
    "Rejuvenation Self",
    "Mana Renewal Self",
    "Heavy Weapon Mastery Self",
    "Light Weapon Mastery Self",
    "Finesse Weapon Mastery Self",
    "Two Handed Combat Mastery Self",
    "Missile Weapon Mastery Self",
    "Invulnerability Self",
    "Impregnability Self",
    "Magic Resistance Self",
    "War Magic Mastery Self",
    "Void Magic Mastery Self",
    "Life Magic Mastery Self",
    "Creature Enchantment Mastery Self",
    "Item Enchantment Mastery Self",
    "Mana Conversion Mastery Self",
    "Healing Mastery Self",
    "Arcane Enlightenment Self",
    "Sprint Self",
    "Jumping Mastery Self",
    "Shield Mastery Self",
    "Dual Wield Mastery Self",
    "Recklessness Mastery Self",
    "Sneak Attack Mastery Self",
    "Dirty Fighting Mastery Self",
    "Summoning Mastery Self",
];

/// A character who knows eight levels of every buff the Tank keeps up, its skills trained but too
/// low for any of them, changes settings on the All settings page. Each change rebuilds the
/// window, which weighs every spell of every buff against the character's skills, and does it
/// with a quarter of the entry's budget to spare: the run's entries get 3 ms of work where the
/// Tank's get 4, so a slower machine or a bigger profile does not stop the plugin. It keeps
/// running, and the Buffs page still says what it would cast.
#[test]
fn the_tank_sets_settings_for_a_character_of_many_buffs_within_its_budget() {
    const NUMERALS: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];
    let names: Vec<(u32, String)> = BUFF_FAMILIES
        .iter()
        .enumerate()
        .flat_map(|(f, family)| {
            NUMERALS.iter().enumerate().map(move |(l, n)| {
                (
                    9000 + u32::try_from(f * 10 + l).expect("small"),
                    format!("{family} {n}"),
                )
            })
        })
        .collect();
    let spells: Vec<(u32, &str, u32)> = names.iter().map(|(id, n)| (*id, n.as_str(), 4)).collect();
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::on_a_work_clock(3.0).with_spells(&spells, true),
        &files,
        Vec::new(),
    );
    // Skills a spell of difficulty 1 and the excess of 5 do not reach: every level is weighed.
    for skill in BUFFED_SKILLS {
        run.set_skill(skill, 5);
    }
    for skill in OTHER_SKILLS {
        run.untrain_skill(skill);
    }
    // The Buffs page shown reads the spell book.
    select(&mut run, "setup_pages", BUFFS_PAGE);
    run.advance(5.0);
    for (row, value) in [(1, "0"), (1, "1"), (2, "2"), (2, "3")] {
        select(&mut run, "all", row);
        run.set(TANK, "editor.all_value", Value::from(value));
        run.click(TANK, "editor.all_set");
        run.advance(0.5);
    }
    assert!(
        !run.console(TANK).iter().any(|l| l.contains("time budget")),
        "{:#?}",
        run.console(TANK)
    );
    assert_eq!(run.status(TANK), "running");
    select(&mut run, "setup_pages", BUFFS_PAGE);
    let buffs = node_line(&run.ui_dump(), "buffs");
    assert!(
        buffs.contains("Focus Self")
            && buffs.contains("none known")
            && !buffs.contains("Focus Self I\\\""),
        "{}",
        buffs.chars().take(600).collect::<String>()
    );
    note_asserted(
        "plugins.samples.the-tank-sets-settings-for-a-character-of-many-buffs-within-its-budget",
    );
}

/// A pack of a thousand items, a tenth each of swords, shields, wands, bows, potions (in pairs)
/// and gems and the rest trinkets, the weapons' names repeating so its lists stay short.
fn a_thousand_items() -> Vec<ScriptedObject> {
    (0..1000_u32)
        .map(|i| {
            let id = 0x8000_2000 + i;
            let n = i / 10;
            match i % 10 {
                4 => held(id, &format!("Sword {}", n % 7), item_type::MELEE_WEAPON),
                5 => held(id, &format!("Kite Shield {}", n % 5), item_type::ARMOR),
                6 => held(id, &format!("Wand {}", n % 3), item_type::CASTER),
                7 => held(id, &format!("Bow {}", n % 4), item_type::MISSILE_WEAPON),
                8 => ScriptedObject {
                    stack: Some(2),
                    ..held(id, "Mana Potion", item_type::FOOD)
                },
                9 => held(id, "Gem of Stillness", item_type::GEM),
                _ => held(id, &format!("Trinket {i}"), item_type::MISC),
            }
        })
        .collect()
}

/// A character carrying a thousand items names consumables, combat items, pets and a buy list,
/// changes settings on the All settings page and leaves a buff out on the Buffs page. Each
/// change builds the window again, and does it with a quarter of the entry's budget to spare:
/// the run's entries get 3 ms of the script's work (a work clock: the same on any machine) where
/// the Tank's get 4. What the lists show of the pack fills in over the next few frames: how many
/// of each consumable and of each item to buy the pack holds and what each is, the pack's weapons
/// and shields a monster row may take, and the auras of the weapon and the caster it carries.
fn the_tank_builds_its_window_for_a_pack_of_a_thousand_items_within_its_budget() {
    let files = SharedFiles::default();
    let mut run = tank_in(PluginRun::on_a_work_clock(3.0), &files, a_thousand_items());
    assert!(!node_line(&run.ui_dump(), "monster_weapon").contains("Sword 1"));
    run.click(TANK, "main.setup");
    run.advance(1.0);
    assert!(!node_line(&run.ui_dump(), "monster_weapon").contains("Sword 1"));
    run.click(TANK, "main.editor");
    run.advance(1.0);
    for line in [
        "/tank set BuffItems true",
        "/tank set Consumables Mana Potion, Gem of Stillness, Fire Bomb, Handy Healing Kit, Mana Scarab",
        "/tank set Weapons Sword 1, Bow 2, Wand 0",
        "/tank set Pets Drudge Essence",
        "/tank buy 300 Mana Potion",
        "/tank buy 5 Gem of Stillness",
    ] {
        run.type_line(line);
        run.advance(0.5);
    }
    for (row, value) in [(1, "0"), (2, "1")] {
        select(&mut run, "all", row);
        run.set(TANK, "editor.all_value", Value::from(value));
        run.click(TANK, "editor.all_set");
        run.advance(0.5);
    }
    select(&mut run, "setup_pages", BUFFS_PAGE);
    run.advance(1.0);
    select(&mut run, "buffs", 1);
    run.click(TANK, "setup.buff_exclude");
    run.advance(1.0);
    assert!(
        !run.console(TANK).iter().any(|l| l.contains("time budget")),
        "{:#?}",
        run.console(TANK)
    );
    assert_eq!(run.status(TANK), "running");
    let dump = run.ui_dump();
    let cons = node_line(&dump, "consumables");
    assert!(
        cons.contains(r#"rows=[["Mana Potion","food or potion",200],["Gem of Stillness","gem",100],["Fire Bomb","not in the pack",0],["Handy Healing Kit","not in the pack",0],["Mana Scarab","not in the pack",0]]"#),
        "{cons}"
    );
    let items = node_line(&dump, "items");
    assert!(
        items.contains(r#"rows=[["Sword 1","melee weapon","yes"],["Bow 2","missile weapon","yes"],["Wand 0","caster","yes"],["Drudge Essence","not in the pack","yes"]]"#),
        "{items}"
    );
    let buys = node_line(&dump, "buylist");
    assert!(
        buys.contains(
            r#"rows=[["Mana Potion",300,200,"Default"],["Gem of Stillness",5,100,"Default"]]"#
        ),
        "{buys}"
    );
    let weapon = node_line(&dump, "monster_weapon");
    assert!(
        weapon.contains(r#"options=["","auto","Sword 1","Bow 2","Wand 0","Sword 0","Bow 0","Wand 1","Bow 1","Sword 2","Wand 2","Sword 3","Bow 3","Sword 4","Sword 5","Sword 6"]"#),
        "{weapon}"
    );
    let offhand = node_line(&dump, "monster_offhand");
    assert!(
        offhand.contains(r#"options=["","Sword 1","Bow 2","Wand 0","Sword 0","Kite Shield 0","Kite Shield 1","Sword 2","Kite Shield 2","Sword 3","Kite Shield 3","Sword 4","Kite Shield 4","Sword 5","Sword 6"]"#),
        "{offhand}"
    );
    let buffs = node_line(&dump, "buffs");
    assert!(
        buffs.contains("Aura of Blood Drinker Self")
            && buffs.contains("Aura of Hermetic Link Self"),
        "{}",
        buffs.chars().take(600).collect::<String>()
    );
    note_asserted(
        "plugins.samples.the-tank-builds-its-window-for-a-pack-of-a-thousand-items-within-its-budget",
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn combat_styles_keep_attacking_in_a_crowd_with_a_thousand_items_and_the_log_open() {
    use dereth_client_model::combat::combat_use;
    use dereth_primitives::ObjectId;
    for (style, attack) in [
        ("Dual wield", "melee_attack "),
        ("Automatic", "melee_attack "),
        ("Bow", "missile_attack "),
        ("War magic", "cast 27"),
    ] {
        let mut objects = a_thousand_items();
        for it in &mut objects {
            it.locations = match it.obj_type {
                item_type::MELEE_WEAPON => Some(loc::MELEE_WEAPON),
                item_type::CASTER => Some(loc::HELD),
                item_type::MISSILE_WEAPON => Some(loc::MISSILE_WEAPON),
                _ => None,
            };
        }
        objects.push(ScriptedObject {
            locations: Some(loc::MISSILE_AMMO),
            stack: Some(100),
            ..held(0x8000_3000, "Arrow", item_type::MISSILE_WEAPON)
        });
        objects.extend(
            (0..350).map(|i| {
                super::tank::monster(0x8000_4000 + i, "Drudge", START_NS + 0.01, START_EW)
            }),
        );
        let mut files = SharedFiles::default();
        let mut run = tank_in(PluginRun::on_a_work_clock(3.0), &files, objects);
        run.world_mut().era_features.dual_wield = true;
        if style == "Bow" {
            run.world_mut().combat.current_style = 0x8000_003F;
            for (id, role) in [
                (0x8000_2007, combat_use::MISSILE),
                (0x8000_3000, combat_use::AMMO),
            ] {
                let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
                item.ammo_type = Some(1);
                item.combat_use = Some(role);
            }
        }
        for command in [
            "/tank set EnableBuffing false",
            "/tank set TargetSelectMethod 4",
            "/tank set Weapons Sword 0, Bow 0, Wand 0",
            "/tank set SummonPets true",
            "/tank monitor on",
        ] {
            run.type_line(command);
        }
        run.set(TANK, "main.quick:CombatStyle", style.into());
        run.click(TANK, "main.activity");
        run.click(TANK, "main.start");
        run.advance(12.0);
        let lines = run.console(TANK);
        assert_eq!(run.status(TANK), "running", "{style}: {lines:?}");
        assert!(
            !lines
                .iter()
                .any(|l| l.contains("time budget") || l.contains("error:")),
            "{style}: {lines:?}"
        );
        let sent = run.sent();
        assert_eq!(
            sent.iter().any(|s| s.ends_with(" 0x200000")),
            style == "Dual wield",
            "{style}: {sent:?} {lines:?}"
        );
        assert!(
            sent.iter().filter(|s| s.starts_with(attack)).count() >= 3,
            "{style}: {sent:?} {lines:?}"
        );
        let path = files.list(TANK).pop().expect("status file");
        let frame: serde_json::Value =
            serde_json::from_str(&read(&files, &path).unwrap()).expect("JSON snapshot");
        assert!(frame["attacks"].as_u64().unwrap() >= 2, "{style}: {frame}");
        assert!(frame["weapon"].is_string(), "{style}: {frame}");
        if style == "Dual wield" {
            assert!(frame["offhand"].is_string(), "{frame}");
        } else if style == "Bow" {
            assert_eq!(frame["ammo"], "Arrow", "{frame}");
            assert!(frame["loaded"].as_u64().unwrap() > 0);
        }
        if style == "War magic" {
            assert_eq!(frame["last_attack"], "Flame Bolt I");
        } else {
            assert_eq!(frame["last_attack"], frame["weapon"]);
        }
    }
}
