//! The hub checks: what any hub must do, run against a real one over its WebSocket and, for the
//! directory, its public HTTP routes at the same address.
//!
//! The suite plays two or three worlds. It needs the hub's address and, for each world, a slug
//! and key the hub's registry accepts with the federation flag on; optionally one more world whose
//! flag is not on. Each check opens its own links and names its own characters and channel, so the
//! checks can run in any order against a hub that is also carrying other traffic.

mod directory;
mod http;

use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dereth_network_protocol::person::is_link_code;
use dereth_network_protocol::phase::{
    Details as PhaseDetails, Effect as PhaseEffect, Face as PhaseFace, Held as PhaseHeld, HeldItem,
    Look as PhaseLook, Motion as PhaseMotion, PhaseMessage, PhaseState, Speech,
};
use dereth_network_protocol::wire::PROTOCOL;
use dereth_network_protocol::{heartbeat, refusal, Game};
use dereth_network_protocol::{
    Address, ChannelOp, ChannelOutcome, DirectoryMessage, ListingOutcome, Message, Outcome,
    PersonOp, PersonOutcome, Profile, ReachMessage, RoomsMessage, SayMessage,
};
use tungstenite::client::IntoClientRequest as _;
use tungstenite::WebSocket;

use crate::Check;

/// What the suite is run against.
#[derive(Debug, Clone)]
pub struct HubTarget {
    /// `ws://host:port`.
    pub base: String,
    /// Federated worlds: `(slug, key)`. Two are needed; a third adds the room checks that need a
    /// world that does not carry the room.
    pub worlds: Vec<(String, String)>,
    /// A world whose federation flag is not on, with its valid key.
    pub off: Option<(String, String)>,
    /// Run the checks that wait out the hub's timers (about half a minute).
    pub slow: bool,
    /// The hub's clock, when the suite may let its time pass: the directory keeps the hour a
    /// profile last changed, which only hours passing show. Without it those checks hold what one
    /// hour shows.
    pub clock: Option<HubClock>,
    /// Puts a world in a phase group while the hub runs, as its operator would. Without it the
    /// phase group checks are left out.
    pub groups: Option<HubGroups>,
}

/// Puts a world (its slug) in a phase group, or in none (`None`).
type SetGroup = dyn Fn(&str, Option<&str>) + Send + Sync;

/// Puts a world in a phase group, or in none, on a running hub, as a hub's own tests can: the
/// hub's operator's command, which a serving hub takes within a second.
#[derive(Clone)]
pub struct HubGroups(Arc<SetGroup>);

impl HubGroups {
    /// Groups that `set` puts each world in: `set(slug, Some(group))`, or `None` for none.
    pub fn new(set: impl Fn(&str, Option<&str>) + Send + Sync + 'static) -> Self {
        Self(Arc::new(set))
    }

    /// Puts `slug` in `group`, or in none.
    pub fn set(&self, slug: &str, group: Option<&str>) {
        (self.0)(slug, group);
    }
}

impl std::fmt::Debug for HubGroups {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HubGroups")
    }
}

/// Lets a hub's time pass, as a hub's own tests can: the hour of the directory's listings, by the
/// hub's clock, moves on by the time given.
#[derive(Clone)]
pub struct HubClock(Arc<dyn Fn(Duration) + Send + Sync>);

impl HubClock {
    /// A clock that `advance` moves on.
    pub fn new(advance: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        Self(Arc::new(advance))
    }

    /// Lets `by` pass on the hub's clock.
    pub fn advance(&self, by: Duration) {
        (self.0)(by);
    }
}

impl std::fmt::Debug for HubClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HubClock")
    }
}

/// How opening a link went.
#[derive(Debug)]
pub enum Open {
    /// The hub answered the upgrade with this status.
    Refused(u16),
    Failed(String),
}

/// One frame a link carried: a link message, or one of the directory's.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Link(Message),
    Directory(DirectoryMessage),
}

/// One link, as a world holds it.
pub struct Link {
    ws: WebSocket<TcpStream>,
    pub slug: String,
    /// The reach messages read while looking for something else, oldest first, for
    /// [`Link::expect_reach`].
    reach: std::collections::VecDeque<ReachMessage>,
    /// The say messages read while looking for something else, oldest first, for
    /// [`Link::expect_say`].
    says: std::collections::VecDeque<SayMessage>,
    /// The rooms messages read while looking for something else, oldest first, for
    /// [`Link::expect_rooms`].
    rooms: std::collections::VecDeque<RoomsMessage>,
    /// The phase messages read while looking for something else, oldest first, for
    /// [`Link::expect_phase`].
    phase: std::collections::VecDeque<PhaseMessage>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("slug", &self.slug)
            .finish_non_exhaustive()
    }
}

impl Link {
    /// Opens `base`'s link for `slug` with `key`.
    ///
    /// # Errors
    /// [`Open::Refused`] for a status answer, [`Open::Failed`] for anything else.
    pub fn open(base: &str, slug: &str, key: &str) -> Result<Self, Open> {
        Self::open_marked(base, slug, key).map_err(|(e, _)| e)
    }

    /// How the hub refuses `slug`'s link with `key`: the status, and the hub's mark on it
    /// ([`dereth_network_protocol::refusal::HEADER`]) if it has one.
    ///
    /// # Errors
    /// When the link is not refused with a status answer.
    pub fn refusal(base: &str, slug: &str, key: &str) -> Result<(u16, Option<String>), String> {
        match Self::open_marked(base, slug, key) {
            Ok(l) => {
                l.close();
                Err("it linked".into())
            }
            Err((Open::Refused(status), mark)) => Ok((status, mark)),
            Err((e, _)) => Err(format!("{e:?}")),
        }
    }

    /// [`Link::open`], with the hub's mark on a refusal.
    fn open_marked(base: &str, slug: &str, key: &str) -> Result<Self, (Open, Option<String>)> {
        let failed = |e: Open| (e, None);
        let url = format!("{}/v1/servers/{slug}/link", base.trim_end_matches('/'));
        let rest = url
            .strip_prefix("ws://")
            .ok_or_else(|| failed(Open::Failed(format!("{url}: the suite speaks ws:// only"))))?;
        let authority = rest.split('/').next().unwrap_or("");
        let tcp = TcpStream::connect(authority).map_err(|e| failed(Open::Failed(e.to_string())))?;
        tcp.set_read_timeout(Some(HANDSHAKE_GUARD))
            .map_err(|e| failed(Open::Failed(e.to_string())))?;
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|e| failed(Open::Failed(e.to_string())))?;
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {key}")
                .parse()
                .map_err(|_| failed(Open::Failed("a key that is no header".into())))?,
        );
        match tungstenite::client::client(request, tcp) {
            Ok((ws, _)) => {
                let _ = ws
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_millis(50)));
                Ok(Self {
                    ws,
                    slug: slug.to_owned(),
                    reach: std::collections::VecDeque::new(),
                    says: std::collections::VecDeque::new(),
                    rooms: std::collections::VecDeque::new(),
                    phase: std::collections::VecDeque::new(),
                })
            }
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r))) => {
                let mark = r
                    .headers()
                    .get(dereth_network_protocol::refusal::HEADER)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                Err((Open::Refused(r.status().as_u16()), mark))
            }
            Err(e) => Err(failed(Open::Failed(e.to_string()))),
        }
    }

    /// Sends a message.
    ///
    /// # Errors
    /// When the link has failed.
    pub fn send(&mut self, m: &Message) -> Result<(), String> {
        self.send_raw(&m.to_json())
    }

    /// Sends a frame as it is.
    ///
    /// # Errors
    /// When the link has failed.
    pub fn send_raw(&mut self, text: &str) -> Result<(), String> {
        self.ws
            .send(tungstenite::Message::Text(text.to_owned().into()))
            .map_err(|e| e.to_string())
    }

    /// Sends a binary frame, which no side of the protocol may send.
    ///
    /// # Errors
    /// When the link has failed.
    pub fn send_binary(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.ws
            .send(tungstenite::Message::Binary(bytes.to_vec().into()))
            .map_err(|e| e.to_string())
    }

    /// The next message within `within`; `Ok(None)` when none came, `Err` when the link closed.
    /// The directory's messages are let by.
    ///
    /// # Errors
    /// When the link closed or failed.
    pub fn recv(&mut self, within: Duration) -> Result<Option<Message>, String> {
        let until = Instant::now() + within;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.recv_frame(left)? {
                Some(Frame::Link(m)) => return Ok(Some(m)),
                Some(Frame::Directory(_)) => {}
                None => return Ok(None),
            }
        }
    }

    /// Reads until a directory message `pick` takes, within `within` (link messages are let by).
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect_directory<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&DirectoryMessage) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.recv_frame(left)? {
                Some(Frame::Directory(m)) => {
                    if let Some(t) = pick(&m) {
                        return Ok(t);
                    }
                }
                Some(Frame::Link(_)) => {}
                None => return Err(format!("{}: no {what} within {within:?}", self.slug)),
            }
        }
    }

    /// Reads until a reach message `pick` takes, within `within` (other frames are let by), the
    /// reach messages read while looking for other frames first.
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect_reach<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&ReachMessage) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            while let Some(m) = self.reach.pop_front() {
                if let Some(t) = pick(&m) {
                    return Ok(t);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{}: no {what} within {within:?}", self.slug));
            }
            self.recv_frame(left.min(Duration::from_millis(50)))?;
        }
    }

    /// The reach messages read so far and not yet taken, oldest first; none are kept after.
    pub fn take_reach(&mut self) -> Vec<ReachMessage> {
        self.reach.drain(..).collect()
    }

    /// Reads until a say message `pick` takes, within `within` (other frames are let by), the say
    /// messages read while looking for other frames first.
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect_say<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&SayMessage) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            while let Some(m) = self.says.pop_front() {
                if let Some(t) = pick(&m) {
                    return Ok(t);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{}: no {what} within {within:?}", self.slug));
            }
            self.recv_frame(left.min(Duration::from_millis(50)))?;
        }
    }

    /// The say messages read so far and not yet taken, oldest first; none are kept after.
    pub fn take_say(&mut self) -> Vec<SayMessage> {
        self.says.drain(..).collect()
    }

    /// Reads until a rooms message `pick` takes, within `within` (other frames are let by), the
    /// rooms messages read while looking for other frames first.
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect_rooms<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&RoomsMessage) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            while let Some(m) = self.rooms.pop_front() {
                if let Some(t) = pick(&m) {
                    return Ok(t);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{}: no {what} within {within:?}", self.slug));
            }
            self.recv_frame(left.min(Duration::from_millis(50)))?;
        }
    }

    /// The rooms messages read so far and not yet taken, oldest first; none are kept after.
    pub fn take_rooms(&mut self) -> Vec<RoomsMessage> {
        self.rooms.drain(..).collect()
    }

    /// Reads until a phase message `pick` takes, within `within` (other frames are let by), the
    /// phase messages read while looking for other frames first.
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect_phase<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&PhaseMessage) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            while let Some(m) = self.phase.pop_front() {
                if let Some(t) = pick(&m) {
                    return Ok(t);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{}: no {what} within {within:?}", self.slug));
            }
            self.recv_frame(left.min(Duration::from_millis(50)))?;
        }
    }

    /// The phase messages read so far and not yet taken, oldest first; none are kept after.
    pub fn take_phase(&mut self) -> Vec<PhaseMessage> {
        self.phase.drain(..).collect()
    }

    /// The next frame of any kind within `within`; `Ok(None)` when none came. A reach message is
    /// kept for [`Link::expect_reach`], a say message for [`Link::expect_say`], a rooms message
    /// for [`Link::expect_rooms`] and a phase message for [`Link::expect_phase`], at most 1,000 of
    /// each, the oldest let go past that.
    ///
    /// # Errors
    /// When the link closed or failed.
    pub fn recv_frame(&mut self, within: Duration) -> Result<Option<Frame>, String> {
        let until = Instant::now() + within;
        loop {
            match self.ws.read() {
                Ok(tungstenite::Message::Text(t)) => {
                    if let Ok(m) = Message::from_json(&t) {
                        return Ok(Some(Frame::Link(m)));
                    }
                    if let Ok(m) = DirectoryMessage::from_json(&t) {
                        return Ok(Some(Frame::Directory(m)));
                    }
                    if let Ok(m) = ReachMessage::from_json(&t) {
                        if self.reach.len() >= 1_000 {
                            self.reach.pop_front();
                        }
                        self.reach.push_back(m);
                    }
                    if let Ok(m) = SayMessage::from_json(&t) {
                        if self.says.len() >= 1_000 {
                            self.says.pop_front();
                        }
                        self.says.push_back(m);
                    }
                    if let Ok(m) = RoomsMessage::from_json(&t) {
                        if self.rooms.len() >= 1_000 {
                            self.rooms.pop_front();
                        }
                        self.rooms.push_back(m);
                    }
                    if let Ok(m) = PhaseMessage::from_json(&t) {
                        if self.phase.len() >= 1_000 {
                            self.phase.pop_front();
                        }
                        self.phase.push_back(m);
                    }
                }
                Ok(tungstenite::Message::Close(_)) => return Err("closed".into()),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => return Err(e.to_string()),
            }
            let _ = self.ws.flush();
            if Instant::now() >= until {
                return Ok(None);
            }
        }
    }

    /// Reads until a message `pick` takes, within `within`.
    ///
    /// # Errors
    /// When none came, or the link closed first.
    pub fn expect<T>(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&Message) -> Option<T>,
    ) -> Result<T, String> {
        let until = Instant::now() + within;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.recv(left)? {
                Some(m) => {
                    if let Some(t) = pick(&m) {
                        return Ok(t);
                    }
                }
                None => return Err(format!("{}: no {what} within {within:?}", self.slug)),
            }
        }
    }

    /// Nothing `pick` takes arrives within `within` (other messages are let by).
    ///
    /// # Errors
    /// When one does.
    pub fn quiet(
        &mut self,
        within: Duration,
        what: &str,
        mut pick: impl FnMut(&Message) -> bool,
    ) -> Result<(), String> {
        let until = Instant::now() + within;
        while Instant::now() < until {
            let left = until.saturating_duration_since(Instant::now());
            match self.recv(left) {
                Ok(Some(m)) if pick(&m) => {
                    return Err(format!("{}: unexpected {what}: {m:?}", self.slug))
                }
                Ok(_) => {}
                Err(_) => return Ok(()),
            }
        }
        Ok(())
    }

    /// Whether the hub closes the link within `within`.
    pub fn closes_within(&mut self, within: Duration) -> bool {
        let until = Instant::now() + within;
        while Instant::now() < until {
            if self.recv(Duration::from_millis(100)).is_err() {
                return true;
            }
        }
        false
    }

    /// `hello`, and the `welcome` it is answered with.
    ///
    /// # Errors
    /// When no welcome comes.
    pub fn greet(&mut self) -> Result<Message, String> {
        self.send(&Message::Hello {
            proto: PROTOCOL,
            software: "conformance suite".into(),
            websocket_url: None,
            status_url: None,
        })?;
        self.expect(HANDSHAKE_GUARD, "welcome", |m| {
            matches!(m, Message::Welcome { .. }).then(|| m.clone())
        })
    }

    /// Closes the link, as dropping it does.
    pub fn close(self) {}

    /// Says the link is closing and waits, briefly, for the hub to end the connection. The end of
    /// a connection that closes first is held by the system for minutes, keeping its port; this
    /// end's port is one of the machine's ephemeral ones, which a run of many links at once would
    /// otherwise use up.
    fn end(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
        let until = Instant::now() + HANG_UP_WAIT;
        let mut b = [0u8; 1024];
        while Instant::now() < until {
            match std::io::Read::read(self.ws.get_mut(), &mut b) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.end();
    }
}

