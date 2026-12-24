//! Divergence: V447
//! The conformance suite's world checks, with the suite playing the hub against Empyrean's network
//! half: what the world sends the hub and what its characters' clients are shown, check by check.
//! Fixture: one virtual-time world with two characters (`super::Net`), its link driven directly.

use dereth_network_conformance::world::{run, Shown, WorldUnderTest};
use dereth_network_conformance::{failures, Check};
use dereth_network_protocol::directory::{OthersSee, Seeable};
use dereth_network_protocol::wire::WireError;
use dereth_network_protocol::{DirectoryMessage, Message, PhaseMessage};
use dereth_primitives::ObjectId;
use dereth_protocol::comms::{
    CommunicationHearDirectSpeech, CommunicationModifyCharacterSquelch, CommunicationWeenieError,
    CommunicationWeenieErrorWithString,
};
use dereth_protocol::social::{SocialAddFriend, SocialFriendsUpdate};
use dereth_protocol::turbine::{decode_incoming, IncomingPayload};
use empyrean_entity::enums::{
    CharacterOption, ChatMessageType, PropertyDataId, PropertyInt, WeenieError,
    WeenieErrorWithString,
};
use empyrean_entity::ObjectGuid;
use empyrean_world::federation;
use empyrean_world::world_objects::{player_allegiance, player_character};

use super::{
    seed, Net, Seed, FRIENDS_UPDATE, TELL, TEXTBOX, TURBINE_CHAT, WEENIE_ERROR, WEENIE_ERROR_STR,
};

struct Empyrean {
    net: Net,
    seeds: Vec<Seed>,
    marks: std::collections::BTreeMap<String, usize>,
    /// What the world sent the hub and the checks have not yet taken, each family apart.
    sent: Vec<Message>,
    listings: Vec<DirectoryMessage>,
    phase: Vec<PhaseMessage>,
}

impl Empyrean {
    fn new() -> Self {
        let cat = seed("cat", 0x5000_0001, "Cat");
        let dan = seed("dan", 0x5000_0002, "Dan");
        let mut net = Net::new(&[("ww", &[cat, dan])]);
        net.enter("ww", cat);
        net.enter("ww", dan);
        let mut me = Self {
            net,
            seeds: vec![cat, dan],
            marks: std::collections::BTreeMap::new(),
            sent: Vec::new(),
            listings: Vec::new(),
            phase: Vec::new(),
        };
        for s in [cat, dan] {
            me.made(s.name);
        }
        me
    }

    fn world(&mut self) -> &mut empyrean_world::World {
        &mut self.net.worlds[0].ts.world
    }

    fn action<M: dereth_protocol::Message>(&mut self, who: &str, m: &M) {
        let w = &mut self.net.worlds[0];
        let id = w.clients[who];
        w.ts.send_game_action(id, m);
        self.advance(0.3);
    }

    fn guid(&self, who: &str) -> ObjectGuid {
        let s = self
            .seeds
            .iter()
            .find(|s| s.name == who)
            .unwrap_or_else(|| panic!("no character {who}"));
        ObjectGuid::new(s.guid)
    }

    /// Sets an integer property of `who`'s character in the world.
    fn set_int(&mut self, who: &str, p: PropertyInt, value: i32) {
        let g = self.guid(who);
        if let Some(o) = self.world().objects.get_mut(g) {
            o.set_property(p, value);
        }
    }

    /// `who` as character creation leaves a player: a level, a heritage and a gender.
    fn made(&mut self, who: &str) {
        self.set_int(who, PropertyInt::Level, 1);
        self.set_int(who, PropertyInt::HeritageGroup, 1);
        self.set_int(who, PropertyInt::Gender, 1);
    }

    /// Takes what the world queued for the hub, sorted by family.
    fn drain(&mut self) {
        for f in federation::take_frames(self.world(), 0) {
            match Message::from_json(&f) {
                Ok(m) => self.sent.push(m),
                Err(WireError::Unknown(_)) => match PhaseMessage::from_json(&f) {
                    Ok(m) => self.phase.push(m),
                    Err(_) => self.listings.push(
                        DirectoryMessage::from_json(&f)
                            .expect("the world sends the directory's messages"),
                    ),
                },
                Err(e) => panic!("the world sent a malformed frame: {e}"),
            }
        }
    }
}

impl WorldUnderTest for Empyrean {
    fn slug(&self) -> String {
        "ww".into()
    }

    fn characters(&self) -> (String, String) {
        ("Cat".into(), "Dan".into())
    }

    fn link_up(&mut self) {
        federation::on_link_up(self.world());
    }

