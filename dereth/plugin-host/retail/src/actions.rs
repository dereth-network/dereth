//! The plugins' actions in the retail client. Dereth's own interaction step turns each action into
//! the requests Dereth's client would send, with its queue, checks and locks; the host then hands
//! each request to the client to send, one of two ways:
//!
//! - **The client's own path,** where the client keeps state of its own: selecting an object, using
//!   it and examining it, moving, dropping and merging items, and closing a vendor go through the
//!   client's own functions for the player's clicks, so its selection, its busy state, its item
//!   lock and its panels follow as for the player. The selection is read back from the client each
//!   frame, so a selection the player makes is the plugins' too.
//! - **A trade's close** hides the client's own trade window, as its close does: the client tells
//!   the server the trade is over, and the window goes as for the player.
//! - **The character's options** go through the client's own setter, as the options panel's
//!   checkbox does: the client's copy, its panel and its own save follow, and the options the
//!   plugins read are the client's own, read back each frame.
//! - **Combat and spells** go through the client's own stance change, attack and spell bar paths,
//!   so its stance, its power bar and its repeating attacks follow as for the player. A plugin's
//!   attack sets the height and starts the attack, as an attack button's press does, and lets it go
//!   at the plugin's power, so the client swings when its own power bar reaches it.
//! - **The split slider.** The client's own move and drop send the count its split slider is set
//!   to, whatever item is moved. So a move or a drop takes the client's path only while the slider
//!   is at the whole stack, and a merge only when the client would merge the count asked for;
//!   otherwise each goes through the client's sender as Dereth's own request, whose count is the
//!   plugin's.
//! - **The client's sender of game actions,** for every other request: the client's next action
//!   number, the bytes Dereth's client sends under it, and the number given back when the send
//!   fails. The client's own state then follows from the server's answers.
//! - **The server's questions.** A question that is a plugin's to answer, by Dereth's own rule, is
//!   kept from the client, which opens no dialog for it; the plugin's answer, or the host's No once
//!   it has waited too long, goes through the client's sender. Every other question is the
//!   client's own.
//! - **The server's audit of the plugins** is answered through the client's sender with Dereth's
//!   own answer for the plugins the host runs, never with the client's own.
//!
//! An action this host can't carry out yet fails at once as `unavailable`; one whose way in the
//! client wasn't found fails as `unavailable (why)`.

use dereth_client_sdk::contract::view::InventoryIntent;
use dereth_client_sdk::contract::UiRequest;
use dereth_client_sdk::model::Request;
use dereth_client_sdk::plugin_api::audit::{self, AuditEntry};
use dereth_client_sdk::primitives::ObjectId;
use dereth_client_sdk::protocol::actions::pack_action;
use dereth_client_sdk::protocol::admin::{
    AdminQueryPluginListResponse, AdminQueryPluginResponseSend,
};
use dereth_client_sdk::protocol::MessageError;
use dereth_client_sdk::runtime::frame_hook::{NavKey, NavRequest};
use dereth_client_sdk::runtime::requests;
use dereth_client_sdk::runtime::travel::TravelCommand;

use crate::hooks::Client;

/// The actions carried out through the client's own path for the player's clicks, each with the
/// table entry it needs.
pub const CLIENT_PATH: &[(&str, &str)] = &[
    ("act.select", "select-object"),
    ("act.use", "use-object"),
    ("act.appraise", "examine-object"),
    ("vendor.close", "close-vendor"),
    ("combat.set_mode", "set-combat-mode"),
    ("combat.set_mode", "combat-system"),
    ("combat.attack", "set-attack-height"),
    ("combat.attack", "release-attack"),
    ("combat.attack", "combat-system"),
    ("magic.cast", "cast-spell"),
    ("nav.face", "turn-to-heading"),
    ("nav.autorun", "set-autorun"),
    ("nav.motion", "hold-motion"),
    ("nav.jump", "charge-jump"),
    ("nav.jump", "jump"),
    ("nav.jump", "put-down-jump"),
    ("nav.move_to", "turn-to-heading"),
    ("nav.move_to", "set-autorun"),
    ("nav.move_along", "hold-motion"),
    ("nav.move_along", "set-heading"),
    ("nav.follow", "set-autorun"),
    ("nav.follow", "set-heading"),
    ("nav.face", "world-view"),
    ("nav.autorun", "world-view"),
    ("nav.motion", "world-view"),
    ("nav.jump", "world-view"),
    ("nav.move_to", "world-view"),
    ("nav.move_along", "world-view"),
    ("nav.follow", "world-view"),
    ("nav.stop", "world-view"),
    ("character.set_option", "set-option"),
];

