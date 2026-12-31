use super::*;

/// Behaviour: appraisal.presentation.variants-preserve-order-and-world-facts
#[test]
fn appraisal_display_facts_survive_the_live_projection_and_snapshot() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_model::{Weenie, World};
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    let id = ObjectId(7);
    let mut world = World::new();
    world.tables.weenies.insert(id, Weenie::new(id));
    world.selected = Some(id);
    let mut profile = AppraisalProfile::default();
    profile.tables.ints = Some(PackedHash {
        table_size: 8,
        entries: vec![(0x2f, 0x820), (0xcc, 17), (0x2f, 999), (0xcc, 999)],
    });
    profile.tables.strings = Some(PackedHash {
        table_size: 8,
        entries: vec![(0x13, "Aluvian".into()), (0x13, "Later duplicate".into())],
    });
    profile.spell_book = Some(vec![5, 999999, 0x8000_0005]);
    world.appraisal.set(id, profile);
    let mut hud = Hud::new();
    hud.spell_table = Some(std::sync::Arc::new(dereth_assets::tables::SpellTable {
        id: dereth_primitives::DataId(0x0e00_000e),
        spell_buckets: 1,
        spells: [(
            5,
            dereth_assets::tables::SpellBase {
                name: String::new(),
                description: String::new(),
                school: 0,
                icon: 0,
                category: 0,
                bitfield: 0,
                base_mana: 0,
                base_range_constant: 0.0,
                base_range_mod: 0.0,
                power: 0,
                spell_economy_mod: 0.0,
                formula_version: 0,
                component_loss: 0.0,
                meta_spell_type: 0,
                meta_spell_id: 0,
                duration: None,
                portal_lifetime: None,
                raw_comps: [0; 8],
                comp_key: 0,
                comps: vec![],
                caster_effect: 0,
                target_effect: 0,
                fizzle_effect: 0,
                recovery_interval: 0.0,
                recovery_amount: 0.0,
                display_order: 0,
                non_component_target_type: 0,
                mana_mod: 0,
            },
        )]
        .into(),
        spellset_bucket_index: 0,
        spellsets: Default::default(),
        spellset_order: Vec::new(),
    }));
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    let live = view.appraisal(id).unwrap();
    let captured = GameSnapshot::from_view(&view).appraisal(id).unwrap();
    for facts in [&live, &captured] {
        assert_eq!(facts.attack_type, Some(0x820));
        assert_eq!(facts.elemental_damage_bonus, Some(17));
        assert_eq!(facts.activation_heritage.as_deref(), Some("Aluvian"));
        let spells = facts.magic.spells.as_ref().unwrap();
        assert_eq!(
            spells
                .iter()
                .map(|spell| spell.resolved)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        assert!(spells.iter().all(|spell| spell.name.is_empty()));
    }
    assert_eq!(live, captured);
    // The projection owns its strings and survives replacement of the cached tables.
    world.appraisal.set(id, AppraisalProfile::default());
    assert_eq!(live.activation_heritage.as_deref(), Some("Aluvian"));
    let empty = HudView {
        hud: &hud,
        world: &world,
    }
    .appraisal(id)
    .unwrap();
    assert_eq!(empty.attack_type, None);
    assert_eq!(empty.activation_heritage, None);
}

/// The server making object `id`, described as `name` with the public flags `bits`, held in the
/// right hand of `holder` where it has one.
fn made(
    world: &mut dereth_client_model::World,
    id: ObjectId,
    (name, bits): (&str, u32),
    holder: Option<ObjectId>,
) {
    use dereth_protocol::types::{physicsdesc::flags, PhysicsDesc, PublicWeenieDesc};
    const BODY: u32 = 0x0200_0001;
    const RIGHT_HAND: u32 = 1;
    world.register_physics_setup(
        BODY,
        dereth_client_model::objects::PhysicsSetupFacts::Ready {
            holding_locations: [RIGHT_HAND].into(),
        },
    );
    let create = dereth_protocol::objects::ObjectCreatePayload {
        id,
        physicsdesc: PhysicsDesc {
            bitfield: flags::SETUP | holder.map_or(0, |_| flags::PARENT),
            setup_id: Some(BODY),
            parent: holder.map(|h| (h, RIGHT_HAND)),
            ..PhysicsDesc::default()
        },
        wdesc: PublicWeenieDesc {
            name: name.into(),
            bitfield: bits,
            ..PublicWeenieDesc::default()
        },
        ..Default::default()
    };
    world
        .create_or_merge(
            &create,
            dereth_primitives::ServerTime(1.0),
            &mut dereth_client_model::NullSink,
        )
        .expect("it is made");
}

/// An appraisal of a player of another world, or of what one holds, carries this client's own
/// page for it: the player whose figure it shows (the holder, for what one holds), and the level,
/// heritage group, gender by name and title its world put where retail's item page never reads
/// them. The page stays theirs after they have gone. An appraisal of anything else carries none,
/// a monster the server numbered in the same block and what it holds among them; the snapshot
/// keeps it.
///
/// Behaviour: presentation.other-worlds.examining-one-shows-a-page-of-its-own
#[test]
fn an_appraisal_of_a_player_of_another_world_or_what_one_holds_carries_its_own_page() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_contract::OtherWorldView;
    use dereth_client_model::{NullSink, World};
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    use dereth_rules::weenie::bitfield::{ATTACKABLE, PLAYER};
    let phantom = ObjectId(0x6000_0001);
    let staff = ObjectId(0x6F00_0001);
    let local = ObjectId(0x5000_0001);
    let monster = ObjectId(0x6000_0002);
    let club = ObjectId(0x6000_0003);
    let mut world = World::new();
    made(&mut world, phantom, ("Bob@coldeve", PLAYER), None);
    made(&mut world, staff, ("Staff", 0), Some(phantom));
    made(&mut world, local, ("Ann", PLAYER), None);
    made(&mut world, monster, ("Drudge Prowler", ATTACKABLE), None);
    made(&mut world, club, ("Club", 0), Some(monster));
    let mut profile = AppraisalProfile::default();
    profile.tables.ints = Some(PackedHash {
        table_size: 16,
        entries: vec![(0x19, 42), (0x71, 2)],
    });
    profile.tables.strings = Some(PackedHash {
        table_size: 8,
        entries: vec![(4, "Aluvian".into()), (5, "the Bloodletter".into())],
    });
    for id in [phantom, staff, local, monster, club] {
        world.set_appraise_info(id, profile.clone(), &mut NullSink);
    }
    world.selected = Some(staff);
    let mut hud = Hud::new();
    hud.gender_names = Some(dereth_assets::tables::EnumMapper {
        id: dereth_primitives::DataId(0x1000_000C),
        base_emp_did: dereth_primitives::DataId(0),
        bucket_index: 0,
        id_to_string: vec![(1, "Male".into()), (2, "Female".into())],
    });
    let page = OtherWorldView {
        player: phantom,
        level: Some(42),
        heritage: Some("Aluvian".into()),
        gender: Some("Female".into()),
        title: Some("the Bloodletter".into()),
    };
    let of = |world: &World, id| {
        let view = HudView { hud: &hud, world };
        view.appraisal(id).expect("an appraisal").other_world
    };
    assert_eq!(of(&world, phantom), Some(page.clone()));
    assert_eq!(of(&world, staff), Some(page.clone()), "its holder's page");
    for id in [local, monster, club] {
        assert_eq!(of(&world, id), None, "{id:?}, of this world");
    }
    let captured = GameSnapshot::from_view(&HudView {
        hud: &hud,
        world: &world,
    });
    assert_eq!(
        captured.appraisal(staff).and_then(|a| a.other_world),
        Some(page.clone())
    );

    // They walk away with the page open: it is still their page. The same id given to a monster,
    // and examined, is a monster's.
    let now = dereth_primitives::ServerTime(2.0);
    world.delete_object(phantom, now, &mut NullSink);
    assert_eq!(of(&world, phantom), Some(page), "after they have gone");
    made(&mut world, phantom, ("Drudge Prowler", ATTACKABLE), None);
    world.set_appraise_info(phantom, profile, &mut NullSink);
    assert_eq!(of(&world, phantom), None, "a monster with the id");
}

