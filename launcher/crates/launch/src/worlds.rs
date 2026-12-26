//! The worlds a launcher shows: the world list's, then the servers the player added, then those
//! the launcher knows of its own, each as it last said of itself (its status, or its heartbeat to
//! the hub).
//!
//! Every front end over this crate (the launcher's window, a web page) shows a world this way, so
//! a world reads the same in each.

use crate::hubstatus::HubCount;
use crate::hubstatus::HubStatus;
use crate::state::LauncherState;
use crate::status::LiveStatus;
use crate::world::{AccountModel, Emulator, EraState, Game, Told, World, WorldState};

/// Every world: the list's, then the servers the player added, as their rows say, then those the
/// launcher knows of its own: played through a relay ([`crate::relayed`]), then reached directly
/// ([`crate::built_in`]) where the list does not name them.
pub fn all<'a>(list: &'a [World], state: &'a LauncherState) -> impl Iterator<Item = World> + 'a {
    list.iter()
        .cloned()
        .chain(state.custom_worlds.iter().map(|c| c.to_world()))
        .chain(crate::relayed::worlds(state))
        .chain(crate::built_in::worlds(list, state))
}

/// Whether a server the player added (`added`, as shown) is a world of the list (`listed`, as
/// shown): one status document, or one WebSocket endpoint ([`crate::direct`]). Such a server is
/// shown once, as the list's world.
#[must_use]
pub fn same_world(listed: &World, added: &World) -> bool {
    let one = |a: &Option<String>, b: &Option<String>, same: fn(&str, &str) -> bool| matches!((a, b), (Some(a), Some(b)) if same(a, b));
    one(
        &listed.status_url,
        &added.status_url,
        crate::direct::same_status,
    ) || one(
        &listed.websocket_url,
        &added.websocket_url,
        crate::direct::same_websocket,
    )
}

/// `w`, shown, takes the hub's count of its players, unless the world answered this launcher itself
/// with one (`own_count`) or is offline.
pub fn take_hub_count(w: &mut World, count: Option<&HubCount>, own_count: bool) {
    let Some(count) = count.filter(|_| !own_count && w.state != WorldState::Offline) else {
        return;
    };
    w.players = Some(count.players);
    w.players_age = Some(count.age);
    w.players_source = Some(count.source.clone());
}

