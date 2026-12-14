//! Behaviour: none (the host's own hook table against the installed client: every entry is where the table says)
//!
//! The installed client's program, laid out as it is mapped, passes the check whole: its image
//! base, link stamp, size and file version, every entry's signature at its address, every read's
//! anchor, and a detour planned at each detour's site.

use std::collections::BTreeMap;

use dereth_plugin_host_retail::hooks::arm;
use dereth_plugin_host_retail::image::Image;
use dereth_plugin_host_retail::table::Table;

/// The installed client's program, mapped: its headers, then each section at its place.
pub(crate) fn mapped(file: &[u8]) -> Vec<u8> {
    let u16_at = |o: usize| u16::from_le_bytes([file[o], file[o + 1]]) as usize;
    let u32_at =
        |o: usize| u32::from_le_bytes([file[o], file[o + 1], file[o + 2], file[o + 3]]) as usize;
    let pe = u32_at(0x3C);
    let optional = pe + 24;
    let size = u32_at(optional + 56);
    let headers = u32_at(optional + 60);
    let mut image = vec![0u8; size];
    image[..headers].copy_from_slice(&file[..headers]);
    let sections = optional + u16_at(pe + 20);
    for i in 0..u16_at(pe + 6) {
        let s = sections + 40 * i;
        let (virtual_size, at, raw_size, raw_at) = (
            u32_at(s + 8),
            u32_at(s + 12),
            u32_at(s + 16),
            u32_at(s + 20),
        );
        let n = raw_size.min(virtual_size);
        image[at..at + n].copy_from_slice(&file[raw_at..raw_at + n]);
    }
    image
}

#[test]
fn every_entry_of_the_table_is_where_it_says_in_the_installed_client() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let ours: BTreeMap<&str, u32> = [
        ("frame-presented", 0x6000_0000),
        ("line-typed", 0x6000_1000),
        ("scene-drawn", 0x6000_F000),
        ("message-arrived", 0x6000_2000),
        ("message-sending", 0x6000_3000),
        ("confirmation-asked", 0x6000_4000),
        ("fellowship-box-made", 0x6000_E000),
        ("plugin-list-asked", 0x6000_5000),
        ("plugin-asked", 0x6000_6000),
        ("player-moved", 0x6000_7000),
        ("palette-made", 0x6000_8000),
        ("palette-let-go", 0x6000_9000),
        ("make-device-call", 0x6000_B000),
        ("reset-device-call", 0x6000_C000),
        ("game-window-messages", 0x6000_D000),
        ("drop-made", 0x6000_E000),
    ]
    .into_iter()
    .collect();
    let armed = arm(
        &Image {
            base: table.client.image_base,
            bytes: &image,
        },
        &table,
        &ours,
        0x7000_0000,
    )
    .expect("the installed client passes the check");
    assert_eq!(armed.checked.matched.len(), table.entries.len());
    assert!(armed.checked.left_out.is_empty());
    // Every anchored value (the screens the host tells apart) is named where its anchor says.
    let values_off = dereth_plugin_host_retail::image::table_values_not_found(
        &Image {
            base: table.client.image_base,
            bytes: &image,
        },
        &table,
    );
    assert!(values_off.is_empty(), "{values_off:?}");
    let screens = &table.entry("screen-now").expect("screen-now").value_anchors;
    assert_eq!(
        screens.keys().map(String::as_str).collect::<Vec<_>>(),
        ["character_list", "disconnected", "in_world"]
    );
    assert_eq!(armed.detours.len(), 14);
}

mod casts;
/// The fake client and the plugin of the host's other tests.
#[path = "../cpu/common.rs"]
#[allow(dead_code)]
mod common;
mod fixes;
mod game_data;
mod keys;
mod land;
mod plans;
mod raises;
mod skin;

