//! A made-up client image that holds everything the hook table names, built from the table
//! itself; a fake client the hooks reach as they reach the real one, and a fake graphics device
//! behind the client's screen; and the recorded sessions replayed into the hooks.

use std::collections::BTreeMap;
use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_plugin_host_retail::draw::{d3d, Device, Saved, Texture, TextureDesc, Vertex};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_player_moved, on_sent, Client, Hooks,
};
use dereth_plugin_host_retail::table::{Kind, Table};
use dereth_plugin_host_retail::ui::{on_event, Event, Routed};
use serde_json::Value;

/// Where the headers' resource directory goes, inside the headers' page.
const RESOURCES: usize = 0x400;
/// Where the version record goes.
const VERSION_RECORD: usize = 0x500;
/// Where the PE header goes.
const PE: usize = 0x80;

fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// The plugins the tests run in the host, from `tests/plugins`: one that says hello when it loads
/// and answers `/hello`, and a window of its own over the client, with the character, the time and
/// a button.
pub fn fixtures() -> Vec<Package> {
    ["hello", "window"]
        .into_iter()
        .map(|name| {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("plugins")
                .join(name);
            dereth_plugin_host_retail::host::package_in(&dir).expect(name)
        })
        .collect()
}

/// The hooks for a client checked against `table`, with the test socket at `endpoint` when one is
/// given, running the tests' plugins ([`fixtures`]).
pub fn hooks(table: &Table, endpoint: Option<&std::path::Path>) -> Result<Hooks, String> {
    Hooks::with_packages(table, endpoint, fixtures())
}

/// An image of the table's client: its headers (image base, link stamp, size and a version
/// resource of its file version), every entry's signature at its address (open bytes left 0, but
/// for a patch's own, which hold the client's), every read's anchor naming its address, and every
/// anchored value named at its anchor.
#[must_use]
pub fn image(table: &Table) -> Vec<u8> {
    let c = &table.client;
    let mut b = vec![0u8; c.image_size as usize];
    b[..2].copy_from_slice(b"MZ");
    put_u32(&mut b, 0x3C, u32::try_from(PE).unwrap());
    b[PE..PE + 4].copy_from_slice(b"PE\0\0");
    put_u16(&mut b, PE + 4, 0x14C);
    put_u32(&mut b, PE + 8, c.link_stamp);
    put_u16(&mut b, PE + 20, 224);
    let opt = PE + 24;
    put_u16(&mut b, opt, 0x10B);
    put_u32(&mut b, opt + 28, c.image_base);
    put_u32(&mut b, opt + 56, c.image_size);
    put_u32(&mut b, opt + 96 + 2 * 8, u32::try_from(RESOURCES).unwrap());
    put_u32(&mut b, opt + 96 + 2 * 8 + 4, 0x100);
    // The resource tree: type 16 (version), then one name, then one language, then the data.
    let dir = |b: &mut Vec<u8>, at: usize, id: u32, to: u32| {
        put_u16(b, at + 14, 1);
        put_u32(b, at + 16, id);
        put_u32(b, at + 20, to);
    };
    dir(&mut b, RESOURCES, 16, 0x8000_0000 | 0x18);
    dir(&mut b, RESOURCES + 0x18, 1, 0x8000_0000 | 0x30);
    dir(&mut b, RESOURCES + 0x30, 0x409, 0x48);
    put_u32(
        &mut b,
        RESOURCES + 0x48,
        u32::try_from(VERSION_RECORD).unwrap(),
    );
    put_u32(&mut b, RESOURCES + 0x48 + 4, 0x80);
    let fixed = VERSION_RECORD + 40;
    put_u32(&mut b, fixed, 0xFEEF_04BD);
    let v = c.version;
    put_u32(&mut b, fixed + 8, u32::from(v[0]) << 16 | u32::from(v[1]));
    put_u32(&mut b, fixed + 12, u32::from(v[2]) << 16 | u32::from(v[3]));
    for e in &table.entries {
        let place = |b: &mut Vec<u8>, at: u32, sig: &[Option<u8>]| {
            let o = (at - c.image_base) as usize;
            for (k, s) in sig.iter().enumerate() {
                if let Some(s) = s {
                    b[o + k] = *s;
                }
            }
        };
        place(&mut b, e.address, &e.signature);
        // A patch's site holds the client's own bytes, which its signature leaves open.
        if let (Some(p), Kind::Patch) = (&e.patch, e.kind) {
            let own: Vec<Option<u8>> = p.from.iter().copied().map(Some).collect();
            place(&mut b, e.address + p.at, &own);
        }
        // Each place of a patch set holds one of its shape, with the client's own byte.
        if e.kind == Kind::PatchSet {
            for &site in &e.sites {
                place(&mut b, site, &shape_at_site());
            }
        }
        if let Some(a) = &e.anchor {
            place(&mut b, a.address, &a.signature);
            put_u32(
                &mut b,
                (a.address - c.image_base + a.operand) as usize,
                e.address,
            );
        }
        // Each anchored value named where its anchor says.
        for (name, a) in &e.value_anchors {
            place(&mut b, a.address, &a.signature);
            put_u32(
                &mut b,
                (a.address - c.image_base + a.operand) as usize,
                e.value(name).expect("an anchored value"),
            );
        }
    }
    b
}

/// The client's padding to four bytes by a signed remainder, as its code has it at each place of
/// the large-address fix: the mask of the address in a register (here the second), the fix-up of a
/// negative remainder skipped for a positive one, and the jump past the padding when it is zero.
#[must_use]
pub fn shape_at_site() -> Vec<Option<u8>> {
    [
        0x81, 0xE1, 0x03, 0x00, 0x00, 0x80, // the mask, its sign bit kept
        0x79, 0x05, // skip the fix-up
        0x49, 0x83, 0xC9, 0xFC, 0x41, // the fix-up of a negative remainder
        0x74, 0x1B, // past the padding when it is zero
    ]
    .into_iter()
    .map(Some)
    .collect()
}

/// A client the hooks reach as they reach the real one: it shows a screen, shows chat lines once
/// its chat exists, and says a line through the hooks' typed-line body first, as the client's own
/// path for a line from the chat bar does.
#[derive(Debug)]
pub struct Fake<'a> {
    pub hooks: &'a Mutex<Option<Hooks>>,
    pub screen: Option<u32>,
    /// The chat window: what was shown in it.
    pub chat: Vec<String>,
    /// Lines the client went on to act on itself (no plugin claimed them).
    pub to_client: Vec<String>,
    /// The characters entered, in order.
    pub entered: Vec<u32>,
    /// Each log-off, and whether it quit.
    pub left: Vec<bool>,
    /// The client's last game-action number taken.
    pub number: u32,
    /// The game actions its sender took, whole, in order.
    pub actions: Vec<Vec<u8>>,
    /// Its sender refuses every action while this is set.
    pub refuse: bool,
    /// The questions put to the character taken back through its own way (kind, number), in
    /// order; its way to was not found while `no_take_back` is set.
    pub taken_back: Vec<(u32, u32)>,
    pub no_take_back: bool,
    /// The question the fellowship panel keeps its invitation's box for, where a test says: a
    /// take-back of a fellowship invitation closes the box only while it is that question's, as
    /// the client's does; with none, every take-back is taken.
    pub fellowship_box_for: Option<u32>,
    /// The time its frames are at, on the frame clock.
    pub time: f64,
    /// The object it has selected; zero for none.
    pub selection: u32,
    /// The objects selected, used and examined through its own paths, in order.
    pub selects: Vec<u32>,
    pub uses: Vec<u32>,
    pub examined: Vec<u32>,
    /// Its split slider: the count, and the selected stack's size.
    pub slider: (u32, u32),
    /// The mouse messages posted to its game window, each with the left button's state after it;
    /// a message it refuses to post, by its place across.
    pub posted: Vec<(dereth_plugin_host_retail::posted::Posted, bool)>,
    pub refuse_post_at: Option<f32>,
    /// Whether its game window has the pointer's capture.
    pub captures: Option<bool>,
    /// What its pack's grid shows.
    pub pack: Option<Vec<dereth_plugin_host_retail::hooks::PackSlot>>,
    /// Whether it carries a drag, and the drag's icon.
    pub drag: Option<(bool, usize)>,
    /// The lines its main chat's bar keeps to bring back, or why they were not found.
    pub history: Result<dereth_plugin_host_retail::hooks::ChatBar, String>,
    /// The items put in containers (item, container, slot), dropped and merged (from, to), the
    /// vendor closes and the panels shown or hidden, through its own paths, in order.
    pub puts: Vec<(u32, u32, u32)>,
    pub drops: Vec<u32>,
    pub merges: Vec<(u32, u32)>,
    pub vendor_closes: usize,
    pub panels: Vec<(u32, bool)>,
    /// The vendor it has open; zero for none.
    pub open_vendor: u32,
    /// The stances set, the attacks (height, power), the stops and the spells cast, through its
    /// own paths, in order.
    pub stances: Vec<u32>,
    pub attacks: Vec<(u32, f32)>,
    pub stops: usize,
    pub casts: Vec<u32>,
    /// Its stance; none when it can't be read.
    pub stance: Option<u32>,
    /// The player's place as it simulates it, and its run lock.
    pub body: Option<dereth_client_sdk::primitives::Position>,
    pub autorun: bool,
    /// The physics states of the bodies it simulates, by object: those it holds a body for.
    pub body_states: std::collections::BTreeMap<u32, u32>,
    /// Its own movement asked of it, in order: turns to a heading, headings set, run locks,
    /// motions (pressed or let go), and jumps (`charge`, `leap`, `put down`).
    pub turns: Vec<f32>,
    pub headings: Vec<f32>,
    pub run_locks: Vec<bool>,
    pub motions: Vec<(u32, bool)>,
    pub jumps: Vec<&'static str>,
    /// Turn in place over time, as the client does, rather than at once: the heading a turn is
    /// making for, which the test's frames (or [`Fake::walk`], at [`TURN_IN_PLACE`]) turn the body
    /// toward. As in the client, a movement control pressed (a movement key's motion, the walk key,
    /// the jump's charge) or the run lock set on ends such a turn where it is, and a heading set
    /// at once ends it there.
    pub gradual_turns: bool,
    pub turn_target: Option<f32>,
    /// The character's options as it keeps them (two words of bits), none while it has no
    /// character; and the options set through its own setter, by number, in order.
    pub options: Option<(u32, u32)>,
    pub options_set: Vec<(u32, bool)>,
    /// Its setter ignores what it is asked while this is set.
    pub options_refused: bool,
    /// The movement controls held down (their motions), and the walk key.
    pub held: std::collections::BTreeSet<u32>,
    pub walking: bool,
    /// The walk key pressed or let go, in order.
    pub walks: Vec<bool>,
    /// The camera's controls worked, by number, pressed or let go, in order.
    pub cameras: Vec<(u32, bool)>,
    /// The administrator's commands it sent on, in order.
    pub commands: Vec<String>,
    /// When a jump began charging, on its frame clock, and whether it began standing still (a
    /// standing long jump, which holds the character where it is until it leaps).
    pub charged: Option<f64>,
    pub standing_leap: bool,
    /// A leap asked for, how hard and when: the character leaves the ground at the client's next
    /// update of its world, a thirtieth of a second on at the soonest.
    pub leap: Option<(f32, f64)>,
    /// A leap in the air: its bearing, its speed across the ground, its speed upward, and the
    /// seconds it has flown, from the height it left.
    pub flight: Option<(f32, f32, f32, f32, f32)>,
    /// Until when (on its frame clock) it is in portal space after the server sent the character
    /// elsewhere, and the teleports so far.
    pub portal_until: Option<f64>,
    pub teleports: u16,
    /// The actions its handler of the movement keys took, each pressed or let go, in order.
    pub keys: Vec<(u32, bool)>,
    /// Its own movement calls reach its handler of the movement keys too, as the player's keys
    /// do, and how many have: the retail client's never do (they are the movement beneath that
    /// handler), but the host's must not count as the player's even were they to.
    pub moves_through_keys: bool,
    pub through_keys: usize,
    /// The game's clock as the client keeps it, where there is one.
    pub game_time: Option<f64>,
    /// The game's clock at the player's last input, as the client keeps it, where there is one,
    /// and each time the host set it.
    pub last_input: Option<f64>,
    pub touched: Vec<f64>,
    /// How many dialogs it has on screen, and whether its fellowship invitation's box is up,
    /// where those can be read.
    pub dialogs: Option<u32>,
    pub fellowship_box: Option<bool>,
    /// The client was ended, and how often it was asked to end.
    pub ended: bool,
    pub ends: u32,
    /// The client's window, where there is one.
    pub window: Option<dereth_plugin_host_retail::hooks::WindowSeen>,
    /// Its display's size and its 3D view's box, where they can be read.
    pub view: Option<dereth_plugin_host_retail::viewfit::Seen>,
    /// The boxes the 3D view was put at through its own resizing and moving, in order; each one
    /// taken, as the client's own does.
    pub fitted: Vec<dereth_plugin_host_retail::viewfit::ViewBox>,
    /// How many times the host looked at the 3D view.
    pub view_looks: std::cell::Cell<usize>,
    /// The display's sizes asked for, in order; none for the player's own.
    pub displays: Vec<Option<(u32, u32)>>,
    /// How many times it was crashed on purpose.
    pub crashes: usize,
    /// Its key map, where it has one the host found.
    pub keymap: Option<FakeKeys>,
    /// Its sound, where it has one the host found.
    pub sound: Option<FakeSound>,
}

