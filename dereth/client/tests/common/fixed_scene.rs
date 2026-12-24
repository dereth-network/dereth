//! A played-in character's game screen in the fixed panels: the recorded player of
//! `house-purchase-and-trade` standing at Holtburg with what they wore and carried, a cloak and
//! three sigils put on, spell components in the pack, a hurt creature in front and a chat with some
//! lines in it, on a world with spell research turned on. [`show`] goes through its screens one
//! after another.
//!
//! Behaviour: none (shared fixture)

use super::logged_in::{beside_the_player, log_in, Peer};

use dereth_client::app::App;
use dereth_client_contract::options::interface::{Interface, INTERFACE};
use dereth_client_contract::options::store;
use dereth_client_contract::view::UiRequest;
use dereth_client_contract::PrefValue;
use dereth_client_net::client_session::testing::{Corpus, Direction};
use dereth_client_runtime::config::Config;
use dereth_client_runtime::scene::SceneConfig;
use dereth_physics::PhysicsState;
use dereth_primitives::{EraFeatureOverrides, LocalTime, ObjectId};
use dereth_protocol::comms::{CommunicationHearSpeech, CommunicationTextboxString};
use dereth_protocol::login::LoginPlayerDescription;
use dereth_protocol::objects::{
    ItemCreateObject, ItemServerSaysContainId, ItemSetAppraiseInfo, ItemSetState,
    ObjectCreatePayload,
};
use dereth_protocol::social::{
    CharacterTitlesMessage, ContractTracker, SocialSendClientContractTrackerTable,
};
use dereth_protocol::trade::{
    BarberSettings, CharacterStartBarber, GameJoinGameResponse, GameStartGame, HouseDataMessage,
    HouseProfileMessage, TradeRegisterTrade,
};
use dereth_protocol::types::physicsdesc::{flags, PhysicsEventStamp};
use dereth_protocol::types::weeniedesc::{
    header, ContentProfile, InventoryPlacement, PublicWeenieDesc,
};
use dereth_protocol::{archive::PackedHash, read_body, Message};
use dereth_rules::weenie::{bitfield, item_type};
use dereth_ui::widgets::panel::Panel;
use dereth_ui::{ElemHandle, ElementId, UiSystem};
use dereth_ui_screens::panels::remaining::SPELL_PAGE;
use dereth_ui_screens::panels::{
    characterinfo, contracts, house, journal, minigame, research, salvage, slumlord, titles, trade,
};
use dereth_ui_screens::screens::gameplay::{window, GamePlayScreen};

/// The quality that holds which aetheria slots are open.
const AETHERIA_UNLOCKED: u32 = 0x142;
/// A rating bought with luminance, and how high it is.
const LUMINANCE_RATING: (u32, i32) = (0x14D, 3);
/// The input action that opens the Client Options page.
const TOGGLE_CONFIG_OPTIONS_PANEL: u32 = 0x1000_001D;

/// What the player puts on beside what they wore: name, class, icon, model, where.
const PUT_ON: [(&str, u32, u32, u32, u32); 4] = [
    ("Cloak", 44840, 0x0600_7090, 0x0200_1B2A, 0x0800_0000),
    (
        "Coalesced Aetheria",
        42635,
        0x0600_6C0A,
        0x0200_0179,
        0x1000_0000,
    ),
    (
        "Coalesced Aetheria",
        42636,
        0x0600_6C0B,
        0x0200_0179,
        0x2000_0000,
    ),
    (
        "Coalesced Aetheria",
        42637,
        0x0600_6C0C,
        0x0200_0179,
        0x4000_0000,
    ),
];

/// The components in the pack, by the number a spell's formula calls them.
const COMPONENTS: [u32; 10] = [1, 2, 7, 10, 20, 30, 40, 50, 63, 64];

/// The settings of a client that shows the scene on a display `size` pixels across and down.
pub fn config((width, height): (u32, u32), dat_dir: std::path::PathBuf) -> Config {
    Config {
        headless: true,
        sound: false,
        ui: true,
        dat_dir,
        width,
        height,
        era_features: EraFeatureOverrides::parse("spell_research=true")
            .expect("a feature by name")
            .0,
        preferences_file: std::env::temp_dir().join("dereth-fixed-scene-not-created/prefs.ini"),
        ..Config::default()
    }
}

