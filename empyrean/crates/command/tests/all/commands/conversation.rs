//! Divergence: V-tried-conversations
//! What `try-conversation` refuses, and, against the retail data files and the world database, what
//! it tells of a character's answers and that the world it is asked of stays as it was.
use super::playtest_character::scratch;
use dereth_progression::conversation::{Asked, Deed, CONVERSATION_VERSION};
use dereth_progression::order::{Gear, Order, ORDER_VERSION};
use dereth_progression::Archetype;

/// What a plain Aluvian warrior of `level` does to the character of the class `with`.
fn asked(with: u32, level: u32, does: Vec<Deed>) -> Asked {
    Asked {
        version: CONVERSATION_VERSION,
        with,
        player: Order {
            version: ORDER_VERSION,
            hash: "test".into(),
            level,
            plan: Archetype::named("melee-heavy").unwrap().plan,
            heritage: None,
            gender: None,
            gear: Gear::None,
            seed: 1,
            items: Vec::new(),
            kit: Vec::new(),
            place_tier: None,
            slots: Default::default(),
            extras: Default::default(),
        },
        quests: Default::default(),
        carries: Vec::new(),
        does,
        luck: 1,
    }
}

/// What the console says to `try-conversation` with `parameters`, by `session`.
fn says(
    ts: &mut empyrean_testkit::TestServer,
    session: Option<empyrean_net::SessionId>,
    parameters: &[String],
) -> Vec<String> {
    empyrean_command::command_manager::start_console_capture();
    empyrean_command::empyrean::conversation::handle(&mut ts.world, session, parameters);
    empyrean_command::command_manager::take_console_output()
}