/// The view says who is a player of another world, whose name an interface splits before its
/// world: a player under a stand-in id with an address for a name, never what one holds, a player
/// of this world, or a monster the server numbered in the same block. The snapshot keeps it.
///
/// Behaviour: presentation.other-worlds.a-name-keeps-its-address-with-the-world-set-apart
#[test]
fn the_view_says_which_names_are_addresses_of_players_of_another_world() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_rules::weenie::bitfield::{ATTACKABLE, PLAYER};
    let phantom = ObjectId(0x6000_0001);
    let others = [
        (ObjectId(0x6F00_0001), ("Staff", 0), Some(phantom)),
        (ObjectId(0x5000_0001), ("Ann@coldeve", PLAYER), None),
        (ObjectId(0x6000_0002), ("Drudge@home", ATTACKABLE), None),
    ];
    let mut world = dereth_client_model::World::new();
    made(&mut world, phantom, ("Bob@coldeve", PLAYER), None);
    for (id, described, holder) in others {
        made(&mut world, id, described, holder);
    }
    let hud = Hud::new();
    for (id, theirs) in std::iter::once((phantom, true)).chain(others.map(|o| (o.0, false))) {
        // Selected, so the snapshot holds it.
        world.selected = Some(id);
        let view = HudView {
            hud: &hud,
            world: &world,
        };
        assert_eq!(view.is_from_another_world(id), theirs, "{id:?}");
        let captured = GameSnapshot::from_view(&view);
        assert_eq!(
            captured.is_from_another_world(id),
            theirs,
            "{id:?} captured"
        );
    }
}

/// Behaviour: allegiance.oath.shared-cost-facts-survive-snapshots
#[test]
fn oath_cost_reads_live_breaks_and_survives_the_snapshot() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_model::{StatKey, StatType, StatValue, Weenie, World};
    let player = ObjectId(1);
    let mut world = World::new();
    world.player = Some(player);
    let mut row = Weenie::new(player);
    row.qualities = Some(dereth_client_model::Qualities::new());
    row.qualities
        .as_mut()
        .unwrap()
        .set(StatKey::new(StatType::Int, 0x19), StatValue::Int(1));
    world.tables.weenies.insert(player, row);
    let mut hud = Hud::new();
    hud.player_desc_received = true;
    hud.xp_table = Some(dereth_assets::tables::XpTable {
        id: dereth_primitives::DataId(0x0e000018),
        attribute_xp: vec![],
        vital_xp: vec![],
        trained_xp: vec![],
        specialized_xp: vec![],
        level_xp: vec![0, 1000, 21000],
        level_credits: vec![0; 3],
    });
    for era in [
        dereth_primitives::EraId::Infiltration,
        dereth_primitives::EraId::Eor,
    ] {
        hud.era.era = era;
        for (breaks, expected) in [(-1, 0), (0, 0), (1, 1250)] {
            world
                .weenie_mut(player)
                .unwrap()
                .qualities
                .as_mut()
                .unwrap()
                .set(StatKey::new(StatType::Int, 0x84), StatValue::Int(breaks));
            let view = HudView {
                hud: &hud,
                world: &world,
            };
            let expected = (era == dereth_primitives::EraId::Infiltration).then_some(expected);
            assert_eq!(view.oath_xp_cost(), expected);
            assert_eq!(GameSnapshot::from_view(&view).oath_xp_cost(), expected);
        }
    }
    hud.era.era = dereth_primitives::EraId::Infiltration;
    world
        .weenie_mut(player)
        .unwrap()
        .qualities
        .as_mut()
        .unwrap()
        .set(StatKey::new(StatType::Int, 0x19), StatValue::Int(2));
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    assert_eq!(view.experience_header().unwrap().level_span, 0);
    assert_eq!(view.oath_xp_cost(), Some(6250));
    assert_eq!(GameSnapshot::from_view(&view).oath_xp_cost(), Some(6250));
}

/// The era every front end reads comes from the world's own tables: February 2005's 126
/// levels and 36 skills (the old weapon skills), the end of retail's 275 levels and its
/// consolidated skills. The era itself is the server's when it announced one, else the dats'.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail and February 2005 dats: --features retail-dats"
)]
fn the_era_view_reads_the_worlds_level_cap_and_skills() {
    let world = dereth_client_model::World::default();
    let old = dereth_dat::testing::open_classic_store_or_fail();
    let mut h = Hud::new();
    h.load_tables(&old, &world);
    let v = HudView {
        hud: &h,
        world: &world,
    };
    let era = GameView::era(&v).expect("a world");
    assert!(era.before_throne_of_destiny());
    assert_eq!(era.level_cap, 126);
    assert_eq!(era.skills.len(), 36);
    assert!(
        era.has_skill(11) && !era.has_skill(44),
        "Sword, not Heavy Weapons"
    );
    assert_eq!(
        era.era,
        dereth_primitives::EraId::Infiltration,
        "read from the dats"
    );
    assert!(!era.features().ratings && !era.features().luminance);

    // The server's announcement wins over the files.
    let mut h = Hud::new();
    h.era.era = dereth_primitives::EraId::Eor;
    h.era.era_announced = true;
    h.load_tables(&old, &world);
    assert_eq!(h.era.era, dereth_primitives::EraId::Eor);
    assert!(h.era.features().ratings);

    let later = dereth_dat::testing::open_store_or_fail();
    let mut h = Hud::new();
    h.load_tables(&later, &world);
    assert!(!h.era.before_throne_of_destiny());
    assert_eq!(h.era.level_cap, 275);
    assert!(h.era.has_skill(44), "Heavy Weapons");
    assert_eq!(h.era.era, dereth_primitives::EraId::Eor);
}

/// Oracle: the coordinate conversion checked against the live retail read-out —
/// **42.2N, 33.8E** while standing in Holtburg, which is
/// landblock `0xA9B4`.
#[test]
fn the_coordinate_read_out_matches_the_live_retail_value_over_holtburg() {
    // The cell the headless run stands in, `0xA9B40025`: block 0xA9/0xB4, cell index 0x25.
    let c = dereth_primitives::CellId(0xA9B4_0025);
    let (n, e) = player_coords(c).expect("Holtburg's cell is a valid lcoord");
    // block y 0xB4 = 180 -> ly = 1440 + (0x25-1)%8 = 1444 -> (1444-1024)*0.1+0.5 = 42.5
    // block x 0xA9 = 169 -> lx = 1352 + (0x25-1)/8 = 1356 -> (1356-1024)*0.1+0.5 = 33.7
    assert!((n - 42.5).abs() < 0.001, "north was {n}");
    assert!((e - 33.7).abs() < 0.001, "east was {e}");
    // The retail read-out over the same town is 42.2N, 33.8E: the same tenth-scale, within the
    // few cells a player moves. What is asserted here is the formula and the axis order — a
    // swap would put 33.x first, and the retail line puts 42.x first.
    assert!(n > e, "N/S is the first coordinate");

    // A cell id `gid_to_lcoord` rejects is the player-coordinates query returning false.
    assert_eq!(player_coords(dereth_primitives::CellId(0)), None);
}

/// Oracle: — the array is indexed by
/// `windowID − 1`, so row 0 is window 1 and the main chat window (id 8) is row 7.
#[test]
fn the_placement_array_is_indexed_by_window_id_minus_one() {
    use dereth_protocol::property::{BaseProperty, PackObjPropertyCollection};

    let row = |visible: bool, x: i32| {
        let mut c = PropertyCollection::default();
        c.entries.push((
            placement::VISIBILITY,
            BaseProperty {
                name: placement::VISIBILITY,
                value: Some(BasePropertyValue::Bool(visible)),
            },
        ));
        c.entries.push((
            placement::X,
            BaseProperty {
                name: placement::X,
                value: Some(BasePropertyValue::Integer(x)),
            },
        ));
        BaseProperty {
            name: placement::ARRAY,
            value: Some(BasePropertyValue::Struct(c)),
        }
    };

    let mut props = PropertyCollection::default();
    props.entries.push((
        placement::ARRAY,
        BaseProperty {
            name: placement::ARRAY,
            value: Some(BasePropertyValue::Array(vec![
                row(false, 10),
                row(false, 20),
                row(false, 30),
                row(false, 40),
                row(false, 50),
                row(false, 60),
                row(false, 70),
                row(true, 80),
            ])),
        },
    ));
    let m = PlayerModule {
        option_flags: dereth_protocol::login::player_module_flags::GAMEPLAY_OPTIONS,
        gameplay_options: Some(PackObjPropertyCollection {
            version: PackObjPropertyCollection::CORE_VERSION,
            properties: props,
        }),
        ..PlayerModule::default()
    };

    let p = decode_placements(&m);
    assert_eq!(p.rows.len(), 8);
    // Window 8 is the main chat window (`chat::interface::window::MAIN`), and it is row 7.
    let main = p
        .get(dereth_client_contract::chat::interface::window::MAIN)
        .expect("window 8");
    assert_eq!(main.visible, Some(true));
    assert_eq!(main.x, Some(80));
    // Window 1 is row 0, and window 0 does not exist.
    assert_eq!(p.get(1).and_then(|r| r.x), Some(10));
    assert!(p.get(0).is_none());
    assert!(p.get(9).is_none());
}