/// The client's take-back of a question put to the character (`question-taken-back`) takes the
/// question's kind and number on the stack and takes them off itself, and in the installed client
/// it has one caller: the handling of the server's withdrawal of a question, which checks the
/// message is `Character_ConfirmationDone` (`0x0276`) and passes its two words on.
#[test]
fn the_questions_take_back_takes_two_words_and_its_one_caller_is_the_servers_withdrawal() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let entry = table
        .entry("question-taken-back")
        .expect("question-taken-back");
    let at = entry.address as usize - base;
    // It reads its second and first arguments from the stack (`mov eax, [esp + 8]`,
    // `mov ecx, [esp + 4]`) and returns taking them off (`ret 8`).
    assert_eq!(
        image[at..at + 8],
        [0x8B, 0x44, 0x24, 0x08, 0x8B, 0x4C, 0x24, 0x04]
    );
    let ret = (0..0x20)
        .find(|&k| image[at + k] == 0xC2)
        .expect("it returns");
    assert_eq!(image[at + ret + 1..at + ret + 3], [0x08, 0x00]);
    // Every direct call of it in the client.
    let callers: Vec<usize> = (0..image.len() - 5)
        .filter(|&c| {
            image[c] == 0xE8 && {
                let rel =
                    i32::from_le_bytes([image[c + 1], image[c + 2], image[c + 3], image[c + 4]]);
                (c + 5).wrapping_add_signed(rel as isize) == at
            }
        })
        .collect();
    assert_eq!(callers.len(), 1, "{callers:X?}");
    let c = callers[0];
    // Just before it: `cmp edx, 0x276` on the message's type, then the message's two words
    // pushed (`mov edx, [eax]`, `mov eax, [eax + 4]`, `push eax`, `push edx`).
    assert!(
        image[c - 0x20..c]
            .windows(6)
            .any(|w| w == [0x81, 0xFA, 0x76, 0x02, 0x00, 0x00]),
        "{:02X?}",
        &image[c - 0x20..c]
    );
    assert_eq!(image[c - 7..c], [0x8B, 0x10, 0x8B, 0x40, 0x04, 0x50, 0x52]);
}

/// The client's keyboard and mouse handler (`input-manager`), as the installed client makes and
/// reads it: its one store at the table's global holds what the handler's maker made; that maker
/// puts its table of calls first, whose sixth call answers the double at the table's `last_input`;
/// the maker's own first call clears both its words; and the anchor's function, each frame, calls
/// that sixth call and compares the game's clock less it with twenty minutes.
/// Behaviour: none (a test path of the host's own: what a test's log says of the client's idle log-off)
#[test]
fn the_input_handlers_last_input_is_the_double_its_getter_answers_and_its_maker_clears() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let called = |c: usize| {
        let rel = i32::from_le_bytes([image[c + 1], image[c + 2], image[c + 3], image[c + 4]]);
        (c + 5).wrapping_add_signed(rel as isize)
    };
    let entry = table.entry("input-manager").expect("input-manager");
    let last = entry.field("last_input").expect("last_input") as usize;
    // `mov [global], eax`: one store, just after the call of the handler's maker.
    let global = entry.address.to_le_bytes();
    let stores: Vec<usize> = (0..image.len() - 5)
        .filter(|&o| image[o] == 0xA3 && image[o + 1..o + 5] == global)
        .collect();
    assert_eq!(stores.len(), 1, "{stores:x?}");
    let call = (stores[0] - 0x20..stores[0])
        .rev()
        .find(|&c| image[c] == 0xE8)
        .expect("the maker called");
    let maker = called(call);
    // The maker: its own first call, then `mov dword [esi], calls`.
    let body = &image[maker..maker + 0x20];
    let first = (0..0x20)
        .find(|&k| body[k] == 0xE8)
        .expect("its first call");
    let k = (0..0x1A)
        .find(|&k| body[k..k + 2] == [0xC7, 0x06])
        .expect("its table of calls put first");
    let calls = word(maker + k + 2) as usize - base;
    let getter = word(calls + 0x14) as usize - base;
    assert_eq!(
        image[getter..getter + 4],
        [0xDD, 0x41, u8::try_from(last).unwrap(), 0xC3],
        "fld qword [ecx + last_input]; ret"
    );
    // The first call clears both words (`xor ebx, ebx`, then `mov [esi + last_input], ebx` and
    // `mov [esi + last_input + 4], ebx`).
    let cleared = called(maker + first);
    let b = &image[cleared..cleared + 0x30];
    let zero = b
        .windows(2)
        .position(|w| w == [0x33, 0xDB])
        .expect("ebx zeroed");
    for f in [last, last + 4] {
        assert!(
            b[zero..]
                .windows(3)
                .any(|w| w == [0x89, 0x5E, u8::try_from(f).unwrap()]),
            "{f:#x} cleared"
        );
    }
    // Each frame: the handler's sixth call, then the clock less what it answers compared with a
    // constant of 1200 seconds.
    let anchor = entry.anchor.as_ref().expect("its anchor");
    let f = anchor.address as usize - base;
    let cmp = (f..f + 0x100)
        .find(|&o| image[o..o + 2] == [0xDC, 0x1D])
        .expect("a comparison");
    assert!(
        image[cmp - 0x10..cmp]
            .windows(3)
            .any(|w| w == [0xFF, 0x52, 0x14]),
        "the getter called just before"
    );
    let at = word(cmp + 2) as usize - base;
    let limit = f64::from_le_bytes(image[at..at + 8].try_into().unwrap());
    assert!((limit - 1200.0).abs() < f64::EPSILON, "{limit}");
}