impl<'a> Fake<'a> {
    pub fn new(hooks: &'a Mutex<Option<Hooks>>) -> Self {
        Self {
            hooks,
            screen: None,
            chat: Vec::new(),
            to_client: Vec::new(),
            entered: Vec::new(),
            left: Vec::new(),
            number: 0,
            actions: Vec::new(),
            refuse: false,
            taken_back: Vec::new(),
            no_take_back: false,
            fellowship_box_for: None,
            time: 0.0,
            selection: 0,
            selects: Vec::new(),
            uses: Vec::new(),
            examined: Vec::new(),
            slider: (1, 1),
            posted: Vec::new(),
            refuse_post_at: None,
            captures: Some(false),
            pack: None,
            drag: Some((false, 0)),
            history: Err("the interface has no elements yet".to_owned()),
            puts: Vec::new(),
            drops: Vec::new(),
            merges: Vec::new(),
            vendor_closes: 0,
            panels: Vec::new(),
            open_vendor: 0,
            stances: Vec::new(),
            attacks: Vec::new(),
            stops: 0,
            casts: Vec::new(),
            stance: None,
            body: None,
            autorun: false,
            body_states: std::collections::BTreeMap::new(),
            turns: Vec::new(),
            headings: Vec::new(),
            run_locks: Vec::new(),
            motions: Vec::new(),
            jumps: Vec::new(),
            gradual_turns: false,
            turn_target: None,
            options: None,
            options_set: Vec::new(),
            options_refused: false,
            held: std::collections::BTreeSet::new(),
            walking: false,
            walks: Vec::new(),
            cameras: Vec::new(),
            commands: Vec::new(),
            charged: None,
            standing_leap: false,
            leap: None,
            flight: None,
            portal_until: None,
            teleports: 0,
            keys: Vec::new(),
            moves_through_keys: false,
            through_keys: 0,
            game_time: None,
            last_input: None,
            touched: Vec::new(),
            dialogs: None,
            fellowship_box: None,
            ended: false,
            ends: 0,
            window: None,
            view: None,
            fitted: Vec::new(),
            view_looks: std::cell::Cell::new(0),
            displays: Vec::new(),
            crashes: 0,
            keymap: None,
            sound: None,
        }
    }
}

/// The device number the fake client gives its keyboard, in the low byte of each of its keys.
pub const KEYBOARD: u32 = 1;

/// A client's key map as the hooks reach it: its input maps' bindings, which maps share keys,
/// who has every key and button, and its key page.
#[derive(Debug, Default)]
pub struct FakeKeys {
    /// Each input map's bindings, in order: the key and its action.
    pub maps: std::collections::BTreeMap<u32, Vec<(dereth_plugin_host_retail::keys::Control, u32)>>,
    /// The maps that share keys with each (itself among them).
    pub sharing: std::collections::BTreeMap<u32, Vec<u32>>,
    pub catcher: Option<dereth_plugin_host_retail::keys::Catcher>,
    /// Its key page is on the screen.
    pub page: bool,
    /// The player is typing into one of its lines.
    pub typing: bool,
    /// The keys its key page's rows were told changed, in order.
    pub refreshed: Vec<dereth_plugin_host_retail::keys::Control>,
    /// The host's handler set (true) and taken back (false), in order.
    pub catches: Vec<bool>,
    /// The keys held down on its keyboard, as it makes its keys: each with the keys held as it
    /// went down.
    pub down: std::collections::BTreeMap<u32, u32>,
    /// The keys its key path handed to the game's key maps, each pressed or let go.
    pub to_game: Vec<(u32, bool)>,
}

impl FakeKeys {
    /// The key at `offset` on the keyboard, with `meta` held, as its key page binds it.
    #[must_use]
    pub fn key(offset: u32, meta: u32) -> dereth_plugin_host_retail::keys::Control {
        dereth_plugin_host_retail::keys::Control {
            key: offset << 16 | KEYBOARD,
            meta,
            activation: dereth_plugin_host_retail::keys::CLICK,
        }
    }