/// The message `T` that `recording` holds first, of those `wanted` takes.
fn recorded<T: Message>(recording: &str, wanted: impl Fn(&T) -> bool) -> T {
    let corpus = Corpus::shared(recording);
    let opcode = T::OPCODE.0.to_le_bytes();
    corpus
        .blobs
        .iter()
        .filter(|b| b.dir == Direction::ServerToClient)
        .filter_map(|b| match b.opcode {
            // The player's own events are in an envelope that names the event inside.
            0xF7B0 if b.payload.get(12..16) == Some(&opcode[..]) => b.payload.get(16..),
            o if o == T::OPCODE.0 => b.payload.get(4..),
            _ => None,
        })
        .filter_map(|body| read_body::<T>(body).ok())
        .find(|m| wanted(m))
        .unwrap_or_else(|| panic!("{recording} holds the message"))
}

fn created(recording: &str, id: ObjectId) -> ObjectCreatePayload {
    recorded::<ItemCreateObject>(recording, |m| m.0.id == id).0
}

/// A thing in `holder`'s pack.
fn carried(
    holder: ObjectId,
    id: u32,
    name: &str,
    wcid: u32,
    icon: u32,
    setup: u32,
) -> ObjectCreatePayload {
    let mut p = ObjectCreatePayload {
        id: ObjectId(id),
        wdesc: PublicWeenieDesc {
            header: header::CONTAINER_ID | header::VALUE | header::BURDEN,
            name: name.to_owned(),
            wcid,
            icon_id: icon,
            container_id: Some(holder),
            value: Some(10),
            burden: Some(5),
            ..Default::default()
        },
        ..Default::default()
    };
    p.physicsdesc.bitfield |= flags::SETUP;
    p.physicsdesc.setup_id = Some(setup);
    p.physicsdesc.timestamps.instance = 1;
    p
}

fn screen(app: &mut App) -> (&mut UiSystem, &mut GamePlayScreen) {
    let shell = app.ui_mut().expect("a UI shell");
    let screen = shell.flow.current_mut().expect("a current screen");
    let any: &mut dyn std::any::Any = &mut **screen;
    (
        &mut shell.ui,
        any.downcast_mut::<GamePlayScreen>()
            .expect("the gameplay screen is current"),
    )
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.frame();
    }
}

fn find(app: &mut App, id: ElementId) -> ElemHandle {
    let (ui, s) = screen(app);
    ui.get_child_recursive(s.root().expect("the screen's root"), id)
        .unwrap_or_else(|| panic!("{id:?} is on the screen"))
}

/// Open the side panel at `page`, or close it.
fn side_panel(app: &mut App, page: ElementId, open: bool) {
    let (ui, s) = screen(app);
    let panel = s
        .panels
        .pages
        .iter()
        .find(|p| p.element == page)
        .expect("a page of the side panel")
        .panel_id;
    s.recv_set_panel_visibility(ui, panel, open);
    frames(app, 4);
    let page = find(app, page);
    let (ui, _) = screen(app);
    assert_eq!(ui.is_visible(page), open);
}

/// Open the panel `inside` is part of, wherever it stands, at the tab that shows it; hand it to
/// `picture` as `name`, and close it again.
fn panel(app: &mut App, inside: ElementId, name: &str, picture: &mut dyn FnMut(&mut App, &str)) {
    let mut at = find(app, inside);
    let (ui, s) = screen(app);
    let mut tabs = Vec::new();
    let panel = loop {
        let mut pages = [&s.panels.pages, &s.env_panel.pages, &s.combat_panel.pages]
            .into_iter()
            .flatten();
        if let Some(page) = pages.find(|p| p.handle == at) {
            break page.panel_id;
        }
        let id = ui.node(at).expect("a live element").element_id();
        at = ui.parent(at).expect("the element is in a panel");
        let tabbed = ui
            .node(at)
            .and_then(|n| n.behaviour.as_ref()?.as_any()?.downcast_ref::<Panel>());
        tabs.extend(tabbed.and_then(|p| p.page_to_tab.get(&id)));
    };
    s.recv_set_panel_visibility(ui, panel, true);
    frames(app, 4);
    for tab in tabs.into_iter().rev() {
        click(app, tab, false);
    }
    frames(app, 6);
    let mut at = Some(find(app, inside));
    let (ui, _) = screen(app);
    while let Some(h) = at {
        assert!(ui.is_visible(h), "{name} shows");
        at = ui.parent(h);
    }
    picture(app, name);
    if inside == trade::WINDOW {
        // Its close button is what gives a trade up.
        click(app, trade::BTN_CLOSE, false);
    } else {
        let (ui, s) = screen(app);
        s.recv_set_panel_visibility(ui, panel, false);
    }
    frames(app, 6);
}