/// The client's counts of its dialogs on screen (`dialogs-on-screen`, `grouped-dialogs-on-screen`)
/// are the two it asks whether any dialog is open by; and its close of a dialog by number, closing
/// one of a group, lowers the grouped count (`mov eax, [count]; dec eax; ...; mov [count], eax`).
/// Behaviour: none (a test path of the host's own: what a test reads of the client's dialogs)
#[test]
fn the_clients_dialogs_on_screen_are_counted_where_the_table_says() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let alone = table.entry("dialogs-on-screen").expect("dialogs-on-screen");
    let grouped = table
        .entry("grouped-dialogs-on-screen")
        .expect("grouped-dialogs-on-screen");
    // Both read in one function, the one that tells whether a dialog is open.
    assert_eq!(
        alone.anchor.as_ref().map(|a| a.address),
        grouped.anchor.as_ref().map(|a| a.address)
    );
    let count = grouped.address.to_le_bytes();
    let read = [&[0xA1][..], &count[..]].concat();
    let write = [&[0xA3][..], &count[..]].concat();
    // The close of a dialog by number: the one that walks the dialogs a test's question box is in.
    let lowered = (0..image.len() - 16).any(|o| {
        image[o..o + 5] == read[..]
            && image[o + 5] == 0x48
            && image[o + 6..o + 16].windows(5).any(|w| w == write)
    });
    assert!(lowered, "the grouped count lowered as a dialog closes");
}