/// The actions that take the client's own path when they can and its sender when they can't, each
/// with the table entry of its own path.
pub const EITHER: &[(&str, &str)] = &[
    ("items.move", "put-in-container"),
    ("items.unwield", "put-in-container"),
    ("items.drop", "drop-on-ground"),
    ("items.merge", "merge-stacks"),
];

/// The actions carried out through the client's sender of game actions.
pub const SHARED: &[&str] = &[
    "act.confirm",
    "act.use_on",
    "items.give",
    "items.split",
    "items.wield",
    "items.inscribe",
    "items.salvage",
    "vendor.buy",
    "vendor.sell",
    "trade.open",
    "trade.add",
    "trade.accept",
    "trade.decline",
    "trade.reset",
    "trade.close",
    "social.fellowship_create",
    "social.fellowship_quit",
    "social.fellowship_recruit",
    "social.fellowship_dismiss",
    "social.fellowship_leader",
    "social.fellowship_openness",
    "social.friend_add",
    "social.friend_remove",
    "character.raise_skill",
    "character.raise_attribute",
    "character.raise_vital",
];

/// The actions this host can't carry out yet: each fails at once as `unavailable`.
pub const NOT_YET: &[&str] = &[];

/// The actions this host can't carry out, as it is made: [`NOT_YET`], and the recipe queries
/// where the server has not offered to answer them.
#[must_use]
pub fn not_yet(recipes_offered: bool) -> Vec<&'static str> {
    let mut out = NOT_YET.to_vec();
    if !recipes_offered {
        out.push("craft.recipes");
    }
    out
}

/// One thing for the client to do for the plugins, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Select the object (`select-object`); zero selects nothing.
    Select(u32),
    /// Use the object (`use-object`).
    Use(u32),
    /// Examine the object (`examine-object`).
    Examine(u32),
    /// Put the item in the container, at the slot (`put-in-container`).
    Put {
        item: u32,
        container: u32,
        slot: u32,
    },
    /// Drop the item on the ground (`drop-on-ground`).
    Drop(u32),
    /// Merge the first stack into the second (`merge-stacks`).
    Merge { from: u32, to: u32 },
    /// Close the vendor (`close-vendor`).
    CloseVendor,
    /// Show or hide a panel by its number (`show-panel`).
    Panel { panel: u32, shown: bool },
    /// Change the stance (`set-combat-mode`).
    CombatMode(u32),
    /// Attack the selected object at a height (1 high, 2 medium, 3 low) and a power from 0 to 1
    /// (`set-attack-height`, then `release-attack`).
    Attack { height: u32, power: f32 },
    /// Stop the attack (`abort-attack`).
    StopAttack,
    /// Cast the spell, at the selected object or on the character (`cast-spell`).
    Cast(u32),
    /// Turn in place to a heading, in degrees clockwise from north (`turn-to-heading`).
    Face(f32),
    /// Set the heading at once, while running (`set-heading`).
    Heading(f32),
    /// The run lock on or off (`set-autorun`).
    Autorun(bool),
    /// A movement key's motion pressed or let go (`hold-motion`).
    Motion { motion: u32, on: bool },
    /// The walk key pressed or let go (`hold-walk-key`).
    Walk(bool),
    /// One of the camera's controls pressed or let go (`camera-control`).
    Camera {
        key: dereth_client_sdk::runtime::frame_hook::CameraKey,
        on: bool,
    },
    /// Start charging a jump (`charge-jump`).
    ChargeJump,
    /// Leap at the charged power (`jump`).
    Jump,
    /// Put a charging jump down without a leap (`put-down-jump`).
    PutDownJump,
    /// Turn one of the character's on and off options on or off, by its number (`set-option`).
    SetOption { option: u32, on: bool },
    /// Send the request through the client's sender of game actions.
    Send(Box<Request>),
}