/// Press the left button on the middle of `id`, twice for a double click.
fn click(app: &mut App, id: ElementId, twice: bool) {
    let h = find(app, id);
    let (ui, _) = screen(app);
    let b = ui.screen_box(h);
    let (x, y) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
    let (down, up) = if twice { (10, 10) } else { (7, 7) };
    ui.mouse_move(LocalTime(0.0), x, y);
    ui.mouse_down(down, x, y);
    ui.mouse_up(up, x, y, twice);
    frames(app, 2);
}

/// The recorded player's description, with less than full vitals, all three aetheria slots open and
/// `put_on` worn beside the rest.
fn description(mut d: LoginPlayerDescription, put_on: &[(u32, u32)]) -> LoginPlayerDescription {
    let vitals = d
        .qualities
        .attribute_cache
        .as_mut()
        .expect("the vitals are recorded");
    for (vital, of_three) in [
        (&mut vitals.health, 2),
        (&mut vitals.stamina, 1),
        (&mut vitals.mana, 2),
    ] {
        let vital = vital.as_mut().expect("a recorded vital");
        vital.current_level = vital.current_level * of_three / 3;
    }
    let ints = &mut d
        .qualities
        .base
        .tables
        .ints
        .as_mut()
        .expect("a character has whole-number qualities")
        .entries;
    let set = [(AETHERIA_UNLOCKED, 7), LUMINANCE_RATING];
    ints.retain(|(k, _)| set.iter().all(|(s, _)| s != k));
    ints.extend(set);
    for (id, location) in put_on {
        d.inventory_placements.push(InventoryPlacement {
            iid: ObjectId(*id),
            location: *location,
            priority: 0,
        });
    }
    d
}

/// Log the character in to `app`, a client made with [`config`], and wait until they stand in the
/// world with everything they carry.
fn arrive(app: &mut App) -> (Peer, ObjectId) {
    const RECORDING: &str = "house-purchase-and-trade";
    let recorded_description = recorded::<LoginPlayerDescription>(RECORDING, |_| true);
    let create = recorded::<ItemCreateObject>(RECORDING, |m| {
        // The player is the one who carries their first thing.
        recorded_description
            .content_profiles
            .iter()
            .any(|c| created(RECORDING, c.iid).wdesc.container_id == Some(m.0.id))
    })
    .0;
    let me = create.id;
    let (state, stamps) = (create.physicsdesc.state, create.physicsdesc.timestamps);

    let mut things: Vec<ObjectCreatePayload> = recorded_description
        .content_profiles
        .iter()
        .map(|c| c.iid)
        .chain(
            recorded_description
                .inventory_placements
                .iter()
                .map(|p| p.iid),
        )
        .map(|id| created(RECORDING, id))
        .collect();
    let mut worn = Vec::new();
    for (id, (name, wcid, icon, setup, location)) in (0x8000_F000..).zip(PUT_ON) {
        let mut thing = carried(me, id, name, wcid, icon, setup);
        thing.wdesc.header &= !header::CONTAINER_ID;
        thing.wdesc.container_id = None;
        thing.wdesc.header |= header::WIELDER_ID | header::VALID_LOCATIONS | header::LOCATION;
        thing.wdesc.wielder_id = Some(me);
        thing.wdesc.valid_locations = Some(location);
        thing.wdesc.location = Some(location);
        things.push(thing);
        worn.push((id, location));
    }
    let mut description = description(recorded_description, &worn);

    // What a spell's formula is laid from, in stacks.
    let components = app.hud().component_catalogue.clone();
    for (id, scid) in (0x8000_F100..).zip(COMPONENTS) {
        let base = components
            .inq_spell_component_base(scid)
            .unwrap_or_else(|| panic!("component {scid} is in the game's files"));
        let mut thing = carried(
            me,
            id,
            &base.name,
            components.scid_to_wcid(scid),
            base.icon,
            0x0200_0179,
        );
        thing.wdesc.obj_type = 0x1000;
        thing.wdesc.header |= header::STACK_SIZE | header::MAX_STACK_SIZE;
        thing.wdesc.stack_size = Some(25);
        thing.wdesc.max_stack_size = Some(100);
        description.content_profiles.push(ContentProfile {
            iid: thing.id,
            container_properties: 0,
        });
        things.push(thing);
    }

    let scene = SceneConfig {
        character: true,
        land_radius: 3,
        scenery_radius: 1,
        time_of_day: Some(0.5),
        ..SceneConfig::default()
    };
    let mut peer = log_in(app, create, &description, scene, |_| ());
    for thing in things {
        peer.world(app, &ItemCreateObject(thing));
    }
    let mut waited = 0;
    while app.ui_context().teleporting() || app.teleport().teleport_in_progress() {
        frames(app, 1);
        waited += 1;
        assert!(waited < 6000, "the portal's tunnel ends");
    }
    // Once they are through, the server shows them, which ends the glow they arrived in. That and
    // the line that said they were on the way last a few seconds more.
    peer.world(
        app,
        &ItemSetState {
            id: me,
            state: state & !(PhysicsState::HIDDEN_PS | PhysicsState::IGNORE_COLLISIONS_PS),
            timestamps: PhysicsEventStamp {
                instance: stamps.instance,
                event: stamps.state.wrapping_add(1),
            },
        },
    );
    frames(app, 400);
    let body = app.world_state().and_then(|w| w.character.as_ref());
    let shown = body.and_then(|c| Some(!c.world.get(c.handle)?.state().is_hidden()));
    assert_eq!(shown, Some(true), "the player has arrived");
    assert_eq!(app.shown_interface(), Interface::Fixed);
    (peer, me)
}