/// The fellowship invitation's box (`fellowship-box-made`), as the installed client makes it and
/// hears it closed: the maker reads the panel's box at the table's `box` first (one up, it makes
/// none), stores the box it made there and the question's number at `question`; the client's
/// handling of an invitation calls it on the panel, from the part at `notices`; and the panel,
/// hearing a box closed (on that part), answers the question itself only while the box is still
/// the one it keeps: `if [box] == the box closed`, it clears it and sends the answer of the
/// fellowship's kind (four) with the number it keeps and the box's answer. So a box the host
/// closes after clearing the panel's claim sends nothing.
/// Behaviour: plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box
#[test]
fn the_fellowship_invitations_box_is_made_and_closed_where_the_table_says() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let made = table
        .entry("fellowship-box-made")
        .expect("fellowship-box-made");
    let field = |name: &str| made.field(name).expect(name);
    let (bx, question, notices) = (field("box"), field("question"), field("notices"));
    let m = made.address as usize - base;
    let body = &image[m..m + 0x200];
    let has = |code: [u8; 2], v: u32| {
        body.windows(6)
            .any(|w| w[..2] == code && w[2..] == v.to_le_bytes())
    };
    assert!(has([0x8B, 0x86], bx), "the box read first");
    assert!(has([0x89, 0x86], bx), "the box made kept");
    assert!(has([0x89, 0x86], question), "the question's number kept");
    // Its one caller: `lea ecx, [esi - notices]; call maker`.
    let calls: Vec<usize> = (0..image.len() - 5)
        .filter(|&c| {
            image[c] == 0xE8 && {
                let rel =
                    i32::from_le_bytes([image[c + 1], image[c + 2], image[c + 3], image[c + 4]]);
                (c + 5).wrapping_add_signed(rel as isize) == m
            }
        })
        .collect();
    assert_eq!(calls.len(), 1, "{calls:x?}");
    let c = calls[0];
    let back = (notices as i32).wrapping_neg().to_le_bytes();
    assert_eq!(image[c - 6..c - 2], [0x8D, 0x8E, back[0], back[1]]);
    assert_eq!(image[c - 2..c], back[2..]);
    // Hearing a box closed: `mov edx, [edi + box - notices]; cmp edx, [the box closed]; jne past;
    // ...; mov ecx, [edi + question - notices]; push answer; push ecx; push 4; mov [edi + box -
    // notices], ebx; call respond`, in one place in the client, and what it calls sends the answer
    // to a question (`Character_ConfirmationResponse`).
    let near = u8::try_from(bx - notices).unwrap();
    let num = u8::try_from(question - notices).unwrap();
    let guard = |w: &[u8]| {
        w[..3] == [0x8B, 0x57, near]
            && w[3..8] == [0x3B, 0x54, 0x24, 0x24, 0x75]
            && w[9..17] == [0x0F, 0xB6, 0x44, 0x24, 0x28, 0x8B, 0x4F, num]
            && w[17..21] == [0x50, 0x51, 0x6A, 0x04]
            && w[21..24] == [0x89, 0x5F, near]
            && w[24] == 0xE8
    };
    let at: Vec<usize> = (0..image.len() - 29)
        .filter(|&o| guard(&image[o..o + 29]))
        .collect();
    assert_eq!(at.len(), 1, "{at:x?}");
    let call = at[0] + 24;
    let rel = i32::from_le_bytes([
        image[call + 1],
        image[call + 2],
        image[call + 3],
        image[call + 4],
    ]);
    let respond = (call + 5).wrapping_add_signed(rel as isize);
    assert!(
        image[respond..respond + 0x80]
            .windows(6)
            .any(|w| w == [0xC7, 0x02, 0x75, 0x02, 0x00, 0x00]),
        "the answer to a question built"
    );
}

/// The plugins' travel reads the places the game's own data names (its towns, landmarks and
/// houses) from the installed client's data files, off the client's thread, and offers them once
/// read: Holtburg among them.
/// Behaviour: plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client
#[test]
fn the_travel_reads_the_games_own_places_from_the_installed_data() {
    use dereth_plugin_host_retail::travel::RetailTravel;
    let store = dereth_dat::RetailDatStore::open_dir(&dereth_dat::testing::dat_dir())
        .expect("the installed client's data files");
    let mut t = RetailTravel::default();
    t.read_map_places(std::sync::Arc::new(store));
    let world = dereth_client_sdk::model::World::default();
    // Waited for as it is read; the bound guards against a hang only.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while t.map_places().is_none() {
        assert!(std::time::Instant::now() < until, "never read");
        std::thread::sleep(std::time::Duration::from_millis(20));
        t.step(None, &world, &Nowhere, false, 0.0);
    }
    let places = t.map_places().expect("read");
    assert!(
        places.iter().any(|p| p.name == "Holtburg"),
        "{}",
        places.len()
    );
}

/// Where nothing stands.
struct Nowhere;

impl dereth_client_sdk::runtime::frame_hook::Places for Nowhere {
    fn player(&self) -> Option<dereth_client_sdk::primitives::Position> {
        None
    }
    fn object(
        &self,
        _id: dereth_client_sdk::primitives::ObjectId,
    ) -> Option<dereth_client_sdk::primitives::Position> {
        None
    }
    fn autorun(&self) -> bool {
        false
    }
}