/// What the plugins asked of the client's own paths this frame, from their actions' requests.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Asked {
    pub selects: Vec<ObjectId>,
    pub uses: Vec<ObjectId>,
    pub appraisals: Vec<ObjectId>,
    /// The items moved, dropped and merged (the stack merged from).
    pub moves: Vec<ObjectId>,
    pub drops: Vec<ObjectId>,
    pub merges: Vec<ObjectId>,
    pub close_vendor: bool,
    /// A trade's close asked for.
    pub close_trade: bool,
    /// A stance change asked for.
    pub combat_toggle: bool,
    /// An attack let go: its height and the power asked for.
    pub attack: Option<(u32, f32)>,
    pub stop_attack: bool,
    /// The spells cast.
    pub casts: Vec<u32>,
    /// The character's on and off options set, by number, in order.
    pub options: Vec<(u32, bool)>,
    /// The objects told something by their ids. A tell a chat line makes (a reply) is not among
    /// them: the client says the line itself.
    pub tells: Vec<ObjectId>,
}

impl Asked {
    /// What `requests` (the plugins' actions, for the interaction step) ask of the client's own
    /// paths.
    #[must_use]
    pub fn of(requests: &[UiRequest]) -> Self {
        let mut a = Self::default();
        let mut power = None;
        for r in requests {
            match r {
                UiRequest::Select(id) => a.selects.push(*id),
                UiRequest::Use(id) => a.uses.push(*id),
                UiRequest::Appraise(id) => a.appraisals.push(*id),
                UiRequest::Inventory(InventoryIntent::PutInContainer { item, .. }) => {
                    a.moves.push(*item);
                }
                UiRequest::Inventory(InventoryIntent::Drop { item }) => a.drops.push(*item),
                UiRequest::Inventory(InventoryIntent::Merge { item, .. }) => a.merges.push(*item),
                UiRequest::VendorClose => a.close_vendor = true,
                UiRequest::TradeClose => a.close_trade = true,
                UiRequest::ToggleCombatMode => a.combat_toggle = true,
                UiRequest::CombatSetDesiredPower { position } => power = Some(*position),
                UiRequest::CombatEndAttack { height } => {
                    #[allow(clippy::cast_precision_loss)] // 0..=1000
                    let p = power.map_or(0.5, |p| (p.min(1000) as f32) / 1000.0);
                    a.attack = Some((*height, p));
                }
                UiRequest::CombatAbortAttack => a.stop_attack = true,
                UiRequest::TellObject { target, .. } => a.tells.push(*target),
                UiRequest::CastSpell { spell_id } => a.casts.push(*spell_id),
                UiRequest::SetPlayerOption(option, on) => {
                    let number = dereth_client_sdk::runtime::hud::option_ordinal(*option);
                    a.options
                        .push((u32::try_from(number).unwrap_or(u32::MAX), *on));
                }
                _ => {}
            }
        }
        a
    }
}

/// What the client's own paths for items depend on, as this frame finds the client.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The split slider: the count it is set to and the selected stack's size; none when it
    /// can't be read.
    pub slider: Option<(u32, u32)>,
    /// The object the client has selected.
    pub selected: Option<ObjectId>,
    /// The table entries of the client's own paths that were not found.
    pub missing: Vec<&'static str>,
    /// The trade window's panel number, when the table gives it.
    pub trade_panel: Option<u32>,
}

impl Paths {
    fn has(&self, entry: &str) -> bool {
        !self.missing.contains(&entry)
    }