/// How long a link or a request waits for the hub to end its connection before ending it itself.
/// How long a link waits for the hub to answer its upgrade, and its hello: a guard against a hub
/// that never answers, not the time an answer is expected to take, so a loaded machine's slow
/// answer still comes.
pub const HANDSHAKE_GUARD: Duration = Duration::from_secs(60);

pub(crate) const HANG_UP_WAIT: Duration = Duration::from_secs(2);

/// A run's tag: letters only, so it fits in a character's and a channel's name.
fn tag() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    let mut n = u64::try_from(n % 1_000_000_000_000).unwrap_or(0);
    let mut s = String::new();
    while n > 0 {
        s.push(char::from(b'a' + u8::try_from(n % 26).unwrap_or(0)));
        n /= 26;
    }
    s
}

fn addr(name: &str, world: &str) -> Address {
    Address::new(name, world).expect("the suite's own addresses are valid")
}

fn open_greeted(t: &HubTarget, i: usize) -> Result<Link, String> {
    let (slug, key) = &t.worlds[i];
    let mut l = Link::open(&t.base, slug, key).map_err(|e| format!("{slug}: {e:?}"))?;
    l.greet()?;
    Ok(l)
}

/// Every phase message `l` is handed within `within`, with those read before and not yet taken.
fn phase_within(l: &mut Link, within: Duration) -> Result<Vec<PhaseMessage>, String> {
    let until = Instant::now() + within;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(l.take_phase());
        }
        l.recv_frame(left)?;
    }
}

/// The identity keys of the characters of `among` that `m` hands a look or a state of.
fn handed_of(m: &PhaseMessage, among: &[Address]) -> Vec<String> {
    match m {
        PhaseMessage::Look { .. } | PhaseMessage::State { .. } => m
            .characters()
            .into_iter()
            .filter(|w| among.iter().any(|c| c.same(w)))
            .map(Address::key)
            .collect(),
        _ => Vec::new(),
    }
}

/// A listing of `who`, with the smallest profile when it is `on`.
fn listing(id: &str, who: &Address, on: bool) -> DirectoryMessage {
    DirectoryMessage::Listing {
        id: id.to_owned(),
        who: who.clone(),
        on,
        profile: on.then(|| {
            Box::new(
                Profile {
                    level: 1,
                    heritage: 1,
                    gender: 1,
                    ..Profile::default()
                }
                .into(),
            )
        }),
    }
}

fn result_of(m: &Message, id: &str) -> Option<Outcome> {
    match m {
        Message::TellResult { id: i, outcome, .. } if i == id => Some(*outcome),
        _ => None,
    }
}

/// The game the hub's public answer names for world `slug`.
fn game_of(t: &HubTarget, slug: &str) -> Result<Game, String> {
    let w = http::get(&t.base, &format!("/v1/servers/{}", http::encode(slug)))?.json()?;
    w["game"]
        .as_str()
        .and_then(|g| g.parse().ok())
        .ok_or_else(|| format!("{slug} names no game: {w}"))
}

/// Posts a heartbeat for the suite's world `i` naming `game` (none: a heartbeat that names none).
fn report_game(t: &HubTarget, i: usize, game: Option<Game>) -> Result<(), String> {
    let (slug, key) = &t.worlds[i];
    let body = serde_json::to_string(&heartbeat::Heartbeat {
        state: "online".into(),
        players_online: Some(0),
        players_kind: Some(heartbeat::CONNECTED_CHARACTERS.into()),
        emulator_version: None,
        adapter: None,
        game,
    })
    .map_err(|e| e.to_string())?;
    let a = http::post(&t.base, &heartbeat::path(slug), key, &body)?;
    (a.status == 200)
        .then_some(())
        .ok_or_else(|| format!("a heartbeat naming {game:?}: {} {}", a.status, a.body))
}

/// Runs `f` with the suite's world `i` reporting `game`, then gives it back the game it had.
pub(super) fn as_game<T>(
    t: &HubTarget,
    i: usize,
    game: Game,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let was = game_of(t, &t.worlds[i].0)?;
    report_game(t, i, Some(game))?;
    let out = f();
    let back = if was == game {
        Ok(())
    } else {
        report_game(t, i, Some(was))
    };
    let out = out?;
    back.map(|()| out)
}

const WAIT: Duration = Duration::from_secs(5);

/// The most characters standing in one block a hub hands a world anew (`docs/network/05-hub.md`
/// section 3).
const MAX_PER_BLOCK: usize = 50;

/// How long a change may take to show on the lists of worlds, which a hub answers from a snapshot
/// a moment old: a guard against a hub that never shows it, not the time it is expected to take.
const LISTS_SETTLE: Duration = Duration::from_secs(30);

/// Whether `/v1/status` names every game under `games`, the games' totals add up to the whole,
/// each game's total is its list's, and `auberean`'s holds a world.
fn each_game_totalled(t: &HubTarget) -> Result<(), String> {
    let status = http::get(&t.base, "/v1/status")?.json()?;
    for field in [
        "total",
        "playersOnline",
        "reportingServers",
        "demoServers",
        "federatedServers",
    ] {
        let mut sum = 0;
        for g in Game::ALL {
            sum += status["games"][g.word()][field]
                .as_u64()
                .ok_or_else(|| format!("games.{g}.{field} is missing: {status}"))?;
        }
        if status[field].as_u64() != Some(sum) {
            return Err(format!("the games' {field} add up to {sum}: {status}"));
        }
    }
    for g in Game::ALL {
        let page = http::get(&t.base, &format!("/v1/servers?game={g}&limit=1"))?.json()?;
        if page["total"] != status["games"][g.word()]["total"] {
            return Err(format!(
                "{g}'s list holds {} worlds, its total {}",
                page["total"],
                status["games"][g.word()]["total"]
            ));
        }
    }
    if status["games"]["auberean"]["total"].as_u64().unwrap_or(0) == 0 {
        return Err(format!("no world is auberean's: {status}"));
    }
    Ok(())
}