/// A question that can't be tried is refused in words, and nothing is written.
#[test]
fn a_conversation_that_cannot_be_tried_is_refused() {
    let _table = super::command_manager::initialized_table();
    let mut ts = empyrean_testkit::TestServer::new();
    let dir = scratch("conversation-refused");
    let path = |n: &str| dir.join(n).display().to_string();
    let files = [path("asked.json"), path("answered.json")];

    assert_eq!(
        says(&mut ts, None, &files[..1]),
        ["Conversation not tried: use try-conversation <asked.json> <answered.json>"]
    );
    let missing = says(&mut ts, None, &files);
    assert!(
        missing[0].starts_with("Conversation not tried: "),
        "{missing:?}"
    );

    let mut old = asked(1, 20, Vec::new());
    old.version = CONVERSATION_VERSION + 1;
    std::fs::write(&files[0], serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(
        says(&mut ts, None, &files),
        [format!(
            "Conversation not tried: version {} is not understood",
            CONVERSATION_VERSION + 1
        )]
    );

    let nobody = asked(4_000_000_000, 20, vec![Deed::Uses]);
    std::fs::write(&files[0], serde_json::to_vec(&nobody).unwrap()).unwrap();
    assert_eq!(
        says(&mut ts, None, &files),
        ["Conversation not tried: the world has no class 4000000000"]
    );
    assert!(!dir.join("answered.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "real-content")]
mod real {
    use super::{asked, says, scratch};
    use dereth_progression::conversation::{Answered, Deed, Done, Ended, How, Why};
    use dereth_progression::order::Item;
    use empyrean_command::empyrean::conversation::converse;
    use empyrean_testkit::TestServer;

    /// Lilly of Glenden Wood, who gives ten elixirs and 3,000 experience for a Fire Auroch Horn.
    const LILLY: u32 = 2607;
    const HORN: Item = Item {
        class: 7039,
        count: 1,
    };
    const ELIXIR: u32 = 2458;
    /// A ley line, which asks before it takes the inert mucor a player carries, and only gives
    /// something for it when it hasn't lately.
    const LEY_LINE: u32 = 34952;
    const INERT: Item = Item {
        class: 34967,
        count: 1,
    };
    const ENHANCED: u32 = 34968;
    const WAIT: &str = "EnhancingMucor_Wait";

    fn server() -> TestServer {
        let dir = dereth_dat::testing::dat_dir();
        let source = empyrean_dat::RealDats::open(&dir).unwrap_or_else(|e| {
            panic!(
                "the real-content tier needs the retail dats under {} (set DERETH_TEST_DAT_DIR): {e}",
                dir.display()
            )
        });
        let dats = empyrean_dat::DatManager::initialize(std::sync::Arc::new(source));
        let path = empyrean_common::test_paths::world_pack();
        let pack = empyrean_content::PackContent::open(&path).unwrap_or_else(|e| {
            panic!(
                "the real-content tier needs world.pack at {} (EMPYREAN_TEST_WORLD_PACK): {e}",
                path.display()
            )
        });
        TestServer::with_setup(dats.expect("retail dats"), |w| {
            w.content = std::sync::Arc::new(pack);
            empyrean_world::managers::guid_manager::initialize(
                w,
                &mut empyrean_testkit::EmptyShard,
            );
        })
    }

    /// How many more of `class` the player has.
    fn got(a: &Answered, class: u32) -> i64 {
        let one = a.items.iter().find(|i| i.class == class);
        one.map_or(0, |i| i.change)
    }

    /// The words told in the way `how`, with the deed each came of.
    fn told(a: &Answered, how: How) -> Vec<(usize, &str)> {
        let all = a
            .steps
            .iter()
            .flat_map(|s| s.heard.iter().map(move |h| (s.deed, h)));
        all.filter(|(_, h)| h.how == how)
            .map(|(d, h)| (d, h.text.as_str()))
            .collect()
    }

    /// Each gift is taken, answered by the set the rows have for it, and rewarded.
    #[test]
    fn a_gift_is_answered_by_its_own_set_and_rewarded() {
        let ts = server();
        let gives = asked(LILLY, 30, vec![Deed::Gives(HORN), Deed::Gives(HORN)]);
        let a = converse(&ts.world, gives).unwrap();
        assert_eq!(
            (a.name.as_str(), a.ended),
            ("Lilly of Glenden Wood", Ended::Done)
        );
        assert!(a.undone.is_empty(), "{:?}", a.undone);
        assert_eq!((got(&a, HORN.class), got(&a, ELIXIR)), (-2, 20));
        assert_eq!(a.experience, 6000);

        let class = ts.world.content.get_cached_weenie(LILLY).unwrap();
        let sets = class.properties_emote.as_ref().unwrap();
        let lines: Vec<_> = a.steps.iter().filter_map(|s| s.line.as_ref()).collect();
        assert!(!lines.is_empty());
        for line in lines {
            let set = &sets[line.set.expect("a set of the class")];
            assert_eq!(set.weenie_class_id, Some(HORN.class));
            let action = &set.properties_emote_action[line.action];
            assert_eq!(action.r#type, line.sort);
        }
        // What a line says is told with it, once for each gift.
        let tells = told(&a, How::Tells);
        let of = |d| {
            tells
                .iter()
                .filter(|t| t.0 == d)
                .map(|t| t.1)
                .collect::<Vec<_>>()
        };
        assert!(of(0)[0].starts_with("A Fire Auroch Horn!"), "{tells:?}");
        assert_eq!(of(0), of(1));
    }

    /// A question waits for its answer; yes and no lead to different things.
    #[test]
    fn a_question_waits_for_its_answer_and_goes_the_way_it_is_answered() {
        let ts = server();
        let try_it = |does: Vec<Deed>| {
            let mut a = asked(LEY_LINE, 150, does);
            a.carries = vec![INERT];
            converse(&ts.world, a).unwrap()
        };
        let open = try_it(vec![Deed::Uses]);
        assert_eq!(open.ended, Ended::Asked);
        assert_eq!(told(&open, How::Asks).len(), 1);
        assert!(open.stands, "it is met where the world has it");

        let yes = try_it(vec![Deed::Uses, Deed::Answers(true)]);
        assert_eq!(yes.ended, Ended::Done);
        assert_eq!((got(&yes, INERT.class), got(&yes, ENHANCED)), (-1, 1));
        let wait = yes.quests.iter().find(|q| q.name == WAIT).expect("stamped");
        assert_eq!((wait.before, wait.after), (None, Some(1)));

        let no = try_it(vec![Deed::Uses, Deed::Answers(false)]);
        assert_eq!(no.ended, Ended::Done);
        assert!(no.items.is_empty() && no.quests.is_empty());
    }

    /// The quests a player has done, and how long ago, are what the character asks after.
    #[test]
    fn the_players_quests_change_what_it_is_answered() {
        let ts = server();
        let done = |ago: u32| {
            let mut a = asked(LEY_LINE, 150, vec![Deed::Uses, Deed::Answers(true)]);
            a.carries = vec![INERT];
            a.quests = [(WAIT.to_owned(), Done { times: 1, ago })].into();
            converse(&ts.world, a).unwrap()
        };
        assert_eq!(got(&done(60), ENHANCED), 0, "a minute ago is too lately");
        assert_eq!(got(&done(365 * 24 * 3600), ENHANCED), 1);
    }

    /// What can't be done is told as such, and the rest is still done.
    #[test]
    fn a_thing_that_cannot_be_done_is_told_and_the_rest_goes_on() {
        let ts = server();
        let does = vec![
            Deed::Answers(true),
            Deed::Kills,
            Deed::Uses,
            Deed::Waits(3600),
        ];
        let a = converse(&ts.world, asked(LILLY, 30, does)).unwrap();
        let undone: Vec<_> = a.undone.iter().map(|u| (u.deed, u.why)).collect();
        assert_eq!(undone, [(0, Why::NotAsked), (2, Why::Gone)]);
        assert_eq!(a.ended, Ended::Done);
    }

    /// A character that takes itself out of the world, before the player has come to it or while it
    /// is talked with, is told of by its class's name.
    #[test]
    fn a_character_that_leaves_by_itself_is_still_called_by_its_name() {
        /// The Jester, who leaves again when nobody has just won his prize.
        const JESTER: u32 = 72262;
        let ts = server();
        let mut gone = 0;
        for luck in 0..8 {
            let mut q = asked(JESTER, 50, vec![Deed::Uses, Deed::Waits(60), Deed::Uses]);
            q.luck = luck;
            let a = converse(&ts.world, q).unwrap();
            assert_eq!(a.name, "Jester");
            gone += a.undone.iter().filter(|u| u.why == Why::Gone).count();
        }
        assert!(gone > 0);
    }

    /// The same luck gives the same answers, and the world that is asked has no more objects,
    /// characters or accounts for it, and draws the same chances after it as it would have.
    #[test]
    fn nothing_of_a_conversation_stays_in_the_world_it_is_asked_of() {
        use empyrean_common::thread_safe_random::ThreadSafeRandom;
        let mut ts = server();
        let before = (ts.world.objects.len(), ts.world.sessions.len());
        ThreadSafeRandom::seed(7);
        let chance = ThreadSafeRandom::next(0, i32::MAX - 1);
        ThreadSafeRandom::seed(7);

        let dir = scratch("conversation-tried");
        let [ask, answer] = ["asked.json", "answered.json"].map(|n| dir.join(n));
        let q = asked(LILLY, 30, vec![Deed::Gives(HORN)]);
        std::fs::write(&ask, serde_json::to_vec(&q).unwrap()).unwrap();
        let files = [ask.display().to_string(), answer.display().to_string()];
        let mut both = [(); 2].map(|()| {
            assert_eq!(says(&mut ts, None, &files), ["Conversation tried."]);
            serde_json::from_slice::<Answered>(&std::fs::read(&answer).unwrap()).unwrap()
        });
        assert_eq!(both[0], both[1]);
        assert!(!std::mem::take(&mut both[0].steps).is_empty());

        assert_eq!(ThreadSafeRandom::next(0, i32::MAX - 1), chance);
        let w = &ts.world;
        assert_eq!((w.objects.len(), w.sessions.len()), before);
        assert!(w.player_manager.offline_players.is_empty());
        assert!(w.emotes_run.is_none());
        let account = ts.auth().get_account_by_name("visitor");
        assert!(account.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