/// The camera's controller, as the installed client builds and calls it: where the world view
/// keeps it, the part of it the camera's keys call (its handler of actions), and where that
/// handler finds the current camera set are each what the table says. The client's setup stores
/// what the controller's constructor made at the world view's field; that constructor puts, at
/// the table's handler offset, a table of calls whose second is the table's `camera-control`; it
/// clears the current camera set at the table's offset; and the handler reads the set at that
/// offset from the part it is called on.
#[test]
fn the_camera_controller_is_built_and_called_as_the_table_says() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let u32_at = |va: usize| {
        let o = va - base;
        u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]])
    };
    let control = table.entry("camera-control").expect("camera-control");
    let field = |name: &str| control.field(name).expect(name);
    let (callback, current_set) = (field("callback"), field("current_set"));
    let manager_field = table
        .entry("world-view")
        .and_then(|e| e.field("camera_manager"))
        .expect("camera_manager");
    // The handler reads the camera set at `current_set` less the handler's place in the
    // controller, from the part it is called on: `mov ecx, [esi + that]`.
    let handler = control.address as usize;
    let read = (0..0x40)
        .find(|&k| image[handler - base + k..handler - base + k + 2] == [0x8B, 0x8E])
        .expect("the handler reads its camera set");
    assert_eq!(u32_at(handler + read + 2), current_set - callback);
    // The setup's store of the controller: `mov [esi + camera_manager], eax`, a few bytes after
    // the call that made it; each call shortly before such a store is a candidate.
    let mut store = Vec::new();
    for o in 16..image.len().saturating_sub(6) {
        if image[o..o + 2] == [0x89, 0x86]
            && u32::from_le_bytes([image[o + 2], image[o + 3], image[o + 4], image[o + 5]])
                == manager_field
        {
            for k in 5..=16 {
                let c = o - k;
                if image[c] == 0xE8 {
                    let rel = i32::from_le_bytes([
                        image[c + 1],
                        image[c + 2],
                        image[c + 3],
                        image[c + 4],
                    ]);
                    let target = (base + c + 5).wrapping_add_signed(rel as isize);
                    if target > base && target < base + image.len() - 0x200 {
                        store.push(target);
                    }
                }
            }
        }
    }
    // Of the constructors called just before such a store, the controller's: it writes its
    // handler's table at `callback` (`mov dword [esi + callback], table`; the last such write is
    // the one that stays) and clears the current camera set (`mov [esi + current_set], edi`).
    let built = store.iter().any(|&ctor| {
        let at = ctor - base;
        let body = &image[at..at + 0x200];
        let tables: Vec<usize> = (0..0x40)
            .filter(|&k| body[k..k + 3] == [0xC7, 0x46, u8::try_from(callback).unwrap()])
            .map(|k| u32_at(ctor + k + 3) as usize)
            .collect();
        let clears = (0..0x1FA)
            .any(|k| body[k..k + 2] == [0x89, 0xBE] && u32_at(ctor + k + 2) == current_set);
        tables
            .last()
            .is_some_and(|&t| u32_at(t + 4) as usize == handler)
            && clears
    });
    assert!(
        built,
        "no constructor stored at the world view's field builds the controller"
    );
}

/// The client's handler of the movement keys and its put-down of a charging jump are what the
/// table says, in the installed client. The handler (`player-moved`) takes the actions from the
/// table's first movement key to its last as one range and reads each one's press at the table's
/// `pressed`. The command interpreter's table of calls holds that handler second; its jump key, pressed, calls the slot holding the table's
/// `charge-jump` and, let go, the one holding `jump`; and the slot holding `put-down-jump` is the
/// one the interpreter's own loss of the character's movement to the server ends by.
#[test]
fn the_movement_keys_handler_and_the_jumps_put_down_are_where_the_table_says() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let u32_at = |va: usize| {
        let o = va - base;
        u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]])
    };
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let handler = entry("player-moved");
    let at = handler.address as usize - base;
    let body = &image[at..at + 0x170];
    let find = |pattern: &[u8]| body.windows(pattern.len()).position(|w| w == pattern);
    // The range: `add eax, -first` then `cmp eax, last - first`.
    let first = handler.value("first_key").expect("first_key");
    let last = handler.value("last_key").expect("last_key");
    let below = u8::try_from(0x100 - first).expect("a byte");
    let span = u8::try_from(last - first).expect("a byte");
    assert!(
        find(&[0x83, 0xC0, below, 0x83, 0xF8, span]).is_some(),
        "the handler takes the keys as one range"
    );
    // Each press read from the action: `movzx eax, byte [edi + pressed]`.
    let pressed = u8::try_from(handler.field("pressed").expect("pressed")).expect("a byte");
    assert!(find(&[0x0F, 0xB6, 0x47, pressed]).is_some());
    // The interpreter's table of calls: the one whose second is the handler.
    let tables: Vec<usize> = (0..image.len() - 0x100)
        .step_by(4)
        .map(|o| base + o)
        .filter(|&t| u32_at(t + 4) == handler.address)
        .collect();
    let [calls] = tables[..] else {
        panic!("not one table of calls holds the handler second: {tables:x?}");
    };
    // The handler's calls through that table (`call [reg + slot]`), in order: the jump key's
    // press calls the charge, and its letting go, after it, the leap.
    let through: Vec<(usize, u32)> = body
        .windows(3)
        .enumerate()
        .filter(|(_, w)| w[0] == 0xFF && (0x50..=0x57).contains(&w[1]))
        .map(|(k, w)| (k, u32_at(calls + w[2] as usize)))
        .collect();
    let call_of = |entry: u32| through.iter().find(|&&(_, f)| f == entry).map(|&(k, _)| k);
    let charge = call_of(entry("charge-jump").address).expect("the jump key's press");
    let leap = call_of(entry("jump").address).expect("the jump key's letting go");
    assert!(charge < leap);
    // The loss of control: one of the interpreter's calls sets it under the server's control and
    // ends by a jump through the table to the put-down: `jmp [edx + slot]`.
    let put_down = entry("put-down-jump").address;
    let ends_by_put_down = (0..64).any(|k| {
        let f = u32_at(calls + 4 * k) as usize;
        if f <= base || f >= base + image.len() - 0x40 {
            return false;
        }
        let code = &image[f - base..f - base + 0x40];
        code.windows(3)
            .any(|w| w[0] == 0xFF && w[1] == 0x62 && u32_at(calls + w[2] as usize) == put_down)
            && code.windows(7).any(|w| w == [0xC7, 0x46, 0x34, 1, 0, 0, 0])
    });
    assert!(ends_by_put_down, "the loss of control puts the jump down");
}