    /// Whether the slider is at the whole stack, so the client's own move or drop moves whole
    /// stacks.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.slider.is_some_and(|(amount, size)| amount >= size)
    }

    /// What the client's own merge of `from` into `to` would merge: the slider's count when
    /// `from` is the selected object, else its whole stack, as much as fits in `to`. `stack`
    /// gives an object's stack size and the most its stack holds.
    #[must_use]
    pub fn merged(
        &self,
        from: ObjectId,
        to: ObjectId,
        stack: impl Fn(ObjectId) -> Option<(u32, u32)>,
    ) -> Option<u32> {
        let (from_size, _) = stack(from)?;
        let (to_size, to_most) = stack(to)?;
        let moved = if self.selected == Some(from) {
            self.slider?.0
        } else {
            from_size.max(1)
        };
        Some(moved.min(to_most.saturating_sub(to_size.max(1))))
    }
}

/// Where request `r`, made by the interaction step for the plugins' actions `asked`, goes, with
/// the client found as `paths` and `stack` an object's stack size and the most it holds:
/// - a use or an appraisal a plugin asked for goes through the client's own path;
/// - a trade's close a plugin asked for hides the client's trade window, when its panel number is
///   known;
/// - a move, a drop or a merge a plugin asked for goes through the client's own path when the
///   client would move the same count (see [`Paths`]), and through its sender when not;
/// - the requests of the actions carried out through the client's sender go through it;
/// - every other request is the client's own business (it sends its own) and is not sent.
#[must_use]
pub fn route(
    r: &Request,
    asked: &Asked,
    paths: &Paths,
    stack: impl Fn(ObjectId) -> Option<(u32, u32)>,
) -> Option<Out> {
    match r {
        Request::UseEvent(m) if asked.uses.contains(&m.object) => Some(Out::Use(m.object.0)),
        Request::Appraise(m) if asked.appraisals.contains(&m.target) => {
            Some(Out::Examine(m.target.0))
        }
        Request::PutItemInContainer(m)
            if asked.moves.contains(&m.item) && paths.whole() && paths.has("put-in-container") =>
        {
            Some(Out::Put {
                item: m.item.0,
                container: m.container.0,
                slot: m.slot,
            })
        }
        Request::DropItem(m)
            if asked.drops.contains(&m.item) && paths.whole() && paths.has("drop-on-ground") =>
        {
            Some(Out::Drop(m.item.0))
        }
        Request::StackableMerge(m)
            if asked.merges.contains(&m.merge_from)
                && paths.has("merge-stacks")
                && u32::try_from(m.amount).ok()
                    == paths.merged(m.merge_from, m.merge_to, stack) =>
        {
            Some(Out::Merge {
                from: m.merge_from.0,
                to: m.merge_to.0,
            })
        }
        Request::TradeCloseTradeNegotiations(_) if asked.close_trade && paths.has("show-panel") => {
            paths.trade_panel.map(|panel| Out::Panel {
                panel,
                shown: false,
            })
        }
        Request::CastTargetedSpell(m) if asked.casts.contains(&m.spell_id) => {
            Some(Out::Cast(m.spell_id))
        }
        Request::CastUntargetedSpell(m) if asked.casts.contains(&m.spell_id) => {
            Some(Out::Cast(m.spell_id))
        }
        Request::TalkDirect(m) if asked.tells.contains(&m.target) => {
            Some(Out::Send(Box::new(r.clone())))
        }
        r if shared(r) => Some(Out::Send(Box::new(r.clone()))),
        _ => None,
    }
}

/// What the client does for a plugin's movement request: none for one it has no path for, which
/// the host logs.
#[must_use]
pub fn nav_out(r: &NavRequest) -> Option<Out> {
    Some(match *r {
        NavRequest::Sit(_) => return None,
        NavRequest::Face(h) => Out::Face(h),
        NavRequest::Heading(h) => Out::Heading(h),
        NavRequest::Autorun(on) => Out::Autorun(on),
        NavRequest::Hold(NavKey::Jump, true) => Out::ChargeJump,
        NavRequest::Hold(NavKey::Jump, false) => Out::Jump,
        NavRequest::Hold(NavKey::Walk, on) => Out::Walk(on),
        NavRequest::Hold(key, on) => Out::Motion {
            motion: motion_of(key)?,
            on,
        },
        NavRequest::CancelJump => Out::PutDownJump,
    })
}

