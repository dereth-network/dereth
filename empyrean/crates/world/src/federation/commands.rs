//! Not ACE: what `/dn` (and `/derethnetwork`, the same command spelled out) does, and the
//! channel requests it makes.
//!
//! `/dn` is every player's: putting a character on the network and taking it off, its remote
//! friends, linking it to its player's Discord account, squelching a whole world, channels, and,
//! on a world that phases, whether the character sees and is seen by players of other worlds
//! where it stands.
//! `/dn admin` is the operator's: blocking a world or one remote character for everyone on this
//! world, where the world carries the Global room, and whether it phases. The command table (`empyrean-command`)
//! parses the line, checks who may use `admin`, and calls [`dn`] or [`admin_by`].
//!
//! Help is one line per command, `@dn on - put this character on the Dereth Network`; a command
//! given wrongly is answered with its own line.
//!
//! A name or address a command takes may be given with the mark a line said from Discord shows
//! beside its speaker (`Ann@coldeve (Discord)`), as a player copies it: the mark is taken off.

use dereth_network_protocol::address::{is_channel_name, SEPARATOR};
use dereth_network_protocol::say::without_mark;
use dereth_network_protocol::{Address, ChannelOp, ChannelOutcome, Message};
use empyrean_entity::ObjectGuid;

use super::phase::NotSeen;
use super::{
    directory, enabled, fresh_id, own_address, persons, record_mut, send, social, tell_player,
    LinkState, PendingChannel, NOT_ON,
};
use crate::managers::player_manager;
use crate::World;

/// The player's commands, each with what it does: `/dn help` shows one line for each,
/// `@dn on - put this character on the Dereth Network`.
pub const COMMANDS: &[(&str, &str)] = &[
    ("@dn", "show your Dereth Network status"),
    ("@dn on", "put this character on the Dereth Network"),
    ("@dn off", "take this character off the Dereth Network"),
    ("@dn friends", "list your friends on other worlds"),
    (
        "@dn friends add <Name@world>",
        "add a friend on another world",
    ),
    (
        "@dn friends remove <Name@world>",
        "remove a friend on another world",
    ),
    ("@dng <text>", "say a line in the Global room"),
    ("@dn global <text>", "say a line in the Global room"),
    ("@dn squelch <world>", "squelch every character of a world"),
    ("@dn unsquelch <world>", "unsquelch a world"),
    ("@dn channel create <channel>", "make a channel"),
    (
        "@dn channel invite <channel> <Name@world>",
        "invite a character to a channel",
    ),
    (
        "@dn channel join <channel>",
        "join a channel you were invited to",
    ),
    ("@dn channel leave <channel>", "leave a channel"),
    ("@dn channel members <channel>", "list a channel's members"),
    ("@dn channel list", "list your channels"),
    (
        "@dn link",
        "get a link that links this character to your Discord account",
    ),
    (
        "@dn unlink",
        "unlink this character from your Discord account",
    ),
    ("@dn help", "show these commands"),
    (
        "@tell <Name@world>, <text>",
        "tell a character on another world",
    ),
    ("@tell <channel>@channel, <text>", "say a line in a channel"),
];

/// The player's commands on a world that phases, which help shows after [`COMMANDS`] there.
pub const PHASE_COMMANDS: &[(&str, &str)] = &[
    (
        "@dn phase",
        "show whether you see and hear players of other worlds where you stand",
    ),
    (
        "@dn phase on",
        "see and hear players of other worlds where you stand, and be seen and heard by them",
    ),
    (
        "@dn phase off",
        "stop seeing and hearing players of other worlds, and being seen and heard by them",
    ),
];