    fn link_down(&mut self) {
        federation::on_link_down(self.world());
    }

    fn give(&mut self, m: &Message) {
        federation::on_link_frame(self.world(), &m.to_json());
    }

    fn take(&mut self) -> Vec<Message> {
        self.drain();
        std::mem::take(&mut self.sent)
    }

    fn give_directory(&mut self, m: &DirectoryMessage) {
        federation::on_link_frame(self.world(), &m.to_json());
    }

    fn take_directory(&mut self) -> Vec<DirectoryMessage> {
        self.drain();
        std::mem::take(&mut self.listings)
    }

    fn log_out(&mut self, who: &str) {
        let id = self.net.worlds[0].clients[who];
        self.net.worlds[0].ts.client_mut(id).log_off();
        self.advance(12.0);
    }

    fn log_in(&mut self, who: &str) {
        let s = *self
            .seeds
            .iter()
            .find(|s| s.name == who)
            .unwrap_or_else(|| panic!("no character {who}"));
        self.net.enter("ww", s);
        // A new client: everything it is shown is new.
        self.marks.insert(who.to_owned(), 0);
        let g = self.guid(who);
        let made = self
            .world()
            .objects
            .get(g)
            .is_some_and(|o| o.get_property(PropertyInt::Level).is_some());
        if !made {
            self.made(who);
        }
        self.advance(0.3);
    }

    fn set_level(&mut self, who: &str, level: u32) {
        self.set_int(
            who,
            PropertyInt::Level,
            i32::try_from(level).unwrap_or(i32::MAX),
        );
    }

    fn set_seeable(&mut self, who: &str, values: Seeable, allowed: OthersSee) {
        let int = |v: Option<u64>| v.and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
        let count = |v: Option<u32>| v.and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
        self.set_int(who, PropertyInt::CreationTimestamp, int(values.birth));
        self.set_int(who, PropertyInt::Age, int(values.age));
        self.set_int(who, PropertyInt::ChessRank, count(values.chess));
        self.set_int(who, PropertyInt::FakeFishingSkill, count(values.fishing));
        self.set_int(who, PropertyInt::NumDeaths, count(values.deaths));
        self.set_int(who, PropertyInt::NumCharacterTitles, count(values.titles));
        let g = self.guid(who);
        let w = self.world();
        for (option, on) in [
            (
                CharacterOption::AllowOthersToSeeYourDateOfBirth,
                allowed.date_of_birth,
            ),
            (CharacterOption::AllowOthersToSeeYourAge, allowed.age),
            (
                CharacterOption::AllowOthersToSeeYourChessRank,
                allowed.chess_rank,
            ),
            (
                CharacterOption::AllowOthersToSeeYourFishingSkill,
                allowed.fishing_skill,
            ),
            (
                CharacterOption::AllowOthersToSeeYourNumberOfDeaths,
                allowed.number_of_deaths,
            ),
            (
                CharacterOption::AllowOthersToSeeYourNumberOfTitles,
                allowed.number_of_titles,
            ),
        ] {
            player_character::set_character_option(w, g, option, on);
        }
    }

    fn swear(&mut self, vassal: &str, patron: &str) {
        let (v, p) = (self.guid(vassal), self.guid(patron));
        player_allegiance::swear_allegiance(self.world(), v, p.full(), true, true);
        self.advance(0.3);
    }

    fn advance(&mut self, secs: f64) {
        // Minutes pass in half seconds: the network's own times are seconds and minutes.
        let step = if secs > 5.0 { 0.5 } else { 0.05 };
        let steps = (secs / step).ceil().max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..steps as u32 {
            let w = &mut self.net.worlds[0];
            w.ts.advance(step);
            federation::tick(&mut w.ts.world);
        }
    }

    fn command(&mut self, who: &str, line: &str) {
        let w = &mut self.net.worlds[0];
        let id = w.clients[who];
        w.ts.send_game_action(
            id,
            &dereth_protocol::comms::CommunicationTalk {
                message: line.to_owned(),
            },
        );
        self.advance(0.2);
    }

    fn tell(&mut self, who: &str, to: &str, text: &str) {
        self.action(
            who,
            &dereth_protocol::comms::CommunicationTalkDirectByName {
                message: text.to_owned(),
                target_name: to.to_owned(),
            },
        );
    }

    fn tell_id(&mut self, who: &str, id: u32, text: &str) {
        self.action(
            who,
            &dereth_protocol::comms::CommunicationTalkDirect {
                message: text.to_owned(),
                target: ObjectId(id),
            },
        );
    }