/// `w` as it is shown, with what it says of itself (`live`: its state, players, software, era,
/// month, systems and files).
///
/// It plays the era it says; else the one its row gives it (the launcher's table of worlds that
/// run a client of their own speaks for the world there); else the end of retail, which is no era
/// named: the Dereth client then plays the end of retail from the later files its world is drawn
/// from. Its systems are the ones it names over that era's table, or the era's whole table. A world
/// of Asheron's Call 2 that names no era plays the end of retail, named, as that game has no other.
/// Its month is the one it says; else its row's, while the world says no other era than the row.
///
/// Whether it is up and how many are on is the world's own word (`live`) when it has one; else
/// the hub's from the world's heartbeat (`hub`, while it counts), for a world of the list; else
/// whether it answered a probe (`probed`).
///
/// A browser reaches it at the WebSocket endpoint the hub names while the world is linked, or a
/// server the player added at the one it was added by or its status document names.
#[must_use]
pub fn shown(
    mut w: World,
    probed: Option<bool>,
    live: Option<&LiveStatus>,
    hub: Option<&HubStatus>,
    state: &LauncherState,
) -> World {
    // The hub speaks for the worlds it lists, never for a server the player added.
    let hub = hub.filter(|_| !state.custom_worlds.iter().any(|c| c.slug == w.slug));
    // Where a browser reaches it: the hub's latest word, which a link coming or going since the
    // list was read changes; else the list's own; else, for a world with none, its status
    // document's.
    if let Some(h) = hub {
        w.websocket_url.clone_from(&h.websocket_url);
        if h.status_url.is_some() {
            w.status_url.clone_from(&h.status_url);
        }
    }
    if w.websocket_url.is_none() {
        w.websocket_url = live.and_then(|l| l.websocket_url.clone());
    }
    if live.is_none() {
        if let Some(h) = hub {
            w.state = h.state;
            w.players = h.players;
        } else if let Some(up) = probed {
            w.state = if up {
                WorldState::Online
            } else {
                WorldState::Offline
            };
        }
    }
    if w.era_features.is_some() {
        w.features_source = Some(Told::World);
    }
    if let Some(l) = live {
        // Only Empyrean publishes the document and answers the status ping.
        if l.software
            .as_deref()
            .is_none_or(|s| s.eq_ignore_ascii_case("Empyrean"))
        {
            w.emulator = Emulator::Empyrean;
        }
        // A server the player added without naming it is called what it calls itself.
        if let Some(name) = &l.world_name {
            if state
                .custom_worlds
                .iter()
                .any(|c| c.slug == w.slug && c.name == c.host)
            {
                w.name.clone_from(name);
            }
        }
        if l.version.is_some() {
            w.emulator_version.clone_from(&l.version);
        }
        w.state = l.state;
        if l.players.is_some() {
            w.players = l.players;
        }
        if l.patching.is_some() {
            w.dats.patches_over_wire = l.patching;
        }
        if l.dats.is_some() {
            w.dats.served = l.dats;
        }
        // Its month is its own, too: its row's stands only beside the era the row names.
        if l.month.is_some() || (l.era.is_some() && l.era != w.era) {
            w.month.clone_from(&l.month);
        }
        // An era it names is its own, with the systems it names over that era's table, or that
        // era's whole table: never systems said for another era.
        if l.era.is_some() {
            w.era.clone_from(&l.era);
            w.era_source = Some(Told::World);
            w.era_features.clone_from(&l.era_features);
            w.features_source = l.era_features.as_ref().map(|_| Told::World);
        } else if l.era_features.is_some() {
            w.era_features.clone_from(&l.era_features);
            w.features_source = Some(Told::World);
        }
        if l.heritages.is_some() {
            w.heritages.clone_from(&l.heritages);
        }
        if w.account_model == AccountModel::Unknown && l.auto_create_accounts == Some(true) {
            w.account_model = AccountModel::AutoCreateOnFirstLogin;
        }
    }
    // Every world of Asheron's Call 2 plays the end of retail, the only era that game has: a world
    // of it that names none plays that one, and that is known.
    if w.game == Game::Auberean && w.era.is_none() {
        w.era = Some(dereth_primitives::EraId::Eor.name().to_owned());
        w.era_source = Some(Told::World);
    }
    w
}

