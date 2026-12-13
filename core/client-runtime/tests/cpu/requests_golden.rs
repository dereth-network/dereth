//! Behaviour: none (a golden of the outbound seam's bytes, kept so a refactor of it can't change what is sent)
//! What the one outbound seam sends for each kind of request: its queue, whether it is ordered,
//! and every byte, written down once and compared on every run.
//! Fixture: one request of every kind, each with its message's default fields, sent in order
//! through one session, so the game actions also show the shared counter climbing.

use dereth_client_model::Request;
use dereth_client_net::client_session::testing::MockTransport;
use dereth_client_net::client_session::Session;
use dereth_client_runtime::requests::{encode, send_request};
use std::fmt::Write as _;
use std::path::Path;

/// One request of every kind the model can emit, in the enum's order.
fn one_of_each() -> Vec<Request> {
    use Request as R;
    vec![
        R::GetAndWieldItem(dereth_protocol::items::InventoryGetAndWieldItem::default()),
        R::StackableSplitToWield(dereth_protocol::items::InventoryStackableSplitToWield::default()),
        R::PutItemInContainer(dereth_protocol::items::InventoryPutItemInContainer::default()),
        R::DropItem(dereth_protocol::items::InventoryDropItem::default()),
        R::StackableMerge(dereth_protocol::items::InventoryStackableMerge::default()),
        R::StackableSplitToContainer(
            dereth_protocol::items::InventoryStackableSplitToContainer::default(),
        ),
        R::StackableSplitTo3d(dereth_protocol::items::InventoryStackableSplitTo3d::default()),
        R::GiveObjectRequest(dereth_protocol::items::InventoryGiveObjectRequest::default()),
        R::Appraise(dereth_protocol::objects::ItemAppraise::default()),
        R::QueryItemMana(dereth_protocol::items::ItemQueryItemMana::default()),
        R::SetInscription(dereth_protocol::trade::WritingSetInscription::default()),
        R::AbuseLog(dereth_protocol::admin::CharacterAbuseLogRequest::default()),
        R::BookAddPage(dereth_protocol::trade::WritingBookAddPage::default()),
        R::BookModifyPage(dereth_protocol::trade::WritingBookModifyPage::default()),
        R::BookDeletePage(dereth_protocol::trade::WritingBookDeletePage::default()),
        R::BookPageData(dereth_protocol::trade::WritingBookPageData::default()),
        R::BookData(dereth_protocol::trade::WritingBookData::default()),
        R::FinishBarber(dereth_protocol::trade::CharacterFinishBarber::default()),
        R::AddShortCut(dereth_protocol::login::CharacterAddShortCut::default()),
        R::RemoveShortCut(dereth_protocol::login::CharacterRemoveShortCut::default()),
        R::UseEvent(dereth_protocol::items::InventoryUseEvent::default()),
        R::UseWithTargetEvent(dereth_protocol::items::InventoryUseWithTargetEvent::default()),
        R::CreateTinkeringTool(dereth_protocol::items::InventoryCreateTinkeringTool::default()),
        R::ForceObjdesc(dereth_protocol::objects::ObjectSendForceObjdesc::default()),
        R::AdminGetServerVersion(dereth_protocol::admin::AdminSendAdminGetServerVersion),
        R::Talk(dereth_protocol::comms::CommunicationTalk::default()),
        R::TurbineChat(dereth_protocol::turbine::SendToRoomById {
            context: 7,
            room: 2,
            text: "hello".into(),
            extra: dereth_protocol::turbine::ExtraBlob::Speaker {
                sender: 0x5000_0001,
                chat_type: 1,
            },
        }),
        R::TalkDirect(dereth_protocol::comms::CommunicationTalkDirect::default()),
        R::TalkDirectByName(dereth_protocol::comms::CommunicationTalkDirectByName::default()),
        R::Emote(dereth_protocol::comms::CommunicationEmote::default()),
        R::SoulEmote(dereth_protocol::comms::CommunicationSoulEmote::default()),
        R::ChannelBroadcast(dereth_protocol::comms::CommunicationChannelBroadcast::default()),
        R::ChangeCombatMode(dereth_protocol::combat::CombatChangeCombatMode::default()),
        R::TargetedMeleeAttack(dereth_protocol::combat::CombatTargetedMeleeAttack::default()),
        R::TargetedMissileAttack(dereth_protocol::combat::CombatTargetedMissileAttack::default()),
        R::CancelAttack(dereth_protocol::combat::CombatCancelAttack),
        R::QueryHealth(dereth_protocol::combat::CombatQueryHealth::default()),
        R::RequestPing(dereth_protocol::admin::CharacterRequestPing),
        R::PlayerOptionChanged(
            dereth_protocol::login::CharacterPlayerOptionChangedEvent::default(),
        ),
        R::AllegianceUpdateRequest(dereth_protocol::social::AllegianceUpdateRequest::default()),
        R::SwearAllegiance(dereth_protocol::social::AllegianceSwearAllegiance::default()),
        R::BreakAllegiance(dereth_protocol::social::AllegianceBreakAllegiance::default()),
        R::AllegianceQueryName(dereth_protocol::social::AllegianceQueryAllegianceName),
        R::AllegianceClearName(dereth_protocol::social::AllegianceClearAllegianceName),
        R::AllegianceSetName(dereth_protocol::social::AllegianceSetAllegianceName::default()),
        R::AllegianceSetOfficer(dereth_protocol::social::AllegianceSetAllegianceOfficer::default()),
        R::AllegianceSetOfficerTitle(
            dereth_protocol::social::AllegianceSetAllegianceOfficerTitle::default(),
        ),
        R::AllegianceListOfficerTitles(
            dereth_protocol::social::AllegianceListAllegianceOfficerTitles,
        ),
        R::AllegianceClearOfficerTitles(
            dereth_protocol::social::AllegianceClearAllegianceOfficerTitles,
        ),
        R::AllegianceDoLockAction(
            dereth_protocol::social::AllegianceDoAllegianceLockAction::default(),
        ),
        R::AllegianceSetApprovedVassal(
            dereth_protocol::social::AllegianceSetAllegianceApprovedVassal::default(),
        ),
        R::AllegianceChatGag(dereth_protocol::social::AllegianceChatGag::default()),
        R::AllegianceDoHouseAction(
            dereth_protocol::social::AllegianceDoAllegianceHouseAction::default(),
        ),
        R::AllegianceSetMotd(dereth_protocol::social::AllegianceSetMotd::default()),
        R::AllegianceQueryMotd(dereth_protocol::social::AllegianceQueryMotd),
        R::AllegianceClearMotd(dereth_protocol::social::AllegianceClearMotd),
        R::AllegianceBreakAllegianceBoot(
            dereth_protocol::social::AllegianceBreakAllegianceBoot::default(),
        ),
        R::AllegianceInfoRequest(dereth_protocol::social::AllegianceInfoRequest::default()),
        R::AllegianceChatBoot(dereth_protocol::social::AllegianceChatBoot::default()),
        R::AllegianceAddBan(dereth_protocol::social::AllegianceAddAllegianceBan::default()),
        R::AllegianceRemoveBan(dereth_protocol::social::AllegianceRemoveAllegianceBan::default()),
        R::AllegianceListBans(dereth_protocol::social::AllegianceListAllegianceBans),
        R::AllegianceRemoveOfficer(
            dereth_protocol::social::AllegianceRemoveAllegianceOfficer::default(),
        ),
        R::AllegianceListOfficers(dereth_protocol::social::AllegianceListAllegianceOfficers),
        R::AllegianceClearOfficers(dereth_protocol::social::AllegianceClearAllegianceOfficers),
        R::AllegianceRecallHometown(dereth_protocol::social::AllegianceRecallAllegianceHometown),
        R::FellowshipUpdateRequest(dereth_protocol::social::FellowshipUpdateRequest::default()),
        R::FellowshipCreate(dereth_protocol::social::FellowshipCreate::default()),
        R::FellowshipQuit(dereth_protocol::social::FellowshipQuitRequest::default()),
        R::FellowshipDismiss(dereth_protocol::social::FellowshipDismiss::default()),
        R::FellowshipRecruit(dereth_protocol::social::FellowshipRecruit::default()),
        R::FellowshipAssignNewLeader(dereth_protocol::social::FellowshipAssignNewLeader::default()),
        R::FellowshipChangeFellowOpenness(
            dereth_protocol::social::FellowshipChangeFellowOpenness::default(),
        ),
        R::SocialAddFriend(dereth_protocol::social::SocialAddFriend::default()),
        R::SocialRemoveFriend(dereth_protocol::social::SocialRemoveFriend::default()),
        R::SocialClearFriends(dereth_protocol::social::SocialClearFriends),
        R::SocialSendFriendsCommand(dereth_protocol::social::SocialSendFriendsCommand::default()),
        R::SocialAbandonContract(dereth_protocol::social::SocialAbandonContract::default()),
        R::CastUntargetedSpell(dereth_protocol::combat::MagicCastUntargetedSpell::default()),
        R::CastTargetedSpell(dereth_protocol::combat::MagicCastTargetedSpell::default()),
        R::TestSpellFormula(dereth_protocol::combat::MagicTestSpellFormula::default()),
        R::SetDisplayCharacterTitle(
            dereth_protocol::social::SocialSetDisplayCharacterTitle::default(),
        ),
        R::TrainSkill(dereth_protocol::admin::TrainSkill::default()),
        R::TrainSkillAdvancementClass(dereth_protocol::admin::TrainSkillAdvancementClass::default()),
        R::TrainAttribute(dereth_protocol::admin::TrainAttribute::default()),
        R::TrainAttribute2nd(dereth_protocol::admin::TrainAttribute2nd::default()),
        R::SpellbookFilterEvent(dereth_protocol::combat::CharacterSpellbookFilterEvent::default()),
        R::AddSpellFavorite(dereth_protocol::combat::CharacterAddSpellFavorite::default()),
        R::RemoveSpellFavorite(dereth_protocol::combat::CharacterRemoveSpellFavorite::default()),
        R::RemoveSpell(dereth_protocol::qualities::MagicRemoveSpell::default()),
        R::OpenTradeNegotiations(dereth_protocol::trade::TradeOpenTradeNegotiations::default()),
        R::NoLongerViewingContents(
            dereth_protocol::objects::InventoryNoLongerViewingContents::default(),
        ),
        R::VendorBuy(dereth_protocol::trade::VendorBuy::default()),
        R::VendorSell(dereth_protocol::trade::VendorSell::default()),
        R::TradeAddToTrade(dereth_protocol::trade::TradeAddToTrade::default()),
        R::TradeAcceptTrade(dereth_protocol::trade::TradeAcceptTradeRequest::default()),
        R::TradeDeclineTrade(dereth_protocol::trade::TradeDeclineTradeRequest),
        R::TradeResetTrade(dereth_protocol::trade::TradeResetTradeRequest),
        R::TradeCloseTradeNegotiations(dereth_protocol::trade::TradeCloseTradeNegotiations),
        R::SetDesiredComponentLevel(dereth_protocol::combat::ComponentLevelRequest::default()),
        R::ModifyCharacterSquelch(
            dereth_protocol::comms::CommunicationModifyCharacterSquelch::default(),
        ),
        R::ModifyAccountSquelch(
            dereth_protocol::comms::CommunicationModifyAccountSquelch::default(),
        ),
        R::CharacterOptionsEvent(dereth_protocol::login::CharacterCharacterOptionsEvent::default()),
        R::ConfirmationResponse(dereth_protocol::comms::CharacterConfirmationResponse::default()),
        R::RecipeQuery(dereth_protocol::admin::RecipeQuery::default()),
        R::TeleToLifestone(dereth_protocol::combat::CharacterTeleToLifestone),
        R::TeleToMarketplace(dereth_protocol::combat::CharacterTeleToMarketplace),
        R::TeleToPkArena(dereth_protocol::combat::CharacterTeleToPkArena),
        R::TeleToPklArena(dereth_protocol::combat::CharacterTeleToPklArena),
        R::EnterPkLite(dereth_protocol::combat::CharacterEnterPkLite),
        R::Suicide(dereth_protocol::combat::CharacterSuicide),
        R::QueryHouse(dereth_protocol::trade::HouseQueryHouse),
        R::AdvocateTeleport(dereth_protocol::trade::AdvocateTeleport::default()),
        R::BuyHouse(dereth_protocol::trade::HouseBuyHouse::default()),
        R::RentHouse(dereth_protocol::trade::HouseRentHouse::default()),
        R::QueryLord(dereth_protocol::trade::HouseQueryLord::default()),
        R::TeleToHouse(dereth_protocol::trade::HouseTeleToHouse),
        R::TeleToMansion(dereth_protocol::trade::HouseTeleToMansion),
        R::SetOpenHouseStatus(dereth_protocol::trade::HouseSetOpenHouseStatus::default()),
        R::SetHooksVisibility(dereth_protocol::trade::HouseSetHooksVisibility::default()),
        R::BootEveryone(dereth_protocol::trade::HouseBootEveryone),
        R::BootSpecificHouseGuest(dereth_protocol::trade::HouseBootSpecificHouseGuest::default()),
        R::AddPermanentGuest(dereth_protocol::trade::HouseAddPermanentGuest::default()),
        R::RemovePermanentGuest(dereth_protocol::trade::HouseRemovePermanentGuest::default()),
        R::RemoveAllPermanentGuests(dereth_protocol::trade::HouseRemoveAllPermanentGuests),
        R::RequestFullGuestList(dereth_protocol::trade::HouseRequestFullGuestList),
        R::ModifyAllegianceGuestPermission(
            dereth_protocol::trade::HouseModifyAllegianceGuestPermission::default(),
        ),
        R::ModifyAllegianceStoragePermission(
            dereth_protocol::trade::HouseModifyAllegianceStoragePermission::default(),
        ),
        R::ChangeStoragePermission(dereth_protocol::trade::HouseChangeStoragePermission::default()),
        R::AddAllStoragePermission(dereth_protocol::trade::HouseAddAllStoragePermission),
        R::RemoveAllStoragePermission(dereth_protocol::trade::HouseRemoveAllStoragePermission),
        R::ListAvailableHouses(dereth_protocol::trade::HouseListAvailableHouses::default()),
        R::AbandonHouse(dereth_protocol::trade::HouseAbandonHouse),
        R::QueryAge(dereth_protocol::admin::CharacterQueryAge::default()),
        R::QueryBirth(dereth_protocol::admin::CharacterQueryBirth::default()),
        R::SetAfkMode(dereth_protocol::comms::CommunicationSetAfkMode::default()),
        R::SetAfkMessage(dereth_protocol::comms::CommunicationSetAfkMessage::default()),
        R::ModifyGlobalSquelch(dereth_protocol::comms::CommunicationModifyGlobalSquelch::default()),
        R::ChannelIndex(dereth_protocol::comms::CommunicationChannelIndexRequest),
        R::ChannelList(dereth_protocol::comms::CommunicationChannelListRequest::default()),
        R::AddToChannel(dereth_protocol::comms::CommunicationAddToChannel::default()),
        R::RemoveFromChannel(dereth_protocol::comms::CommunicationRemoveFromChannel::default()),
        R::DisplayPlayerConsentList(dereth_protocol::admin::CharacterDisplayPlayerConsentList),
        R::ClearPlayerConsentList(dereth_protocol::admin::CharacterClearPlayerConsentList),
        R::RemoveFromPlayerConsentList(
            dereth_protocol::admin::CharacterRemoveFromPlayerConsentList::default(),
        ),
        R::AddPlayerPermission(dereth_protocol::admin::CharacterAddPlayerPermission::default()),
        R::RemovePlayerPermission(
            dereth_protocol::admin::CharacterRemovePlayerPermission::default(),
        ),
        R::GameJoin(dereth_protocol::trade::GameJoin::default()),
        R::GameQuit(dereth_protocol::trade::GameQuit),
        R::GameMove(dereth_protocol::trade::GameMove::default()),
        R::GameMovePass(dereth_protocol::trade::GameMovePass),
        R::GameStalemate(dereth_protocol::trade::GameStalemate::default()),
    ]
}