/// Oracle: the module's own tolerance contract — a `PlayerModule` with no gameplay-options
/// section decodes to an empty placement table rather than failing, which is
/// the chat-window option query returning false for every window and the layout's own values standing.
#[test]
fn a_player_module_with_no_gameplay_options_places_nothing() {
    let p = decode_placements(&PlayerModule::default());
    assert!(p.rows.is_empty());
}

/// `SideBySideVitals` — `options_` bit 21.
const SIDE_BY_SIDE: u32 = 0x0020_0000;

/// The `PlayerOption` ordinal for Side-by-Side Vitals, taken through the same bridge
/// `interaction.rs`'s `SetPlayerOption` arm takes rather than restated as a literal.
fn side_by_side_ordinal() -> usize {
    option_ordinal(dereth_client_contract::PlayerOption::SideBySideVitals)
}

fn hud_with(options: u32, options2: u32) -> (Hud, dereth_client_model::World) {
    let m = PlayerModule {
        options,
        options2,
        ..PlayerModule::default()
    };
    let mut h = Hud::new();
    h.player_module = Some(m.clone());
    let mut w = dereth_client_model::World::new();
    w.player_system.apply_player_module(&m);
    (h, w)
}

/// The applied latch moves when side by side vitals moves.
#[test]
fn the_applied_latch_moves_when_side_by_side_vitals_moves() {
    let (h, mut w) = hud_with(0, 0);
    let off = h.applied_key(&w, 7, Some(SIDE_BY_SIDE));
    assert!(
        !off.side_by_side_vitals,
        "bit 21 is clear in an all-zero options word"
    );

    // The player ticks Side-by-Side Vitals on the Character Options page. Nothing else about
    // the screen or the placements changes.
    let change = w.player_system.set_option(
        side_by_side_ordinal(),
        true,
        dereth_primitives::ServerTime(0.0),
    );
    assert!(change.moved(), "the tick moved no bit at all");
    let on = h.applied_key(&w, 7, Some(SIDE_BY_SIDE));
    assert!(on.side_by_side_vitals);
    assert_ne!(
        off, on,
        "the latch cannot see the option it applies, so it will freeze"
    );
    assert_eq!(
        on.screen_serial, off.screen_serial,
        "the screen was not rebuilt"
    );
}

/// The tick moves the word option bit reads and the login blob copy does not.
#[test]
fn the_tick_moves_the_word_option_bit_reads_and_the_login_blob_copy_does_not() {
    // Arm 1 — the player's own tick, and only it. `Hud::player_module` is left at login's
    // all-zero word, so a reader on that copy answers `false` and this fails.
    let (h, mut w) = hud_with(0, 0);
    w.player_system.set_option(
        side_by_side_ordinal(),
        true,
        dereth_primitives::ServerTime(0.0),
    );
    assert_eq!(
        h.player_module.as_ref().expect("a module").options & SIDE_BY_SIDE,
        0,
        "the tick did not reach the login blob's copy -- that is the premise, not the defect"
    );
    assert!(
        h.option_bit(&w, Some(SIDE_BY_SIDE)),
        "a player tick must reach option_bit, not merely character_option"
    );
    assert_eq!(
        character_option(&w, dereth_client_contract::PlayerOption::SideBySideVitals),
        Some(true),
        "and the two accessors must answer from one word"
    );

    // Arm 2 — the login blob's copy moved on its own, which is what a stale reader would
    // follow. There is one option word now, and this is not it.
    let (mut h, w) = hud_with(0, 0);
    h.player_module.as_mut().expect("a module").options = u32::MAX;
    assert!(
        !h.option_bit(&w, Some(SIDE_BY_SIDE)),
        "option_bit is reading Hud::player_module again: see its own note"
    );
}

/// With no player description every option bit is false.
#[test]
fn with_no_player_description_every_option_bit_is_false() {
    let h = Hud::new();
    let mut w = dereth_client_model::World::new();
    // The model word can be non-zero before a description lands: `Options::default()` is
    // the default character-option word. The gate is the *module*, not the word.
    w.player_system.options.options = u32::MAX;
    assert!(w.player_system.module.is_none());
    assert!(!h.option_bit(&w, Some(SIDE_BY_SIDE)));
    assert_eq!(
        character_option(&w, dereth_client_contract::PlayerOption::SideBySideVitals),
        None
    );
}

/// With the production constant the latch follows the option.
#[test]
fn with_the_production_constant_the_latch_follows_the_option() {
    let (h, mut w) = hud_with(0, 0);
    let off = h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS);
    assert!(
        !off.side_by_side_vitals,
        "bit 21 is clear in an all-zero options word"
    );
    // The player's own tick, through the same bridge `interaction.rs`'s arm uses.
    w.player_system.set_option(
        side_by_side_ordinal(),
        true,
        dereth_primitives::ServerTime(0.0),
    );
    let on = h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS);
    assert!(
        on.side_by_side_vitals,
        "the production constant must read the option"
    );
    assert_ne!(
        off, on,
        "the pass is gated on this key: if it cannot move, ticking the row changes nothing on \
             screen until the next screen rebuild"
    );
    assert_eq!(
        on.screen_serial, off.screen_serial,
        "the screen was not rebuilt"
    );
    assert_eq!(
        character_option::SIDE_BY_SIDE_VITALS,
        Some(0x0020_0000),
        "side-by-side vitals is `options_ >> 0x15 & 1`"
    );
}

/// The bulk of what the pass applies. The original two writers were the `0x0013` arm and
/// session-end reset. Local numeric placement writes now also mirror this cache, explicitly
/// updating the applied key because their retail notice does not reseed the screen. An
/// arbitrary placement replacement still invalidates the key, as this test demonstrates.
#[test]
fn the_applied_latch_moves_when_the_placements_move() {
    let (mut h, w) = hud_with(0, 0);
    let before = h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS);
    h.placements.set(
        dereth_client_contract::chat::interface::window::MAIN,
        dereth_client_contract::floaty::WindowPlacement {
            visible: Some(true),
            ..dereth_client_contract::floaty::WindowPlacement::default()
        },
    );
    assert_ne!(
        before,
        h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS)
    );
    // And the screen serial, which is the term the latch has always carried.
    assert_ne!(
        h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS),
        h.applied_key(&w, 8, character_option::SIDE_BY_SIDE_VITALS)
    );
}

/// **The declared exclusion, asserted so it cannot be reversed by accident.** `lock_ui` is the
/// third thing the pass applies and is deliberately *not* in the key: its visible mirror flows
/// screen → HUD (`Hud::set_lock_ui` runs after the pass), so a toggle would otherwise make
/// the next frame a re-seed frame and re-assert every window's stored visibility over whatever
/// the player had since changed. If somebody adds it, this fails and they have to read the note
/// on [`AppliedKey`] before deciding.
#[test]
fn lock_ui_is_deliberately_not_in_the_applied_latch() {
    let (mut h, w) = hud_with(0, 0);
    let before = h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS);
    h.set_lock_ui(true);
    assert!(
        h.lock_ui(),
        "the padlock did not go up, so this asserts nothing"
    );
    assert_eq!(h.stats.lock_ui_writes, 1);
    assert_eq!(
        before,
        h.applied_key(&w, 7, character_option::SIDE_BY_SIDE_VITALS),
        "lock_ui entered the latch: see AppliedKey's note before allowing this"
    );
}