    /// The keys `action` has in `map`.
    #[must_use]
    pub fn of(&self, action: u32, map: u32) -> Vec<dereth_plugin_host_retail::keys::Control> {
        self.maps
            .get(&map)
            .map(|b| {
                b.iter()
                    .filter(|(_, a)| *a == action)
                    .map(|(k, _)| *k)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn sharing_of(&self, map: u32) -> Vec<u32> {
        self.sharing.get(&map).cloned().unwrap_or_else(|| vec![map])
    }

    /// The name its key page gives a key: the held keys, then the key's own.
    #[must_use]
    pub fn name(key: dereth_plugin_host_retail::keys::Control) -> String {
        use dereth_plugin_host_retail::keys::{ALT, CTRL, SHIFT};
        let own = match key.offset() {
            0x01 => "Esc".to_owned(),
            0x02..=0x0A => (key.offset() - 1).to_string(),
            0x0B => "0".to_owned(),
            0x10 => "Q".to_owned(),
            0x11 => "W".to_owned(),
            0x12 => "E".to_owned(),
            0x3B..=0x44 => format!("F{}", key.offset() - 0x3A),
            n => format!("Key{n:02X}"),
        };
        let mut name = String::new();
        for (bit, word) in [(CTRL, "Ctrl"), (SHIFT, "Shift"), (ALT, "Alt")] {
            if key.meta & bit != 0 {
                name.push_str(word);
                name.push('+');
            }
        }
        name + &own
    }
}

impl dereth_plugin_host_retail::keys::KeyMap for FakeKeys {
    fn keys_of(
        &mut self,
        action: u32,
        map: u32,
    ) -> Option<Vec<dereth_plugin_host_retail::keys::Control>> {
        Some(self.of(action, map))
    }

    fn key_name(&mut self, key: dereth_plugin_host_retail::keys::Control) -> Option<String> {
        Some(Self::name(key))
    }

    fn clashes(
        &mut self,
        key: dereth_plugin_host_retail::keys::Control,
        map: u32,
    ) -> Vec<(dereth_plugin_host_retail::keys::Control, u32)> {
        self.maps
            .get(&map)
            .map(|b| b.iter().filter(|(k, _)| k.clashes(&key)).copied().collect())
            .unwrap_or_default()
    }

    fn bind(
        &mut self,
        key: dereth_plugin_host_retail::keys::Control,
        action: u32,
        map: u32,
    ) -> bool {
        // Refused while the key is bound in another map sharing keys with this one, as the
        // client's own refuses it.
        let elsewhere = self
            .sharing_of(map)
            .into_iter()
            .filter(|m| *m != map)
            .any(|m| {
                self.maps
                    .get(&m)
                    .is_some_and(|b| b.iter().any(|(k, _)| k.clashes(&key)))
            });
        if elsewhere {
            return false;
        }
        self.maps.entry(map).or_default().push((key, action));
        true
    }

    fn unbind(&mut self, key: dereth_plugin_host_retail::keys::Control, map: u32) {
        if let Some(b) = self.maps.get_mut(&map) {
            if let Some(i) = b.iter().position(|(k, _)| k.clashes(&key)) {
                b.remove(i);
            }
        }
    }

    fn refreshed(&mut self, key: dereth_plugin_host_retail::keys::Control) {
        self.refreshed.push(key);
    }

    fn catch_keys(&mut self, on: bool) -> bool {
        use dereth_plugin_host_retail::keys::Catcher;
        self.catches.push(on);
        let now = self.catcher.unwrap_or(Catcher::Nobody);
        if on {
            if now == Catcher::Other {
                return false;
            }
            self.catcher = Some(Catcher::Host);
            true
        } else {
            if now == Catcher::Host {
                self.catcher = Some(Catcher::Nobody);
            }
            false
        }
    }

    fn catcher(&mut self) -> dereth_plugin_host_retail::keys::Catcher {
        self.catcher
            .unwrap_or(dereth_plugin_host_retail::keys::Catcher::Nobody)
    }

    fn key_page_shown(&mut self) -> Option<bool> {
        Some(self.page)
    }

    fn typing(&mut self) -> bool {
        self.typing
    }
}

/// A client's sound as the hooks reach it: its device, the player's settings, its sixteen voices
/// and the host's buffers it made.
#[derive(Debug)]
pub struct FakeSound {
    /// It has a sound device.
    pub device: bool,
    pub settings: dereth_plugin_host_retail::sound::Settings,
    /// The player's sound volume, from 0 to 1.
    pub volume: f32,
    /// Its voices: each the tag of the buffer it was made of, whether it is playing, and the
    /// buffer's handle.
    pub voices: Vec<(u32, bool, u64)>,
    /// The buffers made, each its handle, tag and samples; and those let go.
    pub made: Vec<(u64, u32, usize)>,
    pub released: Vec<u64>,
    /// The voices started, each its buffer and loudness, in order.
    pub started: Vec<(u64, i32)>,
}

impl Default for FakeSound {
    fn default() -> Self {
        Self {
            device: true,
            settings: dereth_plugin_host_retail::sound::Settings {
                interface_on: true,
                only_when_active: false,
                active: true,
            },
            volume: 1.0,
            voices: Vec::new(),
            made: Vec::new(),
            released: Vec::new(),
            started: Vec::new(),
        }
    }
}

impl FakeSound {
    /// The voices stop playing, as each sound ends.
    pub fn end_all(&mut self) {
        for v in &mut self.voices {
            v.1 = false;
        }
    }
}

impl dereth_plugin_host_retail::sound::SoundOut for FakeSound {
    fn ready(&mut self) -> bool {
        self.device
    }

    fn settings(&mut self) -> Option<dereth_plugin_host_retail::sound::Settings> {
        Some(self.settings)
    }

    fn voices(&mut self) -> Vec<(u32, bool)> {
        self.voices.iter().map(|&(t, p, _)| (t, p)).collect()
    }

    fn make(&mut self, tag: u32, pcm: &[i16]) -> Option<u64> {
        let handle = self.made.len() as u64 + 1;
        self.made.push((handle, tag, pcm.len()));
        Some(handle)
    }

    /// As the client's: the volume by the player's sound volume, in decibels rounded up, too quiet
    /// to hear below fifty under full.
    fn loudness(&mut self, volume: f32) -> Option<i32> {
        let a = (volume * self.volume).min(1.0);
        if a <= 0.0 {
            return None;
        }
        let db = dereth_client_sdk::num::to_i32_f64(
            (20.0 * dereth_client_sdk::num::math::log10(f64::from(a))).ceil(),
        );
        (db >= -50).then_some(db)
    }

    /// As the client's: the first voice not playing takes it, else none does.
    fn start(&mut self, handle: u64, loudness: i32) {
        let Some(&(_, tag, _)) = self.made.iter().find(|m| m.0 == handle) else {
            return;
        };
        if let Some(v) = self.voices.iter_mut().find(|v| !v.1) {
            *v = (tag, true, handle);
        } else if self.voices.len() < 16 {
            self.voices.push((tag, true, handle));
        } else {
            return;
        }
        self.started.push((handle, loudness));
    }

    fn release(&mut self, handle: u64) {
        self.released.push(handle);
    }
}

/// The place an administrator's `@teleloc <cell> <x> <y> <z> [<w> <x> <y> <z>]` names, and the
/// rotation when it names one.
#[must_use]
pub fn teleloc(line: &str) -> Option<(Position, Option<Quat>)> {
    let mut w = line.strip_prefix("@teleloc ")?.split_whitespace();
    let cell = u32::from_str_radix(w.next()?, 16).ok()?;
    let mut n = || w.next().and_then(|v| v.parse::<f32>().ok());
    let (x, y, z) = (n()?, n()?, n()?);
    let rotation = match (n(), n(), n(), n()) {
        (Some(w), Some(x), Some(y), Some(z)) => Some(Quat { w, x, y, z }),
        _ => None,
    };
    Some((
        Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY)),
        rotation,
    ))
}

/// How the fake client moves the body, as the retail client does. Its character runs unless the
/// walk key is held, at a run rate from its Run skill: forward 3.12 m/s walking and 4.0 m/s times
/// the rate running; backward 0.65 of the walk, times the rate running; a side step 1.25 m/s times
/// 1.248, times the rate (no more than 3.0) running; forward or backward with a side step, the two
/// added together and clamped to the run's 4.0 m/s times the rate. A jump keeps the velocity the
/// controls give it for its time in the air, its rise from its Jump skill and the charge. Its
/// turn by a turn key is the fake's own, in degrees a second.
const RUN_SKILL: i32 = 40;
const JUMP_SKILL: i32 = 50;
const WALK_FORWARD: f32 = 3.12;
const RUN_FORWARD: f32 = 4.0;
const BACKWARD: f32 = -0.65;
const SIDE_STEP: f32 = 1.25;
const SIDE_STEP_RATE: f32 = 1.248;
const SIDE_STEP_MOST: f32 = 3.0;
const GRAVITY: f32 = 9.8;
const TURN_RATE: f32 = 180.0;
/// How fast the client's own turn in place turns, in degrees a second (the retail client's took a
/// quarter turn in about two thirds of a second; slower here, so a twentieth of a second's frame
/// can find it all but faced, as the client's own frames do).
pub const TURN_IN_PLACE: f32 = 90.0;
/// The least time, in seconds, between the client's updates of its world: a leap leaves the
/// ground at the first after it is asked, however many frames come between.
const WORLD_UPDATE: f64 = 1.0 / 30.0;

/// The character's run rate.
fn run_rate() -> f32 {
    dereth_client_sdk::rules::movement::get_run_rate(0.0, RUN_SKILL, 1.0)
}

impl Fake<'_> {
    /// The way the held controls move the body, as a bearing off its heading, and its speed in
    /// metres a second; none when they move it nowhere.
    fn held_way(&self) -> Option<(f32, f32)> {
        use crate::common::motions::{BACKWARD as BACK, FORWARD, LEFT, RIGHT};
        let held = |m| self.held.contains(&m);
        let rate = if self.walking { 1.0 } else { run_rate() };
        let forward = if self.autorun || held(FORWARD) {
            if self.walking {
                WALK_FORWARD
            } else {
                RUN_FORWARD * rate
            }
        } else if held(BACK) {
            BACKWARD * WALK_FORWARD * rate
        } else {
            0.0
        };
        let step = (SIDE_STEP_RATE * rate).min(SIDE_STEP_MOST) * SIDE_STEP;
        let side = if held(RIGHT) {
            step
        } else if held(LEFT) {
            -step
        } else {
            0.0
        };
        let speed = dereth_client_sdk::num::math::hypotf(forward, side);
        if speed < 1e-4 {
            return None;
        }
        let bearing = dereth_client_sdk::num::math::atan2f(side, forward).to_degrees();
        Some((bearing, speed.min(RUN_FORWARD * run_rate())))
    }