/// The pages of the systems the game gained after its first years, each with something in it.
fn later_years(
    app: &mut App,
    peer: &mut Peer,
    me: ObjectId,
    picture: &mut dyn FnMut(&mut App, &str),
) {
    const RECORDING: &str = "house-purchase-and-trade";
    peer.event(
        app,
        &CharacterTitlesMessage {
            version: 1,
            display_title: 5,
            titles: (1..12).collect(),
        },
    );
    let contracts = (1..4)
        .map(|contract_id| {
            let tracker = ContractTracker {
                version: 1,
                contract_id,
                contract_stage: 2,
                time_when_done: 0.0,
                time_when_repeats: 0.0,
            };
            (contract_id, tracker)
        })
        .collect();
    peer.event(
        app,
        &SocialSendClientContractTrackerTable(PackedHash {
            table_size: 16,
            entries: contracts,
        }),
    );
    peer.event(app, &recorded::<HouseDataMessage>(RECORDING, |_| true));
    frames(app, 6);
    // A game of chess, sat down to at a board behind the player.
    let board = ObjectId(0x8000_F200);
    let mut create = carried(me, board.0, "Chess Board", 1, 0, 0x0200_0179);
    create.wdesc.header &= !header::CONTAINER_ID;
    create.wdesc.container_id = None;
    create.wdesc.obj_type = item_type::GAMEBOARD;
    create.wdesc.bitfield = bitfield::STUCK;
    create.physicsdesc.bitfield |= flags::POSITION;
    create.physicsdesc.position = Some(beside_the_player(0.0, -1.0));
    peer.world(app, &ItemCreateObject(create));
    frames(app, 6);
    app.ui_context()
        .queue(Vec::new(), vec![UiRequest::Use(board)]);
    frames(app, 30);
    let (game_id, team) = (board.0, 0);
    peer.event(app, &GameJoinGameResponse { game_id, team });
    peer.event(app, &GameStartGame { game_id, team });
    frames(app, 6);
    assert_eq!(app.objects().world.minigame.current_game, board);

    for (inside, name) in [
        (titles::PANEL, "titles"),
        (characterinfo::PANEL, "luminance"),
        (journal::PANEL, "journal"),
        (contracts::PANEL, "contracts"),
        (house::PANEL, "house"),
        (salvage::PANEL, "salvage"),
        (minigame::PANEL, "chess"),
    ] {
        panel(app, inside, name, picture);
    }

    // What the server opens: a house for sale, a trade, the barber's chair.
    peer.event(app, &recorded::<HouseProfileMessage>(RECORDING, |_| true));
    frames(app, 6);
    panel(app, slumlord::PANEL, "house-for-sale", picture);
    let mut trade = recorded::<TradeRegisterTrade>(RECORDING, |_| true);
    trade.initiator = me;
    peer.event(app, &trade);
    frames(app, 6);
    panel(app, trade::WINDOW, "trade", picture);
    let desc = recorded::<ItemCreateObject>(RECORDING, |m| m.0.id == me);
    peer.event(
        app,
        &CharacterStartBarber(BarberSettings {
            setup_id: desc.0.physicsdesc.setup_id.unwrap_or_default(),
            ..Default::default()
        }),
    );
    frames(app, 6);
    let chair = find(app, window::BARBER);
    let (ui, _) = screen(app);
    assert!(ui.is_visible(chair), "the barber's window shows");
    picture(app, "barber");
    let (ui, _) = screen(app);
    ui.set_visible(chair, false);
}