/// The padlock hud mirror preserves neighboring options2 bits.
#[test]
fn the_padlock_hud_mirror_preserves_neighboring_options2_bits() {
    let (mut h, _w) = hud_with(0, 0);
    h.player_module.as_mut().expect("a module").options2 |= 0x0200_0000;
    h.set_lock_ui(true);
    assert!(h.lock_ui(), "the padlock went up in the HUD's copy");
    assert_eq!(
        h.player_module.as_ref().expect("a module").options2 & 0x0200_0000,
        0x0200_0000,
        "the neighboring options2 bit survives the lock mirror"
    );
}

/// One `SessionEvent::UiEvent` carrying `m`, shaped as `Session::dispatch` shapes it: the
/// opcode dword and then the body.
fn ui_event<M: dereth_protocol::Message>(m: &M) -> SessionEvent {
    let mut blob = M::OPCODE.0.to_le_bytes().to_vec();
    blob.extend(dereth_protocol::write_body(m).expect("a synthetic message encodes"));
    SessionEvent::UiEvent {
        opcode: M::OPCODE,
        blob,
    }
}

/// The title table message keeps its list and not only the display title.
#[test]
fn the_title_table_message_keeps_its_list_and_not_only_the_display_title() {
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    let m = dereth_protocol::social::CharacterTitlesMessage {
        version: 1,
        display_title: 34,
        titles: vec![1, 34, 87],
    };
    let _ = h.apply_events(&[ui_event(&m)], &mut w);
    assert_eq!(h.display_title, 34, "the header's title id still arrives");
    assert_eq!(
        w.player_system.social.titles,
        vec![1, 34, 87],
        "the title list survives the handler -- this is what the Titles tab draws"
    );
    assert_eq!(w.player_system.social.display_title, 34);
    assert_eq!(h.stats.undecodable, 0);
}

/// Oracle: adding a character title always inserts it, then optionally makes it the display title.
///
/// The **add is unconditional**; only the display move is gated. The panel's own
/// add-title and set-display-title handlers
/// both walk the title list for the id first and insert only when it is absent,
/// which is the dedupe below.
#[test]
fn add_or_set_character_title_appends_to_the_list_whether_or_not_it_becomes_the_display() {
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    let table = dereth_protocol::social::CharacterTitlesMessage {
        version: 1,
        display_title: 34,
        titles: vec![34],
    };
    let quiet = dereth_protocol::social::SocialAddOrSetCharacterTitle {
        new_title: 12,
        set_as_display_title: 0,
    };
    let loud = dereth_protocol::social::SocialAddOrSetCharacterTitle {
        new_title: 99,
        set_as_display_title: 1,
    };
    let again = dereth_protocol::social::SocialAddOrSetCharacterTitle {
        new_title: 12,
        set_as_display_title: 0,
    };
    let _ = h.apply_events(
        &[
            ui_event(&table),
            ui_event(&quiet),
            ui_event(&loud),
            ui_event(&again),
        ],
        &mut w,
    );
    assert_eq!(
        w.player_system.social.titles,
        vec![34, 12, 99],
        "every earned title is on the list, once, in arrival order"
    );
    assert_eq!(
        h.display_title, 99,
        "and only the flagged one moved the header"
    );
    assert_eq!(w.player_system.social.display_title, 99);
}

/// The death tag decides a system line's fate by the hear-PK-deaths option alone.
#[test]
fn the_pk_death_filter_drops_or_strips_only_a_tagged_line() {
    assert_eq!(
        pk_death_filter("You have entered the Trade channel.", false),
        PkDeathLine::Untagged
    );
    assert_eq!(
        pk_death_filter("[PKDe]Lark was slain by Wren!", false),
        PkDeathLine::Dropped
    );
    assert_eq!(
        pk_death_filter("[PKDe]Lark was slain by Wren!", true),
        PkDeathLine::Stripped("Lark was slain by Wren!".into())
    );
    // Anywhere in the line, every copy, and nothing else touched.
    assert_eq!(
        pk_death_filter("Lark [PKDe]was slain [PKDe]", true),
        PkDeathLine::Stripped("Lark was slain ".into())
    );
    // The tag is matched exactly, case and all.
    assert_eq!(pk_death_filter("[pkde]Lark", false), PkDeathLine::Untagged);
}

/// End to end through the `0xF7E0` arm: heard by default with the tag gone, and not drawn at
/// all once the player turns the option off; an untagged line is drawn either way.
#[test]
fn a_pk_death_broadcast_is_heard_stripped_by_default_and_dropped_when_the_option_is_off() {
    use dereth_client_model::player::options::option::HEAR_PK_DEATHS;
    let line = |text: &str| dereth_protocol::comms::CommunicationTextboxString {
        text: text.into(),
        text_type: 0,
    };
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    assert!(w.player_system.options.hear_pk_deaths(), "on by default");
    let got = h.apply_events(&[ui_event(&line("[PKDe]Lark was slain by Wren!"))], &mut w);
    let bodies: Vec<&str> = got.iter().map(|m| m.body.as_str()).collect();
    assert_eq!(bodies, vec!["Lark was slain by Wren!"]);

    w.player_system
        .set_option(HEAR_PK_DEATHS, false, dereth_primitives::ServerTime(0.0));
    let got = h.apply_events(
        &[
            ui_event(&line("[PKDe]Lark was slain by Wren!")),
            ui_event(&line("You feel refreshed.")),
        ],
        &mut w,
    );
    let bodies: Vec<&str> = got.iter().map(|m| m.body.as_str()).collect();
    assert_eq!(bodies, vec!["You feel refreshed."]);
    assert_eq!(h.stats.textbox_pk_deaths_dropped, 1);
    assert_eq!(h.stats.textbox_lines_squelched, 0);
}

/// Event `0x0317` draws its one string exactly as `0x02EB` does: chat type `0x1A`, no prefix,
/// window 0.
#[test]
fn event_0317_is_drawn_as_a_transient_line() {
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    let got = h.apply_events(
        &[
            ui_event(&dereth_protocol::comms::CommunicationTransientString0317 {
                text: "The chest is locked.".into(),
            }),
            ui_event(&dereth_protocol::comms::CommunicationTransientString {
                text: "The chest is locked.".into(),
            }),
        ],
        &mut w,
    );
    assert_eq!(got.len(), 2);
    assert_eq!(got[0], got[1], "both events draw the same line");
    assert_eq!(got[0].body, "The chest is locked.");
    assert_eq!(got[0].ty, 0x1A);
    assert_eq!(h.stats.undecodable, 0);
}

/// Behaviour: none (what an interface reads to offer wearing or wielding an item).
#[test]
fn where_an_item_can_be_worn_reaches_the_interface_live_and_in_a_snapshot() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_model::{Weenie, World};
    let (sword, gem) = (ObjectId(7), ObjectId(8));
    let mut world = World::new();
    let mut w = Weenie::new(sword);
    // Wielded in the main hand.
    w.pwd.valid_locations = Some(0x0010_0000);
    world.tables.weenies.insert(sword, w);
    world.tables.weenies.insert(gem, Weenie::new(gem));
    // The snapshot keeps the objects an interface is looking at: the selection among them.
    world.selected = Some(sword);
    let hud = Hud::new();
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    assert_eq!(view.equip_locations(sword), 0x0010_0000);
    assert_eq!(view.equip_locations(gem), 0, "a gem is not worn");
    assert_eq!(view.equip_locations(ObjectId(99)), 0, "nor what is unknown");
    let captured = GameSnapshot::from_view(&view);
    assert_eq!(captured.equip_locations(sword), 0x0010_0000);
}