    /// The body carried `distance` metres toward `bearing`, in the outdoor cell of its landblock
    /// it stands in.
    fn shift(&mut self, bearing: f32, distance: f32) {
        let Some(b) = self.body.as_mut() else {
            return;
        };
        let h = bearing.to_radians();
        let o = b.frame.origin;
        let (x, y) = (
            o.x + distance * dereth_client_sdk::num::math::sinf(h),
            o.y + distance * dereth_client_sdk::num::math::cosf(h),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // inside the block
        let index = ((x / 24.0) as u32) * 8 + (y / 24.0) as u32 + 1;
        *b = Position::new(
            CellId(b.cell.0 & 0xFFFF_0000 | index),
            Frame::new(Vec3::new(x, y, o.z), b.frame.rotation),
        );
    }

    /// The body moved on by `dt` seconds, as the client moves it: turned by a turn key held, and
    /// carried the way the held controls (and the run lock) go, but not while a jump charged
    /// standing still. A leap asked for leaves the ground here, at the first update of the world
    /// a thirtieth of a second or more after it was asked, and flies until it is down again: across
    /// the ground at the velocity of the controls held as it leaves (none held, straight up), and
    /// up as fast as the charge and the Jump skill give.
    pub fn walk(&mut self, dt: f64) {
        use crate::common::motions::{TURN_LEFT, TURN_RIGHT};
        // Out of portal space, the client says it is there.
        if let Some(until) = self.portal_until {
            if self.time >= until {
                self.portal_until = None;
                let mut done = 0xF7B1_u32.to_le_bytes().to_vec();
                self.number += 1;
                done.extend(self.number.to_le_bytes());
                done.extend(0x00A1_u32.to_le_bytes());
                on_sent(self.hooks, &done, self.time);
            }
            return;
        }
        // In the air: carried at the velocity it left with, rising and falling, until it is down
        // where it left from; no control steers it.
        if let Some((bearing, across, up, flown, from_z)) = self.flight {
            #[allow(clippy::cast_possible_truncation)] // a frame's time
            let dt = dt as f32;
            let flown = flown + dt;
            let rise = up * flown - GRAVITY * flown * flown / 2.0;
            let landed = rise <= 0.0;
            self.shift(bearing, across * dt);
            if let Some(b) = self.body.as_mut() {
                b.frame.origin.z = if landed { from_z } else { from_z + rise };
            }
            self.flight = (!landed).then_some((bearing, across, up, flown, from_z));
            return;
        }
        if let Some((extent, _)) = self.leap.filter(|&(_, at)| self.time - at >= WORLD_UPDATE) {
            self.leap = None;
            self.standing_leap = false;
            let up =
                dereth_client_sdk::rules::movement::jump_velocity(0.0, JUMP_SKILL, extent, 1.0);
            if let Some(b) = self.body {
                let heading = dereth_plugin_host_retail::game::heading_of(b.frame.rotation);
                let (off, across) = self.held_way().unwrap_or((0.0, 0.0));
                self.flight = Some((heading + off, across, up, 0.0, b.frame.origin.z));
            }
            return;
        }
        #[allow(clippy::cast_possible_truncation)] // a frame's time
        let dt = dt as f32;
        // A turn in place, toward its heading until it is there.
        if let (Some(target), Some(b)) = (self.turn_target, self.body.as_mut()) {
            let h = dereth_plugin_host_retail::game::heading_of(b.frame.rotation);
            let d = (target - h + 540.0).rem_euclid(360.0) - 180.0;
            let step = TURN_IN_PLACE * dt;
            let h = if d.abs() <= step {
                self.turn_target = None;
                target
            } else {
                h + step * d.signum()
            };
            b.frame.rotation = Quat::from_heading(h.rem_euclid(360.0));
        }
        if self.charged.is_some() && self.standing_leap {
            return;
        }
        let turn = if self.held.contains(&TURN_RIGHT) {
            TURN_RATE
        } else if self.held.contains(&TURN_LEFT) {
            -TURN_RATE
        } else {
            0.0
        };
        let Some(b) = self.body.as_mut() else {
            return;
        };
        let heading = dereth_plugin_host_retail::game::heading_of(b.frame.rotation) + turn * dt;
        b.frame.rotation = Quat::from_heading(heading.rem_euclid(360.0));
        if let Some((off, pace)) = self.held_way() {
            self.shift(heading + off, pace * dt);
        }
    }

    /// One of its own movement calls, as the movement key `action` pressed or let go would make
    /// it: through its handler of the movement keys when it routes them so.
    fn own_move(&mut self, action: u32, pressed: bool) {
        if self.moves_through_keys {
            self.through_keys += 1;
            on_player_moved(self.hooks, action, pressed);
        }
    }

    /// Its options, as Dereth's model keeps the same two words.
    #[must_use]
    pub fn player_options_now(&self) -> dereth_client_sdk::model::player::options::Options {
        let (options, options2) = self.options.unwrap_or_default();
        dereth_client_sdk::model::player::options::Options { options, options2 }
    }

    /// The player presses or lets go of a movement key: its handler of the movement keys hears it,
    /// the hook first, as in the client, then the key's movement. Forward, backward and stop end
    /// the run lock as they press; stop leaves the held keys as they are.
    pub fn press_movement_key(&mut self, action: u32, pressed: bool) {
        on_player_moved(self.hooks, action, pressed);
        self.keys.push((action, pressed));
        if pressed && [keys::FORWARD, keys::BACKWARD, keys::STOP].contains(&action) {
            self.autorun = false;
        }
        if let Some(&(_, motion)) = keys::MOTIONS.iter().find(|&&(a, _)| a == action) {
            if pressed {
                self.held.insert(motion);
            } else {
                self.held.remove(&motion);
            }
        }
        match action {
            keys::AUTORUN if pressed => self.autorun = !self.autorun,
            keys::WALK => self.walking = pressed,
            keys::JUMP if pressed => {
                self.charged = Some(self.time);
                self.standing_leap = self.held_way().is_none();
            }
            keys::JUMP => {
                if let Some(since) = self.charged.take() {
                    #[allow(clippy::cast_possible_truncation)] // a charge's seconds
                    let extent = ((self.time - since) as f32).clamp(0.001, 1.0);
                    self.leap = Some((extent, self.time));
                }
            }
            _ => {}
        }
    }
}

impl Client for Fake<'_> {
    fn screen(&self) -> Option<u32> {
        self.screen
    }

    fn post_mouse(
        &mut self,
        message: &dereth_plugin_host_retail::posted::Posted,
        down: bool,
    ) -> Result<String, String> {
        if self.refuse_post_at == Some(message.x) {
            return Err("refused".to_owned());
        }
        self.posted.push((*message, down));
        Ok(format!("at {},{}", message.x, message.y))
    }

    fn window_captures(&mut self) -> Option<bool> {
        self.captures
    }

    fn pack_slots(&mut self) -> Option<Vec<dereth_plugin_host_retail::hooks::PackSlot>> {
        self.pack.clone()
    }

    fn client_drag(&mut self) -> Option<(bool, usize)> {
        self.drag
    }

    fn chat_history(&mut self) -> Result<dereth_plugin_host_retail::hooks::ChatBar, String> {
        self.history.clone()
    }

    fn game_time(&self) -> Option<f64> {
        self.game_time
    }

    fn last_input(&self) -> Option<f64> {
        self.last_input
    }

    fn open_dialogs(&self) -> Option<u32> {
        self.dialogs
    }

    fn fellowship_box(&self) -> Option<bool> {
        self.fellowship_box
    }

    fn sound(&mut self) -> Option<&mut dyn dereth_plugin_host_retail::sound::SoundOut> {
        self.sound
            .as_mut()
            .map(|s| s as &mut dyn dereth_plugin_host_retail::sound::SoundOut)
    }

    fn set_last_input(&mut self, t: f64) -> bool {
        self.last_input = Some(t);
        self.touched.push(t);
        true
    }

    fn window(&self) -> Option<dereth_plugin_host_retail::hooks::WindowSeen> {
        self.window
    }

    fn world_view(&self) -> Option<dereth_plugin_host_retail::viewfit::Seen> {
        self.view_looks.set(self.view_looks.get() + 1);
        self.view
    }

    fn fit_world_view(&mut self, view: dereth_plugin_host_retail::viewfit::ViewBox) -> bool {
        self.fitted.push(view);
        if let Some(v) = self.view.as_mut() {
            v.view = view;
        }
        true
    }

    fn print(&mut self, text: &str, _chat_type: i32) -> bool {
        self.chat.push(text.to_owned());
        true
    }

    fn say(&mut self, text: &str) {
        if !on_line_typed(self.hooks, text) {
            self.to_client.push(text.to_owned());
            // An administrator's command to a place: the server puts the character there.
            // The server sends the character there: the client goes into portal space, and out
            // of it half a second later, there.
            if let Some((p, turned)) = teleloc(text) {
                self.commands.push(text.to_owned());
                let rotation = turned
                    .or(self.body.map(|b| b.frame.rotation))
                    .unwrap_or_default();
                self.body = Some(Position::new(p.cell, Frame::new(p.frame.origin, rotation)));
                self.teleports += 1;
                let sent = dereth_client_sdk::protocol::write_blob(
                    &dereth_client_sdk::protocol::objects::EffectsPlayerTeleport {
                        teleport_sequence: self.teleports,
                    },
                )
                .expect("the teleport encodes");
                dereth_plugin_host_retail::hooks::on_message(self.hooks, &sent);
                self.portal_until = Some(self.time + 0.5);
            }
        }
    }

    fn enter(&mut self, character: u32) {
        self.entered.push(character);
    }

    fn leave(&mut self, now: bool) {
        self.left.push(now);
    }

    fn take_back_question(&mut self, kind: u32, context: u32) -> bool {
        if self.no_take_back {
            return false;
        }
        if kind == 4 {
            if let Some(kept) = self.fellowship_box_for {
                if kept != context {
                    return false;
                }
                self.fellowship_box_for = None;
            }
        }
        self.taken_back.push((kind, context));
        true
    }

    fn end_client(&mut self) {
        self.ended = true;
        self.ends += 1;
    }

    fn selected(&self) -> Option<u32> {
        Some(self.selection)
    }

    fn select(&mut self, id: u32) {
        self.selection = id;
        self.selects.push(id);
    }

    fn use_object(&mut self, id: u32) {
        self.uses.push(id);
    }

    fn examine(&mut self, id: u32) {
        self.examined.push(id);
    }

    fn split_slider(&self) -> Option<(u32, u32)> {
        Some(self.slider)
    }

    fn put_in(&mut self, item: u32, container: u32, slot: u32) {
        self.puts.push((item, container, slot));
    }

    fn drop_item(&mut self, item: u32) {
        self.drops.push(item);
    }

    fn merge(&mut self, from: u32, to: u32) {
        self.merges.push((from, to));
    }

    fn close_vendor(&mut self) {
        self.vendor_closes += 1;
        self.open_vendor = 0;
    }

    fn open_vendor(&self) -> Option<u32> {
        Some(self.open_vendor)
    }

    fn set_combat_mode(&mut self, mode: u32) {
        self.stances.push(mode);
    }

    fn stance(&self) -> Option<u32> {
        self.stance
    }

    fn body(&self) -> (Option<dereth_client_sdk::primitives::Position>, bool) {
        (self.body, self.autorun)
    }

    fn body_state(&self, id: u32) -> Option<u32> {
        self.body_states.get(&id).copied()
    }

    fn turn_to(&mut self, degrees: f32) {
        self.turns.push(degrees);
        if self.gradual_turns {
            self.turn_target = Some(degrees);
            return;
        }
        // The client turns the body there.
        if let Some(b) = self.body.as_mut() {
            b.frame.rotation = dereth_client_sdk::primitives::Quat::from_heading(degrees);
        }
    }

