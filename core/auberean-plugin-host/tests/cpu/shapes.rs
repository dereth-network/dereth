//! The events a plugin hears, held to the shapes the plugin API's schema declares for Auberean:
//! every game event and every notice the client reads, each in each of its forms, made into its
//! plugin event and checked. The host's other tests deliver theirs through an engine that checks
//! each one too (`common::host`); this makes sure every form is made at least once.

use std::collections::BTreeSet;

use auberean_client_contract::event::{
    ChatEvent, ChatLine, CraftEvent, EffectEvent, GameEvent, SessionEvent, SocialEvent, TradeEvent,
};
use auberean_client_contract::notice::{
    change, vital, AllegianceNotice, BookNotice, ChatNotice, CombatNotice, CraftNotice,
    DialogNotice, ExaminationLine, ExaminationNotice, ExaminationProfile, ExaminationRequest,
    Fellow, FellowshipNotice, FriendState, FriendsNotice, HitText, InterfaceNotice,
    InventoryNotice, Keyframe, MapNotice, Member, Notice, PetNotice, PlayerNotice, Quest,
    QuestNotice, Said, Scene, Scenes, SelectionNotice, SelectionVitals, ShortcutsNotice,
    SkillsNotice, Store, StoreNotice, TradeNotice, WorldNotice,
};
use auberean_client_contract::notice::{Allegiance, Fellowship, Sale};
use auberean_client_contract::pet;
use auberean_client_contract::session::{Character, CharacterList, Phase, SessionEnd};
use auberean_client_contract::text::TextRef;
use auberean_plugin_host::events::{translate, Session};
use auberean_plugin_host::notices;
use dereth_plugin_api::schema::events::{self, auberean, Shape};
use dereth_plugin_api::{Event, Game};

const PLAYER: u64 = 0x2130_0000_0000_0001;
const CARA: u64 = 0x2130_0000_0000_0002;

/// A name given as text.
fn lit() -> TextRef {
    TextRef::literal("Cara")
}

/// A name given only as a reference to the string tables.
fn by_ref() -> TextRef {
    TextRef {
        string: 5,
        table: 7,
        ..TextRef::default()
    }
}

fn line(text: Option<TextRef>, effect: Vec<ExaminationLine>) -> ExaminationLine {
    ExaminationLine {
        kind: 1,
        value: u64::MAX,
        time: 2.5,
        text,
        icon: vec![(3, 4)],
        effect,
        ..ExaminationLine::default()
    }
}

fn store() -> Store {
    Store {
        id: 9,
        name: lit(),
        description: by_ref(),
        sales: vec![Sale {
            item: CARA,
            description: lit(),
            cost_description: by_ref(),
            cost_quantity: 1.5,
            stock: -1,
            ..Sale::default()
        }],
        ..Store::default()
    }
}

fn scenes() -> Scenes {
    Scenes {
        scenes: vec![Scene {
            id: 1,
            playable: true,
            keyframes: vec![
                Keyframe {
                    picture: Some(1),
                    subtitle: Some(lit()),
                    seconds: Some(2.0),
                    ..Keyframe::default()
                },
                Keyframe::default(),
            ],
        }],
        packed: Vec::new(),
    }
}