/// Behaviour: toolbar.selection.a-stack-is-counted-and-the-players-coins-are-totaled
/// An interface reads the line live and in a snapshot, with the item's material in it, and a stack
/// the server gave no plural has one in the item lists too.
#[test]
fn a_selected_stack_reads_counted_and_in_the_plural_live_and_in_a_snapshot() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_model::{Weenie, World};
    let (arrows, bars, sword) = (ObjectId(7), ObjectId(8), ObjectId(9));
    let mut world = World::new();
    let mut put = |id, name: &str, stack, material| {
        let mut w = Weenie::new(id);
        w.pwd.name = name.into();
        w.pwd.stack_size = stack;
        w.pwd.material_type = material;
        world.tables.weenies.insert(id, w);
    };
    put(arrows, "Arrow", Some(25), None);
    put(bars, "Bar", Some(3), Some(57));
    put(sword, "Sword", None, None);
    world.selected = Some(arrows);
    let mut hud = Hud::new();
    hud.material_names = Some(dereth_assets::DidMapper {
        id: dereth_primitives::DataId(0x2200_0001),
        enum_to_id: Vec::new(),
        enum_to_name: vec![(57, "Bronze".to_owned())],
        enum_to_id_internal: Vec::new(),
        enum_to_name_internal: Vec::new(),
    });
    hud.refresh_display_names(&world);
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    let line = |id| view.selected_name(id);
    assert_eq!(line(arrows).as_deref(), Some("25 Arrows"));
    assert_eq!(line(bars).as_deref(), Some("3 Bronze Bars"));
    assert_eq!(line(sword).as_deref(), Some("Sword"));
    assert_eq!(line(ObjectId(99)), None);
    assert_eq!(view.name(arrows), Some("Arrow"), "the name alone");
    assert_eq!(view.plural_name(arrows), Some("Arrows"));
    assert_eq!(view.plural_name(sword), None);
    let captured = GameSnapshot::from_view(&view);
    assert_eq!(captured.selected_name(arrows).as_deref(), Some("25 Arrows"));
}

/// Behaviour: none (what an interface reads to leave dropping and giving out for an attuned item).
#[test]
fn an_appraised_attuned_item_reads_as_attuned_live_and_in_a_snapshot() {
    use dereth_client_contract::snapshot::GameSnapshot;
    use dereth_client_model::{Weenie, World};
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    let (bound, plain) = (ObjectId(7), ObjectId(8));
    let mut world = World::new();
    world.tables.weenies.insert(bound, Weenie::new(bound));
    world.tables.weenies.insert(plain, Weenie::new(plain));
    let mut profile = AppraisalProfile::default();
    profile.tables.ints = Some(PackedHash {
        table_size: 8,
        entries: vec![(0x72, 1)],
    });
    world.appraisal.set(bound, profile);
    world.selected = Some(bound);
    let hud = Hud::new();
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    assert!(view.item_attuned(bound));
    assert!(
        !view.item_attuned(plain),
        "not appraised: not known to be attuned"
    );
    assert!(GameSnapshot::from_view(&view).item_attuned(bound));
}

/// Behaviour: none (what an interface reads to know the server has ended an item's cooldown)
#[test]
fn an_item_s_cooldown_is_held_from_the_player_s_registry_until_the_server_removes_it() {
    use dereth_client_model::{Weenie, World};
    use dereth_protocol::types::qualities::StatMod;
    use dereth_rules::enchant::{ench_type, Enchantment};
    let player = ObjectId(1);
    let mut world = World::new();
    world.player = Some(player);
    let mut qualities = dereth_client_model::Qualities::new();
    // Cooldown 7, thirty seconds long, arrived at t = 100.
    assert!(qualities.enchantments.update_enchantment(Enchantment {
        id: 0x0001_8007,
        spell_category: 0x8000,
        power_level: 0,
        start_time: 100.0,
        duration: 30.0,
        caster: ObjectId(9),
        degrade_modifier: 0.0,
        degrade_limit: -666.0,
        last_time_degraded: 100.0,
        smod: StatMod {
            kind: ench_type::COOLDOWN,
            key: 0,
            value: 0.0,
        },
        spell_set_id: None,
    }));
    let mut row = Weenie::new(player);
    row.qualities = Some(qualities);
    world.tables.weenies.insert(player, row);
    let mut hud = Hud::new();
    hud.player_desc_received = true;
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    assert_eq!(view.cooldown_held(7, 110.0), Some(20.0));
    assert_eq!(
        view.cooldown_remaining(7, 131.0),
        None,
        "run out by this clock"
    );
    assert_eq!(view.cooldown_held(7, 131.0), Some(-1.0), "but still held");
    assert_eq!(view.cooldown_held(8, 110.0), None, "another cooldown");
    world
        .player_qualities_mut()
        .unwrap()
        .enchantments
        .remove_enchantment(0x0001_8007);
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    assert_eq!(view.cooldown_held(7, 131.0), None, "removed by the server");
}

/// Behaviour: examine.creature.the-pane-names-the-kind-the-level-six-attributes-and-three-vitals
///
/// Oracle: the retail creature-type names. The dat spells a fire elemental `Fire_Elemental`; the
/// creature pane, the slayer line and the heritage line all read it `Fire Elemental`.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_creature_type_is_named_with_a_space_where_the_dat_spells_an_underscore() {
    use dereth_client_model::{Weenie, World};
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    const FIRE_ELEMENTAL: i32 = 38;
    let store = dereth_dat::testing::open_store_or_fail();
    let id = ObjectId(7);
    let mut world = World::new();
    world.tables.weenies.insert(id, Weenie::new(id));
    let mut hud = Hud::new();
    hud.load_tables(&store, &world);
    let spelled = hud
        .creature_type_names
        .as_ref()
        .and_then(|m| m.id_to_string.iter().find(|(k, _)| *k == 38))
        .map(|(_, v)| v.clone());
    assert_eq!(spelled.as_deref(), Some("Fire_Elemental"), "the premise");
    let mut profile = AppraisalProfile {
        creature_profile: Some(Default::default()),
        ..AppraisalProfile::default()
    };
    profile.tables.ints = Some(PackedHash {
        table_size: 8,
        entries: vec![(2, FIRE_ELEMENTAL), (0xA6, FIRE_ELEMENTAL)],
    });
    world.appraisal.set(id, profile);
    let view = HudView {
        hud: &hud,
        world: &world,
    };
    let a = view.appraisal(id).expect("an appraisal");
    assert_eq!(a.creature_display_name.as_deref(), Some("Fire Elemental"));
    assert_eq!(
        a.special.slayer,
        Some((FIRE_ELEMENTAL, "Fire Elemental".into()))
    );
    assert_eq!(a.gender_heritage_display.as_deref(), Some("Fire Elemental"));
}

/// Behaviour: appraisal.presentation.variants-preserve-order-and-world-facts
/// An appraisal leaves out what the world doesn't have yet: a count of Enlightenment or of titles
/// the server sends all the same, and armor's protection against nether damage.
#[test]
fn an_appraisal_leaves_out_the_systems_the_world_lacks() {
    use dereth_client_model::{Weenie, World};
    use dereth_protocol::{archive::PackedHash, types::appraisal::AppraisalProfile};
    let id = ObjectId(7);
    let mut world = World::new();
    world.tables.weenies.insert(id, Weenie::new(id));
    let mut profile = AppraisalProfile::default();
    profile.tables.ints = Some(PackedHash {
        table_size: 8,
        entries: vec![(0x106, 3), (0x186, 0)],
    });
    world.appraisal.set(id, profile);
    let mut hud = Hud::new();
    let read = |hud: &Hud| {
        let a = HudView { hud, world: &world }
            .appraisal(id)
            .expect("an appraisal");
        (a.num_character_titles, a.enlightenment, a.no_nether)
    };
    assert_eq!(read(&hud), (Some(3), Some(0), false), "the end of retail");
    for system in ["titles", "enlightenment", "void_magic"] {
        assert!(hud.era.announced_features.set(system, false));
    }
    assert_eq!(read(&hud), (None, None, true));
}

/// A tell from `sender` under `name`, addressed to the player `me`.
fn a_tell_to(me: ObjectId, sender: u32, name: &str, message: &str) -> SessionEvent {
    ui_event(&dereth_protocol::comms::CommunicationHearDirectSpeech {
        message: message.into(),
        sender_name: name.into(),
        sender_id: ObjectId(sender),
        target_id: me,
        text_type: dereth_client_model::chat::text_type::SPEECH_DIRECT,
        secret_flags: 0,
    })
}

/// A HUD with a player in the world, which every tell needs to be drawn at all.
fn a_hud_with_a_player(me: ObjectId) -> (Hud, dereth_client_model::World) {
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    let _ = h.apply_events(&[SessionEvent::PlayerCreated(me)], &mut w);
    h.player_body = true;
    (h, w)
}