/// Go through the scene's screens in `app`, a client made with [`config`], and hand each to
/// `picture` with its name while it shows.
pub fn show(app: &mut App, picture: &mut dyn FnMut(&mut App, &str)) {
    app.start_shell().expect("the UI shell starts");
    store::set_value(INTERFACE, PrefValue::Int(Interface::Fixed.value()));
    let (mut peer, me) = arrive(app);

    // A few lines of chat, said and told.
    let speech = |name: &str, text: &str, text_type| CommunicationHearSpeech {
        message: text.to_owned(),
        sender_name: name.to_owned(),
        sender_id: ObjectId(0x5000_0077),
        text_type,
    };
    let line = |text: &str, text_type| CommunicationTextboxString {
        text: text.to_owned(),
        text_type,
    };
    peer.interface(app, &speech("Ulgrim", "Anyone for a drink?", 2));
    peer.interface(
        app,
        &line(
            "Sparring Golem hits you for 12 points of bludgeoning damage!",
            22,
        ),
    );
    peer.interface(app, &line("You feel a little less tired.", 7));
    peer.interface(app, &speech("Ulgrim", "The first one is on you.", 2));

    // A creature in front of the player, facing them, and chosen.
    let golem = ObjectId(0x8000_09D9);
    let mut create = created("long-solo-play", golem);
    create.physicsdesc.bitfield |= flags::POSITION;
    create.physicsdesc.position = Some(beside_the_player(1.5, 5.0));
    peer.world(app, &ItemCreateObject(create));
    app.ui_context()
        .queue(Vec::new(), vec![UiRequest::Select(golem)]);
    frames(app, 30);
    picture(app, "world");

    side_panel(app, window::INVENTORY_PAGE, true);
    picture(app, "inventory");

    // The cloak and the sigils put in the pack, and the trinket.
    let trinket = 0x8000_09FF;
    for id in (0x8000_F000..).take(PUT_ON.len()).chain([trinket]) {
        peer.event(
            app,
            &ItemServerSaysContainId {
                item: ObjectId(id),
                container: me,
                slot: 0,
                container_properties: 0,
            },
        );
    }
    frames(app, 6);
    picture(app, "inventory-slots-empty");
    side_panel(app, window::INVENTORY_PAGE, false);

    side_panel(app, SPELL_PAGE, true);
    click(app, research::TAB, false);
    for slot in [0, 2, 4, 8] {
        click(app, ElementId(research::FIRST_GRID_SLOT + slot), true);
    }
    let first = find(app, ElementId(research::FIRST_FORMULA_SLOT));
    let (ui, _) = screen(app);
    assert!(ui.is_visible(first), "the Create Spell page shows");
    picture(app, "create-spell");
    side_panel(app, SPELL_PAGE, false);

    let leggings = ObjectId(0x8000_0A20);
    let mut create = created("long-solo-play", leggings);
    create.wdesc.header |= header::CONTAINER_ID;
    create.wdesc.container_id = Some(me);
    peer.world(app, &ItemCreateObject(create));
    for (id, name) in [(leggings, "examine-item"), (golem, "examine-creature")] {
        app.ui_context()
            .queue(Vec::new(), vec![UiRequest::Examine(id)]);
        frames(app, 4);
        peer.event(
            app,
            &recorded::<ItemSetAppraiseInfo>("long-solo-play", |m| m.object == id),
        );
        frames(app, 6);
        let page = find(app, window::EXAMINATION);
        let (ui, _) = screen(app);
        assert!(ui.is_visible(page), "{name}");
        picture(app, name);
    }

    later_years(app, &mut peer, me, picture);

    // The options, with the interface's choice in view.
    screen(app)
        .0
        .dispatch_input_action(TOGGLE_CONFIG_OPTIONS_PANEL);
    frames(app, 6);
    assert!(screen(app).1.env_panel.current.is_none());
    picture(app, "options");
    store::set_value(INTERFACE, PrefValue::Int(Interface::Modern.value()));
}