/// Runs every hub check against `t`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn run(t: &HubTarget) -> Vec<Check> {
    let mut out = Vec::new();
    if t.worlds.len() < 2 {
        out.push(Check::new(
            "hub",
            "hub.setup",
            Err("two federated worlds are needed".into()),
        ));
        return out;
    }
    let (a, b) = (t.worlds[0].0.clone(), t.worlds[1].0.clone());
    let tg = tag();
    let ann = format!("Ann{tg}");
    let bob = format!("Bob{tg}");
    let mut check = |name: &'static str, f: &mut dyn FnMut() -> Result<(), String>| {
        out.push(Check::new("hub", name, f()));
    };

    check("link.a_wrong_key_is_refused_401", &mut || {
        let wrong = format!("drth_{}", "A".repeat(43));
        match Link::refusal(&t.base, &a, &wrong)? {
            (401, Some(m)) if m == refusal::KEY => Ok(()),
            other => Err(format!("{other:?}")),
        }
    });
    if let Some((off, key)) = &t.off {
        check(
            "link.a_world_whose_flag_is_not_on_is_refused_403",
            &mut || match Link::refusal(&t.base, off, key)? {
                (403, Some(m)) if m == refusal::FEDERATION => Ok(()),
                other => Err(format!("{other:?}")),
            },
        );
    }
    check(
        "link.hello_is_welcomed_with_the_worlds_own_slug",
        &mut || {
            let mut l = Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1)
                .map_err(|e| format!("{e:?}"))?;
            match l.greet()? {
                Message::Welcome { proto, world, .. } if proto == PROTOCOL && world == a => {
                    l.close();
                    Ok(())
                }
                other => Err(format!("{other:?}")),
            }
        },
    );
    check("link.anything_before_hello_is_refused", &mut || {
        let mut l =
            Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1).map_err(|e| format!("{e:?}"))?;
        l.send(&Message::Status {
            state: "online".into(),
            players_online: None,
        })?;
        let code = l.expect(WAIT, "error", |m| match m {
            Message::Error { code, .. } => Some(code.clone()),
            _ => None,
        })?;
        if code != "order" {
            return Err(format!("code {code}"));
        }
        if !l.closes_within(WAIT) {
            return Err("the link stayed open".into());
        }
        Ok(())
    });
    check("link.another_protocol_version_is_refused", &mut || {
        let mut l =
            Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1).map_err(|e| format!("{e:?}"))?;
        l.send(&Message::Hello {
            proto: PROTOCOL + 100,
            software: "x".into(),
            websocket_url: None,
            status_url: None,
        })?;
        let code = l.expect(WAIT, "error", |m| match m {
            Message::Error { code, .. } => Some(code.clone()),
            _ => None,
        })?;
        (code == "protocol" && l.closes_within(WAIT))
            .then_some(())
            .ok_or_else(|| format!("code {code}, or the link stayed open"))
    });
    check("link.an_unknown_type_is_skipped", &mut || {
        let mut la = open_greeted(t, 0)?;
        let mut lb = open_greeted(t, 1)?;
        la.send_raw(r#"{"type":"mail.send","to":"x"}"#)?;
        let id = format!("u{tg}");
        la.send(&Message::Tell {
            id: id.clone(),
            from: addr(&ann, &a),
            to: addr(&bob, &b),
            text: "after an unknown type".into(),
            friend: false,
        })?;
        lb.expect(WAIT, "the tell after the unknown message", |m| {
            matches!(m, Message::Tell { .. }).then_some(())
        })?;
        la.close();
        lb.close();
        Ok(())
    });
    check(
        "rooms.a_world_is_told_its_rooms_after_its_welcome",
        &mut || {
            let mut l = open_greeted(t, 0)?;
            l.expect_rooms(WAIT, "its rooms", |m| {
                matches!(m, RoomsMessage::Setup { id: None, .. }).then_some(())
            })?;
            l.close();
            Ok(())
        },
    );
    check(
        "rooms.a_worlds_global_room_is_set_and_a_seed_taken_only_while_none_is_held",
        &mut || {
            let mut l = open_greeted(t, 0)?;
            let answer = |l: &mut Link, id: &str, room: &str, seed: bool| {
                l.send_raw(
                    &RoomsMessage::Global {
                        id: id.to_owned(),
                        room: room.to_owned(),
                        seed,
                    }
                    .to_json(),
                )?;
                l.expect_rooms(WAIT, "the answer", |m| match m {
                    RoomsMessage::Setup {
                        id: Some(i),
                        global,
                        mirrored,
                    } if i == id => Some((global.clone(), mirrored.clone())),
                    _ => None,
                })
            };
            let (global, mirrored) = answer(&mut l, &format!("g{tg}"), "lfg", false)?;
            if global.as_deref() != Some("lfg") || mirrored.iter().any(|r| r == "lfg") {
                return Err(format!("set: {global:?} {mirrored:?}"));
            }
            let (global, _) = answer(&mut l, &format!("s{tg}"), "trade", true)?;
            if global.as_deref() != Some("lfg") {
                return Err(format!("a seed changed the room held: {global:?}"));
            }
            l.close();
            Ok(())
        },
    );
    check(
        "rooms.a_worlds_rooms_message_is_refused_as_the_hubs_own",
        &mut || {
            let mut l = open_greeted(t, 0)?;
            l.send_raw(r#"{"type":"rooms","global":"trade","mirrored":[]}"#)?;
            let code = l.expect(WAIT, "error", |m| match m {
                Message::Error { code, .. } => Some(code.clone()),
                _ => None,
            })?;
            l.close();
            (code == "malformed")
                .then_some(())
                .ok_or_else(|| format!("code {code}"))
        },
    );
    // Phasing: blocks at the map's corner, open sea in every era, which no world's players are
    // likely to stand near while the suite runs.
    let (b1, b2, b3) = (0x0102_u16, 0x0103_u16, 0x0104_u16);
    let phase_view = |blocks: &[u16], blocked: &[&str]| PhaseMessage::View {
        blocks: blocks.to_vec(),
        blocked: blocked.iter().map(|s| (*s).to_owned()).collect(),
        off: false,
    };
    let phase_state = |who: &Address, block: u16| PhaseState {
        who: who.clone(),
        cell: (u32::from(block) << 16) | 0x0019,
        x: 84.25,
        y: 12.5,
        z: 0.0,
        heading: 270.0,
        motion: PhaseMotion {
            forward: Some(0x4400_0007),
            forward_speed: Some(2.5),
            ..PhaseMotion::standing()
        },
        grounded: true,
        actions: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        jump: None,
        age: 0.0,
    };
    let phase_look = |who: &Address| PhaseLook {
        who: who.clone(),
        setup: 0x0200_0001,
        motion_table: 0x0900_0001,
        sound_table: Some(0x2000_0001),
        effect_table: Some(0x3400_0004),
        palette: Some(0x0400_007E),
        subpalettes: Vec::new(),
        textures: Vec::new(),
        parts: Vec::new(),
        scale: None,
    };
    let phase_held = |who: &Address, setup: u32| PhaseHeld {
        who: who.clone(),
        items: vec![HeldItem {
            location: 1,
            placement: 1,
            setup,
            palette: Some(0x0400_007E),
            subpalettes: Vec::new(),
            textures: Vec::new(),
            parts: Vec::new(),
            scale: None,
            translucency: None,
            name: "Ebon Staff".into(),
        }],
    };
    let watched = |l: &mut Link, what: &str, want: &dyn Fn(&[u16]) -> bool| {
        l.expect_phase(WAIT, what, |m| match m {
            PhaseMessage::Watched { blocks, .. } if want(blocks) => Some(()),
            _ => None,
        })
    };
    check(
        "phase.a_world_watches_the_blocks_of_its_view_another_world_views",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b1, b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| {
                w.contains(&b2) && !w.contains(&b3)
            })?;
            lb.expect_phase(WAIT, "b2 watched, and a seen", |m| match m {
                PhaseMessage::Watched { blocks, worlds }
                    if blocks.contains(&b2) && !blocks.contains(&b1) && worlds.contains(&a) =>
                {
                    Some(())
                }
                _ => None,
            })?;
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_world_that_phases_no_more_is_gone_for_the_others",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            let shown = |la: &mut Link, lb: &mut Link| -> Result<(), String> {
                la.send_raw(
                    &PhaseMessage::Look {
                        looks: vec![phase_look(&ann_a)],
                    }
                    .to_json(),
                )?;
                la.send_raw(
                    &PhaseMessage::State {
                        states: vec![phase_state(&ann_a, b2)],
                    }
                    .to_json(),
                )?;
                lb.expect_phase(WAIT, "Ann's state", |m| match m {
                    PhaseMessage::State { states } if states.iter().any(|s| s.who.same(&ann_a)) => {
                        Some(())
                    }
                    _ => None,
                })
            };
            shown(&mut la, &mut lb)?;
            // a phases no more, its link still up: its characters go. Its next view begins afresh.
            la.send_raw(r#"{"type":"phase.view","blocks":[],"off":true}"#)?;
            lb.expect_phase(WAIT, "Ann gone", |m| match m {
                PhaseMessage::Gone { who } if who.iter().any(|w| w.same(&ann_a)) => Some(()),
                _ => None,
            })?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched again", &|w| w.contains(&b2))?;
            shown(&mut la, &mut lb)?;
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.an_entry_out_of_its_bounds_is_left_out_and_the_rest_go_on",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let (ann_a, bob_a) = (addr(&ann, &a), addr(&bob, &a));
            let mut huge = phase_look(&bob_a);
            huge.scale = Some(1_000.0);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![huge, phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&bob_a, b2), phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            let mut bob_handed = false;
            lb.expect_phase(WAIT, "Ann's state", |m| {
                bob_handed |= m.characters().iter().any(|w| w.same(&bob_a));
                match m {
                    PhaseMessage::State { states } if states.iter().any(|s| s.who.same(&ann_a)) => {
                        Some(())
                    }
                    _ => None,
                }
            })?;
            la.close();
            lb.close();
            if bob_handed {
                return Err("a character whose look is out of its bounds was handed on".into());
            }
            Ok(())
        },
    );
    check(
        "phase.a_state_reaches_the_worlds_viewing_its_block_after_its_look",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            let sent = phase_state(&ann_a, b2);
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![sent.clone()],
                }
                .to_json(),
            )?;
            let mut looked = false;
            let got = lb.expect_phase(WAIT, "the state", |m| match m {
                PhaseMessage::Look { looks } if looks.iter().any(|l| l.who.same(&ann_a)) => {
                    looked = true;
                    None
                }
                PhaseMessage::State { states } => states
                    .iter()
                    .find(|s| s.who.same(&ann_a))
                    .map(|s| (s.clone(), looked)),
                _ => None,
            })?;
            // As it was sent, but as old as its place is by now: the time the hub held it counts.
            let as_sent = PhaseState {
                age: sent.age,
                ..got.0.clone()
            };
            if as_sent != sent || got.0.age < sent.age {
                return Err(format!("handed {:?}, sent {sent:?}", got.0));
            }
            if !got.1 {
                return Err("the state came before the look".into());
            }
            // Nothing of it goes back to its own world.
            let _ = la.recv_frame(Duration::from_millis(500))?;
            if la
                .take_phase()
                .iter()
                .any(|m| m.characters().iter().any(|w| w.same(&ann_a)))
            {
                return Err("its own world was handed its character".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_character_gone_or_out_of_view_is_gone_for_the_worlds_handed_it",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let (ann_a, cara_a) = (addr(&ann, &a), addr(&format!("Cara{tg}"), &a));
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a), phase_look(&cara_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2), phase_state(&cara_a, b2)],
                }
                .to_json(),
            )?;
            lb.expect_phase(WAIT, "both states", |m| match m {
                PhaseMessage::State { states } if states.iter().any(|s| s.who.same(&cara_a)) => {
                    Some(())
                }
                _ => None,
            })?;
            // Ann's world says she is gone; Cara walks into a block b does not view.
            la.send_raw(
                &PhaseMessage::Gone {
                    who: vec![ann_a.clone()],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&cara_a, b3)],
                }
                .to_json(),
            )?;
            let mut gone = (false, false);
            lb.expect_phase(WAIT, "both gone", |m| {
                if let PhaseMessage::Gone { who } = m {
                    gone.0 |= who.iter().any(|w| w.same(&ann_a));
                    gone.1 |= who.iter().any(|w| w.same(&cara_a));
                }
                (gone.0 && gone.1).then_some(())
            })?;
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_world_cannot_speak_for_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let bob_b = addr(&bob, &b);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&addr(&ann, &a)), phase_look(&bob_b)],
                }
                .to_json(),
            )?;
            let code = la.expect(WAIT, "error", |m| match m {
                Message::Error { code, .. } => Some(code.clone()),
                _ => None,
            })?;
            if code != "identity" {
                return Err(format!("code {code}"));
            }
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&addr(&ann, &a), b2)],
                }
                .to_json(),
            )?;
            let _ = lb.recv_frame(Duration::from_millis(1_000))?;
            if lb
                .take_phase()
                .iter()
                .any(|m| matches!(m, PhaseMessage::Look { .. } | PhaseMessage::State { .. }))
            {
                return Err("a look of the message refused was handed on".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.details_follow_the_look_to_the_worlds_handed_the_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            let details = PhaseDetails {
                who: ann_a.clone(),
                level: Some(126),
                heritage: Some(1),
                gender: Some(2),
                title: Some("the Bloodletter".into()),
                face: Some(PhaseFace {
                    eyes_texture: 0x0500_106C,
                    nose_texture: 0x0500_1080,
                    mouth_texture: 0x0500_10B5,
                    eyes_palette: 0x0400_04AE,
                    hair_palette: 0x0400_1FD8,
                    skin_palette: 0x0400_02BA,
                }),
            };
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::Details {
                    details: vec![details.clone()],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            let mut looked = false;
            let got = lb.expect_phase(WAIT, "the details", |m| match m {
                PhaseMessage::Look { looks } if looks.iter().any(|l| l.who.same(&ann_a)) => {
                    looked = true;
                    None
                }
                PhaseMessage::Details { details } => details
                    .iter()
                    .find(|d| d.who.same(&ann_a))
                    .map(|d| (d.clone(), looked)),
                _ => None,
            })?;
            if got.0 != details {
                return Err(format!("handed {:?}, sent {details:?}", got.0));
            }
            if !got.1 {
                return Err("the details came before the look".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_local_line_reaches_only_the_worlds_shown_its_speaker",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            let mut lc = if t.worlds.len() > 2 {
                Some(open_greeted(t, 2)?)
            } else {
                None
            };
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            if let Some(lc) = lc.as_mut() {
                lc.send_raw(&phase_view(&[b3], &[]).to_json())?;
            }
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            lb.expect_phase(WAIT, "the state", |m| match m {
                PhaseMessage::State { states } if states.iter().any(|s| s.who.same(&ann_a)) => {
                    Some(())
                }
                _ => None,
            })?;
            let line = PhaseMessage::Say {
                who: ann_a.clone(),
                how: Speech::Emote,
                text: "waves at the crowd.".into(),
            };
            la.send_raw(&line.to_json())?;
            let got = lb.expect_phase(WAIT, "the line", |m| {
                matches!(m, PhaseMessage::Say { .. }).then(|| m.clone())
            })?;
            if got != line {
                return Err(format!("handed {got:?}, sent {line:?}"));
            }
            // Nothing of it goes back to its own world, nor to a world not viewing its block.
            let _ = la.recv_frame(Duration::from_millis(500))?;
            if la
                .take_phase()
                .iter()
                .any(|m| matches!(m, PhaseMessage::Say { .. }))
            {
                return Err("its own world was handed its line".into());
            }
            if let Some(mut lc) = lc {
                let _ = lc.recv_frame(Duration::from_millis(500))?;
                if lc
                    .take_phase()
                    .iter()
                    .any(|m| matches!(m, PhaseMessage::Say { .. }))
                {
                    return Err("a world not viewing the block was handed the line".into());
                }
                lc.close();
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_world_cannot_say_a_line_as_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut lb, "b2 watched", &|w| w.contains(&b2))?;
            let bob_b = addr(&bob, &b);
            lb.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&bob_b)],
                }
                .to_json(),
            )?;
            lb.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&bob_b, b2)],
                }
                .to_json(),
            )?;
            la.expect_phase(WAIT, "Bob's state", |m| match m {
                PhaseMessage::State { states } if states.iter().any(|s| s.who.same(&bob_b)) => {
                    Some(())
                }
                _ => None,
            })?;
            // a speaks as b's Bob: refused, and no line of his reaches b.
            la.send_raw(
                &PhaseMessage::Say {
                    who: bob_b.clone(),
                    how: Speech::Say,
                    text: "not mine to say".into(),
                }
                .to_json(),
            )?;
            let code = la.expect(WAIT, "error", |m| match m {
                Message::Error { code, .. } => Some(code.clone()),
                _ => None,
            })?;
            if code != "identity" {
                return Err(format!("code {code}"));
            }
            let _ = lb.recv_frame(Duration::from_millis(1_000))?;
            if lb
                .take_phase()
                .iter()
                .any(|m| matches!(m, PhaseMessage::Say { .. }))
            {
                return Err("a line said as another world's character was handed on".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "phase.a_worlds_watched_message_is_refused_as_the_hubs_own",
        &mut || {
            let mut l = open_greeted(t, 0)?;
            l.send_raw(r#"{"type":"phase.watched","blocks":[1]}"#)?;
            let code = l.expect(WAIT, "error", |m| match m {
                Message::Error { code, .. } => Some(code.clone()),
                _ => None,
            })?;
            l.close();
            (code == "malformed")
                .then_some(())
                .ok_or_else(|| format!("code {code}"))
        },
    );
    check(
        "phase.worlds_kept_apart_see_nothing_of_each_other",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[b.as_str()]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut lb, "a view naming b2", &|w| !w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            let _ = lb.recv_frame(Duration::from_millis(1_000))?;
            if lb
                .take_phase()
                .iter()
                .any(|m| m.characters().iter().any(|w| w.same(&ann_a)))
            {
                return Err("a world kept apart was handed a character".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    let state_of = |who: &Address| {
        let who = who.clone();
        move |m: &PhaseMessage| match m {
            PhaseMessage::State { states } => states.iter().find(|s| s.who.same(&who)).cloned(),
            _ => None,
        }
    };
    if let Some(groups) = &t.groups {
        let group = format!("g{}", &tg[..tg.len().min(10)]);
        check(
            "phase.worlds_in_two_phase_groups_see_nothing_of_each_other",
            &mut || {
                groups.set(&a, Some(group.as_str()));
                groups.set(&b, None);
                let result: Result<(), String> = (|| {
                    let mut la = open_greeted(t, 0)?;
                    let mut lb = open_greeted(t, 1)?;
                    la.send_raw(&phase_view(&[b2], &[]).to_json())?;
                    lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
                    watched(&mut lb, "b2 not watched across groups", &|w| {
                        !w.contains(&b2)
                    })?;
                    let ann_a = addr(&ann, &a);
                    la.send_raw(
                        &PhaseMessage::Look {
                            looks: vec![phase_look(&ann_a)],
                        }
                        .to_json(),
                    )?;
                    la.send_raw(
                        &PhaseMessage::State {
                            states: vec![phase_state(&ann_a, b2)],
                        }
                        .to_json(),
                    )?;
                    if phase_within(&mut lb, Duration::from_millis(1_000))?
                        .iter()
                        .any(|m| m.characters().iter().any(|w| w.same(&ann_a)))
                    {
                        return Err("a world in another phase group was handed a character".into());
                    }
                    // In one group, the two see each other as two in none do.
                    groups.set(&b, Some(group.as_str()));
                    watched(&mut lb, "b2 watched in one group", &|w| w.contains(&b2))?;
                    lb.expect_phase(WAIT, "Ann's state in one group", state_of(&ann_a))?;
                    la.close();
                    lb.close();
                    Ok(())
                })();
                groups.set(&a, None);
                groups.set(&b, None);
                result
            },
        );
        check(
            "phase.a_change_of_phase_group_takes_hold_for_linked_worlds",
            &mut || {
                let result: Result<(), String> = (|| {
                    let mut la = open_greeted(t, 0)?;
                    let mut lb = open_greeted(t, 1)?;
                    la.send_raw(&phase_view(&[b2], &[]).to_json())?;
                    lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
                    watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
                    let ann_a = addr(&ann, &a);
                    la.send_raw(
                        &PhaseMessage::Look {
                            looks: vec![phase_look(&ann_a)],
                        }
                        .to_json(),
                    )?;
                    la.send_raw(
                        &PhaseMessage::State {
                            states: vec![phase_state(&ann_a, b2)],
                        }
                        .to_json(),
                    )?;
                    lb.expect_phase(WAIT, "Ann's state", state_of(&ann_a))?;
                    // a joins a group of its own: b is told Ann is gone.
                    groups.set(&a, Some(group.as_str()));
                    lb.expect_phase(WAIT, "Ann gone", |m| match m {
                        PhaseMessage::Gone { who } if who.iter().any(|w| w.same(&ann_a)) => {
                            Some(())
                        }
                        _ => None,
                    })?;
                    // Back in none: b is handed her again, look first.
                    groups.set(&a, None);
                    let mut looked = false;
                    lb.expect_phase(WAIT, "Ann's look, then her state", |m| match m {
                        PhaseMessage::Look { looks }
                            if looks.iter().any(|l| l.who.same(&ann_a)) =>
                        {
                            looked = true;
                            None
                        }
                        PhaseMessage::State { states }
                            if looked && states.iter().any(|s| s.who.same(&ann_a)) =>
                        {
                            Some(())
                        }
                        _ => None,
                    })?;
                    la.close();
                    lb.close();
                    Ok(())
                })();
                groups.set(&a, None);
                result
            },
        );
    }
    // A crowd of the first world's characters, named in the order they come.
    let crowd = |n: usize| -> Vec<Address> {
        let letter = |k: usize| char::from(b'a' + u8::try_from(k % 26).unwrap_or(0));
        (0..n)
            .map(|i| addr(&format!("Crowd{}{}{tg}", letter(i / 26), letter(i)), &a))
            .collect()
    };
    // Their looks, then their states in `block`, in order.
    let send_crowd = |l: &mut Link, who: &[Address], block: u16| -> Result<(), String> {
        for part in who.chunks(26) {
            l.send_raw(
                &PhaseMessage::Look {
                    looks: part.iter().map(&phase_look).collect(),
                }
                .to_json(),
            )?;
        }
        for part in who.chunks(26) {
            l.send_raw(
                &PhaseMessage::State {
                    states: part.iter().map(|w| phase_state(w, block)).collect(),
                }
                .to_json(),
            )?;
        }
        Ok(())
    };
    // Reads until fifty of `who` have been handed to `l`, and answers those.
    let fifty_of =
        |l: &mut Link, who: &[Address]| -> Result<std::collections::BTreeSet<String>, String> {
            let mut handed = std::collections::BTreeSet::new();
            l.expect_phase(WAIT, "fifty of the crowd", |m| {
                handed.extend(handed_of(m, who));
                (handed.len() >= MAX_PER_BLOCK).then_some(())
            })?;
            Ok(handed)
        };
    check(
        "phase.a_world_is_handed_at_most_fifty_characters_standing_in_one_block",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let crowd = crowd(MAX_PER_BLOCK + 1);
            send_crowd(&mut la, &crowd, b2)?;
            let mut handed = fifty_of(&mut lb, &crowd)?;
            for m in phase_within(&mut lb, Duration::from_millis(1_000))? {
                handed.extend(handed_of(&m, &crowd));
            }
            la.close();
            lb.close();
            if handed.len() != MAX_PER_BLOCK || handed.contains(&crowd[MAX_PER_BLOCK].key()) {
                return Err(format!(
                    "handed {} of the crowd, the last to come {}among them",
                    handed.len(),
                    if handed.contains(&crowd[MAX_PER_BLOCK].key()) {
                        ""
                    } else {
                        "not "
                    }
                ));
            }
            Ok(())
        },
    );
    check(
        "phase.a_full_block_holds_no_more_whoever_walks_in",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            watched(&mut la, "b2 and b3 watched", &|w| {
                w.contains(&b2) && w.contains(&b3)
            })?;
            let zed = addr(&format!("Zed{tg}"), &a);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&zed)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&zed, b3)],
                }
                .to_json(),
            )?;
            lb.expect_phase(WAIT, "Zed's state", state_of(&zed))?;
            let crowd = crowd(MAX_PER_BLOCK);
            send_crowd(&mut la, &crowd, b2)?;
            fifty_of(&mut lb, &crowd)?;
            // Zed walks into b2, which holds fifty handed to b already.
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&zed, b2)],
                }
                .to_json(),
            )?;
            let mut gone = std::collections::BTreeSet::new();
            lb.expect_phase(WAIT, "Zed gone, the latest to come to b2", |m| {
                if let PhaseMessage::Gone { who } = m {
                    gone.extend(who.iter().map(Address::key));
                }
                gone.contains(&zed.key()).then_some(())
            })?;
            for m in phase_within(&mut lb, Duration::from_millis(500))? {
                if let PhaseMessage::Gone { who } = m {
                    gone.extend(who.iter().map(Address::key));
                }
            }
            la.close();
            lb.close();
            if gone.len() > 1 {
                return Err(format!("{} went for the one that came", gone.len()));
            }
            Ok(())
        },
    );
    check(
        "phase.the_longest_waiting_is_handed_when_a_place_frees",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let crowd = crowd(MAX_PER_BLOCK + 2);
            send_crowd(&mut la, &crowd, b2)?;
            fifty_of(&mut lb, &crowd)?;
            // The first of the crowd goes: the first waiting takes its place, look first.
            la.send_raw(
                &PhaseMessage::Gone {
                    who: vec![crowd[0].clone()],
                }
                .to_json(),
            )?;
            let (first, second) = (&crowd[MAX_PER_BLOCK], &crowd[MAX_PER_BLOCK + 1]);
            let (mut gone, mut looked) = (false, false);
            lb.expect_phase(WAIT, "the first waiting handed", |m| match m {
                PhaseMessage::Gone { who } => {
                    gone |= who.iter().any(|w| w.same(&crowd[0]));
                    None
                }
                PhaseMessage::Look { looks } => {
                    looked |= looks.iter().any(|l| l.who.same(first));
                    None
                }
                PhaseMessage::State { states } => {
                    (looked && states.iter().any(|s| s.who.same(first))).then_some(())
                }
                _ => None,
            })?;
            let second_handed = phase_within(&mut lb, Duration::from_millis(1_000))?
                .iter()
                .any(|m| !handed_of(m, std::slice::from_ref(second)).is_empty());
            la.close();
            lb.close();
            if !gone {
                return Err("the one that went was not said to be gone".into());
            }
            if second_handed {
                return Err("the second waiting was handed too, into a full block".into());
            }
            Ok(())
        },
    );
    let held_of = |who: &Address| {
        let who = who.clone();
        move |m: &PhaseMessage| match m {
            PhaseMessage::Held { held } => held.iter().find(|h| h.who.same(&who)).cloned(),
            _ => None,
        }
    };
    check(
        "phase.held_items_follow_the_look_and_again_when_they_change",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            // What she holds is said before her look: it is handed after it.
            let sent = phase_held(&ann_a, 0x0200_0E00);
            la.send_raw(
                &PhaseMessage::Held {
                    held: vec![sent.clone()],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            let mut looked = false;
            let got = lb.expect_phase(WAIT, "what she holds", |m| match m {
                PhaseMessage::Look { looks } if looks.iter().any(|l| l.who.same(&ann_a)) => {
                    looked = true;
                    None
                }
                _ => held_of(&ann_a)(m).map(|h| (h, looked)),
            })?;
            if got.0 != sent {
                return Err(format!("handed {:?}, sent {sent:?}", got.0));
            }
            if !got.1 {
                return Err("what she holds came before her look".into());
            }
            // She wields another.
            let changed = phase_held(&ann_a, 0x0200_0E01);
            la.send_raw(
                &PhaseMessage::Held {
                    held: vec![changed.clone()],
                }
                .to_json(),
            )?;
            let got = lb.expect_phase(WAIT, "what she holds now", |m| {
                held_of(&ann_a)(m).filter(|h| *h == changed)
            });
            la.close();
            lb.close();
            got.map(|_| ())
        },
    );
    check("phase.held_items_go_with_their_character", &mut || {
        let mut la = open_greeted(t, 0)?;
        let mut lb = open_greeted(t, 1)?;
        la.send_raw(&phase_view(&[b2], &[]).to_json())?;
        lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
        watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
        let ann_a = addr(&ann, &a);
        let arrive = |la: &mut Link| -> Result<(), String> {
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )
        };
        arrive(&mut la)?;
        la.send_raw(
            &PhaseMessage::Held {
                held: vec![phase_held(&ann_a, 0x0200_0E00)],
            }
            .to_json(),
        )?;
        lb.expect_phase(WAIT, "what she holds", held_of(&ann_a))?;
        la.send_raw(
            &PhaseMessage::Gone {
                who: vec![ann_a.clone()],
            }
            .to_json(),
        )?;
        lb.expect_phase(WAIT, "Ann gone", |m| match m {
            PhaseMessage::Gone { who } if who.iter().any(|w| w.same(&ann_a)) => Some(()),
            _ => None,
        })?;
        // Back, her world saying nothing of what she holds: her look and state, nothing she held.
        arrive(&mut la)?;
        let mut held_again = false;
        lb.expect_phase(WAIT, "Ann's state again", |m| {
            held_again |= held_of(&ann_a)(m).is_some();
            state_of(&ann_a)(m)
        })?;
        held_again |= phase_within(&mut lb, Duration::from_millis(500))?
            .iter()
            .any(|m| held_of(&ann_a)(m).is_some());
        la.close();
        lb.close();
        if held_again {
            return Err("what she held before she went was handed again".into());
        }
        Ok(())
    });
    check(
        "phase.held_items_reach_a_character_the_fifty_held_back_with_its_look",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let crowd = crowd(MAX_PER_BLOCK + 1);
            let last = &crowd[MAX_PER_BLOCK];
            let sent = phase_held(last, 0x0200_0E00);
            la.send_raw(
                &PhaseMessage::Held {
                    held: vec![sent.clone()],
                }
                .to_json(),
            )?;
            send_crowd(&mut la, &crowd, b2)?;
            let mut early = false;
            let mut handed = std::collections::BTreeSet::new();
            lb.expect_phase(WAIT, "fifty of the crowd", |m| {
                early |= held_of(last)(m).is_some();
                handed.extend(handed_of(m, &crowd));
                (handed.len() >= MAX_PER_BLOCK).then_some(())
            })?;
            early |= phase_within(&mut lb, Duration::from_millis(500))?
                .iter()
                .any(|m| held_of(last)(m).is_some());
            if early {
                la.close();
                lb.close();
                return Err("what the fifty-first holds was handed before it was".into());
            }
            // One of the fifty goes: the fifty-first is handed, its look, then what it holds.
            la.send_raw(
                &PhaseMessage::Gone {
                    who: vec![crowd[0].clone()],
                }
                .to_json(),
            )?;
            let mut looked = false;
            let got = lb.expect_phase(WAIT, "what the fifty-first holds", |m| match m {
                PhaseMessage::Look { looks } if looks.iter().any(|l| l.who.same(last)) => {
                    looked = true;
                    None
                }
                _ => held_of(last)(m).map(|h| (h, looked)),
            });
            la.close();
            lb.close();
            let got = got?;
            if got.0 != sent {
                return Err(format!("handed {:?}, sent {sent:?}", got.0));
            }
            if !got.1 {
                return Err("what it holds came before its look".into());
            }
            Ok(())
        },
    );
    check(
        "phase.what_a_character_began_reaches_the_worlds_handed_it_whatever_follows",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let ann_a = addr(&ann, &a);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            lb.expect_phase(WAIT, "Ann's state", state_of(&ann_a))?;
            // Her look changes again and again, each change handed with her state, more than the
            // pace hands at once: the states that follow may wait, and take each other's place.
            for i in 0..25u32 {
                la.send_raw(
                    &PhaseMessage::Look {
                        looks: vec![PhaseLook {
                            palette: Some(0x0400_0080 + i % 2),
                            ..phase_look(&ann_a)
                        }],
                    }
                    .to_json(),
                )?;
            }
            let played = PhaseEffect {
                script: 138,
                intensity: None,
            };
            let (cast, on) = (20.0, 21.0);
            for (x, effects) in [(cast, vec![played.clone()]), (on, Vec::new())] {
                la.send_raw(
                    &PhaseMessage::State {
                        states: vec![PhaseState {
                            x,
                            effects,
                            ..phase_state(&ann_a, b2)
                        }],
                    }
                    .to_json(),
                )?;
            }
            let mut told = 0;
            let got = lb.expect_phase(WAIT, "Ann's state where she went on to", |m| {
                state_of(&ann_a)(m).and_then(|s| {
                    told += s.effects.iter().filter(|e| **e == played).count();
                    ((s.x - on).abs() < 1e-9).then_some(())
                })
            });
            la.close();
            lb.close();
            got?;
            if told != 1 {
                return Err(format!("told {told} times of the effect played on her"));
            }
            Ok(())
        },
    );
    check(
        "phase.a_view_change_hands_only_what_came_into_the_view",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send_raw(&phase_view(&[b2], &[]).to_json())?;
            lb.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            watched(&mut la, "b2 watched", &|w| w.contains(&b2))?;
            let (ann_a, bob_b) = (addr(&ann, &a), addr(&bob, &b));
            let zed_b = addr(&format!("Zed{tg}"), &b);
            la.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&ann_a)],
                }
                .to_json(),
            )?;
            la.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&ann_a, b2)],
                }
                .to_json(),
            )?;
            lb.send_raw(
                &PhaseMessage::Look {
                    looks: vec![phase_look(&bob_b), phase_look(&zed_b)],
                }
                .to_json(),
            )?;
            lb.send_raw(
                &PhaseMessage::State {
                    states: vec![phase_state(&bob_b, b2), phase_state(&zed_b, b3)],
                }
                .to_json(),
            )?;
            la.expect_phase(WAIT, "Bob's state", state_of(&bob_b))?;
            lb.expect_phase(WAIT, "Ann's state", state_of(&ann_a))?;
            // a's view takes in b3: it is handed Zed, and neither world anything it has already.
            la.send_raw(&phase_view(&[b2, b3], &[]).to_json())?;
            let mut bob_again = false;
            la.expect_phase(WAIT, "Zed's state", |m| {
                bob_again |= state_of(&bob_b)(m).is_some();
                state_of(&zed_b)(m).map(|_| ())
            })?;
            bob_again |= phase_within(&mut la, Duration::from_millis(500))?
                .iter()
                .any(|m| state_of(&bob_b)(m).is_some());
            let ann_again = phase_within(&mut lb, Duration::from_millis(500))?
                .iter()
                .any(|m| state_of(&ann_a)(m).is_some());
            la.close();
            lb.close();
            if bob_again {
                return Err("the world whose view changed was handed a state it had".into());
            }
            if ann_again {
                return Err("the other world was handed a state it had".into());
            }
            Ok(())
        },
    );
    check("world.a_link_up_and_down_is_announced", &mut || {
        let mut la = open_greeted(t, 0)?;
        let lb = open_greeted(t, 1)?;
        la.expect(WAIT, "world up", |m| match m {
            Message::World(w) if w.slug == b && w.online => Some(()),
            _ => None,
        })?;
        lb.close();
        la.expect(WAIT, "world down", |m| match m {
            Message::World(w) if w.slug == b && !w.online => Some(()),
            _ => None,
        })?;
        la.close();
        Ok(())
    });
    check(
        "link.a_worlds_web_addresses_are_listed_only_while_its_link_is_up",
        &mut || {
            let listed = |slug: &str| -> Result<(serde_json::Value, serde_json::Value), String> {
                let w =
                    http::get(&t.base, &format!("/v1/servers/{}", http::encode(slug)))?.json()?;
                Ok((w["websocketUrl"].clone(), w["statusUrl"].clone()))
            };
            let none = (serde_json::Value::Null, serde_json::Value::Null);
            let link_naming = |ws: String, status: String| -> Result<Link, String> {
                let mut l =
                    Link::open(&t.base, &b, &t.worlds[1].1).map_err(|e| format!("{e:?}"))?;
                l.send(&Message::Hello {
                    proto: PROTOCOL,
                    software: "conformance suite".into(),
                    websocket_url: Some(ws),
                    status_url: Some(status),
                })?;
                l.expect(WAIT, "welcome", |m| {
                    matches!(m, Message::Welcome { .. }).then_some(())
                })?;
                Ok(l)
            };
            let ws = format!("wss://{b}.example.org/ws");
            let status = format!("https://{b}.example.org/status");
            let mut la = open_greeted(t, 0)?;
            let lb = link_naming(ws.clone(), status.clone())?;
            // This link's coming up, so that the going down awaited below is this link's.
            la.expect(WAIT, "world up", |m| match m {
                Message::World(w) if w.slug == b && w.online => Some(()),
                _ => None,
            })?;
            let up = listed(&b)?;
            if up != (serde_json::json!(ws), serde_json::json!(status)) {
                return Err(format!("while its link is up: {up:?}"));
            }
            lb.close();
            la.expect(WAIT, "world down", |m| match m {
                Message::World(w) if w.slug == b && !w.online => Some(()),
                _ => None,
            })?;
            let down = listed(&b)?;
            if down != none {
                return Err(format!("once its link is down: {down:?}"));
            }
            let lb = link_naming(
                format!("ws://{b}.example.org/ws"),
                format!("http://{b}.example.org/status"),
            )?;
            let plain = listed(&b)?;
            lb.close();
            la.close();
            if plain != none {
                return Err(format!("plain addresses to another machine: {plain:?}"));
            }
            Ok(())
        },
    );
    check(
        "registry.a_world_is_listed_under_the_game_its_heartbeat_names",
        &mut || {
            let key = &t.worlds[1].1;
            let game_of = || game_of(t, &b);
            let beat = |game: Option<Game>| report_game(t, 1, game);
            // Whether `b` is on the list `query` names. The lists are answered from a snapshot a
            // moment old, so a change shows once the next one is made.
            let listed = |query: &str| -> Result<bool, String> {
                let page = http::get(
                    &t.base,
                    &format!("/v1/servers?q={}&limit=100{query}", http::encode(&b)),
                )?
                .json()?;
                Ok(page["data"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|w| w["slug"] == b.as_str())))
            };
            let until = |query: &str, shown: bool| -> Result<(), String> {
                let give_up = Instant::now() + LISTS_SETTLE;
                while listed(query)? != shown {
                    if Instant::now() >= give_up {
                        return Err(format!(
                            "{b} is {}on the list ?{query} after {LISTS_SETTLE:?}",
                            if shown { "not " } else { "still " }
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Ok(())
            };
            let was = game_of()?;
            beat(Some(Game::Auberean))?;
            if game_of()? != Game::Auberean {
                return Err(format!("{b} is not auberean's once its heartbeat names it"));
            }
            until("&game=auberean", true)?;
            until("", false)?;
            until("&game=all", true)?;
            beat(None)?;
            if game_of()? != Game::Auberean {
                return Err("a heartbeat naming no game changed the world's".into());
            }
            let odd = http::post(
                &t.base,
                &heartbeat::path(&b),
                key,
                r#"{"state":"online","game":"no-such-game"}"#,
            )?;
            if odd.status != 400 {
                return Err(format!("a game the hub does not know: {}", odd.status));
            }
            beat(Some(Game::Dereth))?;
            until("&game=dereth", true)?;
            until("", true)?;
            until("&game=auberean", false)?;
            if was != Game::Dereth {
                beat(Some(was))?;
            }
            Ok(())
        },
    );
    check(
        "tell.crosses_games_as_between_worlds_of_one_game",
        &mut || {
            as_game(t, 1, Game::Auberean, || {
                // `b` links first, so that `a`'s welcome names it among the linked worlds.
                let mut lb = open_greeted(t, 1)?;
                let mut la =
                    Link::open(&t.base, &a, &t.worlds[0].1).map_err(|e| format!("{a}: {e:?}"))?;
                let welcome = la.greet()?;
                match &welcome {
                    Message::Welcome { worlds, .. } if worlds.iter().any(|w| w.slug == b) => {}
                    other => return Err(format!("{a}'s welcome does not name {b}: {other:?}")),
                }
                for (from, to, l_from, l_to, id) in [
                    (addr(&ann, &a), addr(&bob, &b), 0, 1, format!("xg{tg}")),
                    (addr(&bob, &b), addr(&ann, &a), 1, 0, format!("xh{tg}")),
                ] {
                    let links = [&mut la, &mut lb];
                    links[l_from].send(&Message::Tell {
                        id: id.clone(),
                        from: from.clone(),
                        to: to.clone(),
                        text: "across games".into(),
                        friend: false,
                    })?;
                    let (hub_id, got_from, text) =
                        links[l_to].expect(WAIT, "the tell", |m| match m {
                            Message::Tell { id, from, text, .. } => {
                                Some((id.clone(), from.clone(), text.clone()))
                            }
                            _ => None,
                        })?;
                    if !got_from.same(&from) || text != "across games" {
                        return Err(format!("forwarded as {got_from} {text:?}"));
                    }
                    links[l_to].send(&Message::TellResult {
                        id: hub_id,
                        outcome: Outcome::Delivered,
                        message: None,
                    })?;
                    let o = links[l_from].expect(WAIT, "the result", |m| result_of(m, &id))?;
                    if o != Outcome::Delivered {
                        return Err(format!("{from} to {to}: {o:?}"));
                    }
                }
                la.close();
                lb.close();
                Ok(())
            })
        },
    );
    check("presence.crosses_games", &mut || {
        as_game(t, 1, Game::Auberean, || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send(&Message::Watch {
                owner: addr(&ann, &a),
                target: addr(&bob, &b),
                on: true,
            })?;
            lb.expect(WAIT, "the watch", |m| match m {
                Message::Watch {
                    owner,
                    target,
                    on: true,
                } if owner.same(&addr(&ann, &a)) && target.same(&addr(&bob, &b)) => Some(()),
                _ => None,
            })?;
            lb.send(&Message::Presence {
                to: addr(&ann, &a),
                of: addr(&bob, &b),
                online: true,
            })?;
            la.expect(WAIT, "the presence", |m| match m {
                Message::Presence {
                    of, online: true, ..
                } if of.same(&addr(&bob, &b)) => Some(()),
                _ => None,
            })?;
            la.close();
            lb.close();
            Ok(())
        })
    });
    check("status.each_game_is_totalled_apart", &mut || {
        as_game(t, 1, Game::Auberean, || {
            // The totals and the lists are answered from a snapshot a moment old: read until one
            // snapshot shows `b` under `auberean`.
            let give_up = Instant::now() + LISTS_SETTLE;
            loop {
                let found = each_game_totalled(t);
                match found {
                    Ok(()) => return Ok(()),
                    Err(e) if Instant::now() >= give_up => return Err(e),
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        })
    });
    check(
        "tell.is_routed_and_answered_under_the_senders_id",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            let id = format!("t{tg}");
            la.send(&Message::Tell {
                id: id.clone(),
                from: addr(&ann, &a),
                to: addr(&bob, &b),
                text: "still playing?".into(),
                friend: true,
            })?;
            let (hub_id, from, text, friend) = lb.expect(WAIT, "the tell", |m| match m {
                Message::Tell {
                    id,
                    from,
                    text,
                    friend,
                    ..
                } => Some((id.clone(), from.clone(), text.clone(), *friend)),
                _ => None,
            })?;
            if from.to_string() != format!("{ann}@{a}") || text != "still playing?" || !friend {
                return Err(format!("forwarded as {from} {text:?} friend={friend}"));
            }
            if hub_id == id {
                return Err("forwarded under the sender's own id, not one of the hub's".into());
            }
            lb.send(&Message::TellResult {
                id: hub_id,
                outcome: Outcome::Delivered,
                message: None,
            })?;
            let o = la.expect(WAIT, "the result", |m| result_of(m, &id))?;
            la.close();
            lb.close();
            (o == Outcome::Delivered)
                .then_some(())
                .ok_or_else(|| format!("{o:?}"))
        },
    );
    check(
        "tell.a_world_cannot_send_as_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send(&Message::Tell {
                id: format!("s{tg}"),
                from: addr(&bob, &b),
                to: addr(&bob, &b),
                text: "spoofed".into(),
                friend: false,
            })?;
            let code = la.expect(WAIT, "error", |m| match m {
                Message::Error { code, .. } => Some(code.clone()),
                _ => None,
            })?;
            lb.quiet(Duration::from_secs(1), "spoofed tell", |m| {
                matches!(m, Message::Tell { .. })
            })?;
            la.close();
            lb.close();
            (code == "identity").then_some(()).ok_or(code)
        },
    );
    check(
        "tell.to_a_world_not_on_the_network_is_not_on_network",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut targets = vec![format!("nowhere{}", &tg[..tg.len().min(4)])];
            if let Some((off, _)) = &t.off {
                targets.push(off.clone());
            }
            for (i, w) in targets.iter().enumerate() {
                let id = format!("n{i}{tg}");
                la.send(&Message::Tell {
                    id: id.clone(),
                    from: addr(&ann, &a),
                    to: addr("Cid", w),
                    text: "hello".into(),
                    friend: false,
                })?;
                let o = la.expect(WAIT, "the result", |m| result_of(m, &id))?;
                if o != Outcome::NotOnNetwork {
                    return Err(format!("{w}: {o:?}"));
                }
            }
            la.close();
            Ok(())
        },
    );
    check("tell.a_resent_id_is_delivered_once", &mut || {
        let mut la = open_greeted(t, 0)?;
        let mut lb = open_greeted(t, 1)?;
        let m = Message::Tell {
            id: format!("d{tg}"),
            from: addr(&ann, &a),
            to: addr(&bob, &b),
            text: "once".into(),
            friend: false,
        };
        la.send(&m)?;
        la.send(&m)?;
        lb.expect(WAIT, "the tell", |m| {
            matches!(m, Message::Tell { .. }).then_some(())
        })?;
        lb.quiet(Duration::from_secs(1), "a second copy", |m| {
            matches!(m, Message::Tell { .. })
        })?;
        la.close();
        lb.close();
        Ok(())
    });
    check("tell.held_for_a_world_that_reconnects", &mut || {
        let mut la =
            Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1).map_err(|e| format!("{e:?}"))?;
        // b must be away first: an earlier check's link may still be closing.
        if let Message::Welcome { worlds, .. } = la.greet()? {
            if worlds.iter().any(|w| w.slug == b && w.online) {
                la.expect(WAIT, "b going down", |m| match m {
                    Message::World(w) if w.slug == b && !w.online => Some(()),
                    _ => None,
                })?;
            }
        }
        let id = format!("h{tg}");
        la.send(&Message::Tell {
            id: id.clone(),
            from: addr(&ann, &a),
            to: addr(&bob, &b),
            text: "are you back?".into(),
            friend: false,
        })?;
        la.quiet(
            Duration::from_millis(500),
            "an answer while b is away",
            |m| result_of(m, &id).is_some(),
        )?;
        let mut lb = open_greeted(t, 1)?;
        let hub_id = lb.expect(WAIT, "the held tell", |m| match m {
            Message::Tell { id, text, .. } if text == "are you back?" => Some(id.clone()),
            _ => None,
        })?;
        lb.send(&Message::TellResult {
            id: hub_id,
            outcome: Outcome::Delivered,
            message: None,
        })?;
        la.expect(WAIT, "the result", |m| result_of(m, &id))?;
        la.close();
        lb.close();
        Ok(())
    });
    check("limits.a_characters_tells_are_rate_limited", &mut || {
        let mut la =
            Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1).map_err(|e| format!("{e:?}"))?;
        let burst = match la.greet()? {
            Message::Welcome { limits, .. } => limits.tells_per_character.burst,
            other => return Err(format!("{other:?}")),
        };
        let mut lb = open_greeted(t, 1)?;
        let sender = format!("Rat{tg}");
        let mut limited_at = None;
        for i in 0..40u32 {
            let id = format!("r{i}{tg}");
            la.send(&Message::Tell {
                id: id.clone(),
                from: addr(&sender, &a),
                to: addr(&bob, &b),
                text: "spam".into(),
                friend: false,
            })?;
            // b answers every tell that reaches it while a waits, so a's answer comes from b or
            // from the hub, however the two links are scheduled.
            let until = Instant::now() + WAIT;
            let outcome = loop {
                if let Some(Message::Tell { id, .. }) = lb.recv(Duration::from_millis(10))? {
                    lb.send(&Message::TellResult {
                        id,
                        outcome: Outcome::Delivered,
                        message: None,
                    })?;
                }
                if let Some(m) = la.recv(Duration::from_millis(10))? {
                    if let Some(o) = result_of(&m, &id) {
                        break o;
                    }
                }
                if Instant::now() >= until {
                    return Err(format!("{a}: no result for tell {i} within {WAIT:?}"));
                }
            };
            if outcome == Outcome::RateLimited {
                limited_at = Some(i);
                break;
            }
        }
        la.close();
        lb.close();
        // A token may come back while the tells go, at the limit's own rate.
        #[allow(clippy::cast_precision_loss)]
        match limited_at {
            Some(i) if f64::from(i) >= burst && f64::from(i) <= burst + 2.0 => Ok(()),
            Some(i) => Err(format!(
                "limited at tell {i}, not near the burst of {burst}"
            )),
            None => Err("40 tells at once, none limited".into()),
        }
    });
    check("link.a_second_link_replaces_the_first", &mut || {
        let mut first = open_greeted(t, 0)?;
        let mut second = open_greeted(t, 0)?;
        if !first.closes_within(WAIT) {
            return Err("the first link stayed open".into());
        }
        if second.closes_within(Duration::from_millis(500)) {
            return Err("the second link closed too".into());
        }
        second.close();
        Ok(())
    });
    check(
        "link.a_binary_or_oversized_frame_closes_the_link",
        &mut || {
            let mut l = open_greeted(t, 0)?;
            l.send_binary(b"not text")?;
            if !l.closes_within(WAIT) {
                return Err("a binary frame left the link open".into());
            }
            let mut l = open_greeted(t, 0)?;
            let big = format!(
                "{{\"type\":\"status\",\"state\":\"online\",\"pad\":\"{}\"}}",
                "x".repeat(dereth_network_protocol::wire::MAX_MESSAGE_BYTES)
            );
            // The hub may close before it has read the whole frame.
            let _ = l.send_raw(&big);
            if !l.closes_within(WAIT) {
                return Err("a frame over the limit left the link open".into());
            }
            Ok(())
        },
    );
    check(
        "identity.a_world_cannot_watch_say_or_ask_as_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            lb.send(&Message::RoomJoin {
                room: "global".into(),
                on: true,
            })?;
            la.send(&Message::RoomJoin {
                room: "global".into(),
                on: true,
            })?;
            let spoofed = addr(&bob, &b);
            let sends = [
                Message::Watch {
                    owner: spoofed.clone(),
                    target: addr(&bob, &b),
                    on: true,
                },
                Message::RoomSay {
                    id: format!("is{tg}"),
                    room: "global".into(),
                    from: spoofed.clone(),
                    text: "spoofed".into(),
                    via: None,
                },
                Message::Channel {
                    id: format!("ic{tg}"),
                    op: ChannelOp::Create,
                    channel: format!("s{}", &tg[..tg.len().min(16)]),
                    by: spoofed,
                    who: None,
                },
            ];
            for m in &sends {
                la.send(m)?;
                la.expect(WAIT, "an identity error", |r| {
                    matches!(r, Message::Error { code, .. } if code == "identity").then_some(())
                })?;
            }
            lb.quiet(Duration::from_millis(500), "a spoofed message", |m| {
                matches!(m, Message::Watch { .. } | Message::RoomLine { .. })
            })?;
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "presence.watches_and_presence_go_between_the_named_worlds",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            la.send(&Message::Watch {
                owner: addr(&ann, &a),
                target: addr(&bob, &b),
                on: true,
            })?;
            lb.expect(WAIT, "the watch", |m| {
                matches!(m, Message::Watch { .. }).then_some(())
            })?;
            lb.send(&Message::Presence {
                to: addr(&ann, &a),
                of: addr(&bob, &b),
                online: true,
            })?;
            la.expect(WAIT, "the presence", |m| {
                matches!(m, Message::Presence { online: true, .. }).then_some(())
            })?;
            // a may not speak for b's characters.
            la.send(&Message::Presence {
                to: addr(&bob, &b),
                of: addr(&bob, &b),
                online: true,
            })?;
            la.expect(WAIT, "an identity error", |m| {
                matches!(m, Message::Error { code, .. } if code == "identity").then_some(())
            })?;
            lb.quiet(Duration::from_millis(500), "spoofed presence", |m| {
                matches!(m, Message::Presence { .. })
            })?;
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "room.a_line_reaches_the_other_worlds_carrying_the_room",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            for l in [&mut la, &mut lb] {
                l.send(&Message::RoomJoin {
                    room: "global".into(),
                    on: true,
                })?;
            }
            let mut lc = if t.worlds.len() > 2 {
                Some(open_greeted(t, 2)?)
            } else {
                None
            };
            std::thread::sleep(Duration::from_millis(200));
            let id = format!("e{tg}");
            la.send(&Message::RoomSay {
                id: id.clone(),
                room: "global".into(),
                from: addr(&ann, &a),
                text: "dance at 8".into(),
                via: None,
            })?;
            lb.expect(WAIT, "the room line", |m| match m {
                Message::RoomLine { from, text, .. }
                    if text == "dance at 8" && from.world() == a =>
                {
                    Some(())
                }
                _ => None,
            })?;
            // Its own line back is a failure whether it comes before the result or after it.
            let mut echoed = None;
            let o = la.expect(WAIT, "the room result", |m| match m {
                Message::RoomResult { id: i, outcome } if *i == id => Some(*outcome),
                Message::RoomLine { .. } => {
                    echoed.get_or_insert_with(|| format!("{m:?}"));
                    None
                }
                _ => None,
            })?;
            if let Some(e) = echoed {
                return Err(format!("{a}: its own line back: {e}"));
            }
            if o != Outcome::Ok {
                return Err(format!("{o:?}"));
            }
            la.quiet(Duration::from_millis(500), "its own line back", |m| {
                matches!(m, Message::RoomLine { .. })
            })?;
            if let Some(lc) = lc.as_mut() {
                lc.quiet(
                    Duration::from_millis(500),
                    "a line for a room it does not carry",
                    |m| matches!(m, Message::RoomLine { .. }),
                )?;
                let id = format!("f{tg}");
                lc.send(&Message::RoomSay {
                    id: id.clone(),
                    room: "global".into(),
                    from: addr("Cid", &t.worlds[2].0),
                    text: "not carried".into(),
                    via: None,
                })?;
                let o = lc.expect(WAIT, "the room result", |m| match m {
                    Message::RoomResult { id: i, outcome } if *i == id => Some(*outcome),
                    _ => None,
                })?;
                if o != Outcome::NotMember {
                    return Err(format!("a world not carrying the room: {o:?}"));
                }
            }
            la.close();
            lb.close();
            if let Some(lc) = lc {
                lc.close();
            }
            Ok(())
        },
    );
    check(
        "channel.joined_by_invitation_and_its_lines_reach_the_other_members",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let mut lb = open_greeted(t, 1)?;
            let channel = format!("c{}", &tg[..tg.len().min(16)]);
            let req = |l: &mut Link,
                       n: &str,
                       op: ChannelOp,
                       by: &Address,
                       who: Option<Address>|
             -> Result<ChannelOutcome, String> {
                let id = format!("{n}{tg}");
                l.send(&Message::Channel {
                    id: id.clone(),
                    op,
                    channel: channel.clone(),
                    by: by.clone(),
                    who,
                })?;
                l.expect(WAIT, "the channel result", |m| match m {
                    Message::ChannelResult { id: i, outcome, .. } if *i == id => Some(*outcome),
                    _ => None,
                })
            };
            let (x, y) = (addr(&ann, &a), addr(&bob, &b));
            if req(&mut lb, "cj", ChannelOp::Join, &y, None)? != ChannelOutcome::NoChannel {
                return Err("joined a channel that does not exist".into());
            }
            if req(&mut la, "cc", ChannelOp::Create, &x, None)? != ChannelOutcome::Ok {
                return Err("could not create".into());
            }
            if req(&mut lb, "cn", ChannelOp::Join, &y, None)? != ChannelOutcome::NotInvited {
                return Err("joined uninvited".into());
            }
            if req(&mut lb, "cx", ChannelOp::Invite, &y, Some(y.clone()))?
                != ChannelOutcome::NotMember
            {
                return Err("a non-member invited".into());
            }
            let outsider = format!("co{tg}");
            lb.send(&Message::Tell {
                id: outsider.clone(),
                from: y.clone(),
                to: addr(&channel, "channel"),
                text: "let me in".into(),
                friend: false,
            })?;
            if lb.expect(WAIT, "the result", |m| result_of(m, &outsider))? != Outcome::NotMember {
                return Err("a non-member's channel tell was not refused not_member".into());
            }
            if req(&mut la, "ci", ChannelOp::Invite, &x, Some(y.clone()))? != ChannelOutcome::Ok {
                return Err("could not invite".into());
            }
            lb.expect(WAIT, "the invitation", |m| {
                matches!(m, Message::ChannelInvite { .. }).then_some(())
            })?;
            if req(&mut lb, "cy", ChannelOp::Join, &y, None)? != ChannelOutcome::Ok {
                return Err("could not join".into());
            }
            let id = format!("cl{tg}");
            lb.send(&Message::Tell {
                id: id.clone(),
                from: y.clone(),
                to: addr(&channel, "channel"),
                text: "anyone around?".into(),
                friend: false,
            })?;
            la.expect(WAIT, "the channel line", |m| match m {
                Message::ChannelLine { to, from, text, .. }
                    if to.same(&x) && from.same(&y) && text == "anyone around?" =>
                {
                    Some(())
                }
                _ => None,
            })?;
            if lb.expect(WAIT, "the result", |m| result_of(m, &id))? != Outcome::Delivered {
                return Err("the channel tell was not delivered".into());
            }
            req(&mut lb, "cl1", ChannelOp::Leave, &y, None)?;
            req(&mut la, "cl2", ChannelOp::Leave, &x, None)?;
            if req(&mut lb, "cz", ChannelOp::Join, &y, None)? != ChannelOutcome::NoChannel {
                return Err("the channel outlived its last member".into());
            }
            la.close();
            lb.close();
            Ok(())
        },
    );
    check(
        "person.a_world_cannot_ask_for_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            for m in [
                Message::Person {
                    id: format!("pi{tg}"),
                    op: PersonOp::Code,
                    who: addr(&bob, &b),
                    target: None,
                    targets: Vec::new(),
                    shown: None,
                },
                Message::PersonWatch {
                    who: addr(&bob, &b),
                    on: true,
                },
            ] {
                la.send(&m)?;
                let code = la.expect(WAIT, "an identity error", |m| match m {
                    Message::Error { code, .. } => Some(code.clone()),
                    Message::PersonResult { .. } | Message::PersonFriends { .. } => {
                        Some(format!("an answer: {m:?}"))
                    }
                    _ => None,
                })?;
                if code != "identity" {
                    return Err(code);
                }
            }
            la.close();
            Ok(())
        },
    );
    check(
        "person.a_character_nobody_linked_has_no_person",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let who = addr(&format!("Nobody{tg}"), &a);
            la.send(&Message::PersonWatch {
                who: who.clone(),
                on: true,
            })?;
            let view = la.expect(WAIT, "the view", |m| match m {
                Message::PersonFriends {
                    to,
                    linked,
                    persons,
                    ..
                } if to.same(&who) => Some((*linked, persons.len())),
                _ => None,
            })?;
            if view != (false, 0) {
                return Err(format!("its view: {view:?}"));
            }
            let asks = [
                (
                    PersonOp::Characters,
                    Some(addr(&bob, &b)),
                    Vec::new(),
                    None,
                    PersonOutcome::Ok,
                ),
                (
                    PersonOp::Befriend,
                    Some(addr(&bob, &b)),
                    Vec::new(),
                    None,
                    PersonOutcome::NotLinked,
                ),
                (
                    PersonOp::Carry,
                    None,
                    vec![addr(&bob, &b)],
                    None,
                    PersonOutcome::NotLinked,
                ),
                (
                    PersonOp::Alts,
                    None,
                    Vec::new(),
                    Some(true),
                    PersonOutcome::NotLinked,
                ),
            ];
            for (i, (op, target, targets, shown, want)) in asks.into_iter().enumerate() {
                let id = format!("pn{tg}{i}");
                la.send(&Message::Person {
                    id: id.clone(),
                    op,
                    who: who.clone(),
                    target,
                    targets,
                    shown,
                })?;
                let (outcome, characters) = la.expect(WAIT, "the answer", |m| match m {
                    Message::PersonResult {
                        id: i,
                        outcome,
                        characters,
                        ..
                    } if *i == id => Some((*outcome, characters.len())),
                    _ => None,
                })?;
                if outcome != want || characters != 0 {
                    return Err(format!("{op:?}: {outcome:?} naming {characters}"));
                }
            }
            la.close();
            Ok(())
        },
    );
    check(
        "person.a_link_code_is_well_formed_or_refused_unavailable",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let id = format!("pc{tg}");
            la.send(&Message::Person {
                id: id.clone(),
                op: PersonOp::Code,
                who: addr(&ann, &a),
                target: None,
                targets: Vec::new(),
                shown: None,
            })?;
            let answer = la.expect(WAIT, "the answer", |m| match m {
                Message::PersonResult { id: i, .. } if *i == id => Some(m.clone()),
                _ => None,
            })?;
            la.close();
            match answer {
                Message::PersonResult {
                    outcome: PersonOutcome::Unavailable,
                    code: None,
                    ..
                } => Ok(()),
                Message::PersonResult {
                    outcome: PersonOutcome::Ok,
                    code: Some(code),
                    expires_secs: Some(secs),
                    url: Some(_),
                    ..
                } if is_link_code(&code) && (1..=600).contains(&secs) => Ok(()),
                other => Err(format!("{other:?}")),
            }
        },
    );
    check(
        "listing.a_world_cannot_list_another_worlds_character",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            la.send_raw(&listing(&format!("li{tg}"), &addr(&bob, &b), true).to_json())?;
            let until = Instant::now() + WAIT;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match la.recv_frame(left)? {
                    Some(Frame::Link(Message::Error { code, .. })) if code == "identity" => break,
                    Some(Frame::Link(Message::Error { code, .. })) => return Err(code),
                    Some(Frame::Directory(m)) => return Err(format!("an answer: {m:?}")),
                    Some(Frame::Link(_)) => {}
                    None => return Err("no identity error".into()),
                }
            }
            la.close();
            Ok(())
        },
    );
    check(
        "listing.a_listing_is_answered_and_taking_it_out_is_ok",
        &mut || {
            let mut la = open_greeted(t, 0)?;
            let who = addr(&format!("Lis{tg}"), &a);
            let answer = |la: &mut Link, id: String, on: bool| {
                la.send_raw(&listing(&id, &who, on).to_json())?;
                la.expect_directory(WAIT, "the listing's answer", |m| match m {
                    DirectoryMessage::ListingResult {
                        id: i,
                        outcome,
                        url,
                        ..
                    } if *i == id => Some((*outcome, url.is_some())),
                    _ => None,
                })
            };
            let on = answer(&mut la, format!("lo{tg}"), true)?;
            let off = answer(&mut la, format!("lf{tg}"), false)?;
            la.close();
            match (on, off) {
                ((ListingOutcome::Ok, true), (ListingOutcome::Ok, _))
                | ((ListingOutcome::Unavailable, _), (ListingOutcome::Unavailable, _)) => Ok(()),
                other => Err(format!("{other:?}")),
            }
        },
    );
    if t.slow {
        check(
            "tell.an_unanswered_tell_is_answered_unavailable",
            &mut || {
                let mut la = open_greeted(t, 0)?;
                let mut lb = open_greeted(t, 1)?;
                let id = format!("x{tg}");
                la.send(&Message::Tell {
                    id: id.clone(),
                    from: addr(&ann, &a),
                    to: addr(&bob, &b),
                    text: "never answered".into(),
                    friend: false,
                })?;
                lb.expect(WAIT, "the tell", |m| {
                    matches!(m, Message::Tell { .. }).then_some(())
                })?;
                let o = la.expect(Duration::from_secs(45), "the hub's answer", |m| {
                    result_of(m, &id)
                })?;
                la.close();
                lb.close();
                (o == Outcome::Unavailable)
                    .then_some(())
                    .ok_or_else(|| format!("{o:?}"))
            },
        );
        check("tell.a_held_tell_lapses_unavailable", &mut || {
            let mut la = Link::open(&t.base, &t.worlds[0].0, &t.worlds[0].1)
                .map_err(|e| format!("{e:?}"))?;
            if let Message::Welcome { worlds, .. } = la.greet()? {
                if worlds.iter().any(|w| w.slug == b && w.online) {
                    la.expect(WAIT, "b going down", |m| match m {
                        Message::World(w) if w.slug == b && !w.online => Some(()),
                        _ => None,
                    })?;
                }
            }
            let id = format!("hx{tg}");
            la.send(&Message::Tell {
                id: id.clone(),
                from: addr(&ann, &a),
                to: addr(&bob, &b),
                text: "nobody comes back".into(),
                friend: false,
            })?;
            let o = la.expect(Duration::from_secs(75), "the hub's answer", |m| {
                result_of(m, &id)
            })?;
            la.close();
            (o == Outcome::Unavailable)
                .then_some(())
                .ok_or_else(|| format!("{o:?}"))
        });
    }
    out.extend(directory::checks(t, &tg));
    out
}