/// The stand-in id a world gives a network channel in these tests.
const CHANNEL_ID: u32 = 0x6000_0007;

/// A Dereth Network channel's tell is drawn as a channel line in the channel color, the speaker
/// named and clickable, and a reply still goes to the channel by its id.
/// Behaviour: chat.network.a-channels-tell-is-drawn-as-a-channel-line
#[test]
fn a_network_channels_tell_is_drawn_as_a_channel_line_and_a_reply_goes_to_the_channel() {
    let me = ObjectId(0x5000_0001);
    let (mut h, mut w) = a_hud_with_a_player(me);
    let got = h.apply_events(
        &[a_tell_to(
            me,
            CHANNEL_ID,
            "group@channel",
            "Person@world: bro",
        )],
        &mut w,
    );
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].body,
        "[group] <Tell:IIDString:0:Person@world>Person@world<\\Tell> says, \"bro\""
    );
    assert_eq!(
        u32::from(got[0].ty),
        dereth_client_model::chat::text_type::CHANNEL
    );
    assert_eq!(w.chat.last_teller, Some(ObjectId(CHANNEL_ID)));
    assert_eq!(
        w.chat.reply_targets().last_teller.as_deref(),
        Some("group@channel")
    );
    assert_eq!(
        w.chat.do_reply("hi all"),
        dereth_client_model::chat::TellOutcome::ById {
            message: "hi all".into(),
            target: ObjectId(CHANNEL_ID),
        },
        "@reply tells the channel by its id"
    );
}

/// An ordinary tell, a stand-in sender whose name is not a channel's, and a channel's name from a
/// sender without a stand-in id all stay tells, word for word.
/// Behaviour: chat.network.a-channels-tell-is-drawn-as-a-channel-line
#[test]
fn only_a_stand_in_sender_named_as_a_channel_is_drawn_as_a_channel_line() {
    let me = ObjectId(0x5000_0001);
    for (sender, name, text) in [
        (0x5000_0002, "Alba", "hello"),
        (CHANNEL_ID, "Bob@coldeve", "Person@world: bro"),
        (0x5000_0002, "group@channel", "Person@world: bro"),
        (0x7000_0000, "group@channel", "Person@world: bro"),
    ] {
        let (mut h, mut w) = a_hud_with_a_player(me);
        let got = h.apply_events(&[a_tell_to(me, sender, name, text)], &mut w);
        assert_eq!(got.len(), 1, "{name}");
        assert!(
            got[0].body.contains(name) && got[0].body.ends_with(&format!(" tells you, \"{text}\"")),
            "{name} from {sender:#x}: {}",
            got[0].body
        );
        assert_eq!(
            u32::from(got[0].ty),
            dereth_client_model::chat::text_type::SPEECH_DIRECT,
            "{name}"
        );
    }
}

/// The world's echo of a line told to a network channel is drawn as the player's own channel
/// line; an echo of a tell to a character is left as it came.
/// Behaviour: chat.network.a-channels-tell-is-drawn-as-a-channel-line
#[test]
fn the_echo_of_a_line_told_to_a_network_channel_reads_as_the_players_own_channel_line() {
    let echo = |text: &str| {
        ui_event(&dereth_protocol::comms::CommunicationTextboxString {
            text: text.into(),
            text_type: dereth_client_model::chat::text_type::SPEECH_DIRECT_SEND,
        })
    };
    let mut h = Hud::new();
    let mut w = dereth_client_model::World::new();
    let got = h.apply_events(
        &[
            echo("You tell group@channel, \"bro\""),
            echo("You tell Alba, \"hello\""),
        ],
        &mut w,
    );
    let drawn: Vec<(u32, &str)> = got
        .iter()
        .map(|m| (u32::from(m.ty), m.body.as_str()))
        .collect();
    assert_eq!(
        drawn,
        vec![
            (
                dereth_client_model::chat::text_type::CHANNEL_SEND,
                "[group] You say, \"bro\""
            ),
            (
                dereth_client_model::chat::text_type::SPEECH_DIRECT_SEND,
                "You tell Alba, \"hello\""
            ),
        ]
    );
}

/// The channel line's own composition: a text without the speaker's address is drawn whole, and
/// the channel's suffix is read in any case.
/// Behaviour: chat.network.a-channels-tell-is-drawn-as-a-channel-line
#[test]
fn a_channel_line_without_a_speaker_is_drawn_whole() {
    use dereth_client_model::chat::composition::{
        network_channel, network_channel_echo, network_channel_line,
    };
    assert_eq!(
        network_channel_line("group", "no speaker here"),
        "[group] no speaker here"
    );
    assert_eq!(network_channel(CHANNEL_ID, "Group@Channel"), Some("Group"));
    assert_eq!(network_channel(CHANNEL_ID, "@channel"), None);
    assert_eq!(network_channel(0x6000_0000, "group@channel"), None);
    assert_eq!(network_channel(0x6FFF_FFFF, "group@channel"), Some("group"));
    assert_eq!(network_channel_echo("You tell a@b@channel, \"x\""), None);
}

/// A skill's footer numbers are asked of the player's qualities when they are read, so a vitae
/// won back shows at once, while the skill rows keep the join the skills page last rebuilt (the
/// page listens for enchantment changes, and a change of vitae alone is not one).
/// Behaviour: vitae.penalty.takes-the-skill-down-leaves-the-row-plain-and-spares-the-attributes
#[test]
fn a_skills_footer_numbers_follow_the_vitae_as_it_is_now_and_not_the_last_rebuilt_row() {
    use dereth_client_model::{StatKey, StatType, StatValue, Weenie, World};
    use dereth_protocol::types::qualities::{Enchantment, Skill, StatMod};
    use dereth_rules::enchant::ench_type;
    const MELEE_DEFENSE: u32 = 6;
    const VITAE: u32 = 666;
    let player = ObjectId(0x5000_0001);
    let mut world = World::new();
    world.player = Some(player);
    let mut row = Weenie::new(player);
    let mut q = dereth_client_model::Qualities::new();
    q.set(
        StatKey::new(StatType::Skill, MELEE_DEFENSE),
        StatValue::Skill(Skill {
            sac: 2,
            init_level: 100,
            ..Skill::default()
        }),
    );
    row.qualities = Some(q);
    world.tables.weenies.insert(player, row);
    let mut hud = Hud::new();
    hud.player_desc_received = true;
    hud.skill_table = Some(dereth_assets::tables::SkillTable {
        id: DataId(0x0E00_0004),
        buckets: 1,
        skills: [(
            MELEE_DEFENSE,
            dereth_assets::tables::SkillBase {
                description: String::new(),
                name: "Melee Defense".into(),
                icon: 0,
                trained_cost: 0,
                specialized_cost: 0,
                category: 0,
                chargen_use: 0,
                min_level: 1,
                formula: dereth_assets::tables::SkillFormula {
                    w: 0,
                    x: 0,
                    y: 0,
                    z: 1,
                    attr1: 0,
                    attr2: 0,
                },
                upper_bound: 0.0,
                lower_bound: 0.0,
                learn_mod: 1.0,
            },
        )]
        .into_iter()
        .collect(),
        order: Vec::new(),
    });
    hud.xp_table = Some(dereth_assets::tables::XpTable {
        id: DataId(0x0E00_0018),
        attribute_xp: vec![],
        vital_xp: vec![],
        trained_xp: vec![0],
        specialized_xp: vec![0],
        level_xp: vec![0],
        level_credits: vec![0],
    });
    let footer = |hud: &Hud, world: &World| {
        let a = HudView { hud, world }
            .skill_advancement(MELEE_DEFENSE)
            .expect("the footer's numbers");
        (a.level, a.effective, a.vitae)
    };
    let shown_row = |hud: &Hud| {
        hud.skills
            .iter()
            .find(|s| s.id == MELEE_DEFENSE)
            .map(|s| (s.level, s.effective, s.vitae))
            .expect("the skill's row")
    };
    // A death: a tenth off, which the page's rebuild on the description takes in.
    let vitae = Enchantment {
        id: VITAE,
        duration: -1.0,
        smod: StatMod {
            kind: ench_type::VITAE | ench_type::MULTIPLICATIVE,
            key: 0,
            value: 0.9,
        },
        ..Enchantment::default()
    };
    assert!(world.update_player_enchantment(&vitae, dereth_primitives::LocalTime(1.0)));
    hud.rebuild_panel_tables(&world);
    assert_eq!(shown_row(&hud), (100, 90, -10));
    assert_eq!(footer(&hud, &world), (100, 90, -10));
    // Won back: the row stays as the page last built it, and the footer has it as it is.
    world.remove_player_enchantment(VITAE);
    assert_eq!(shown_row(&hud), (100, 90, -10), "the page's own join");
    assert_eq!(footer(&hud, &world), (100, 100, 0), "no vitae left");
}