    fn add_friend(&mut self, who: &str, name: &str) {
        self.action(
            who,
            &SocialAddFriend {
                name: name.to_owned(),
            },
        );
    }

    fn squelch(&mut self, who: &str, name: &str) {
        self.action(
            who,
            &CommunicationModifyCharacterSquelch {
                add: 1,
                character_id: ObjectId(0),
                character_name: name.to_owned(),
                msg_type: ChatMessageType::AllChannels.0,
            },
        );
    }

    fn phase_on(&mut self) -> bool {
        for s in self.seeds.clone() {
            // Every player has a motion table, which its look names.
            let g = ObjectGuid::new(s.guid);
            if let Some(o) = self.world().objects.get_mut(g) {
                o.set_property(PropertyDataId::MotionTable, 0x0900_0001);
            }
        }
        self.world().federation.settings.phasing.on = true;
        true
    }

    fn give_phase(&mut self, m: &PhaseMessage) {
        federation::on_link_frame(self.world(), &m.to_json());
    }

    fn take_phase(&mut self) -> Vec<PhaseMessage> {
        self.drain();
        std::mem::take(&mut self.phase)
    }

    fn appraise(&mut self, who: &str, id: u32) {
        self.action(
            who,
            &dereth_protocol::objects::ItemAppraise {
                target: ObjectId(id),
            },
        );
    }