/// The variant's name, as `Debug` writes it before its payload.
fn kind(r: &Request) -> String {
    let debug = format!("{r:?}");
    debug
        .split(['(', ' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Every variant named in the model's `Request` enum, read from its source.
fn declared_kinds() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client-model/src/lib.rs");
    let source = std::fs::read_to_string(&path).expect("the model's source");
    let start = source.find("pub enum Request {").expect("the enum");
    let end = start + source[start..].find("\n}\n").expect("the enum's end");
    source[start..end]
        .lines()
        .skip(1)
        .map(|l| l.split("//").next().unwrap_or_default().trim())
        .filter_map(|l| {
            let name = l.split('(').next()?;
            (l.contains('(') && name.chars().next()?.is_ascii_uppercase()).then(|| name.to_owned())
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[test]
fn every_kind_of_request_has_a_sample() {
    let sampled: Vec<String> = one_of_each().iter().map(kind).collect();
    assert_eq!(sampled, declared_kinds());
}

#[test]
fn the_outbound_seam_sends_the_same_bytes_for_every_kind_of_request() {
    let mut session = Session::new(MockTransport::new());
    let mut actual = String::new();
    for r in one_of_each() {
        let before = session.transport.sent.len();
        let ok = send_request(&mut session, &r);
        let _ = write!(actual, "{} ok={ok}", kind(&r));
        for blob in &session.transport.sent[before..] {
            let _ = write!(
                actual,
                " | {:?} ordered={} {}",
                blob.queue,
                blob.ordered,
                hex(&blob.payload)
            );
        }
        actual.push('\n');
    }

    let path = golden_path();
    if std::env::var_os("DERETH_TEST_GOLDEN").is_some_and(|v| v != "0" && !v.is_empty()) {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("the golden directory");
        std::fs::write(&path, &actual).expect("the golden");
        return;
    }
    let golden = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (DERETH_TEST_GOLDEN=1 writes it)", path.display()));
    for (i, (want, got)) in golden.lines().zip(actual.lines()).enumerate() {
        assert_eq!(got, want, "line {} of {}", i + 1, path.display());
    }
    assert_eq!(
        actual.lines().count(),
        golden.lines().count(),
        "the number of kinds sent"
    );
}

#[test]
fn encode_gives_the_bytes_the_seam_sends_for_each_game_action_and_nothing_else() {
    let mut session = Session::new(MockTransport::new());
    for r in one_of_each() {
        let number = session.next_action_stamp();
        let before = session.transport.sent.len();
        assert!(send_request(&mut session, &r), "{}", kind(&r));
        let sent = &session.transport.sent[before..];
        let encoded = encode(&r, number).map(|e| e.expect("it encodes"));
        match sent {
            [blob] if blob.ordered => {
                assert_eq!(
                    encoded.as_deref(),
                    Some(blob.payload.as_slice()),
                    "{}",
                    kind(&r)
                );
            }
            _ => assert_eq!(encoded, None, "{} is not a game action", kind(&r)),
        }
    }
}

/// Where the requests golden is kept, the one tracked file `DERETH_TEST_GOLDEN` rewrites.
fn golden_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/requests-sent.txt")
}