    fn set_heading(&mut self, degrees: f32) {
        self.headings.push(degrees);
        self.turn_target = None;
        if let Some(b) = self.body.as_mut() {
            b.frame.rotation = dereth_client_sdk::primitives::Quat::from_heading(degrees);
        }
    }

    fn set_autorun(&mut self, on: bool) {
        self.own_move(keys::AUTORUN, on);
        self.run_locks.push(on);
        self.autorun = on;
        if on {
            self.turn_target = None;
        }
    }

    fn hold_motion(&mut self, motion: u32, on: bool) {
        if let Some(&(action, _)) = keys::MOTIONS.iter().find(|&&(_, m)| m == motion) {
            self.own_move(action, on);
        }
        self.motions.push((motion, on));
        if on {
            self.turn_target = None;
            self.held.insert(motion);
        } else {
            self.held.remove(&motion);
        }
    }

    fn camera_control(&mut self, control: u32, on: bool) {
        self.cameras.push((control, on));
    }

    fn hold_walk(&mut self, on: bool) {
        self.own_move(keys::WALK, on);
        self.walks.push(on);
        if on {
            self.turn_target = None;
        }
        self.walking = on;
    }

    fn charge_jump(&mut self) {
        self.own_move(keys::JUMP, true);
        self.jumps.push("charge");
        self.turn_target = None;
        self.charged = Some(self.time);
        // Charged standing still, the character stays where it is until it leaps, whatever
        // controls are pressed meanwhile.
        self.standing_leap = self.held_way().is_none();
    }

    fn jump(&mut self) {
        self.own_move(keys::JUMP, false);
        self.jumps.push("leap");
        // The character leaves the ground at the world's next update, not now.
        if let Some(since) = self.charged.take() {
            #[allow(clippy::cast_possible_truncation)] // a charge's seconds
            let extent = ((self.time - since) as f32).clamp(0.001, 1.0);
            self.leap = Some((extent, self.time));
        }
    }

    fn put_down_jump(&mut self) {
        self.own_move(keys::JUMP, false);
        self.jumps.push("put down");
        // The charge forgotten, and no leap: the character stays where it is.
        self.charged = None;
        self.standing_leap = false;
    }

    /// Its handler of the movement keys, as the client's own: the player's key.
    fn press_movement_key(&mut self, action: u32, pressed: bool) {
        Fake::press_movement_key(self, action, pressed);
    }

    fn player_options(&self) -> Option<(u32, u32)> {
        self.options
    }

    fn set_option(&mut self, option: u32, on: bool) {
        self.options_set.push((option, on));
        if self.options_refused {
            return;
        }
        // The client flips the option's bit in its words, as Dereth's own model does.
        if let Some((first, second)) = self.options {
            let mut o = dereth_client_sdk::model::player::options::Options {
                options: first,
                options2: second,
            };
            o.set(option as usize, on);
            self.options = Some((o.options, o.options2));
        }
    }

    fn attack(&mut self, height: u32, power: f32) {
        self.attacks.push((height, power));
    }

    fn stop_attack(&mut self) {
        self.stops += 1;
    }

    fn cast(&mut self, spell: u32) {
        self.casts.push(spell);
    }

    fn crash(&mut self) {
        self.crashes += 1;
    }

    fn force_display(&mut self, size: Option<(u32, u32)>) -> bool {
        self.displays.push(size);
        true
    }

    fn show_panel(&mut self, panel: u32, shown: bool) {
        self.panels.push((panel, shown));
    }

    fn next_action_number(&mut self) -> u32 {
        self.number += 1;
        self.number
    }

    fn send_action(&mut self, bytes: &[u8]) -> bool {
        if self.refuse {
            return false;
        }
        self.actions.push(bytes.to_vec());
        // The client hands each message it sends to `message-sending`, on the same thread.
        on_sent(self.hooks, bytes, self.time);
        true
    }

    fn return_action_number(&mut self) {
        self.number -= 1;
    }

    fn keymap(&mut self) -> Option<&mut dyn dereth_plugin_host_retail::keys::KeyMap> {
        self.keymap
            .as_mut()
            .map(|k| k as &mut dyn dereth_plugin_host_retail::keys::KeyMap)
    }

    /// Its key path, as the client's: a key made with the held keys as its press had them, handed
    /// to the host's handler while it has every key, else to the game's key maps.
    fn test_key(&mut self, offset: u32, down: bool) -> bool {
        use dereth_plugin_host_retail::keys::{meta, Catcher, Control, Device};
        let Some(keys) = self.keymap.as_mut() else {
            return false;
        };
        let held = |k: &FakeKeys, place: u32| k.down.contains_key(&place);
        let now_meta = meta(held(keys, 0x2A), held(keys, 0x1D), held(keys, 0x38));
        let meta_at = if down {
            keys.down.insert(offset, now_meta);
            now_meta
        } else {
            keys.down.remove(&offset).unwrap_or(now_meta)
        };
        let key = Control {
            key: offset << 16 | KEYBOARD,
            meta: meta_at,
            activation: 0x8000_0000 | if down { 1 } else { 2 },
        };
        if keys.catcher == Some(Catcher::Host) {
            dereth_plugin_host_retail::hooks::on_key_hit(self.hooks, key, Device::Keyboard);
        } else {
            keys.to_game.push((offset, down));
        }
        true
    }
}

/// The server's character list for account `testbot`: each name with its id.
#[must_use]
pub fn character_set(characters: &[(u32, &str)]) -> Vec<u8> {
    use dereth_client_sdk::primitives::ObjectId;
    use dereth_client_sdk::protocol::login::{CharacterIdentity, LoginCharacterSet};
    dereth_client_sdk::protocol::write_blob(&LoginCharacterSet {
        characters: characters
            .iter()
            .map(|&(id, name)| CharacterIdentity {
                gid: ObjectId(id),
                name: name.to_owned(),
                seconds_greyed_out: 0,
            })
            .collect(),
        num_allowed_characters: 5,
        account: "testbot".to_owned(),
        ..LoginCharacterSet::default()
    })
    .expect("the list encodes")
}

/// A screen of the table's, by name (`in_world`, `character_list`).
#[must_use]
pub fn screen(table: &Table, name: &str) -> u32 {
    table
        .entry("screen-now")
        .and_then(|e| e.value(name))
        .expect("the table names the screen")
}

/// The screen that is the game, from the table.
#[must_use]
pub fn in_world(table: &Table) -> u32 {
    table
        .entry("screen-now")
        .and_then(|e| e.value("in_world"))
        .expect("the table names the game's screen")
}