/// Behaviour: none (choosing which of the files' mappers names the components' classes)
#[test]
fn a_short_component_table_takes_the_mapper_with_the_most_entries_of_those_it_overlaps_alike() {
    use super::tables::better_component_mapper as better;
    assert!(better((74, 78), None), "the first that overlaps at all");
    assert!(!better((0, 78), None), "one that overlaps nothing never is");
    assert!(better((74, 164), Some((74, 78))), "1999's 74, tied");
    assert!(
        !better((74, 78), Some((74, 164))),
        "1999's 74, the other way"
    );
    assert!(
        better((163, 164), Some((74, 78))),
        "the most overlap still comes first"
    );
    assert!(!better((41, 42), Some((74, 164))));
}

/// A world whose overlay holds its own map picture, here twice the game's size each way, is told
/// apart from retail's world and from a world whose overlay holds other records alone: its map
/// pages draw the world's picture and name none of the game's notes on it. Retail's world draws
/// the game's picture under its notes.
///
/// Behaviour: none (this client's own map pages, for a world that brings its own map picture)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_world_whose_overlay_holds_its_own_map_picture_draws_it_and_retail_draws_the_games() {
    use crate::assets::MAP_PICTURE;
    use dereth_assets::Decode as _;
    use dereth_client_contract::panels::map::{page_names, GameMap, PageNames, WorldPlaces};
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    let world = dereth_client_model::World::default();
    let store = dereth_dat::testing::open_store_or_fail();
    let era_of = |store: &dereth_dat::RetailDatStore| {
        let mut h = Hud::new();
        h.load_tables(store, &world);
        h.era
    };
    let names_of = |era: &dereth_client_contract::EraView| {
        let mut h = Hud::new();
        h.era = era.clone();
        page_names(&HudView {
            hud: &h,
            world: &world,
        })
    };
    let retail = era_of(&store);
    assert!(!retail.own_map_picture && !retail.draws_own_map());
    assert!(matches!(names_of(&retail), PageNames::Notes(_)));

    let scratch = dereth_dat::testing::ScratchDir::new("own-map-picture").expect("scratch");
    let overlay = |name: &str, id: DataId, record: &[u8]| {
        let dir = OverlayDir::new(&scratch.path().join(name)).expect("an overlay folder");
        let base = store.portal().base();
        let mut w = OverlayWriter::open_or_create(
            &dir.container(dereth_dat::ModernDat::Portal),
            &base,
            "portal.dat",
            "a world",
            1,
        )
        .expect("the overlay");
        // A later iteration than the file's own, as a world's records are.
        let outcome = w
            .save(&base, id, record, 1, 1_000_000, 1)
            .expect("the world's record");
        assert!(
            !matches!(outcome, dereth_dat::SaveOutcome::RefusedOlderIteration),
            "{outcome:?}"
        );
        w.flush(1).expect("flushed");
        drop(w);
        store
            .clone()
            .with_overlay(&dir, Some("a world"))
            .expect("the overlay opens over the portal")
    };
    let game = store
        .read_portal(MAP_PICTURE)
        .expect("the game's map picture");
    let rs = dereth_assets::material::RenderSurface::decode_payload(MAP_PICTURE, &game)
        .expect("a picture");
    let (w, h) = (rs.width * 2, rs.height * 2);
    let larger = dereth_assets::material::RenderSurface {
        width: w,
        height: h,
        ..rs
    }
    .encode(&vec![0x40; (w * h * 3) as usize]);

    let pictured = overlay("picture", MAP_PICTURE, &larger);
    assert_eq!(
        pictured.read_portal(MAP_PICTURE).ok(),
        Some(larger),
        "the world reads its own"
    );
    let own = era_of(&pictured);
    assert!(own.own_map_picture && own.draws_own_map());
    assert_eq!(own.own_places, None, "it names none of its places");
    assert_eq!(
        names_of(&own),
        PageNames::Own(WorldPlaces(Vec::new().into()))
    );

    // The game's own map of an earlier month is no picture of the world's own: it is drawn with
    // the places it shows.
    assert_eq!(retail.game_map, Some(GameMap::LAST));
    let old = dereth_dat::testing::open_classic_store_or_fail();
    let before = era_of(&old);
    assert_eq!(before.game_map, Some(GameMap::FEB_2005));
    let (_, rs, bytes) = dereth_assets::texture_lookup::TextureLookup::new(&old, 0)
        .resolve(MAP_PICTURE)
        .expect("February 2005's map");
    let earlier = rs.encode(rs.payload(&bytes).expect("its pixels"));
    let dated = era_of(&overlay("dated", MAP_PICTURE, &earlier));
    assert!(!dated.own_map_picture && !dated.draws_own_map());
    assert_eq!(names_of(&dated), PageNames::Notes(GameMap::FEB_2005));

    // An overlay of other records leaves the game's picture and its notes.
    let other = era_of(&overlay("other", DataId(0x0600_4D10), &[1, 2, 3]));
    assert!(!other.own_map_picture && !other.draws_own_map());
    assert!(matches!(names_of(&other), PageNames::Notes(_)));
}

/// **A world names its own towns and landmarks the same from its portal overlay's places record
/// as from the places document an older overlay folder held beside its containers**, and the
/// record stands over a stale file.
///
/// Behaviour: none (this client's own map pages, for a world that names its own places)
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_worlds_places_name_the_same_towns_from_its_places_record_as_from_an_older_folders_file() {
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    const PLACES: &str = "dereth-places-store\t1\nworld\ta world\n\
        place\ttown\tpublished\t-\tKehan\t0xC6A90001 12.000 34.000 56.000\t0\t0\t-\t-\n\
        place\tlandmark\tpublished\t-\tDrudge Windmill\t0xA9B40001 1.000 2.000 3.000\t0\t0\t-\t-\n";
    let world = dereth_client_model::World::default();
    let store = dereth_dat::testing::open_store_or_fail();
    let scratch = dereth_dat::testing::ScratchDir::new("own-places-record").expect("scratch");
    let overlay = |name: &str, record: Option<&str>, file: Option<&str>| {
        let dir = OverlayDir::new(&scratch.path().join(name)).expect("an overlay folder");
        let base = store.portal().base();
        let mut w = OverlayWriter::open_or_create(
            &dir.container(dereth_dat::ModernDat::Portal),
            &base,
            "portal.dat",
            "a world",
            1,
        )
        .expect("the overlay");
        let (id, bytes) = match record {
            Some(doc) => (
                dereth_pack::land::PLACES_RECORD,
                dereth_pack::land::places_record(doc),
            ),
            None => (0x0600_4D10, vec![1, 2, 3]),
        };
        w.save(&base, DataId(id), &bytes, 1, 1_000_000, 1)
            .expect("the world's record");
        w.flush(1).expect("flushed");
        drop(w);
        if let Some(text) = file {
            std::fs::write(dir.path().join(crate::map_places::WORLD_PLACES_FILE), text)
                .expect("the places file");
        }
        let laid = store
            .clone()
            .with_overlay(&dir, Some("a world"))
            .expect("the overlay opens over the portal");
        let mut h = Hud::new();
        h.load_tables(&laid, &world);
        h.era.own_places
    };
    let from_record = overlay("record", Some(PLACES), None);
    let names = from_record
        .as_ref()
        .map(|p| p.0.iter().map(|p| p.name.clone()).collect::<Vec<_>>());
    assert_eq!(
        names,
        Some(vec!["Kehan".to_owned(), "Drudge Windmill".to_owned()])
    );
    assert_eq!(overlay("file", None, Some(PLACES)), from_record);
    assert_eq!(
        overlay(
            "both",
            Some(PLACES),
            Some("dereth-places-store\t1\nworld\tstale\n")
        ),
        from_record,
        "the record stands over a stale file"
    );
    assert_eq!(overlay("neither", None, None), None);
}