/// How sure `w`'s shown era is: whether it was heard from (`heard`: its own word, or what it told
/// the hub), and whether an answer may still come (`may_answer`). Only Empyrean plays an era other
/// than the end of retail; a world whose software nobody names is taken to play the end of retail.
#[must_use]
pub fn era_state(w: &World, heard: bool, may_answer: bool) -> EraState {
    if w.era.is_some() || heard {
        return EraState::Known;
    }
    match w.emulator {
        Emulator::Empyrean if may_answer => EraState::Checking,
        Emulator::Empyrean => EraState::Unknown,
        Emulator::Unknown => EraState::Assumed,
        _ => EraState::Known,
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the launcher's worlds as shown: their own word, the hub's, the probe's).
    use super::*;
    use crate::world::{Emulator, Month};

    #[test]
    fn a_world_is_shown_with_its_status_over_its_row() {
        let mut state = crate::testing::without_built_in_worlds();
        let slug = state
            .add_custom_world("", "play.example.org", "9000", None, Emulator::Unknown)
            .unwrap();
        let listed = World::new("coldeve", "Coldeve");
        let worlds: Vec<World> = all(std::slice::from_ref(&listed), &state).collect();
        assert_eq!(
            worlds.iter().map(|w| w.slug.as_str()).collect::<Vec<_>>(),
            ["coldeve", slug.as_str()],
            "the list's, then the player's"
        );

        // Nothing said: no era named, which is the end of retail.
        let w = shown(worlds[1].clone(), None, None, None, &state);
        assert_eq!((w.era.as_deref(), w.era_source), (None, None));
        assert_eq!(w.state, WorldState::Unknown, "no status: unknown");

        // A status: its era wins, it names the server, and it is Empyrean.
        let live = LiveStatus {
            state: WorldState::Online,
            players: Some(3),
            patching: Some(true),
            era: Some("eor".into()),
            era_features: Some("trade=false".into()),
            world_name: Some("Eulmore".into()),
            dats: Some(crate::Iterations::END_OF_RETAIL),
            ..LiveStatus::default()
        };
        let w = shown(worlds[1].clone(), None, Some(&live), None, &state);
        assert_eq!(
            w.dats.served,
            Some(crate::Iterations::END_OF_RETAIL),
            "the files its server opened"
        );
        assert_eq!(
            w.name, "Eulmore",
            "an unnamed server is called what it calls itself"
        );
        assert_eq!(w.emulator, Emulator::Empyrean);
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("eor"), Some(Told::World))
        );
        assert_eq!(w.features_source, Some(Told::World));
        assert_eq!((w.state, w.players), (WorldState::Online, Some(3)));
        assert!(w.patches());

        // A probe alone says up or down.
        let w = shown(listed, Some(false), None, None, &state);
        assert_eq!(w.state, WorldState::Offline);
    }

    /// The hub's word for a world from its heartbeat, counting until `expires_at`.
    fn hub(state: WorldState, players: Option<u32>) -> HubStatus {
        HubStatus {
            state,
            players,
            expires_at: 1_000,
            websocket_url: None,
            status_url: None,
        }
    }

    /// A browser reaches a world of the list at the WebSocket endpoint the hub's latest word
    /// names, which may take the list's own away; a server the player added, at the one it was
    /// added by, or its status document's; and nothing else.
    #[test]
    fn a_world_is_reached_directly_where_the_hub_or_its_own_status_says() {
        let mut state = crate::testing::without_built_in_worlds();
        let mut listed = World::new("ironwood", "Ironwood");
        listed.websocket_url = Some("wss://ironwood.example.org/old".into());
        let linked = HubStatus {
            websocket_url: Some("wss://ironwood.example.org/ws".into()),
            status_url: Some("https://ironwood.example.org/status".into()),
            ..hub(WorldState::Online, Some(3))
        };
        let w = shown(listed.clone(), None, None, Some(&linked), &state);
        assert_eq!(
            (w.websocket_url.as_deref(), w.status_url.as_deref()),
            (
                Some("wss://ironwood.example.org/ws"),
                Some("https://ironwood.example.org/status")
            )
        );
        let unlinked = hub(WorldState::Online, Some(3));
        let w = shown(listed.clone(), None, None, Some(&unlinked), &state);
        assert_eq!(w.websocket_url, None, "the hub names none now");
        let w = shown(listed, None, None, None, &state);
        assert_eq!(
            w.websocket_url.as_deref(),
            Some("wss://ironwood.example.org/old"),
            "without the hub's word, the list's"
        );

        let by_ws = state
            .add_custom_world("", "play.example.org", "9000", None, Emulator::Unknown)
            .unwrap();
        state.set_custom_world_url(&by_ws, Some("wss://play.example.org/ws"));
        let by_status = state
            .add_custom_world("", "other.example.org", "9000", None, Emulator::Unknown)
            .unwrap();
        state.set_custom_world_url(&by_status, Some("https://other.example.org/status"));
        let added: Vec<World> = state.custom_worlds.iter().map(|c| c.to_world()).collect();
        let w = shown(added[0].clone(), None, None, Some(&linked), &state);
        assert_eq!(
            w.websocket_url.as_deref(),
            Some("wss://play.example.org/ws"),
            "the hub never speaks for a server the player added"
        );
        let w = shown(added[1].clone(), None, None, None, &state);
        assert_eq!(
            (w.websocket_url.as_deref(), w.status_url.as_deref()),
            (None, Some("https://other.example.org/status"))
        );
        let says = LiveStatus {
            websocket_url: Some("wss://other.example.org/ws".into()),
            ..LiveStatus::default()
        };
        let w = shown(added[1].clone(), None, Some(&says), None, &state);
        assert_eq!(
            w.websocket_url.as_deref(),
            Some("wss://other.example.org/ws")
        );
    }

    /// A server the player added is a world of the list when the two name one status document or
    /// one WebSocket endpoint, however each spells it; an address only one of them names makes
    /// nothing one.
    #[test]
    fn a_server_added_is_a_listed_world_by_its_status_document_or_its_websocket() {
        let mut listed = World::new("ironwood", "Ironwood");
        listed.websocket_url = Some("wss://ironwood.example.org/ws".into());
        listed.status_url = Some("https://ironwood.example.org/status".into());
        let mut added = World::new("custom-1", "ironwood.example.org");
        assert!(!same_world(&listed, &added));
        added.status_url = Some("https://Ironwood.example.org/".into());
        assert!(same_world(&listed, &added), "one status document");
        added.status_url = Some("https://ironwood.example.org/other".into());
        assert!(!same_world(&listed, &added));
        added.websocket_url = Some("wss://ironwood.example.org:443/ws/".into());
        assert!(same_world(&listed, &added), "one WebSocket endpoint");
        listed.websocket_url = None;
        listed.status_url = None;
        assert!(!same_world(&listed, &added), "the list names neither");
    }

    /// Each step wins where the one before it says nothing: the world's own answer, then the
    /// hub's word from its heartbeat, then the probe.
    #[test]
    fn the_worlds_own_answer_goes_before_the_hubs_word_and_the_hubs_before_the_probe() {
        let state = crate::testing::without_built_in_worlds();
        let mut listed = World::new("frostfell", "Frostfell");
        listed.emulator = Emulator::Empyrean;
        let own = LiveStatus {
            state: WorldState::Starting,
            players: Some(1),
            ..LiveStatus::default()
        };
        let up = hub(WorldState::Online, Some(30));

        let w = shown(listed.clone(), Some(false), Some(&own), Some(&up), &state);
        assert_eq!(
            (w.state, w.players),
            (WorldState::Starting, Some(1)),
            "the world's own answer over the hub's"
        );
        let w = shown(listed.clone(), Some(false), None, Some(&up), &state);
        assert_eq!(
            (w.state, w.players),
            (WorldState::Online, Some(30)),
            "the hub's over the probe"
        );
        let down = hub(WorldState::Offline, None);
        let w = shown(listed.clone(), Some(true), None, Some(&down), &state);
        assert_eq!((w.state, w.players), (WorldState::Offline, None));
        let w = shown(listed.clone(), Some(true), None, None, &state);
        assert_eq!(
            (w.state, w.players),
            (WorldState::Online, None),
            "the probe when the hub says nothing"
        );
        let w = shown(listed, None, None, None, &state);
        assert_eq!(w.state, WorldState::Unknown);
    }

    #[test]
    fn an_ace_world_shows_the_players_its_heartbeat_reported_to_the_hub() {
        let mut ace = World::new("coldeve", "Coldeve");
        ace.emulator = Emulator::Ace;
        let w = shown(
            ace,
            Some(true),
            None,
            Some(&hub(WorldState::Online, Some(57))),
            &crate::testing::without_built_in_worlds(),
        );
        assert_eq!((w.state, w.players), (WorldState::Online, Some(57)));
        assert_eq!(
            w.emulator,
            Emulator::Ace,
            "the hub does not make it Empyrean"
        );
        assert_eq!(w.era, None, "and names no era for it");
    }

    #[test]
    fn a_server_the_player_added_never_takes_the_hubs_word() {
        let mut state = crate::testing::without_built_in_worlds();
        let slug = state
            .add_custom_world("Coldeve", "play.example.org", "9000", None, Emulator::Ace)
            .unwrap();
        let added = all(&[], &state).next().unwrap();
        let w = shown(
            added,
            Some(false),
            None,
            Some(&hub(WorldState::Online, Some(57))),
            &state,
        );
        assert_eq!(w.slug, slug);
        assert_eq!((w.state, w.players), (WorldState::Offline, None));
    }

    /// An Empyrean world, which may play any era, shows its era as being checked while an answer
    /// may still come, the era it says once it answers, and unknown once nothing will. A world
    /// whose software nobody names is taken to play the end of retail; one whose software plays
    /// only the end of retail, or whose row names its era, is known at once.
    #[test]
    fn an_empyrean_worlds_era_is_checked_then_known_or_unknown_and_unnamed_software_is_assumed() {
        let world = |emulator: Emulator, era: Option<&str>| {
            let mut w = World::new("w", "W");
            w.emulator = emulator;
            w.era = era.map(str::to_owned);
            w
        };
        let empyrean = world(Emulator::Empyrean, None);
        assert_eq!(era_state(&empyrean, false, true), EraState::Checking);
        assert_eq!(
            era_state(&empyrean, true, true),
            EraState::Known,
            "it answered"
        );
        assert_eq!(
            era_state(&empyrean, false, false),
            EraState::Unknown,
            "nothing will answer"
        );
        assert_eq!(
            era_state(
                &world(Emulator::Empyrean, Some("infiltration")),
                false,
                true
            ),
            EraState::Known,
            "its row names it"
        );
        for unnamed_may_answer in [true, false] {
            assert_eq!(
                era_state(&world(Emulator::Unknown, None), false, unnamed_may_answer),
                EraState::Assumed
            );
        }
        for plays_only_eor in [Emulator::Ace, Emulator::ClassicAce, Emulator::Gdle] {
            assert_eq!(
                era_state(&world(plays_only_eor, None), false, true),
                EraState::Known,
                "{plays_only_eor:?}"
            );
        }
        // Heard from, naming no era: it plays the end of retail, and that is known.
        let said = LiveStatus {
            state: WorldState::Online,
            ..LiveStatus::default()
        };
        let state = crate::testing::without_built_in_worlds();
        let w = shown(empyrean, None, Some(&said), None, &state);
        assert_eq!(
            (w.era.as_deref(), era_state(&w, true, false)),
            (None, EraState::Known)
        );
    }

    /// Every world of Asheron's Call 2 plays the end of retail, and that is known whatever its
    /// software and whether it was heard from; the era a world of it says is its own. A world of
    /// Asheron's Call whose software nobody names is still taken to play the end of retail.
    #[test]
    fn an_asherons_call_2_world_plays_the_end_of_retail_known_and_an_asherons_call_world_is_assumed_to(
    ) {
        let state = crate::testing::without_built_in_worlds();
        let world = |game: Game, emulator: Emulator| {
            let mut w = World::new("w", "W");
            w.game = game;
            w.emulator = emulator;
            w
        };
        for emulator in [Emulator::Yalain, Emulator::Icefire, Emulator::Unknown] {
            let w = shown(world(Game::Auberean, emulator), None, None, None, &state);
            assert_eq!(
                (w.era.as_deref(), w.era_source),
                (Some("eor"), Some(Told::World)),
                "{emulator:?}"
            );
            for may_answer in [true, false] {
                assert_eq!(
                    era_state(&w, false, may_answer),
                    EraState::Known,
                    "{emulator:?}"
                );
            }
        }
        let says = LiveStatus {
            state: WorldState::Online,
            era: Some("launch".into()),
            ..LiveStatus::default()
        };
        let w = shown(
            world(Game::Auberean, Emulator::Yalain),
            None,
            Some(&says),
            None,
            &state,
        );
        assert_eq!(w.era.as_deref(), Some("launch"), "its own word");

        let w = shown(
            world(Game::Dereth, Emulator::Unknown),
            None,
            None,
            None,
            &state,
        );
        assert_eq!((w.era.as_deref(), w.era_source), (None, None));
        assert_eq!(era_state(&w, false, false), EraState::Assumed);
    }

    /// A world from the list, as the community list gives it: `emulator`, and the id the
    /// launcher's table may know it by.
    fn listed(slug: &str, emulator: Emulator, list_id: Option<&str>) -> World {
        let mut w = World::new(slug, slug);
        w.emulator = emulator;
        w.list_id = list_id.map(str::to_owned);
        crate::known::apply(&mut w);
        w
    }

    /// What the Dereth client is told about the world: the tail of its command line.
    fn told(w: &World) -> Vec<String> {
        crate::launch::describe(w).args()
    }

    /// The era a world plays, and its systems, are the world's own word; else the launcher's
    /// table's, which speaks for the worlds it knows; else the end of retail, which the client is
    /// not told and plays from its later files. The player is never asked.
    #[test]
    fn a_world_plays_the_era_it_says_else_the_tables_else_the_end_of_retail() {
        const SEEDSOW: &str = "394C58D0-885D-466B-B17F-D7E0B96FE3E2";
        let mut state = crate::testing::without_built_in_worlds();
        let added = state
            .add_custom_world("", "play.example.org", "9000", None, Emulator::Unknown)
            .unwrap();
        let unmarked = all(&[], &state).next().unwrap();
        assert_eq!(unmarked.slug, added);
        let says = |era: Option<&str>, features: Option<&str>| LiveStatus {
            state: WorldState::Online,
            era: era.map(str::to_owned),
            era_features: features.map(str::to_owned),
            software: Some("Empyrean".into()),
            ..LiveStatus::default()
        };

        // 1. What the world says of itself: a server added by hand, unmarked, that answered the
        // status ping with its era and systems.
        let ping = says(Some("infiltration"), Some("trade=false,aetheria=true"));
        let w = shown(unmarked.clone(), None, Some(&ping), None, &state);
        assert_eq!(
            (w.era.as_deref(), w.era_source, w.features_source),
            (Some("infiltration"), Some(Told::World), Some(Told::World))
        );
        assert_eq!(
            told(&w),
            [
                "--era",
                "infiltration",
                "--era-features",
                "10:0002def7fefff700000ff801"
            ]
        );
        assert_eq!(
            crate::choices::required_set_for(&w),
            crate::datset::SetKind::Classic
        );
        // ... over what the table says of a world it knows.
        let w = shown(
            listed("seedsow", Emulator::Gdle, Some(SEEDSOW)),
            None,
            Some(&says(Some("eor"), None)),
            None,
            &state,
        );
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("eor"), Some(Told::World))
        );
        assert_eq!(
            (w.era_features.as_deref(), w.features_source),
            (None, None),
            "an era named without its systems has its whole table, not the systems said for another"
        );
        assert!(told(&w).windows(2).any(|p| p == ["--era", "eor"]));
        assert!(!told(&w).contains(&"--era-features".to_owned()));

        // 2. Else the launcher's table, for a world it knows.
        let w = shown(
            listed("seedsow", Emulator::Gdle, Some(SEEDSOW)),
            Some(true),
            None,
            None,
            &state,
        );
        assert_eq!(
            (w.era.as_deref(), w.era_source, w.features_source),
            (Some("infiltration"), Some(Told::World), Some(Told::World))
        );
        assert_eq!(
            told(&w),
            [
                "--world-base",
                "modern",
                "--era",
                "infiltration",
                "--era-features",
                "10:0000dff7fefff700000ff801",
                "--logon-version",
                "1802",
                "--world-profile",
                "classicdereth"
            ]
        );

        // 3. Else the end of retail: a plain ACE world, and a server added by hand that does not
        // answer the status ping. No era is named, and the client is told nothing.
        for w in [listed("achard", Emulator::Ace, None), unmarked] {
            let w = shown(w, Some(true), None, None, &state);
            assert_eq!(
                (w.era.as_deref(), w.era_source, w.features_source),
                (None, None, None),
                "{}",
                w.slug
            );
            assert!(told(&w).is_empty(), "{}", w.slug);
            assert_eq!(
                crate::choices::required_set_for(&w),
                crate::datset::SetKind::Modern
            );
        }

        // A world that says its era but not its systems plays that era's whole table.
        let w = shown(
            listed("achard", Emulator::Ace, None),
            None,
            Some(&says(Some("infiltration"), None)),
            None,
            &state,
        );
        assert_eq!(told(&w), ["--era", "infiltration"]);
    }

    /// The month a world plays is the one it says, over its row's; its row's stands while the world
    /// is not heard from, or says the same era and no month, as an older server does, and not
    /// beside another era. A world nobody names a month for has none.
    #[test]
    fn a_world_plays_the_month_it_says_else_its_rows() {
        let state = crate::testing::without_built_in_worlds();
        let coast = Month::of("2002-11-the-iron-coast", "The Iron Coast", "2002-11-12");
        let launch = Month::of("base", "Launch", "1999-11-23");
        assert!(coast.is_some() && launch.is_some());
        let mut row = listed("ironwood", Emulator::Empyrean, None);
        row.era = Some("launch".into());
        row.month.clone_from(&launch);
        let says = |era: Option<&str>, month: &Option<Month>| LiveStatus {
            state: WorldState::Online,
            era: era.map(str::to_owned),
            month: month.clone(),
            ..LiveStatus::default()
        };
        let month =
            |w: &World, live: Option<&LiveStatus>| shown(w.clone(), None, live, None, &state).month;
        assert_eq!(month(&row, None), launch, "not heard from");
        assert_eq!(month(&row, Some(&says(Some("launch"), &coast))), coast);
        assert_eq!(month(&row, Some(&says(Some("launch"), &None))), launch);
        assert_eq!(month(&row, Some(&says(None, &None))), launch);
        assert_eq!(month(&row, Some(&says(Some("eor"), &None))), None);
        let plain = listed("achard", Emulator::Ace, None);
        assert_eq!(month(&plain, None), None);
        assert_eq!(month(&plain, Some(&says(Some("eor"), &None))), None);
    }

    /// Behaviour: none (what a launcher shows of a world).
    #[test]
    fn a_world_takes_the_hubs_count_unless_it_answered_with_its_own_or_is_offline() {
        let count = HubCount {
            players: 630,
            source: "treestats".into(),
            age: 2000,
        };
        let mut w = World::new("coldeve", "Coldeve");
        w.state = WorldState::Online;
        take_hub_count(&mut w, Some(&count), false);
        assert_eq!(
            (w.players, w.players_age, w.players_source.as_deref()),
            (Some(630), Some(2000), Some("treestats"))
        );

        let mut own = World::new("coldeve", "Coldeve");
        own.players = Some(3);
        take_hub_count(&mut own, Some(&count), true);
        assert_eq!((own.players, own.players_age), (Some(3), None));

        let mut off = World::new("coldeve", "Coldeve");
        off.state = WorldState::Offline;
        take_hub_count(&mut off, Some(&count), false);
        assert_eq!((off.players, off.players_age), (None, None));

        let mut none = World::new("coldeve", "Coldeve");
        take_hub_count(&mut none, None, false);
        assert_eq!((none.players, none.players_age), (None, None));
    }
}