/// A game action's envelope.
const GAME_ACTION: u32 = 0xF7B1;
/// A plugin that carries out an action on a command, and tells in the chat how each ended.
pub fn actor() -> Package {
    let manifest = "id = \"test.actor\"\nname = \"Actor\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
                    contexts = [\"pregame\", \"world\"]\n";
    let main = "on(\"action.completed\", function(e) chat.print(\"done \" .. e.action) end)\n\
                on(\"action.failed\", function(e) chat.print(\"failed \" .. e.action .. \" \" .. e.reason) end)\n\
                commands.add(\"fcreate\", \"\", function(args) social.fellowship_create(args) end)\n\
                commands.add(\"fquit\", \"\", function() social.fellowship_quit() end)\n\
                commands.add(\"friendadd\", \"\", function(args) social.friend_add(args) end)\n\
                commands.add(\"friendremove\", \"\", function(args) social.friend_remove(tonumber(args)) end)\n\
                commands.add(\"frecruit\", \"\", function(args) social.fellowship_recruit(tonumber(args)) end)\n\
                commands.add(\"fleader\", \"\", function(args) social.fellowship_leader(tonumber(args)) end)\n\
                commands.add(\"fwatch\", \"\", function(args) social.fellowship_watch(args == \"on\") end)\n\
                commands.add(\"tellid\", \"\", function(args, w) social.tell(tonumber(w[1]), w[2]) end)\n\
                commands.add(\"raise\", \"\", function(args) character.raise_attribute(tonumber(args)) end)\n\
                commands.add(\"vital\", \"\", function(args) character.raise_vital(tonumber(args)) end)\n\
                commands.add(\"skill\", \"\", function(args) character.raise_skill(tonumber(args)) end)\n\
                commands.add(\"select\", \"\", function(args) act.select(tonumber(args)) end)\n\
                commands.add(\"seltell\", \"\", function() local o = game.selection(); chat.print(\"selection \" .. tostring(o and o.id)) end)\n\
                commands.add(\"use\", \"\", function(args) act.use(tonumber(args)) end)\n\
                commands.add(\"appraise\", \"\", function(args) act.appraise(tonumber(args)) end)\n\
                commands.add(\"useon\", \"\", function(args, w) act.use_on(tonumber(w[1]), tonumber(w[2])) end)\n\
                commands.add(\"give\", \"\", function(args, w) items.give(tonumber(w[1]), tonumber(w[2]), tonumber(w[3])) end)\n\
                commands.add(\"drop\", \"\", function(args) items.drop(tonumber(args)) end)\n\
                local function nums(w) local t = {} for _, x in ipairs(w) do t[#t + 1] = tonumber(x) end return t end\n\
                commands.add(\"move\", \"\", function(args, w) items.move(tonumber(w[1]), tonumber(w[2]), tonumber(w[3])) end)\n\
                commands.add(\"unwield\", \"\", function(args) items.unwield(tonumber(args)) end)\n\
                commands.add(\"split\", \"\", function(args, w) items.split(tonumber(w[1]), tonumber(w[2]), tonumber(w[3])) end)\n\
                commands.add(\"merge\", \"\", function(args, w) items.merge(tonumber(w[1]), tonumber(w[2]), tonumber(w[3])) end)\n\
                commands.add(\"wield\", \"\", function(args) items.wield(tonumber(args)) end)\n\
                commands.add(\"inscribe\", \"\", function(args, w) items.inscribe(tonumber(w[1]), w[2]) end)\n\
                commands.add(\"salvage\", \"\", function(args, w) local n = nums(w) local tool = table.remove(n, 1) items.salvage(n, tool) end)\n\
                commands.add(\"buy\", \"\", function(args, w) local n = nums(w) local rows = {} for i = 1, #n, 2 do rows[#rows + 1] = { id = n[i], count = n[i + 1] } end vendor.buy(rows) end)\n\
                commands.add(\"sell\", \"\", function(args, w) vendor.sell(nums(w)) end)\n\
                commands.add(\"vclose\", \"\", function() vendor.close() end)\n\
                commands.add(\"topen\", \"\", function(args) trade.open(tonumber(args)) end)\n\
                commands.add(\"tadd\", \"\", function(args) trade.add(tonumber(args)) end)\n\
                commands.add(\"taccept\", \"\", function() trade.accept() end)\n\
                commands.add(\"tdecline\", \"\", function() trade.decline() end)\n\
                commands.add(\"treset\", \"\", function() trade.reset() end)\n\
                commands.add(\"tclose\", \"\", function() trade.close() end)\n\
                commands.add(\"tinfo\", \"\", function() chat.print(\"trade \" .. (trade.info() and \"open\" or \"none\")) end)\n\
                commands.add(\"cast\", \"\", function(args) magic.cast(tonumber(args)) end)\n\
                commands.add(\"face\", \"\", function(args) nav.face(tonumber(args)) end)\n\
                commands.add(\"runlock\", \"\", function(args) nav.autorun(args == \"on\") end)\n\
                commands.add(\"motion\", \"\", function(args, w) nav.motion(w[1], tonumber(w[2]), { walk = w[3] == \"walk\" }) end)\n\
                commands.add(\"leap\", \"\", function(args) nav.jump({ ms = tonumber(args) }) end)\n\
                commands.add(\"leapleft\", \"\", function(args) nav.jump({ ms = tonumber(args), direction = { \"forward\", \"strafe_left\" } }) end)\n\
                commands.add(\"hop\", \"\", function(args) nav.jump({ heading = tonumber(args), ms = 300, walk = true, direction = \"forward\" }) end)\n\
                commands.add(\"goto\", \"\", function(args, w) nav.move_to({ cell = tonumber(w[1]), x = tonumber(w[2]), y = tonumber(w[3]), z = tonumber(w[4]) }, 2) end)\n\
                commands.add(\"along\", \"\", function(args, w) local c = tonumber(w[1]) local pts = {} for i = 2, #w, 2 do pts[#pts + 1] = { cell = c, x = tonumber(w[i]), y = tonumber(w[i + 1]), z = 94 } end nav.move_along(pts, { range = 2 }) end)\n\
                commands.add(\"whereami\", \"\", function() local c = game.player.coords local p = game.player.position chat.print(string.format(\"at %s %s heading %s cell %s\", c and string.format(\"%.1f\", c.x) or \"nil\", c and string.format(\"%.1f\", c.y) or \"nil\", tostring(game.player.heading), p and tostring(p.cell) or \"nil\")) end)\n\
                commands.add(\"recipe\", \"\", function(args) craft.recipes({ tonumber(args) }) end)\n\
                commands.add(\"stance\", \"\", function(args) combat.set_mode(args) end)\n\
                commands.add(\"attack\", \"\", function(args, w) combat.attack(tonumber(w[1]), { height = w[2], power = tonumber(w[3]) }) end)\n\
                commands.add(\"stop\", \"\", function() combat.stop() end)\n\
                commands.add(\"spell\", \"\", function(args, w) magic.cast(tonumber(w[1]), w[2] and tonumber(w[2]) or nil) end)\n\
                commands.add(\"opt\", \"\", function(args, w) character.set_option(w[1], w[2] == \"on\") end)\n\
                commands.add(\"optread\", \"\", function(args) chat.print(\"option \" .. args .. \" \" .. tostring(game.player.options[args])) end)\n\
                local answer = \"leave\"\n\
                commands.add(\"answer\", \"\", function(args) answer = args end)\n\
                local function asked(e, kind) chat.print(\"asked \" .. kind .. \" \" .. tostring(e.question)) if answer ~= \"leave\" then act.confirm(e.question, answer == \"yes\") end end\n\
                on(\"game.confirm\", function(e) asked(e, \"game\") end)\n\
                on(\"craft.confirm\", function(e) asked(e, \"craft\") end)\n\
                commands.add(\"held\", \"\", function(args) local ids = {} for _, o in ipairs(game.inventory.items()) do if o.name == args then ids[#ids + 1] = string.format(\"%d\", o.id) end end chat.print(\"held \" .. table.concat(ids, \",\")) end)\n";
    Package {
        origin: "actor".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

pub fn seconds(b: &CorpusBlob) -> f64 {
    #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
    let micros = b.t_rel_micros as f64;
    micros / 1e6
}

pub fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// A recorded game action's type; none for another message.
pub fn action_of(b: &CorpusBlob) -> Option<u32> {
    (b.dir == Direction::ClientToServer
        && b.payload.len() >= 12
        && word(&b.payload, 0) == GAME_ACTION)
        .then(|| word(&b.payload, 8))
}

/// Whether `sent` is the recorded `want`, apart from the action number, which is the client's
/// own; and that number is `number`.
pub fn same_but_number(sent: &[u8], want: &[u8], number: u32) -> bool {
    sent.len() == want.len()
        && sent[..4] == want[..4]
        && word(sent, 4) == number
        && sent[8..] == want[8..]
}

/// Say `line` as the player would, then run frames from `time` on until the client's sender has
/// taken `count` more actions. The plugin host sends one action at a time, so an action waits for
/// the one before it to settle or time out (10 s): the frames go on, a second apart, for as long.
/// Answers the time of the last frame.
pub fn act(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    line: &str,
    time: f64,
    count: usize,
) -> f64 {
    let before = client.actions.len();
    assert!(on_line_typed(hooks, line), "{line} is the plugin's");
    let mut now = time;
    for k in 0..16_u32 {
        now = time + f64::from(k);
        client.time = now;
        on_frame(hooks, client, now);
        if client.actions.len() >= before + count {
            break;
        }
    }
    now
}

/// The motions the client's own movement keys press.
pub mod motions {
    pub const FORWARD: u32 = 0x4500_0005;
    pub const BACKWARD: u32 = 0x4500_0006;
    pub const RIGHT: u32 = 0x6500_000F;
    pub const LEFT: u32 = 0x6500_0010;
    pub const TURN_RIGHT: u32 = 0x6500_000D;
    pub const TURN_LEFT: u32 = 0x6500_000E;
}

/// The actions of the client's movement keys, and the motion each of the movement controls'
/// presses.
pub mod keys {
    use super::motions;

    pub const FORWARD: u32 = 0x29;
    pub const BACKWARD: u32 = 0x2A;
    pub const STOP: u32 = 0x2B;
    pub const AUTORUN: u32 = 0x30;
    pub const JUMP: u32 = 0x31;
    pub const WALK: u32 = 0x32;
    pub const MOTIONS: &[(u32, u32)] = &[
        (FORWARD, motions::FORWARD),
        (BACKWARD, motions::BACKWARD),
        (0x2C, motions::RIGHT),
        (0x2D, motions::LEFT),
        (0x2E, motions::TURN_RIGHT),
        (0x2F, motions::TURN_LEFT),
    ];
}

/// The player in the world, from a recording's entry (its messages taken in until the session has
/// the player), the game on screen and the client's body at `at`: answers the frame clock's time,
/// and the stamp of the last game event the server sent.
pub fn enter_world(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    table: &Table,
    at: Position,
) -> (f64, u32) {
    use dereth_client_sdk::net::client_session::testing::Corpus;
    client.screen = Some(in_world(table));
    on_frame(hooks, client, 0.0);
    let mut t = 0.0;
    let mut stamp = 0;
    for b in &Corpus::shared("fellowship-two-monarch").blobs {
        t = seconds(b);
        if b.dir == Direction::ServerToClient {
            if b.payload.len() >= 12 && word(&b.payload, 0) == 0xF7B0 {
                stamp = word(&b.payload, 8);
            }
            dereth_plugin_host_retail::hooks::on_message(hooks, &b.payload);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
        // In once the player is known by name too, as a plugin's login waits for.
        // And once shown: the server hides the character until the portal screen ends, and a
        // plugin's jump waits for that.
        let entered = |h: &Hooks| {
            let w = h.game().world();
            let named = w
                .player
                .and_then(|p| w.weenie(p))
                .is_some_and(|o| !o.pwd.name.is_empty());
            let hidden = w.player.and_then(|p| w.physics(p)).is_none_or(|p| {
                p.state & dereth_client_sdk::protocol::objects::physics_state::HIDDEN_PS != 0
            });
            named && !hidden
        };
        if hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .is_some_and(entered)
        {
            break;
        }
    }
    client.body = Some(at);
    client.time = t;
    on_frame(hooks, client, t);
    (t, stamp)
}

/// Everything a device holds that the drawing touches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub render: BTreeMap<u32, u32>,
    pub stage: BTreeMap<(u32, u32), u32>,
    pub sampler: BTreeMap<(u32, u32), u32>,
    pub format: u32,
    /// The client's own programs are set.
    pub shaders: bool,
    pub viewport: (u32, u32),
    pub textures: BTreeMap<u32, Option<usize>>,
}

/// A graphics device that keeps its state as Direct3D 9 does, and notes what was done to it.
#[derive(Debug, Default)]
pub struct FakeDevice {
    pub identity: usize,
    pub lost: bool,
    pub size: (u32, u32),
    pub state: State,
    /// The saved copies, by handle.
    saved: BTreeMap<usize, State>,
    next: usize,
    pub in_scene: bool,
    pub scenes: usize,
    /// Triangles drawn, and how many of them were drawn outside a scene or with nothing saved.
    pub triangles: usize,
    pub stray: usize,
    /// The textures made and not let go of, every texture made, and every texture let go of
    /// (a texture is let go of by itself, whichever device made it).
    pub live: BTreeMap<usize, TextureDesc>,
    pub made: Vec<TextureDesc>,
    pub released: Vec<usize>,
    /// Calls that changed the device's state.
    pub changes: usize,
    /// Triangles drawn this frame, and how many had been when the frame was last read back (and
    /// whether the host's scene was closed and the state put back by then).
    pub frame_triangles: usize,
    pub read_after: Option<(usize, bool)>,
    /// The depth buffer the device draws with, as it answers: width, height and format.
    pub depth: Option<(u32, u32, u32)>,
    /// Triangles drawn tested against the depth (its test on, passing at equal or nearer), and
    /// the last vertices drawn.
    pub depth_tested: usize,
    pub last: Vec<Vertex>,
    /// A frame and a depth buffer the device draws into, where a test gives one: each triangle
    /// filled where its pixels' middles fall, tested against the depth as the state says.
    pub raster: Option<Raster>,
    /// The world-to-view and view-to-clip transforms the client left, where a test gives them.
    pub view: Option<[f32; 16]>,
    /// The scissor rectangle (left, top, right, bottom), as last set.
    pub scissor: Option<(i32, i32, i32, i32)>,
    pub projection: Option<[f32; 16]>,
}

/// A frame of pixels (`0xAARRGGBB`) and its depth, row by row.
#[derive(Debug, Clone, Default)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub color: Vec<u32>,
    pub depth: Vec<f32>,
}

impl Raster {
    /// A frame of `color` everywhere, its depth `depth(x, y)`.
    pub fn new(width: u32, height: u32, color: u32, depth: impl Fn(u32, u32) -> f32) -> Self {
        let mut d = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                d.push(depth(x, y));
            }
        }
        Self {
            width,
            height,
            color: vec![color; (width * height) as usize],
            depth: d,
        }
    }

    /// Triangle `t` filled where its pixels' middles fall, each pixel's depth tested when `test`.
    /// Cut to `clip` (left, top, right, bottom) where one is given.
    fn fill_in(&mut self, t: &[Vertex], test: bool, clip: Option<(i32, i32, i32, i32)>) {
        let side = |a: &Vertex, b: &Vertex, x: f32, y: f32| {
            (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
        };
        let (lo_x, hi_x) = (
            t.iter().map(|v| v.x).fold(f32::MAX, f32::min),
            t.iter().map(|v| v.x).fold(f32::MIN, f32::max),
        );
        let (lo_y, hi_y) = (
            t.iter().map(|v| v.y).fold(f32::MAX, f32::min),
            t.iter().map(|v| v.y).fold(f32::MIN, f32::max),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, x1, y0, y1) = (
            lo_x.max(0.0) as u32,
            (hi_x.max(0.0).ceil() as u32 + 1).min(self.width),
            lo_y.max(0.0) as u32,
            (hi_y.max(0.0).ceil() as u32 + 1).min(self.height),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                #[allow(clippy::cast_precision_loss)]
                let (px, py) = (x as f32, y as f32);
                let (a, b, c) = (
                    side(&t[0], &t[1], px, py),
                    side(&t[1], &t[2], px, py),
                    side(&t[2], &t[0], px, py),
                );
                let inside =
                    (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0);
                let i = (y * self.width + x) as usize;
                #[allow(clippy::cast_possible_wrap)] // a frame's pixels
                let cut = clip.is_some_and(|(l, tp, r, b)| {
                    let (x, y) = (x as i32, y as i32);
                    x < l || x >= r || y < tp || y >= b
                });
                if inside && !cut && (!test || t[0].z <= self.depth[i]) {
                    self.color[i] = t[0].color;
                }
            }
        }
    }
}