/// Every form of what the scripts tell the panels that the client reads.
#[allow(clippy::too_many_lines)]
fn every_notice() -> Vec<Said> {
    use Said as S;
    let member = Member {
        id: CARA,
        name: lit(),
        title: by_ref(),
        experience_passed: u64::MAX,
        ..Member::default()
    };
    vec![
        S::Player(PlayerNotice::Vital {
            vital: vital::HEALTH,
            current: 5,
            max: u64::MAX,
        }),
        S::Player(PlayerNotice::Vital {
            vital: 0x99,
            current: 5,
            max: 10,
        }),
        S::Player(PlayerNotice::Hero {
            hero: true,
            focus: 1,
            max_focus: 2,
        }),
        S::Player(PlayerNotice::Vitae {
            kept: 0.9,
            regained: 0.1,
            experience: 100.0,
        }),
        S::Player(PlayerNotice::Conflict { kind: 1 }),
        S::Player(PlayerNotice::Conflict { kind: 0xFFFF }),
        S::Player(PlayerNotice::Death { dead: true }),
        S::Player(PlayerNotice::Mounted { mounted: false }),
        S::Player(PlayerNotice::EffectsChanged),
        S::Player(PlayerNotice::PulseMissed { effect: 3 }),
        S::Player(PlayerNotice::OptionsRead { options: Some(3) }),
        S::Player(PlayerNotice::OptionsChanged { options: None }),
        S::Selection(SelectionNotice::Changed { selected: 0 }),
        S::Selection(SelectionNotice::Changed { selected: CARA }),
        S::Selection(SelectionNotice::Selectable { selectable: true }),
        S::Selection(SelectionNotice::Vitals(None)),
        S::Selection(SelectionNotice::Vitals(Some(SelectionVitals::default()))),
        S::Selection(SelectionNotice::Targeting { waiting: true }),
        S::Examination(ExaminationNotice::Profile(None)),
        S::Examination(ExaminationNotice::Profile(Some(ExaminationProfile {
            request: ExaminationRequest {
                object: CARA,
                ..ExaminationRequest::default()
            },
            tabs: 1,
            lines: vec![line(Some(lit()), vec![line(Some(by_ref()), Vec::new())])],
        }))),
        S::Examination(ExaminationNotice::RequestChanged(None)),
        S::Examination(ExaminationNotice::RequestChanged(Some(
            ExaminationRequest::default(),
        ))),
        S::Examination(ExaminationNotice::Open),
        S::Chat(ChatNotice::StartTell { to: Some(lit()) }),
        S::Chat(ChatNotice::StartTell { to: None }),
        S::Chat(ChatNotice::SettingsRead),
        S::Dialog(DialogNotice::Message {
            text: Some(by_ref()),
            at_once: true,
        }),
        S::Dialog(DialogNotice::ResurrectionOffered { by: Some(lit()) }),
        S::Dialog(DialogNotice::EffectQuestion {
            target: CARA,
            source: 0,
            effect: 3,
            question: Some(lit()),
        }),
        S::World(WorldNotice::LookChanged),
        S::World(WorldNotice::ItemChanged),
        S::World(WorldNotice::Damage(None)),
        S::World(WorldNotice::Damage(Some(HitText {
            text: "12".into(),
            color: [1.0, 0.0, 0.0, 1.0],
            seconds: 1.5,
            scale: 1.0,
        }))),
        S::Combat(CombatNotice::Attacking { attacking: true }),
        S::Combat(CombatNotice::SpecialAsked {
            skill: 1,
            special: 2,
        }),
        S::Combat(CombatNotice::SpecialStarted { special: 2 }),
        S::Combat(CombatNotice::SpecialEnded { special: 2 }),
        S::Combat(CombatNotice::SpecialToggled { skill: 1, on: true }),
        S::Skills(SkillsNotice::Changed { skill: 1 }),
        S::Skills(SkillsNotice::Points {
            experience: u64::MAX,
            credits: 1,
            hero_credits: 2,
            whole: true,
        }),
        S::Skills(SkillsNotice::ResetTimes),
        S::Shortcuts(ShortcutsNotice::Reloaded),
        S::Shortcuts(ShortcutsNotice::RecipeGone { recipe: 4 }),
        S::Inventory(InventoryNotice::Worn {
            change: change::ADDED,
            item: CARA,
            location: 2,
        }),
        S::Inventory(InventoryNotice::Contents {
            container: PLAYER,
            change: 77,
            item: 0,
            slot: 1,
        }),
        S::Inventory(InventoryNotice::ContainerState {
            container: PLAYER,
            state: 1,
        }),
        S::Inventory(InventoryNotice::PackChanged),
        S::Inventory(InventoryNotice::Money { amount: 50 }),
        S::Fellowship(FellowshipNotice::Changed(None)),
        S::Fellowship(FellowshipNotice::Changed(Some(Box::new(Fellowship {
            fellows: vec![(
                CARA,
                Fellow {
                    name: lit(),
                    ..Fellow::default()
                },
            )],
            name: "Band".into(),
            leader: CARA,
            social: 1,
            looting: 0,
        })))),
        S::Fellowship(FellowshipNotice::Cleared),
        S::Fellowship(FellowshipNotice::Fellow {
            fellow: CARA,
            record: Some(Box::new(Fellow {
                name: by_ref(),
                ..Fellow::default()
            })),
        }),
        S::Fellowship(FellowshipNotice::Fellow {
            fellow: CARA,
            record: None,
        }),
        S::Fellowship(FellowshipNotice::FellowGone { fellow: CARA }),
        S::Fellowship(FellowshipNotice::Level {
            fellow: CARA,
            level: 3,
        }),
        S::Fellowship(FellowshipNotice::Health {
            fellow: CARA,
            health: 3,
            taken_by_players: 1,
        }),
        S::Fellowship(FellowshipNotice::MaxHealth {
            fellow: CARA,
            max: 3,
        }),
        S::Fellowship(FellowshipNotice::Vigor {
            fellow: CARA,
            vigor: 3,
            taken_by_players: 1,
        }),
        S::Fellowship(FellowshipNotice::MaxVigor {
            fellow: CARA,
            max: 3,
        }),
        S::Fellowship(FellowshipNotice::Leader { leader: 0 }),
        S::Fellowship(FellowshipNotice::Cell {
            fellow: CARA,
            cell: 3,
        }),
        S::Fellowship(FellowshipNotice::Offered {
            leader: CARA,
            leader_name: Some(lit()),
            fellowship: Some(by_ref()),
        }),
        S::Fellowship(FellowshipNotice::OfferExpired { leader: CARA }),
        S::Allegiance(AllegianceNotice::Changed(None)),
        S::Allegiance(AllegianceNotice::Changed(Some(Box::new(Allegiance {
            monarch: (member.clone(), true),
            vassals: vec![(member, false), (Member::default(), true)],
            officers: vec![CARA],
            name: lit(),
            message: by_ref(),
            ..Allegiance::default()
        })))),
        S::Allegiance(AllegianceNotice::OathOffered {
            vassal: CARA,
            name: None,
        }),
        S::Allegiance(AllegianceNotice::OathAnswered {
            patron: CARA,
            answer: 1,
        }),
        S::Friends(FriendsNotice::List(vec![FriendState {
            name: "Cara".into(),
            location: "Arwic".into(),
            mode: 1,
        }])),
        S::Friends(FriendsNotice::Added { name: Some(lit()) }),
        S::Friends(FriendsNotice::Removed { name: None }),
        S::Friends(FriendsNotice::State(None)),
        S::Friends(FriendsNotice::State(Some(FriendState::default()))),
        S::Friends(FriendsNotice::OwnState { mode: 2 }),
        S::Trade(TradeNotice::Registered {
            asker: PLAYER,
            asked: CARA,
            partner: Some(lit()),
        }),
        S::Trade(TradeNotice::Opened),
        S::Trade(TradeNotice::Closed { by: 0, reason: 1 }),
        S::Trade(TradeNotice::Accepted { by: CARA }),
        S::Trade(TradeNotice::Declined { by: CARA }),
        S::Trade(TradeNotice::Emptied),
        S::Trade(TradeNotice::AcceptanceCleared),
        S::Trade(TradeNotice::Offered {
            by: CARA,
            item: PLAYER,
            quantity: 2,
        }),
        S::Trade(TradeNotice::Withdrawn {
            by: CARA,
            item: PLAYER,
        }),
        S::Pet(PetNotice::Added {
            pet: CARA,
            name: Some(lit()),
            icon: 1,
            mode: pet::mode::AGGRESSIVE,
        }),
        S::Pet(PetNotice::Added {
            pet: CARA,
            name: None,
            icon: 1,
            mode: 0x7777,
        }),
        S::Pet(PetNotice::Removed { pet: CARA }),
        S::Pet(PetNotice::Named {
            pet: CARA,
            name: Some(by_ref()),
        }),
        S::Pet(PetNotice::Mode {
            pet: CARA,
            mode: pet::mode::IDLE,
        }),
        S::Pet(PetNotice::Attacked { pet: CARA }),
        S::Map(MapNotice::MarkerAdded {
            kind: 1,
            object: 0,
            cell: 2,
            picture: 3,
            label: Some(lit()),
        }),
        S::Map(MapNotice::MarkerRemoved {
            kind: 1,
            object: CARA,
        }),
        S::Map(MapNotice::MarkersCleared { kind: 1 }),
        S::Store(StoreNotice::Catalog {
            header: Some(lit()),
            shops: vec![store()],
        }),
        S::Store(StoreNotice::CatalogLeft),
        S::Store(StoreNotice::Shown(None)),
        S::Store(StoreNotice::Changed(Some(Box::new(store())))),
        S::Store(StoreNotice::Stock {
            item: CARA,
            stock: -1,
        }),
        S::Store(StoreNotice::Left),
        S::Store(StoreNotice::Purchase {
            product: Some(lit()),
            quantity: 1,
            cost: Some(by_ref()),
            cost_quantity: 2,
        }),
        S::Store(StoreNotice::Consignments(Some(Box::new(Store::default())))),
        S::Store(StoreNotice::ConsignmentsChanged(None)),
        S::Store(StoreNotice::ConsignmentsLeft),
        S::Store(StoreNotice::SaleWaiting { waiting: true }),
        S::Craft(CraftNotice::PanelChanged),
        S::Craft(CraftNotice::IngredientAdded {
            recipe: 1,
            slot: 2,
            item: CARA,
            amount: 3,
            error: 0,
        }),
        S::Craft(CraftNotice::Made {
            recipe: 1,
            error: 0,
        }),
        S::Craft(CraftNotice::Open { recipe: 1 }),
        S::Craft(CraftNotice::SkillChanged { skill: 1 }),
        S::Quest(QuestNotice::Journal {
            change: change::ALL,
            quest: Some(Quest {
                name: lit(),
                journal: by_ref(),
                challenge: -999,
                given: 12.5,
                ..Quest::default()
            }),
            all: Some(vec![Quest::default()]),
        }),
        S::Quest(QuestNotice::Journal {
            change: change::REMOVED,
            quest: None,
            all: None,
        }),
        S::Quest(QuestNotice::Acts { change: 1, act: 2 }),
        S::Quest(QuestNotice::Scenes(None)),
        S::Quest(QuestNotice::Scenes(Some(scenes()))),
        S::Book(BookNotice::Open {
            controls: true,
            look: 1,
            title: Some(lit()),
            text: Some(by_ref()),
            picture: 2,
        }),
        S::Interface(InterfaceNotice::ThroughPortal { inside: true }),
        S::Interface(InterfaceNotice::PortalScene {
            playing: true,
            scenes: Some(scenes()),
        }),
        S::Interface(InterfaceNotice::PortalScene {
            playing: false,
            scenes: None,
        }),
        S::Interface(InterfaceNotice::SaveLayout { name: Some(lit()) }),
        S::Interface(InterfaceNotice::LoadLayout { name: None }),
        S::Interface(InterfaceNotice::ChatServiceLost),
        S::Interface(InterfaceNotice::ChatServiceTicket { taken: true }),
    ]
}

