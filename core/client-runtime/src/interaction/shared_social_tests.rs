use super::*;
use {
    dereth_client_model::weenie::Weenie, dereth_client_model::World,
    dereth_rules::fellowship::Fellow, dereth_rules::fellowship::Fellowship,
    dereth_rules::weenie::bitfield,
};

fn actors() -> (World, Interaction) {
    let mut world = World::new();
    world.player = Some(ObjectId(1));
    for id in 1..=10 {
        let mut row = Weenie::new(ObjectId(id));
        row.pwd.bitfield = bitfield::PLAYER;
        world.tables.weenies.insert(ObjectId(id), row);
    }
    world.fellowship = Some(Fellowship {
        members: (1..=9)
            .map(|id| (ObjectId(id), Fellow::default()))
            .collect(),
        leader: ObjectId(1),
        locked: true,
        ..Default::default()
    });
    (world, Interaction::new())
}

fn deliver(
    world: &mut World,
    interaction: &mut Interaction,
    requests: Vec<UiRequest>,
) -> Vec<Request> {
    interaction.queue(vec![], requests);
    assert!(interaction
        .run_ui_requests(world, false, ServerTime(0.0))
        .is_empty());
    interaction.take_pending_requests()
}

/// Behaviour: fellowship.actions.shared-sender-guards-and-refusals
#[test]
fn direct_social_actions_keep_sender_guards_separate_from_button_availability() {
    let (mut world, mut interaction) = actors();
    let requests = deliver(
        &mut world,
        &mut interaction,
        vec![UiRequest::FellowshipRecruit {
            target: ObjectId(10),
        }],
    );
    assert!(
        matches!(requests.as_slice(), [Request::FellowshipRecruit(r)] if r.target == ObjectId(10)),
        "full locked membership does not add a sender guard"
    );
    let requests = deliver(
        &mut world,
        &mut interaction,
        vec![
            UiRequest::FellowshipRecruit {
                target: ObjectId(1),
            },
            UiRequest::FellowshipRecruit {
                target: ObjectId(2),
            },
            UiRequest::FellowshipDismiss {
                target: ObjectId(10),
            },
            UiRequest::FellowshipDismiss {
                target: ObjectId(1),
            },
            UiRequest::FellowshipAssignNewLeader {
                target: ObjectId(1),
            },
        ],
    );
    assert!(requests.is_empty());
    let lines: Vec<_> = world
        .scroll
        .pending()
        .iter()
        .map(|f| (f.chat_type, f.body.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            (0x1A, "You can't recruit yourself"),
            (0x1A, "That person is already in your fellowship"),
            (0x1A, "That person is not in your fellowship"),
            (0x1A, "You can't dismiss yourself"),
            (0x1A, "You are already the leader"),
        ]
    );
    assert!(deliver(
        &mut world,
        &mut interaction,
        vec![UiRequest::FellowshipRecruit {
            target: ObjectId(50)
        }]
    )
    .is_empty());
}

/// Behaviour: fellowship.buttons.a-leader-who-leaves-hands-the-lead-on-first
#[test]
fn one_quit_intent_sends_the_leadership_transfer_before_the_quit() {
    let (mut world, mut interaction) = actors();
    let sent = deliver(
        &mut world,
        &mut interaction,
        vec![UiRequest::FellowshipQuit { disband: false }],
    );
    assert!(
        matches!(sent.as_slice(), [Request::FellowshipAssignNewLeader(leader), Request::FellowshipQuit(quit)] if leader.target == ObjectId(2) && quit.disband == 0)
    );
    let sent = deliver(
        &mut world,
        &mut interaction,
        vec![UiRequest::FellowshipQuit { disband: true }],
    );
    assert!(matches!(sent.as_slice(), [Request::FellowshipQuit(quit)] if quit.disband == 1));
}

/// The server has one switch for the fellows' vitals, and the fellowship page and the plugins may
/// each want them: it goes off only when neither does, and with no plugin wanting them the page's
/// every request goes out as before.
/// Behaviour: plugins.actions.a-plugin-keeps-its-fellows-vitals-live-until-none-wants-them
#[test]
fn neither_the_page_nor_the_plugins_turn_the_fellows_vitals_off_for_the_other() {
    use UiRequest::{FellowshipUpdateRequest as Page, FellowshipWatch as Plugins};
    let sent = |steps: Vec<UiRequest>| -> Vec<Option<i32>> {
        let (mut world, mut interaction) = actors();
        steps
            .into_iter()
            .map(|r| {
                let out = deliver(&mut world, &mut interaction, vec![r]);
                match out.as_slice() {
                    [] => None,
                    [Request::FellowshipUpdateRequest(m)] => Some(m.on),
                    other => panic!("{other:?}"),
                }
            })
            .collect()
    };
    let (open, close) = (Page { on: true }, Page { on: false });
    let (watch, leave) = (Plugins { on: true }, Plugins { on: false });
    // The page alone, a second close and all.
    assert_eq!(
        sent(vec![
            open.clone(),
            close.clone(),
            close.clone(),
            open.clone()
        ]),
        [Some(1), Some(0), Some(0), Some(1)]
    );
    // The page opened and closed under a plugin's want; then the plugin's end.
    assert_eq!(
        sent(vec![
            watch.clone(),
            open.clone(),
            close.clone(),
            leave.clone()
        ]),
        [Some(1), Some(1), None, Some(0)]
    );
    // A plugin's want come and gone under the open page: asked, for the whole fellowship the
    // server answers with, and not stopped; then the page's close.
    assert_eq!(
        sent(vec![open, watch.clone(), leave.clone(), close]),
        [Some(1), Some(1), None, Some(0)]
    );
    // Each want asks again; the end is sent once.
    assert_eq!(
        sent(vec![watch.clone(), watch, leave.clone(), leave]),
        [Some(1), Some(1), Some(0), None]
    );
}

/// A tell to an object goes out by its id, its text narrowed as a typed line is and never read as
/// a command.
/// Behaviour: plugins.chat.a-plugin-tells-an-object-something-by-its-id
#[test]
fn a_tell_to_an_object_goes_out_by_its_id_with_its_text_narrowed() {
    let (mut world, mut interaction) = actors();
    let tell = |text: &str| UiRequest::TellObject {
        target: ObjectId(10),
        text: text.to_owned(),
    };
    let requests = deliver(
        &mut world,
        &mut interaction,
        vec![tell("level 1"), tell("\u{FF0F}quit")],
    );
    let told: Vec<(u32, &str)> = requests
        .iter()
        .map(|r| match r {
            Request::TalkDirect(m) => (m.target.0, m.message.as_str()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(told, [(10, "level 1"), (10, "/quit")]);
}