impl FakeDevice {
    pub fn new(identity: usize) -> Self {
        // Each device's handles are its own.
        Self {
            identity,
            size: (800, 600),
            next: identity * 1_000_000 + 1,
            ..Self::default()
        }
    }

    /// The client's own drawing: states of its own, its picture bound, its programs set.
    pub fn client_draws(&mut self) {
        self.frame_triangles = 0;
        let s = &mut self.state;
        s.render.insert(d3d::rs::ZENABLE, 1);
        s.render.insert(d3d::rs::ZWRITEENABLE, 1);
        s.render.insert(d3d::rs::CULLMODE, 3);
        s.render.insert(d3d::rs::ALPHABLENDENABLE, 0);
        s.render.insert(d3d::rs::SRCBLEND, 2);
        s.render.insert(d3d::rs::LIGHTING, 1);
        s.render.insert(d3d::rs::FOGENABLE, 1);
        s.stage.insert((0, d3d::tss::COLOROP), 7);
        s.sampler.insert((0, d3d::samp::MAGFILTER), 3);
        s.format = 0x152;
        s.shaders = true;
        s.viewport = (640, 480);
        s.textures.insert(0, Some(9_999));
    }

    fn saving(&self) -> bool {
        !self.saved.is_empty()
    }

    fn change(&mut self) {
        self.changes += 1;
    }
}

/// The fake device as the drawing reaches it.
#[derive(Debug)]
pub struct Dev<'a>(pub &'a mut FakeDevice);

impl Device for Dev<'_> {
    fn identity(&self) -> usize {
        self.0.identity
    }
    fn ready(&mut self) -> bool {
        !self.0.lost
    }
    fn target_size(&mut self) -> Option<(u32, u32)> {
        Some(self.0.size)
    }
    fn save(&mut self) -> Option<Saved> {
        let d = &mut *self.0;
        let h = d.next;
        d.next += 1;
        d.saved.insert(h, d.state.clone());
        Some(Saved(h))
    }
    fn restore(&mut self, saved: Saved) {
        if let Some(s) = self.0.saved.remove(&saved.0) {
            self.0.state = s;
        }
    }
    fn begin_scene(&mut self) -> bool {
        if self.0.in_scene {
            return false;
        }
        self.0.in_scene = true;
        self.0.scenes += 1;
        true
    }
    fn end_scene(&mut self) {
        self.0.in_scene = false;
    }
    fn render_state(&mut self, state: u32, value: u32) {
        self.0.change();
        self.0.state.render.insert(state, value);
    }
    fn stage_state(&mut self, stage: u32, state: u32, value: u32) {
        self.0.change();
        self.0.state.stage.insert((stage, state), value);
    }
    fn sampler_state(&mut self, sampler: u32, state: u32, value: u32) {
        self.0.change();
        self.0.state.sampler.insert((sampler, state), value);
    }
    fn vertex_format(&mut self, format: u32) {
        self.0.change();
        self.0.state.format = format;
    }
    fn no_shaders(&mut self) {
        self.0.change();
        self.0.state.shaders = false;
    }
    fn viewport(&mut self, width: u32, height: u32) {
        self.0.change();
        self.0.state.viewport = (width, height);
    }
    fn texture(&mut self, stage: u32, texture: Option<Texture>) {
        self.0.change();
        self.0.state.textures.insert(stage, texture.map(|t| t.0));
    }
    fn triangles(&mut self, vertices: &[Vertex]) {
        let n = vertices.len() / 3;
        let r = &self.0.state.render;
        if r.get(&d3d::rs::ZENABLE) == Some(&1)
            && r.get(&d3d::rs::ZFUNC) == Some(&d3d::CMP_LESSEQUAL)
        {
            self.0.depth_tested += n;
        }
        self.0.last = vertices.to_vec();
        let test = self.0.state.render.get(&d3d::rs::ZENABLE) == Some(&1);
        let clip = (self.0.state.render.get(&d3d::rs::SCISSORTESTENABLE) == Some(&1))
            .then_some(self.0.scissor)
            .flatten();
        if let Some(r) = self.0.raster.as_mut() {
            for t in vertices.chunks(3) {
                r.fill_in(t, test, clip);
            }
        }
        self.0.triangles += n;
        self.0.frame_triangles += n;
        if !self.0.in_scene || !self.0.saving() {
            self.0.stray += n;
        }
    }
    fn create_texture(&mut self, desc: TextureDesc, bgra: &[u8]) -> Option<Texture> {
        assert!(bgra.len() >= desc.width as usize * desc.height as usize * 4);
        let d = &mut *self.0;
        let h = d.next;
        d.next += 1;
        d.live.insert(h, desc);
        d.made.push(desc);
        Some(Texture(h))
    }
    fn release_texture(&mut self, texture: Texture) {
        assert!(
            !self.0.released.contains(&texture.0),
            "a texture let go of twice"
        );
        self.0.live.remove(&texture.0);
        self.0.released.push(texture.0);
    }
    fn depth_buffer(&mut self) -> Option<(u32, u32, u32)> {
        self.0.depth
    }
    fn scissor(&mut self, rect: (i32, i32, i32, i32)) {
        self.0.scissor = Some(rect);
    }
    fn scissor_now(&mut self) -> Option<(i32, i32, i32, i32)> {
        self.0.scissor
    }
    fn transform(&mut self, kind: u32) -> Option<[f32; 16]> {
        match kind {
            d3d::TS_VIEW => self.0.view,
            d3d::TS_PROJECTION => self.0.projection,
            _ => None,
        }
    }
    fn render_state_now(&mut self, state: u32) -> Option<u32> {
        Some(self.0.state.render.get(&state).copied().unwrap_or(0))
    }
    fn stage_state_now(&mut self, stage: u32, state: u32) -> Option<u32> {
        Some(
            self.0
                .state
                .stage
                .get(&(stage, state))
                .copied()
                .unwrap_or(0),
        )
    }
    fn read_target(&mut self) -> Result<(u32, u32, Vec<u8>), String> {
        if let Some(r) = &self.0.raster {
            let bytes = r.color.iter().flat_map(|c| c.to_le_bytes()).collect();
            return Ok((r.width, r.height, bytes));
        }
        let d = &mut *self.0;
        d.read_after = Some((d.frame_triangles, !d.in_scene && !d.saving()));
        let (w, h) = d.size;
        Ok((w, h, frame_picture(w, h)))
    }
}