/// Every game event the client tells, in each of its forms.
fn every_game_event() -> Vec<GameEvent> {
    vec![
        GameEvent::Session(SessionEvent::Characters(CharacterList {
            characters: vec![Character {
                id: PLAYER,
                name: "Cara".into(),
                ..Character::default()
            }],
            ..CharacterList::default()
        })),
        GameEvent::Session(SessionEvent::Phase(Phase::Characters)),
        GameEvent::Session(SessionEvent::Phase(Phase::Entering)),
        GameEvent::Session(SessionEvent::Phase(Phase::World)),
        GameEvent::Session(SessionEvent::Phase(Phase::Characters)),
        GameEvent::Session(SessionEvent::EntryRefused { reason: 11 }),
        GameEvent::Session(SessionEvent::Ended(SessionEnd::default())),
        GameEvent::Chat(ChatEvent::Line(ChatLine {
            kind: 2,
            about: Some(CARA),
            text: "hi".into(),
        })),
        GameEvent::Chat(ChatEvent::Line(ChatLine {
            kind: 2,
            about: None,
            text: "hi".into(),
        })),
        GameEvent::Chat(ChatEvent::Said {
            speaker: None,
            text: "hi".into(),
        }),
        GameEvent::Chat(ChatEvent::Told {
            teller: CARA,
            name: "Cara".into(),
            text: "hi".into(),
        }),
        GameEvent::Social(SocialEvent::RecruitmentOffered {
            leader: CARA,
            leader_name: "Cara".into(),
            fellowship: "Band".into(),
        }),
        GameEvent::Social(SocialEvent::OathOffered {
            vassal: CARA,
            name: "Cara".into(),
        }),
        GameEvent::Trade(TradeEvent::Registered {
            asker: PLAYER,
            asked: CARA,
            partner: "Cara".into(),
        }),
        GameEvent::Trade(TradeEvent::Opened),
        GameEvent::Trade(TradeEvent::Accepted { by: CARA }),
        GameEvent::Effect(EffectEvent::Added { effect: 7 }),
        GameEvent::Effect(EffectEvent::Removed { effect: 7 }),
        GameEvent::Craft(CraftEvent::Done {
            recipe: 1,
            error: 0,
            shown: true,
        }),
    ]
}