    fn shown(&mut self, who: &str) -> Vec<Shown> {
        let mark = self.marks.get(who).copied().unwrap_or(0);
        let now = self.net.mark("ww", who);
        self.marks.insert(who.to_owned(), now);
        let mut out = objects_since(&self.net, who, mark);
        out.extend(bodies_since(&self.net, who, mark));
        for g in self.net.since("ww", who, mark) {
            match g.kind {
                TELL => {
                    let t: CommunicationHearDirectSpeech = g.decode();
                    out.push(Shown::Tell {
                        from: t.sender_name,
                        id: t.sender_id.0,
                        text: t.message,
                    });
                }
                TEXTBOX => out.push(Shown::Line(
                    g.plain::<dereth_protocol::comms::CommunicationTextboxString>()
                        .text,
                )),
                WEENIE_ERROR => {
                    if g.decode::<CommunicationWeenieError>().error_type
                        == WeenieError::CharacterNotAvailable.0.cast_unsigned()
                    {
                        out.push(Shown::NotAvailable);
                    }
                }
                WEENIE_ERROR_STR => {
                    let e: CommunicationWeenieErrorWithString = g.decode();
                    if e.error_type == WeenieErrorWithString::AFK.0.cast_unsigned() {
                        out.push(Shown::Away(e.text));
                    }
                }
                FRIENDS_UPDATE => {
                    let u: SocialFriendsUpdate = g.decode();
                    for f in u.friends {
                        out.push(Shown::FriendRow {
                            kind: u.update_type,
                            id: f.id.0,
                            name: f.name,
                            online: f.online != 0,
                        });
                    }
                }
                TURBINE_CHAT => {
                    if let Ok(packet) = decode_incoming(&g.blob[4..]) {
                        if let IncomingPayload::RoomEvent(e) = packet.payload {
                            let id = e.extra.get(0..4).map_or(0, |b| {
                                u32::from_le_bytes(b.try_into().expect("four bytes"))
                            });
                            out.push(Shown::RoomLine {
                                name: e.name,
                                text: e.text,
                                id,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// What `who`'s client was shown of phantoms since `mark`: created and deleted, lines heard from
/// them, appraisals of them, effects played on them and velocities set.
fn objects_since(net: &Net, who: &str, mark: usize) -> Vec<Shown> {
    use dereth_network_protocol::phase::Speech;
    use dereth_network_protocol::standin::is_stand_in;
    use dereth_protocol::comms::CommunicationHearSpeech;
    use dereth_protocol::objects::{ItemCreateObject, ItemDeleteObject, ItemSetAppraiseInfo};
    use dereth_protocol::Message as _;
    let word = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .map(|x| u32::from_le_bytes(x.try_into().expect("four bytes")))
    };
    let w = &net.worlds[0];
    w.ts.received_raw(w.clients[who])[mark..]
        .iter()
        .filter_map(|m| {
            if m.opcode == ItemCreateObject::OPCODE.0 {
                let c = dereth_protocol::read_body_padded::<ItemCreateObject>(&m.body).ok()?;
                is_stand_in(c.0.id.0).then_some(Shown::Created {
                    id: c.0.id.0,
                    name: c.0.wdesc.name,
                })
            } else if m.opcode == ItemDeleteObject::OPCODE.0 {
                let d = dereth_protocol::read_body_padded::<ItemDeleteObject>(&m.body).ok()?;
                (is_stand_in(d.id.0) || dereth_network_protocol::standin::is_held(d.id.0))
                    .then_some(Shown::Deleted { id: d.id.0 })
            } else if m.opcode == CommunicationHearSpeech::OPCODE.0 {
                let h =
                    dereth_protocol::read_body_padded::<CommunicationHearSpeech>(&m.body).ok()?;
                (is_stand_in(h.sender_id.0) && h.text_type == ChatMessageType::Speech.0).then_some(
                    Shown::Heard {
                        how: Speech::Say,
                        id: h.sender_id.0,
                        name: h.sender_name,
                        text: h.message,
                    },
                )
            } else if m.opcode == HEAR_EMOTE || m.opcode == HEAR_SOUL_EMOTE {
                let mut r = dereth_protocol::archive::Reader::new(&m.body);
                let id = r.u32().ok()?;
                let name = r.pstring().ok()?;
                let text = r.pstring().ok()?;
                let how = if m.opcode == HEAR_EMOTE {
                    Speech::Emote
                } else {
                    Speech::SoulEmote
                };
                is_stand_in(id).then_some(Shown::Heard {
                    how,
                    id,
                    name,
                    text,
                })
            } else if m.opcode == super::GAME_EVENT && word(&m.body, 8) == Some(APPRAISAL) {
                let a =
                    dereth_protocol::read_body_padded::<ItemSetAppraiseInfo>(&m.body[12..]).ok()?;
                let tables = &a.profile.tables;
                let int = |key: u32| {
                    tables
                        .ints
                        .as_ref()
                        .and_then(|t| t.entries.iter().find(|(k, _)| *k == key).map(|(_, v)| *v))
                };
                let string = |key: u32| {
                    tables.strings.as_ref().and_then(|t| {
                        t.entries
                            .iter()
                            .find(|(k, _)| *k == key)
                            .map(|(_, v)| v.clone())
                    })
                };
                let did = |key: u32| {
                    tables
                        .dids
                        .as_ref()
                        .and_then(|t| t.entries.iter().find(|(k, _)| *k == key).map(|(_, v)| *v))
                };
                let ids = [9, 10, 11, 16, 15, 17].map(did);
                let face = ids
                    .iter()
                    .all(Option::is_some)
                    .then(|| ids.map(Option::unwrap_or_default));
                is_stand_in(a.object.0).then_some(Shown::Appraisal {
                    id: a.object.0,
                    success: a.profile.success_flag != 0,
                    creature: a.profile.creature_profile.is_some(),
                    page_title: string(GEAR_PLATING_NAME),
                    text: string(SHORT_DESC),
                    level: int(u32::from(PropertyInt::Level.0)),
                    gender: int(u32::from(PropertyInt::Gender.0)),
                    title: string(TEMPLATE),
                    heritage_number: int(u32::from(PropertyInt::HeritageGroup.0)).is_some(),
                    face,
                })
            } else if m.opcode == PLAY_EFFECT {
                let id = word(&m.body, 0)?;
                is_stand_in(id).then_some(Shown::Effect {
                    id,
                    script: word(&m.body, 4)?,
                })
            } else if m.opcode == VECTOR_UPDATE {
                let id = word(&m.body, 0)?;
                #[allow(clippy::cast_possible_truncation)] // hundredths of a jump's speed
                let hundredths = |at: usize| {
                    (f32::from_bits(word(&m.body, at).unwrap_or(0)) * 100.0).round() as i32
                };
                is_stand_in(id).then_some(Shown::Velocity {
                    id,
                    x: hundredths(4),
                    y: hundredths(8),
                    z: hundredths(12),
                })
            } else {
                None
            }
        })
        .collect()
}

/// How the bodies of phantoms were set since `mark` on `who`'s client: their physics state as
/// created or set, the places given them (at once when their teleport stamp moved on since the
/// last the client was given), the walks they were sent on, and the objects created in their
/// hands.
fn bodies_since(net: &Net, who: &str, mark: usize) -> Vec<Shown> {
    use dereth_network_protocol::standin::is_stand_in;
    use dereth_protocol::movement::{
        MoveToArm, MovementParameters, MovementPositionEvent, MovementSetObjectMovement,
    };
    use dereth_protocol::objects::{ItemCreateObject, ItemSetState};
    use dereth_protocol::Message as _;
    const USE_SPHERES: u32 = 0x400;
    let body = |id: u32, state: u32| Shown::Body {
        id,
        gravity: state & 0x400 != 0,
        edge_slide: state & 0x40_0000 != 0,
    };
    let w = &net.worlds[0];
    let all = w.ts.received_raw(w.clients[who]);
    let mut stamps: std::collections::HashMap<u32, u16> = std::collections::HashMap::new();
    for m in &all[..mark] {
        if m.opcode == ItemCreateObject::OPCODE.0 {
            if let Ok(c) = dereth_protocol::read_body_padded::<ItemCreateObject>(&m.body) {
                stamps.insert(c.0.id.0, c.0.physicsdesc.timestamps.teleport);
            }
        } else if m.opcode == MovementPositionEvent::OPCODE.0 {
            if let Ok(p) = dereth_protocol::read_body_padded::<MovementPositionEvent>(&m.body) {
                stamps.insert(p.id.0, p.position.teleport_timestamp);
            }
        }
    }
    all[mark..]
        .iter()
        .filter_map(|m| {
            if m.opcode == ItemCreateObject::OPCODE.0 {
                let c = dereth_protocol::read_body_padded::<ItemCreateObject>(&m.body).ok()?;
                stamps.insert(c.0.id.0, c.0.physicsdesc.timestamps.teleport);
                if dereth_network_protocol::standin::is_held(c.0.id.0) {
                    let (parent, location) = c.0.physicsdesc.parent?;
                    return Some(Shown::Held {
                        id: c.0.id.0,
                        parent: parent.0,
                        location,
                    });
                }
                is_stand_in(c.0.id.0).then(|| body(c.0.id.0, c.0.physicsdesc.state))
            } else if m.opcode == ItemSetState::OPCODE.0 {
                let s = dereth_protocol::read_body_padded::<ItemSetState>(&m.body).ok()?;
                is_stand_in(s.id.0).then(|| body(s.id.0, s.state))
            } else if m.opcode == MovementPositionEvent::OPCODE.0 {
                let p = dereth_protocol::read_body_padded::<MovementPositionEvent>(&m.body).ok()?;
                let was = stamps.insert(p.id.0, p.position.teleport_timestamp);
                is_stand_in(p.id.0).then_some(Shown::Placed {
                    id: p.id.0,
                    at_once: was.is_some_and(|was| was != p.position.teleport_timestamp),
                })
            } else if m.opcode == MovementSetObjectMovement::OPCODE.0 {
                let s =
                    dereth_protocol::read_body_padded::<MovementSetObjectMovement>(&m.body).ok()?;
                let body = s.decoded_movement().ok()?.body;
                let Ok(Some(MoveToArm::MoveToPosition { params, .. })) = body.decode_move_to()
                else {
                    return None;
                };
                let MovementParameters::MoveTo {
                    bitfield,
                    distance_to_object,
                    ..
                } = params
                else {
                    return None;
                };
                #[allow(clippy::cast_possible_truncation)] // centimeters of a short distance
                let arrive_cm = (distance_to_object * 100.0).round() as i32;
                is_stand_in(s.id.0).then_some(Shown::Walked {
                    id: s.id.0,
                    arrive_cm,
                    spheres: bitfield & USE_SPHERES != 0,
                })
            } else {
                None
            }
        })
        .collect()
}

const HEAR_EMOTE: u32 = 0x01E0;
const HEAR_SOUL_EMOTE: u32 = 0x01E2;
const APPRAISAL: u32 = 0x00C9;
const PLAY_EFFECT: u32 = 0xF755;
const VECTOR_UPDATE: u32 = 0xF74E;
/// The string property a character's title is shown in.
const TEMPLATE: u32 = 5;
/// The string properties an item's page takes its text and its title from.
const SHORT_DESC: u32 = 15;
const GEAR_PLATING_NAME: u32 = 52;

/// Divergence: V447
#[test]
fn empyrean_passes_every_world_check() {
    let checks: Vec<Check> = run(&mut || Box::new(Empyrean::new()));
    let failed = failures(&checks);
    assert!(checks.len() >= 24, "{} checks ran", checks.len());
    assert_eq!(
        checks
            .iter()
            .filter(|c| c.name.starts_with("person."))
            .count(),
        9,
        "the person layer's checks ran"
    );
    assert_eq!(
        checks
            .iter()
            .filter(|c| c.name.starts_with("listing."))
            .count(),
        9,
        "the directory's checks ran"
    );
    assert_eq!(
        checks
            .iter()
            .filter(|c| c.name.starts_with("phase."))
            .count(),
        13,
        "the phasing checks ran"
    );
    assert!(
        failed.is_empty(),
        "{}",
        failed
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
}