/// The plugins' sounds go through the client's own start of a voice and its own copy of a sound's
/// buffer into a voice: the start reads how much a sound is wanted and its buffer at the table's
/// places, the copy reads a buffer's system buffer, tag, size, placing and wave at the table's
/// places and the sound interface at the device's field, and the voices stand as far apart as the
/// table says.
#[test]
fn the_sounds_places_are_where_the_clients_own_start_and_copy_read_them() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base as usize;
    let entry = |name: &str| table.entry(name).expect(name);
    let byte = |entry_name: &str, field: &str| {
        u8::try_from(entry(entry_name).field(field).expect(field)).expect("a byte's offset")
    };
    let holds = |at: u32, len: usize, instruction: &[u8]| {
        let at = at as usize - base;
        image[at..at + len]
            .windows(instruction.len())
            .any(|w| w == instruction)
    };
    let start = entry("sound-voice-start").address;
    // `fcomp [ebp + wanted]` and `mov ecx, [ebp + buffer]`, the sound at `ebp`.
    assert!(holds(
        start,
        0x160,
        &[0xD8, 0x5D, byte("sound-voice-start", "priority")]
    ));
    assert!(holds(
        start,
        0x160,
        &[0x8B, 0x4D, byte("sound-voice-start", "template")]
    ));
    // The copy, where the no-data id is read: the buffer it copies at `edi`.
    let copy = entry("no-data-id")
        .anchor
        .as_ref()
        .expect("its anchor")
        .address;
    for (op, field) in [
        ([0x8B, 0x4F], "buffer"),
        ([0x8B, 0x47], "size"),
        ([0x8B, 0x4F], "tag"),
        ([0x8B, 0x57], "placed"),
        ([0x8B, 0x47], "wave"),
    ] {
        assert!(
            holds(
                copy,
                0x70,
                &[op[0], op[1], byte("sound-voice-start", field)]
            ),
            "{field}"
        );
    }
    // `mov eax, [eax + interface]`, the device in `eax`.
    assert!(holds(
        copy,
        0x70,
        &[0x8B, 0x40, byte("sound-device", "direct_sound")]
    ));
    // The voices' place: `shl eax, 4`, so each stands sixteen bytes on.
    let voices = entry("sound-voices")
        .anchor
        .as_ref()
        .expect("its anchor")
        .address;
    assert!(holds(voices, 0x10, &[0xC1, 0xE0, 0x04]));
    assert_eq!(entry("sound-voices").field("stride"), Some(16));
}