/// What the fake device's frame holds: a colour of its own at each pixel, blue first.
pub fn frame_picture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            #[allow(clippy::cast_possible_truncation)]
            out.extend_from_slice(&[(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, 255]);
        }
    }
    out
}

/// A client with the game on screen, its chat, and its graphics device.
#[derive(Debug)]
pub struct Screen<'a> {
    pub hooks: &'a Mutex<Option<Hooks>>,
    pub screen: Option<u32>,
    pub chat: Vec<String>,
    pub device: FakeDevice,
    /// The client has no device (yet).
    pub no_device: bool,
    /// Where the client has the player's body.
    pub body: Option<dereth_client_sdk::primitives::Position>,
    /// The world's part of the screen, where a test gives it.
    pub viewport: Option<(f32, f32, f32, f32)>,
    /// The client's radar, where a test gives it.
    pub radar: Option<dereth_plugin_host_retail::radar_marks::RadarPanel>,
    /// The client's map, where a test gives it.
    pub map: Option<dereth_plugin_host_retail::map_marks::MapPanel>,
}

impl Client for Screen<'_> {
    fn screen(&self) -> Option<u32> {
        self.screen
    }
    fn print(&mut self, text: &str, _chat_type: i32) -> bool {
        self.chat.push(text.to_owned());
        true
    }
    fn say(&mut self, text: &str) {
        on_line_typed(self.hooks, text);
    }
    fn enter(&mut self, _character: u32) {}
    fn leave(&mut self, _now: bool) {}
    fn end_client(&mut self) {}
    fn selected(&self) -> Option<u32> {
        None
    }
    fn select(&mut self, _id: u32) {}
    fn use_object(&mut self, _id: u32) {}
    fn examine(&mut self, _id: u32) {}
    fn split_slider(&self) -> Option<(u32, u32)> {
        None
    }
    fn put_in(&mut self, _item: u32, _container: u32, _slot: u32) {}
    fn drop_item(&mut self, _item: u32) {}
    fn merge(&mut self, _from: u32, _to: u32) {}
    fn close_vendor(&mut self) {}
    fn set_combat_mode(&mut self, _mode: u32) {}
    fn attack(&mut self, _height: u32, _power: f32) {}
    fn stop_attack(&mut self) {}
    fn cast(&mut self, _spell: u32) {}
    fn stance(&self) -> Option<u32> {
        None
    }
    fn body(&self) -> (Option<dereth_client_sdk::primitives::Position>, bool) {
        (self.body, false)
    }
    fn radar(&mut self) -> Option<dereth_plugin_host_retail::radar_marks::RadarPanel> {
        self.radar
    }
    fn map(&mut self) -> Option<dereth_plugin_host_retail::map_marks::MapPanel> {
        self.map
    }
    fn game_viewport(&mut self) -> Option<(f32, f32, f32, f32)> {
        self.viewport
    }
    fn turn_to(&mut self, _degrees: f32) {}
    fn set_heading(&mut self, _degrees: f32) {}
    fn set_autorun(&mut self, _on: bool) {}
    fn hold_motion(&mut self, _motion: u32, _on: bool) {}
    fn hold_walk(&mut self, _on: bool) {}
    fn camera_control(&mut self, _control: u32, _on: bool) {}
    fn charge_jump(&mut self) {}
    fn jump(&mut self) {}
    fn put_down_jump(&mut self) {}
    fn press_movement_key(&mut self, _action: u32, _pressed: bool) {}
    fn player_options(&self) -> Option<(u32, u32)> {
        None
    }
    fn set_option(&mut self, _option: u32, _on: bool) {}
    fn open_vendor(&self) -> Option<u32> {
        None
    }
    fn show_panel(&mut self, _panel: u32, _shown: bool) {}
    fn next_action_number(&mut self) -> u32 {
        0
    }
    fn send_action(&mut self, _bytes: &[u8]) -> bool {
        false
    }
    fn return_action_number(&mut self) {}
    fn device(&mut self) -> Option<Box<dyn Device + '_>> {
        if self.no_device {
            return None;
        }
        Some(Box::new(Dev(&mut self.device)))
    }
}

/// The window's plugin and its window.
pub const PLUGIN: &str = "network.dereth.window";

/// A place or size in a snapshot, in pixels.
#[allow(clippy::cast_possible_truncation)]
pub fn px(v: &Value, key: &str) -> Option<f32> {
    v[key].as_f64().map(|v| v as f32)
}

/// A run of frames, a twentieth of a second apart.
pub struct Run<'a> {
    pub hooks: &'a Mutex<Option<Hooks>>,
    pub client: Screen<'a>,
    pub time: f64,
}

impl<'a> Run<'a> {
    pub fn new(hooks: &'a Mutex<Option<Hooks>>, table: &Table) -> Self {
        let mut device = FakeDevice::new(1);
        device.client_draws();
        Self {
            hooks,
            client: Screen {
                hooks,
                screen: Some(in_world(table)),
                chat: Vec::new(),
                device,
                no_device: false,
                body: None,
                viewport: None,
                radar: None,
                map: None,
            },
            time: 0.0,
        }
    }

    /// One frame, the client having drawn its own first.
    pub fn frame(&mut self) {
        self.time += 0.05;
        self.client.device.client_draws();
        on_frame(self.hooks, &mut self.client, self.time);
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// What the windows showed at the last frame.
    pub fn snapshot(&self) -> Value {
        let mut held = self.hooks.lock().expect("the hooks");
        held.as_mut().expect("hooks").windows().0.snapshot()
    }

    /// The window's place, `(x, y, w, h)`, as last drawn.
    pub fn window(&self) -> Option<(f32, f32, f32, f32)> {
        let snap = self.snapshot();
        let w = snap["windows"]
            .as_array()?
            .iter()
            .find(|w| w["plugin"] == PLUGIN)?
            .clone();
        let n = |k: &str| px(&w, k);
        Some((n("x")?, n("y")?, n("w")?, n("h")?))
    }

    /// The widest place a press acts on inside the window: its button (the close box is
    /// narrower).
    pub fn button(&self) -> (f32, f32) {
        let (x, y, w, h) = self.window().expect("the window is drawn");
        let snap = self.snapshot();
        let inside = |c: &Value| {
            let n = |k: &str| px(c, k).unwrap_or(-1.0);
            c["kind"] == "press"
                && n("x") >= x
                && n("y") >= y
                && n("x") + n("w") <= x + w
                && n("y") + n("h") <= y + h
        };
        let c = snap["controls"]
            .as_array()
            .expect("controls")
            .iter()
            .filter(|c| inside(c))
            .max_by(|a, b| a["w"].as_f64().partial_cmp(&b["w"].as_f64()).unwrap())
            .expect("a button in the window")
            .clone();
        let n = |k: &str| px(&c, k).expect("a place");
        (n("x") + n("w") / 2.0, n("y") + n("h") / 2.0)
    }

    pub fn event(&self, e: Event) -> Routed {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ms = (self.time * 1000.0) as u32;
        on_event(self.hooks, e, ms)
    }

    /// The window opened by its command, as the player would type it, and drawn.
    pub fn open_window(&mut self) {
        self.frames(2);
        self.client.say("/dereth");
        self.frames(3);
        assert!(self.window().is_some(), "{:#}", self.snapshot());
    }
}

/// A place in Holtburg, facing north.
pub fn in_holtburg() -> dereth_client_sdk::primitives::Position {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    )
}

/// Replay the recording `name`'s server messages until the player is in the world.
pub fn into_world(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, name: &str) -> f64 {
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(hooks, &b.payload);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
        let held = hooks.lock().expect("the hooks");
        if held
            .as_ref()
            .is_some_and(|h| h.game().world().player.is_some())
        {
            return t;
        }
    }
    panic!("{name} never put the player in the world");
}

/// The game actions of a use, a use on a target and a question's answer.
pub const USE: u32 = 0x0036;
pub const USE_ON: u32 = 0x0035;
pub const ANSWER: u32 = 0x0275;
/// A game event's envelope.
pub const GAME_EVENT: u32 = 0xF7B0;

/// A recorded session replayed into the hooks, up to the first action of a kind the player sent.
pub struct Replay {
    /// The player, and the last game event's number: a question made up after it comes next.
    pub player: u32,
    pub stamp: u32,
    /// The action the player sent there, whole, and when.
    pub action: Vec<u8>,
    pub time: f64,
}

/// Replay recording `name`'s messages both ways into `hooks` up to the first game action of kind
/// `kind` the player sent, which is not handed over.
pub fn replay_to(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    name: &str,
    kind: u32,
) -> Replay {
    let mut stamp = 0;
    for b in &Corpus::shared(name).blobs {
        let t = seconds(b);
        client.time = t;
        if b.dir == Direction::ServerToClient {
            if b.payload.len() >= 12 && word(&b.payload, 0) == GAME_EVENT {
                stamp = stamp.max(word(&b.payload, 8));
            }
            on_message(hooks, &b.payload);
        } else if action_of(b) == Some(kind) {
            let player = hooks
                .lock()
                .expect("the hooks")
                .as_ref()
                .and_then(|h| h.game().world().player)
                .expect("the player is in the world");
            return Replay {
                player: player.0,
                stamp,
                action: b.payload.clone(),
                time: t,
            };
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, client, t);
    }
    panic!("{name} has no action {kind:04X}");
}

/// The hooks running the test's plugin, in the world of a fake client, unhurried: a plugin's call
/// is never cut short by its time budget on a loaded machine.
pub fn hooks_with(table: &Table, packages: Vec<Package>) -> Mutex<Option<Hooks>> {
    let mut hooks = Hooks::with_packages(table, None, packages).expect("hooks");
    hooks.unhurried();
    Mutex::new(Some(hooks))
}

/// Run frames a second apart from `from` for `seconds` seconds; answers the time of the last.
pub fn frames(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, from: f64, seconds: u32) -> f64 {
    let mut now = from;
    for k in 1..=seconds {
        now = from + f64::from(k);
        client.time = now;
        on_frame(hooks, client, now);
    }
    now
}