/// How the host carries out one of a journey's steps: as a plugin's own action, its own
/// movements, or a line said in the chat.
#[derive(Debug, Clone, PartialEq)]
pub enum TravelOut {
    Ui(UiRequest),
    Nav(Vec<NavRequest>),
    Say(String),
}

/// How the host carries out journey step `c`, as Dereth's own client carries it out; `None` for
/// a question, which a plugin's journey never puts to the player.
#[must_use]
pub fn travel_out(c: TravelCommand) -> Option<TravelOut> {
    let hold = |key, on| NavRequest::Hold(key, on);
    Some(match c {
        TravelCommand::Forward(on) => TravelOut::Nav(vec![hold(NavKey::Forward, on)]),
        TravelCommand::Walk(on) => TravelOut::Nav(vec![hold(NavKey::Walk, on)]),
        TravelCommand::Jump => {
            TravelOut::Nav(vec![hold(NavKey::Jump, true), hold(NavKey::Jump, false)])
        }
        TravelCommand::Turn(turn) => {
            // Both let go, then the one asked for held.
            let mut v = vec![
                hold(NavKey::TurnLeft, false),
                hold(NavKey::TurnRight, false),
            ];
            if let Some(right) = turn {
                v.push(hold(
                    if right {
                        NavKey::TurnRight
                    } else {
                        NavKey::TurnLeft
                    },
                    true,
                ));
            }
            TravelOut::Nav(v)
        }
        // Steering while it walks: the heading set at once.
        TravelCommand::Face(heading) => TravelOut::Nav(vec![NavRequest::Heading(heading)]),
        TravelCommand::Use(id) => TravelOut::Ui(UiRequest::Use(id)),
        TravelCommand::Wield(item) => {
            TravelOut::Ui(UiRequest::Inventory(InventoryIntent::Wield { item }))
        }
        TravelCommand::ToggleCombat => TravelOut::Ui(UiRequest::ToggleCombatMode),
        TravelCommand::Cast(spell_id) => TravelOut::Ui(UiRequest::CastSpell { spell_id }),
        TravelCommand::Chat(text) => TravelOut::Say(text),
        TravelCommand::Give { item, target } => {
            TravelOut::Ui(UiRequest::Inventory(InventoryIntent::Give {
                item,
                target,
                amount: 1,
            }))
        }
        TravelCommand::Ask(_) => return None,
    })
}

/// The motion a movement key presses, as the client's own movement keys press them; none for
/// the walk toggle and the jump, which aren't motions.
#[must_use]
pub fn motion_of(key: NavKey) -> Option<u32> {
    match key {
        NavKey::Forward => Some(0x4500_0005),
        NavKey::Backward => Some(0x4500_0006),
        NavKey::StrafeRight => Some(0x6500_000F),
        NavKey::StrafeLeft => Some(0x6500_0010),
        NavKey::TurnRight => Some(0x6500_000D),
        NavKey::TurnLeft => Some(0x6500_000E),
        NavKey::Walk | NavKey::Jump => None,
    }
}

/// Whether request `r` is one the client's own paths send for themselves when the host takes
/// them: an attack's swing and its cancel, a stance change, the health query a selection makes, an
/// option's change and the options' save.
#[must_use]
pub fn clients_own(r: &Request) -> bool {
    matches!(
        r,
        Request::TargetedMeleeAttack(_)
            | Request::TargetedMissileAttack(_)
            | Request::CancelAttack(_)
            | Request::ChangeCombatMode(_)
            | Request::QueryHealth(_)
            | Request::PlayerOptionChanged(_)
            | Request::CharacterOptionsEvent(_)
    )
}

