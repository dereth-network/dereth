//! Behaviour: none (the host's own hook table and reading of the game's action map, against the
//! installed client)
//!
//! The player's keys for the plugins, against the installed client: the place where the client's
//! keyboard and mouse handler keeps the handler of every key is the one its own setting and taking
//! back of that handler use, and the rows the host lists are every action of the installed action
//! map a player may give a key, each by its name.

use dereth_client_sdk::contract::actions::names::action_for_enum_name;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::primitives::DataId;
use dereth_plugin_host_retail::keys::Catalogue;
use dereth_plugin_host_retail::table::Table;

/// Whether the function at `entry`'s address holds `instruction` (an opcode, then a byte naming
/// the place) within its first bytes.
fn holds(image: &[u8], table: &Table, entry: &str, instruction: &[u8]) -> bool {
    let at = (table.entry(entry).expect(entry).address - table.client.image_base) as usize;
    image[at..at + 0x140]
        .windows(instruction.len())
        .any(|w| w == instruction)
}

#[test]
fn the_handler_of_every_key_is_kept_where_the_clients_own_setting_and_taking_back_keep_it() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = crate::mapped(&file);
    let place = u8::try_from(
        table
            .entry("input-manager")
            .and_then(|e| e.field("key_catcher"))
            .expect("the field"),
    )
    .expect("a byte's offset");
    // Setting it: the handler held read, and the new one written, through the handler's own
    // register; taking it back: the one held compared with the one let go.
    assert!(holds(&image, &table, "catch-keys", &[0x8B, 0x47, place]));
    assert!(holds(&image, &table, "catch-keys", &[0x89, 0x77, place]));
    assert!(holds(
        &image,
        &table,
        "stop-catching-keys",
        &[0x39, 0x7E, place]
    ));
}

#[test]
fn the_rows_the_host_lists_are_every_action_of_the_installed_action_map_a_player_may_give_a_key() {
    let store = RetailDatStore::open_dir(&dereth_dat::testing::dat_dir()).expect("the data files");
    let bytes = store
        .read_portal(DataId(0x2600_0000))
        .expect("the action map");
    let map = dereth_input::ActionMap::read(&bytes).expect("it reads");
    let bindable = map
        .entries()
        .filter(|(m, a, _)| map.is_user_bindable(*m, *a))
        .count();
    let catalogue = Catalogue::of_action_map(&map);
    assert_eq!(catalogue.rows().len(), bindable);
    assert_eq!(
        bindable, 306,
        "the installed action map's actions a player may give a key"
    );
    // Each by its name in the key map file, which names it back.
    for r in catalogue.rows() {
        assert_eq!(
            action_for_enum_name(&r.name).map(|a| a.0),
            Some(r.action),
            "{}",
            r.name
        );
        assert!(r.name.parse::<u32>().is_err(), "{} has no name", r.action);
    }
    let (_, maps) = catalogue
        .action("UseQuickSlot_5")
        .expect("the fifth shortcut");
    assert_eq!(maps, [0x1000_000C]);
    assert!(catalogue.sharing(0x1000_000C).contains(&0x1000_000C));
}