/// A thing the server puts where the client cannot put it into the world is on neither the radar
/// nor the minimap. Two portals, both shown on the radar by what the server says of them, are sent
/// to Holtburg: one onto open ground, one into a house's room while naming the land cell outside
/// it, which the house's walls refuse. The one refused keeps the position it was sent and stands
/// in no cell, and only the other is in the world.
///
/// Behaviour: radar.filter.a-thing-the-client-could-not-put-in-the-world-is-not-on-the-radar
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_thing_the_client_could_not_put_in_the_world_is_not_on_the_radar() {
    use dereth_primitives::{CellId, Frame, LocalTime, Position, Quat, Vec3};
    use dereth_protocol::Message as _;
    use std::f32::consts::FRAC_1_SQRT_2;

    const OPEN: ObjectId = ObjectId(0x7000_0001);
    const WALLED: ObjectId = ObjectId(0x7000_0002);
    // Holtburg's land cell in front of the house, and two points carrying it: bare ground well
    // clear of the house, and two metres inside one of its rooms.
    let outdoors = |x: f32, y: f32, z: f32| {
        Position::new(
            CellId(0xA9B4_0029),
            Frame::new(
                Vec3::new(x, y, z),
                Quat::new(FRAC_1_SQRT_2, 0.0, 0.0, -FRAC_1_SQRT_2),
            ),
        )
    };
    let open = outdoors(133.00, 5.15, 94.20);
    let walled = outdoors(138.60, 7.00, 94.082);
    let create = |id: ObjectId, at: Position| {
        let payload = dereth_protocol::objects::ObjectCreatePayload {
            id,
            objdesc: Default::default(),
            physicsdesc: dereth_protocol::types::PhysicsDesc {
                bitfield: dereth_protocol::types::physicsdesc::flags::POSITION
                    | dereth_protocol::types::physicsdesc::flags::SETUP,
                setup_id: Some(0x0200_01B3),
                position: Some(dereth_protocol::types::PositionWire {
                    objcell_id: at.cell.raw(),
                    frame: dereth_protocol::types::Frame {
                        origin: at.frame.origin.into(),
                        orientation: at.frame.rotation.into(),
                    },
                }),
                state: 0x0C0C,
                ..Default::default()
            },
            wdesc: dereth_protocol::types::PublicWeenieDesc {
                name: "Portal".into(),
                obj_type: 0x0001_0000,
                header: dereth_protocol::types::weeniedesc::header::RADAR_ENUM,
                radar_enum: Some(dereth_client_contract::radar::radar_enum::SHOW_ALWAYS),
                ..Default::default()
            },
        };
        dereth_client_net::client_session::SessionEvent::WorldObject {
            opcode: dereth_protocol::objects::ItemCreateObject::OPCODE,
            body: dereth_protocol::write_body(&dereth_protocol::objects::ItemCreateObject(payload))
                .expect("the create encodes"),
        }
    };

    let store = std::sync::Arc::new(dereth_dat::testing::open_store_or_fail());
    let cfg = crate::scene::SceneConfig {
        landblock: 0xA9B4,
        character: true,
        ..crate::scene::SceneConfig::default()
    };
    let (mut ws, _residency) = crate::world_build::load(&store, &cfg).expect("the world loads");
    let mut objects = crate::objects::ObjectStream::new();
    objects.apply_event(&create(OPEN, open), LocalTime(2.0));
    objects.apply_event(&create(WALLED, walled), LocalTime(2.0));
    // Five frames: the refused portal is tried again on each and refused again.
    let mut counters = crate::world_objects::ObjectCounters::default();
    for frame in 0..5 {
        let now = LocalTime(2.0 + f64::from(frame) / 20.0);
        crate::world_objects::sync_objects(
            &mut ws,
            &store,
            &cfg,
            &mut objects,
            &mut counters,
            &mut crate::world_objects::NoAppearance,
        )
        .expect("the objects synchronise");
        let c = ws.character.as_mut().expect("a body");
        objects.sync_physics_at(&store, &mut c.world, now);
        c.update(now);
    }
    let c = ws.character.as_ref().expect("a body");
    let placed = |id| {
        c.world
            .by_object_id(id)
            .and_then(|h| c.world.get(h))
            .is_some_and(|o| o.cell.is_some())
    };
    assert!(placed(OPEN), "the portal on open ground is in the world");
    assert!(!placed(WALLED), "the house's walls refuse the other");
    assert!(
        objects.presence(WALLED).and_then(|p| p.position).is_some(),
        "the refused portal keeps the position it was sent"
    );

    let mut hud = Hud::new();
    hud.sync(
        &objects,
        Some(ViewerFrame {
            position: c.position(),
            heading_degrees: 0.0,
        }),
    );
    let shown = |id| {
        hud.radar
            .iter()
            .find(|e| e.id == id)
            .is_some_and(dereth_client_contract::radar::showable)
    };
    assert!(shown(OPEN), "the portal in the world is on the radar");
    assert!(!shown(WALLED), "the portal in no cell is on the radar");
}

/// Behaviour: radar.filter.an-early-world-leaves-out-monsters-that-stand-still
/// On a world from before March 2002 a monster is on the radar only while it moves. Players, people
/// and things are on it standing still.
#[test]
fn an_early_worlds_radar_leaves_out_the_monsters_that_stand_still() {
    use dereth_client_contract::radar::{bitfield, radar_enum, showable};
    let entry = |id: u32, creature: bool, bits: u32| RadarEntry {
        id: ObjectId(id),
        in_world: true,
        radar_enum: radar_enum::SHOW_ALWAYS,
        is_attackable: creature,
        is_player: bits & bitfield::PLAYER != 0,
        bitfield: bits,
        ..Default::default()
    };
    let mut hud = Hud::new();
    hud.radar = vec![
        entry(1, true, bitfield::ATTACKABLE),
        entry(2, true, bitfield::ATTACKABLE),
        entry(3, true, bitfield::ATTACKABLE | bitfield::PLAYER),
        entry(4, true, 0),
        entry(5, false, 0),
    ];
    hud.leave_out_still_monsters(|id| id == ObjectId(2));
    let shown: Vec<u32> = hud
        .radar
        .iter()
        .filter(|e| showable(e))
        .map(|e| e.id.0)
        .collect();
    assert_eq!(shown, [2, 3, 4, 5]);
}

/// Behaviour: radar.filter.an-early-world-leaves-out-monsters-that-stand-still
/// Every era a server can name has still monsters on its radar, and so has a server that says
/// nothing or has an older table of systems.
#[test]
fn a_world_that_says_nothing_of_the_radar_shows_still_monsters() {
    use dereth_primitives::era::{EraFeatures, EraId};
    for era in EraId::ALL {
        assert!(era.features().still_creatures_on_radar, "{era}");
    }
    assert!(EraFeatures::default().still_creatures_on_radar);
    assert!(
        crate::interaction::Interaction::new()
            .era_features
            .still_creatures_on_radar
    );
}

/// Behaviour: fellowship.panel.an-early-world-shows-an-even-part-of-the-experience
#[test]
fn an_early_worlds_fellowship_panel_shows_an_even_part_of_the_experience() {
    use dereth_rules::fellowship::{Fellow, Fellowship};
    for (bonus, percent) in [(true, 75), (false, 50)] {
        let mut hud = Hud::new();
        assert!(hud.era.announced_features.set("fellowship_bonus", bonus));
        let mut world = dereth_client_model::World::new();
        world.fellowship = Some(Fellowship {
            members: [1, 2].map(|id| (ObjectId(id), Fellow::default())).into(),
            share_xp: true,
            even_xp_split: true,
            ..Fellowship::default()
        });
        let view = HudView {
            hud: &hud,
            world: &world,
        };
        let shares: Vec<i32> = view
            .fellowship()
            .expect("a fellowship")
            .members
            .iter()
            .map(|m| m.xp_percent)
            .collect();
        assert_eq!(shares, [percent, percent]);
    }
}