/// Whether request `r` goes out through the client's sender of game actions.
#[must_use]
pub fn shared(r: &Request) -> bool {
    matches!(
        r,
        Request::UseWithTargetEvent(_)
            | Request::GiveObjectRequest(_)
            | Request::PutItemInContainer(_)
            | Request::DropItem(_)
            | Request::StackableMerge(_)
            | Request::StackableSplitToContainer(_)
            | Request::StackableSplitTo3d(_)
            | Request::StackableSplitToWield(_)
            | Request::GetAndWieldItem(_)
            | Request::SetInscription(_)
            | Request::CreateTinkeringTool(_)
            | Request::VendorBuy(_)
            | Request::VendorSell(_)
            | Request::OpenTradeNegotiations(_)
            | Request::TradeAddToTrade(_)
            | Request::TradeAcceptTrade(_)
            | Request::TradeDeclineTrade(_)
            | Request::TradeResetTrade(_)
            | Request::TradeCloseTradeNegotiations(_)
            | Request::FellowshipCreate(_)
            | Request::FellowshipQuit(_)
            | Request::FellowshipRecruit(_)
            | Request::FellowshipDismiss(_)
            | Request::FellowshipAssignNewLeader(_)
            | Request::FellowshipChangeFellowOpenness(_)
            | Request::FellowshipUpdateRequest(_)
            | Request::SocialAddFriend(_)
            | Request::SocialRemoveFriend(_)
            | Request::TrainSkill(_)
            | Request::TrainAttribute(_)
            | Request::TrainAttribute2nd(_)
            | Request::ConfirmationResponse(_)
    )
}

/// What became of a request handed to the client's sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// It went, under this action number.
    Went(u32),
    /// The client's sender refused it; its number was given back.
    Refused,
    /// It would not encode; its number was given back.
    NotEncoded,
}

/// Send `r` through the client's sender of game actions: the client's next action number, then
/// the bytes Dereth's client sends for `r` under that number. A send that fails gives the number
/// back, as the client's own senders do.
pub fn send(client: &mut dyn Client, r: &Request) -> Sent {
    send_with(client, |number| requests::encode(r, number))
}

/// Send the game action `encode` makes under the client's next action number, through the
/// client's sender; the number given back when it is not sent.
fn send_with(
    client: &mut dyn Client,
    encode: impl FnOnce(u32) -> Option<Result<Vec<u8>, MessageError>>,
) -> Sent {
    let number = client.next_action_number();
    match encode(number) {
        Some(Ok(bytes)) => {
            if client.send_action(&bytes) {
                Sent::Went(number)
            } else {
                client.return_action_number();
                Sent::Refused
            }
        }
        _ => {
            client.return_action_number();
            Sent::NotEncoded
        }
    }
}

/// A request's kind, for the host's log.
#[must_use]
pub fn kind(r: &Request) -> String {
    let debug = format!("{r:?}");
    debug
        .split(['(', ' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// What the server asked of the plugins the client runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Audit {
    /// Which plugins it runs (`Admin_QueryPluginList`, `0x02AE`), under the question's number.
    List { context: u32 },
    /// One plugin, by its id or its name (`Admin_QueryPlugin`, `0x02B1`).
    One { context: u32, name: String },
}

/// The answer to an audit question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditAnswer {
    /// `Admin_QueryPluginListResponse` (`0x02AF`).
    List(AdminQueryPluginListResponse),
    /// `Admin_QueryPluginResponse` (`0x02B2`).
    One(AdminQueryPluginResponseSend),
}

/// Dereth's own answer to `asked` for the plugins `entries`: every one by its id and version, or
/// one by its name, version, authors, permissions and homepage; with none loaded, the answer of a
/// client that runs no plugins.
#[must_use]
pub fn audit_answer(asked: &Audit, entries: &[AuditEntry]) -> AuditAnswer {
    match asked {
        Audit::List { context } => AuditAnswer::List(AdminQueryPluginListResponse {
            context: *context,
            plugin_list: audit::list_text(entries),
        }),
        Audit::One { context, name } => {
            let (success, name, author, email, webpage) = audit::query_answer(entries, name);
            AuditAnswer::One(AdminQueryPluginResponseSend {
                context: *context,
                success: i32::from(success),
                name,
                author,
                email,
                webpage,
            })
        }
    }
}

/// Send the answer `a` through the client's sender of game actions.
pub fn send_audit(client: &mut dyn Client, a: &AuditAnswer) -> Sent {
    send_with(client, |number| {
        Some(match a {
            AuditAnswer::List(m) => pack_action(number, m),
            AuditAnswer::One(m) => pack_action(number, m),
        })
    })
}