/// The operator's commands, as [`COMMANDS`] (`@dn` replaced by `prefix`: the console types `dn`).
pub const ADMIN_COMMANDS: &[(&str, &str)] = &[
    (
        "@dn admin block <world or Name@world>",
        "block a world or a character for everyone on this world",
    ),
    ("@dn admin unblock <world or Name@world>", "lift a block"),
    ("@dn admin block", "show the blocks and the network's state"),
    (
        "@dn admin global <general|trade|lfg|roleplay|off>",
        "carry the Global room in another of this world's rooms",
    ),
    (
        "@dn admin global",
        "show where this world carries the Global room",
    ),
    (
        "@dn admin phase",
        "show how phasing stands: with which worlds, and how many players are shown",
    ),
    (
        "@dn admin phase <on|off>",
        "stop showing players of other worlds here and this world's there, or start again",
    ),
    (
        "@dn verify <token>",
        "verify this world with the token the site gave you",
    ),
];

/// One command's help line: `@dn on - put this character on the Dereth Network`.
fn line(command: &str, does: &str) -> String {
    format!("{command} - {does}")
}

/// `/dn help`: one line for each of the player's commands.
#[must_use]
pub fn help() -> String {
    COMMANDS
        .iter()
        .map(|(c, d)| line(c, d))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `/dn help` on this world: [`help`], and the phasing commands where the world phases.
#[must_use]
pub fn help_on(w: &World) -> String {
    let phasing = super::phase::phases(w);
    COMMANDS
        .iter()
        .chain(PHASE_COMMANDS.iter().filter(|_| phasing))
        .map(|(c, d)| line(c, d))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The operator's help, one line for each of its commands, as typed in game (`@dn`) or at the
/// console (`dn`).
#[must_use]
pub fn admin_help(prefix: &str) -> String {
    ADMIN_COMMANDS
        .iter()
        .map(|(c, d)| line(&c.replacen("@dn", prefix, 1), d))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The help line of the command that starts `command`, for a command given wrongly.
#[must_use]
pub fn usage(command: &str) -> String {
    COMMANDS
        .iter()
        .chain(ADMIN_COMMANDS)
        .chain(PHASE_COMMANDS)
        .find(|(c, _)| c.starts_with(command))
        .map_or_else(help, |(c, d)| line(c, d))
}

/// `n` of `thing`, in words: "1 friend", "3 friends".
fn count(n: usize, thing: &str) -> String {
    if n == 1 {
        format!("1 {thing}")
    } else {
        format!("{n} {thing}s")
    }
}

/// `/dn <args>` for `player`.
pub fn dn(w: &mut World, player: ObjectGuid, args: &[String]) {
    if !enabled(w) {
        tell_player(w, player, "This world is not on the Dereth Network.");
        return;
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let character = player.full();
    match words.as_slice() {
        [] | ["status"] => status(w, player),
        ["help"] => tell_player(w, player, &help_on(w)),
        ["on"] => on(w, player),
        ["phase", rest @ ..] => phase(w, player, rest),
        ["off"] => {
            if !super::is_on(w, character) {
                tell_player(w, player, "You are not on the Dereth Network.");
                return;
            }
            let linked = persons::linked(w, player);
            go_off(w, player);
            tell_player(
                w,
                player,
                "You are off the Dereth Network. Nobody on another world can see you or tell you, and your profile is out of its directory.",
            );
            if linked {
                tell_player(w, player, PAUSED);
            }
        }
        ["friends"] => {
            let rows = social::friend_rows(w, player);
            if rows.is_empty() {
                tell_player(
                    w,
                    player,
                    "You have no friends on other worlds. Add one with @dn friends add Name@world.",
                );
            } else {
                let lines: Vec<String> = rows
                    .iter()
                    .map(|(_, n, on)| format!("{n}: {}", if *on { "online" } else { "offline" }))
                    .collect();
                tell_player(
                    w,
                    player,
                    &format!("Your friends on other worlds:\n{}", lines.join("\n")),
                );
            }
        }
        ["link"] => persons::link(w, player),
        ["unlink"] => persons::unlink(w, player),
        ["friends", "add", name @ ..] if !name.is_empty() => {
            // What `@friends add Name@world` does.
            if !social::add_friend(w, player, without_mark(&name.join(" "))) {
                tell_player(w, player, &usage("@dn friends add"));
            }
        }
        ["friends", "remove", name @ ..] if !name.is_empty() => {
            // What removing the friend's row in the friends panel does.
            let listed = Address::parse(without_mark(&name.join(" ")))
                .ok()
                .and_then(|a| {
                    w.federation
                        .store
                        .characters
                        .get(&character)
                        .and_then(|r| r.friends.get(&a.key()).cloned())
                });
            match listed.and_then(|a| super::stand_in(w, &a)) {
                Some(id) => {
                    social::remove_friend(w, player, id);
                }
                None => tell_player(w, player, "That character is not in your friends list!"),
            }
        }
        ["friends", "add" | "remove"] => {
            tell_player(w, player, &usage(&format!("@dn friends {}", words[1])));
        }
        ["squelch", world] | ["unsquelch", world] => squelch_world(w, player, words[0], world),
        ["channel", rest @ ..] => channel(w, player, rest),
        ["global", rest @ ..] => global(w, player, &rest.join(" ")),
        _ => tell_player(w, player, &help_on(w)),
    }
}

/// What a character that takes part in phasing is told, once, before it does: at `/dn on`, at its
/// login, or as soon as its world phases while it is in it.
pub const PHASED_ON: &str = "Players of other worlds who stand where you stand can see you and hear what you say aloud, and you can see and hear them. Some you can't see may hear you too. Type @dn phase off to stay out of it.";

/// `/dn phase`, `/dn phase on` and `/dn phase off`: whether the character sees and hears players of
/// other worlds where it stands, and is seen and heard by them, or turns that on or off. The choice
/// is the character's own, taken at any time: off the network, on a world that does not phase and
/// while the hub is away too, and kept through `/dn off` and `/dn on`.
fn phase(w: &mut World, player: ObjectGuid, words: &[&str]) {
    let character = player.full();
    let phased = |w: &World| {
        w.federation
            .record(character)
            .is_none_or(|r| !r.settings.unphased)
    };
    let (wanted, chosen) = match words {
        [] => (phased(w), false),
        ["on"] => (true, true),
        ["off"] => (false, true),
        _ => {
            tell_player(w, player, &usage("@dn phase"));
            return;
        }
    };
    if chosen {
        let r = record_mut(w, character);
        r.settings.unphased = !wanted;
        r.phase_told = true;
        w.federation.dirty = true;
    }
    let line = if !wanted {
        if chosen {
            "You no longer see or hear players of other worlds, and they no longer see or hear you."
        } else {
            "You don't see or hear players of other worlds, and they don't see or hear you. Type @dn phase on to start."
        }
    } else if !super::phase::phases(w) {
        "This world doesn't show players of other worlds now. When it does, you will see and hear those who stand where you stand, and they you."
    } else if !super::is_on(w, character) {
        "Type @dn on to join the Dereth Network. Then you will see and hear players of other worlds who stand where you stand, and they you."
    } else if w.federation.link != LinkState::Up {
        "The hub is away just now. When it is back, you will see and hear players of other worlds who stand where you stand, and they you."
    } else {
        match super::phase::not_seen(w, player) {
            Some(NotSeen::KeptOut) => "Players of other worlds aren't shown here, and don't see or hear you here. Elsewhere you see and hear those who stand where you stand, and they you.",
            Some(NotSeen::Hidden) => "While you are hidden, players of other worlds don't see or hear you, and you see them only where others of this world stand.",
            Some(NotSeen::Offline) => "You see and hear players of other worlds who stand where you stand, but while you appear offline they don't see or hear you.",
            None => "You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.",
        }
    };
    tell_player(w, player, line);
}

/// A character has been told of phasing ([`PHASED_ON`]).
pub(super) fn set_phase_told(w: &mut World, character: u32) {
    record_mut(w, character).phase_told = true;
    w.federation.dirty = true;
}

/// What a linked character going off the network is told: its link pauses, and `/dn on` resumes
/// it with nothing to redo.
pub const PAUSED: &str =
    "This character's link to your Discord account is paused until you type @dn on.";

/// `player`'s character goes off the network, as `/dn off` takes it: its watchers see it offline,
/// the rows its person friends listed leave its friends panel, and it is out of the directory at
/// once.
pub(super) fn go_off(w: &mut World, player: ObjectGuid) {
    social::went_off(w, player);
    // Its phasing choice is kept for when it comes back on.
    record_mut(w, player.full()).settings.on = false;
    w.federation.dirty = true;
    directory::went_off(w, player);
}

/// `/dn on`: the character goes on the network as `Name@thisworld`, seen online by anyone, told by
/// anyone and listed in the directory.
fn on(w: &mut World, player: ObjectGuid) {
    let name = crate::dispatch::name::name(w, player).unwrap_or_default();
    let Some(address) = own_address(w, player).filter(|_| !name.contains(SEPARATOR)) else {
        tell_player(
            w,
            player,
            "This character's name cannot be a network address, so it cannot join the Dereth Network.",
        );
        return;
    };
    let character = player.full();
    if super::is_on(w, character) {
        tell_player(
            w,
            player,
            &format!("You are on the Dereth Network already, as {address}."),
        );
        return;
    }
    record_mut(w, character).settings.on = true;
    w.federation.dirty = true;
    tell_player(
        w,
        player,
        &format!(
            "You are on the Dereth Network as {address}. Anyone on the network can see when you are online, send you tells and find your profile in its directory. Type @dn help for the commands."
        ),
    );
    tell_player(
        w,
        player,
        "Your profile shows your level, skills, allegiance and more, and changes as you play. Type @dn off to leave the network.",
    );
    let phased = w
        .federation
        .record(character)
        .is_some_and(|r| r.settings.phased());
    if super::phase::phases(w) && phased {
        tell_player(w, player, PHASED_ON);
        set_phase_told(w, character);
    }
    directory::announce(w, player);
    social::on_login(w, player);
    directory::back_on(w, player);
    super::rooms::listen_on_joining(w, player);
}

/// `/dn squelch <world>` and `/dn unsquelch <world>`.
fn squelch_world(w: &mut World, player: ObjectGuid, word: &str, world: &str) {
    let character = player.full();
    let world = world.to_ascii_lowercase();
    if !dereth_network_protocol::address::is_slug(&world) || world == w.federation.settings.slug {
        tell_player(w, player, &usage(&format!("@dn {word}")));
        return;
    }
    let add = word == "squelch";
    let held = w.federation.store.characters.get(&character).map(|r| {
        (
            r.squelched_worlds.contains(&world),
            r.squelched_worlds.len(),
        )
    });
    if add && held.is_some_and(|(already, n)| !already && n >= super::MAX_SQUELCHED_WORLDS) {
        tell_player(
            w,
            player,
            &format!(
                "You squelch {} worlds already. Unsquelch one first.",
                super::MAX_SQUELCHED_WORLDS
            ),
        );
        return;
    }
    let changed = match (add, held) {
        (true, Some((true, _))) | (false, None | Some((false, _))) => false,
        (true, _) => record_mut(w, character)
            .squelched_worlds
            .insert(world.clone()),
        (false, Some((true, _))) => record_mut(w, character).squelched_worlds.remove(&world),
    };
    w.federation.dirty |= changed;
    let line = match (add, changed) {
        (true, true) if phased_here(w, character) => format!(
            "Every character of {world} has been squelched. They can still see and hear you: type @dn phase off to stop that."
        ),
        (true, true) => format!("Every character of {world} has been squelched."),
        (true, false) => format!("{world} is already squelched."),
        (false, true) => format!("{world} has been unsquelched."),
        (false, false) => format!("{world} is not squelched."),
    };
    tell_player(w, player, &line);
}

/// Whether a character sees and is seen by players of other worlds, on a world that phases.
fn phased_here(w: &World, character: u32) -> bool {
    super::phase::phases(w)
        && w.federation
            .record(character)
            .is_some_and(|r| r.settings.phased())
}

/// `/dng <text>`, and `/dn global <text>`, for `player`.
pub fn global(w: &mut World, player: ObjectGuid, text: &str) {
    if !enabled(w) {
        tell_player(w, player, "This world is not on the Dereth Network.");
        return;
    }
    super::rooms::say_global(w, player, text);
}

/// The hub's state, as the status lines say it.
fn hub_state(w: &World) -> &'static str {
    match w.federation.link {
        LinkState::Up => "connected",
        LinkState::Greeting => "connecting",
        LinkState::Down => "not connected",
    }
}

/// `/dn`: whether the character is on the network, as what, the hub, its friends on other worlds,
/// whether it is linked, and its page in the directory once the hub has named one.
fn status(w: &mut World, player: ObjectGuid) {
    let rec = w
        .federation
        .store
        .characters
        .get(&player.full())
        .cloned()
        .unwrap_or_default();
    let who = own_address(w, player)
        .map(|a| a.to_string())
        .unwrap_or_default();
    if !rec.settings.on {
        tell_player(
            w,
            player,
            &format!("You are not on the Dereth Network. Type @dn on to join it as {who}."),
        );
        return;
    }
    let friends = match rec.friends.len() {
        0 => "You have no friends on other worlds.".to_owned(),
        n => format!("You have {} on other worlds.", count(n, "friend")),
    };
    let linked = match persons::state(w, player.full()) {
        Some(st) if st.linked => " This character is linked to a Discord account.",
        _ => "",
    };
    let phased = match (super::phase::phases(w), rec.settings.phased()) {
        (false, _) => "",
        (true, true) => match super::phase::not_seen(w, player) {
            Some(NotSeen::KeptOut) => " Players of other worlds aren't shown where you stand.",
            Some(NotSeen::Hidden) => " While you are hidden, players of other worlds don't see you.",
            Some(NotSeen::Offline) => {
                " You see players of other worlds where you stand; while you appear offline, they don't see you."
            }
            None => " You see players of other worlds where you stand, and they see you.",
        },
        (true, false) => " You don't see players of other worlds where you stand.",
    };
    tell_player(
        w,
        player,
        &format!(
            "You are on the Dereth Network as {who}. The hub is {}. {friends}{linked}{phased}",
            hub_state(w)
        ),
    );
    if let Some(page) = rec.listing.as_ref().and_then(|l| l.page.as_deref()) {
        tell_player(w, player, &format!("Your directory page: {page}"));
    }
}

fn channel(w: &mut World, player: ObjectGuid, words: &[&str]) {
    if !super::is_on(w, player.full()) {
        tell_player(w, player, NOT_ON);
        return;
    }
    let (op, name, who) = match words {
        ["create", n] => (ChannelOp::Create, *n, None),
        ["join", n] => (ChannelOp::Join, *n, None),
        ["leave", n] => (ChannelOp::Leave, *n, None),
        ["members", n] => (ChannelOp::Members, *n, None),
        ["list"] => (ChannelOp::List, "list", None),
        ["invite", n, rest @ ..] if !rest.is_empty() => {
            match Address::parse(without_mark(&rest.join(" "))) {
                Ok(a) if !a.is_channel() => (ChannelOp::Invite, *n, Some(a)),
                _ => {
                    tell_player(w, player, &usage("@dn channel invite"));
                    return;
                }
            }
        }
        [op @ ("create" | "join" | "leave" | "members" | "invite"), ..] => {
            tell_player(w, player, &usage(&format!("@dn channel {op}")));
            return;
        }
        _ => {
            tell_player(w, player, &help());
            return;
        }
    };
    let name = name.trim_end_matches("@channel").to_ascii_lowercase();
    if !is_channel_name(&name) {
        tell_player(
            w,
            player,
            "A channel's name is 2 to 20 letters, digits and hyphens.",
        );
        return;
    }
    // A channel request carries text to other worlds' players (an invitation, a channel's name): a
    // gagged or too new character may not make one, and each counts against the hub's pace.
    if w.objects
        .get(player)
        .is_some_and(crate::world_objects::world_object::WorldObject::is_gagged)
    {
        crate::world_objects::player::send_gag_error(w, player);
        return;
    }
    if super::too_new(w, player) {
        tell_player(w, player, super::tells::TOO_NEW);
        return;
    }
    if !super::may_send(w, player, super::Sends::ChannelRequests) {
        tell_player(w, player, super::tells::TOO_QUICKLY);
        return;
    }
    request(w, player, op, &name, who);
}

fn request(w: &mut World, player: ObjectGuid, op: ChannelOp, name: &str, who: Option<Address>) {
    let Some(by) = own_address(w, player) else {
        return;
    };
    let id = fresh_id(w, 'c');
    w.federation.pending_channels.insert(
        id.clone(),
        PendingChannel {
            player,
            op,
            who: who.clone(),
            sent: None,
        },
    );
    send(
        w,
        Message::Channel {
            id,
            op,
            channel: name.to_owned(),
            by,
            who,
        },
    );
}

/// Leaves a channel (a squelch of the channel's address).
pub(super) fn leave_channel(w: &mut World, player: ObjectGuid, name: &str) {
    request(w, player, ChannelOp::Leave, name, None);
}

pub use dereth_network_protocol::answers::channel_line;

/// The answer to a channel request.
pub(super) fn on_channel_result(
    w: &mut World,
    id: &str,
    outcome: ChannelOutcome,
    channel: &str,
    members: &[Address],
    channels: &[String],
) {
    let Some(p) = w.federation.pending_channels.remove(id) else {
        return;
    };
    if player_manager::get_online_player(w, p.player.full()).is_none() {
        return;
    }
    let line = channel_line(p.op, outcome, channel, p.who.as_ref(), members, channels);
    tell_player(w, p.player, &line);
}

/// A channel request that will not be answered.
pub(super) fn give_up_channel(w: &mut World, id: &str) {
    if let Some(p) = w.federation.pending_channels.remove(id) {
        if player_manager::get_online_player(w, p.player.full()).is_some() {
            tell_player(w, p.player, "The Dereth Network is unavailable.");
        }
    }
}

/// An invitation for one of this world's characters. It is shown as a tell from the inviter would
/// be: never past a squelch of the inviter, of its world or of the channel, or the operator's
/// blocks, and held to the pace a tell from the inviter's world to that character is.
pub(super) fn on_channel_invite(w: &mut World, channel: &str, by: &Address, to: &Address) {
    if to.world() != w.federation.settings.slug {
        return;
    }
    let Some(target) = player_manager::get_online_player_by_name(w, to.name()) else {
        return;
    };
    let character = target.full();
    let channel_address =
        Address::new(channel, dereth_network_protocol::address::CHANNEL_WORLD).ok();
    if !super::is_on(w, character)
        || super::blocked(w, by)
        || super::tells::squelches(w, character, by)
        || channel_address
            .as_ref()
            .is_none_or(|c| super::tells::squelches(w, character, c))
    {
        return;
    }
    let Ok(by_name) = dereth_network_protocol::text::sanitize_name(&by.to_string()) else {
        return;
    };
    let rate = w.federation.limits.tells_per_recipient;
    if !super::may_receive(w, by.world(), &to.key(), rate) {
        return;
    }
    tell_player(
        w,
        target,
        &format!(
            "{by_name} invites you to the channel {channel}@channel. Type @dn channel join {channel} to join it."
        ),
    );
}

/// `/dn admin <args>` at the console: [`admin_by`] with nobody to tell but the log.
pub fn admin(w: &mut World, args: &[String]) -> String {
    admin_by(w, None, args)
}

/// What the operator's bare `/dn admin block` and `/dn admin unblock` show: the network's state on
/// this world, then what is blocked.
fn admin_status(w: &World) -> String {
    let f = &w.federation;
    let mirrored: Vec<&str> = super::mirrored_slots(w)
        .into_iter()
        .map(super::RoomSlot::name)
        .collect();
    let online = f.worlds.values().filter(|i| i.online).count();
    let queued = f.queued();
    let blocked = if f.store.blocked.is_empty() {
        "Nothing is blocked.".to_owned()
    } else {
        format!(
            "Blocked: {}.",
            f.store
                .blocked
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    format!(
        "This world is on the Dereth Network as {}. The hub is {}. {} online. {} waiting for the hub. The Global room is carried in {}. Rooms mirrored into Discord: {}.\n{blocked}",
        f.settings.slug,
        hub_state(w),
        if online == 1 {
            "1 world is".to_owned()
        } else {
            format!("{online} worlds are")
        },
        if queued == 1 {
            "1 message is".to_owned()
        } else {
            format!("{queued} messages are")
        },
        super::global_slot(w).map_or("no room", super::RoomSlot::name),
        if mirrored.is_empty() {
            "none".to_owned()
        } else {
            mirrored.join(", ")
        },
    )
}

/// `/dn admin phase`, `/dn admin phase on` and `/dn admin phase off`: how phasing stands on this
/// world, or switches it off, at once and for good, until it is switched on again. The settings
/// file is what turns it on at all.
fn admin_phase(w: &mut World, prefix: &str, words: &[&str]) -> String {
    use super::phase::{standing, switch, Standing};
    match (words, standing(w)) {
        ([], _) => {}
        (["on" | "off"], Standing::NoNetwork | Standing::Off | Standing::Wrong(_)) => {}
        (["on"], _) => switch(w, true),
        (["off"], _) => switch(w, false),
        _ => return usage("@dn admin phase <").replacen("@dn", prefix, 1),
    }
    match standing(w) {
        Standing::On => phasing_now(w),
        Standing::NoNetwork => "This world is not on the Dereth Network.".to_owned(),
        Standing::Off => "Phasing is off. To turn it on, set phasing = true under [federation] in empyrean.toml and start the server again.".to_owned(),
        Standing::Wrong(why) => format!("Phasing is off: {why}. Set that right in empyrean.toml and start the server again."),
        Standing::SwitchedOff => format!("Phasing is off, and stays off until you type {prefix} admin phase on."),
        Standing::Paused => "Phasing met a fault and goes on in a few seconds. The log says what it was.".to_owned(),
        Standing::Stopped => format!("Phasing is off after several faults; the log says what they were. Type {prefix} admin phase on to turn it on again."),
    }
}

/// How phasing goes: the worlds this one phases with, how many of its characters are seen there, and
/// how many of theirs here.
fn phasing_now(w: &World) -> String {
    if w.federation.link != LinkState::Up {
        return format!(
            "Phasing is on. The hub is {}, so no player of another world is shown.",
            hub_state(w)
        );
    }
    let ph = &w.federation.phase;
    if ph.worlds().is_empty() {
        return "Phasing is on. No other world phases with this one now.".to_owned();
    }
    let here = ph.phantoms_by_world();
    let theirs: usize = here.values().sum();
    let by_world = if here.len() > 1 {
        let of: Vec<String> = here.iter().map(|(s, n)| format!("{s} {n}")).collect();
        format!(" ({})", of.join(", "))
    } else {
        String::new()
    };
    format!(
        "Phasing is on, with {}. {} of this world's seen there, {theirs} of theirs here{by_world}.",
        ph.worlds().join(", "),
        count(ph.seen_elsewhere(), "player"),
    )
}

/// `/dn admin <args>`, typed by `who` (the console when none): the operator's blocks, phasing, and
/// where the world carries the Global room, whose answer from the hub goes to `who`. The line
/// returned is the immediate one. `/dn admin block` or `/dn admin unblock` without a target shows
/// the network's state and the blocks.
pub fn admin_by(w: &mut World, who: Option<ObjectGuid>, args: &[String]) -> String {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let prefix = if who.is_some() { "@dn" } else { "dn" };
    if !matches!(
        words.as_slice(),
        ["block" | "unblock" | "global" | "phase", ..]
    ) {
        return admin_help(prefix);
    }
    if !enabled(w) {
        // With the network off nothing is linked or saved: a block would be lost at the restart.
        return "This world is not on the Dereth Network.".to_owned();
    }
    match words.as_slice() {
        ["global", rest @ ..] => super::rooms::admin_global(w, who, rest),
        ["phase", rest @ ..] => admin_phase(w, prefix, rest),
        ["block" | "unblock"] => admin_status(w),
        [op, rest @ ..] => {
            let named = without_mark(&rest.join(" ")).to_owned();
            let key = match Address::parse(&named) {
                Ok(a) => a.key(),
                Err(_)
                    if dereth_network_protocol::address::is_slug(&named.to_ascii_lowercase()) =>
                {
                    named.to_ascii_lowercase()
                }
                Err(_) => {
                    return usage(&format!("@dn admin {op} <")).replacen("@dn", prefix, 1);
                }
            };
            let add = *op == "block";
            let changed = if add {
                let new = !w.federation.store.blocked.contains(&key);
                if new {
                    // What the block covers is told this world's characters are offline first.
                    social::block_beginning(w, &key);
                }
                w.federation.store.blocked.insert(key.clone())
            } else {
                let removed = w.federation.store.blocked.remove(&key);
                if removed {
                    social::block_ended(w, &key);
                }
                removed
            };
            w.federation.dirty |= changed;
            match (add, changed) {
                (true, true) if key.contains(SEPARATOR) && super::phase::phases(w) => format!(
                    "{key} is blocked for everyone on this world. It can still see and hear this world's players where they stand; a block of its whole world stops that too."
                ),
                (true, true) => format!("{key} is blocked for everyone on this world."),
                (true, false) => format!("{key} was already blocked."),
                (false, true) => format!("{key} is no longer blocked."),
                (false, false) => format!("{key} was not blocked."),
            }
        }
        [] => admin_help(prefix),
    }
}

/// Whether `token` has the shape of the hub's verification token: `dnv_` and 32 characters of
/// base64url.
#[must_use]
pub fn is_verification_token(token: &str) -> bool {
    token.len() == 36
        && token.starts_with("dnv_")
        && token[4..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `/dn verify <token>`: the operator proves to the hub that this world is the one registered or
/// claimed on the site. The host sends the token to the hub with the world's key; the hub then
/// challenges the world's game port, and the world answers while the verification waits. The
/// hub's answer comes back to `who` (the console when none). The line returned is the immediate
/// one.
pub fn verify(w: &mut World, who: Option<ObjectGuid>, by: &str, args: &[String]) -> String {
    if !enabled(w) {
        return "This world is not on the Dereth Network.".to_owned();
    }
    let token = match args {
        [t] if is_verification_token(t.trim()) => t.trim().to_owned(),
        _ => {
            let prefix = if who.is_some() { "@dn" } else { "dn" };
            return usage("@dn verify").replacen("@dn", prefix, 1);
        }
    };
    if w.federation.verifying {
        return "A verification is on its way to the hub already.".to_owned();
    }
    w.federation.verifying = true;
    w.federation.verify_asked_at = Some(super::now(w));
    w.federation.answered_nonces.clear();
    w.federation.verify_requests.push(super::VerifyRequest {
        token,
        by: by.chars().take(32).collect(),
        who,
    });
    "Asking the Dereth Network's hub to verify this world...".to_owned()
}

/// Whether the link would carry a message now (for the host's status line).
#[must_use]
pub fn link_up(w: &World) -> bool {
    w.federation.link == LinkState::Up
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V451
    ///
    /// Help is one line per command, the command, a dash and what it does, with no padding, no
    /// line split mid-sentence and no command the network no longer has.
    #[test]
    fn help_is_one_plain_line_per_command() {
        let help = help();
        let lines: Vec<&str> = help.lines().collect();
        assert_eq!(lines.len(), COMMANDS.len());
        assert_eq!(
            lines[1],
            "@dn on - put this character on the Dereth Network"
        );
        for l in lines.iter().copied().chain(admin_help("@dn").lines()) {
            assert!(l.starts_with('@'), "{l}");
            assert_eq!(l.matches(" - ").count(), 1, "{l}");
            assert!(!l.contains("  ") && l.trim() == l, "{l}");
            for gone in ["visible", "reachable", "listed", "alts", "worlds", "status"] {
                assert!(!l.starts_with(&format!("@dn {gone}")), "{l}");
            }
        }
        assert_eq!(
            usage("@dn friends add"),
            "@dn friends add <Name@world> - add a friend on another world"
        );
        assert!(admin_help("dn").starts_with("dn admin block <world or Name@world> - "));
    }
}