/// Each event and notice the client tells is made into a plugin event of the shape the plugin
/// API's schema declares for Auberean, and every form the schema declares for a notice is one the
/// host makes.
///
/// Behaviour: plugins.host.every-event-a-plugin-hears-is-the-shape-the-schema-declares
#[test]
fn every_event_and_notice_the_client_tells_is_the_shape_the_schema_declares() {
    let mut made: Vec<Event> = Vec::new();
    let mut session = Session {
        playing: Some(PLAYER),
        ..Session::default()
    };
    for e in every_game_event() {
        made.extend(translate(&e, &mut session, Some("Test"), None));
    }
    let mut forms = BTreeSet::new();
    for (i, said) in every_notice().into_iter().enumerate() {
        let about = (i % 2 == 0).then_some(CARA);
        let e = notices::translate(&Notice { about, said }).expect("a notice the client reads");
        let what = e.data.get("what").as_str().expect("its word").to_owned();
        forms.insert((e.name.clone(), what));
        made.push(e);
    }
    let faults: Vec<String> = made
        .iter()
        .flat_map(|e| events::check(Game::Auberean, e))
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));

    let names: BTreeSet<&str> = made.iter().map(|e| e.name.as_str()).collect();
    for e in auberean::OWN {
        assert!(names.contains(e.name), "{} is never made", e.name);
    }
    for name in [
        "session.pregame",
        "session.login",
        "session.login_failed",
        "session.enter_world",
        "session.logout",
        "session.disconnect",
        "chat.line",
    ] {
        assert!(names.contains(name), "{name} is never made");
    }
    for e in auberean::NOTICES {
        let Shape::Union(u) = e.data else {
            panic!("{} is not a union", e.name)
        };
        for v in u.variants {
            assert!(
                forms.contains(&(e.name.to_owned(), v.word.to_owned())),
                "{} {} is never made",
                e.name,
                v.word
            );
        }
    }
}
