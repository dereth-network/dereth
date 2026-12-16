//! The client fixes against the installed client: each patch site is where the hook table says,
//! with the client's own bytes there for the fix to change.

use std::collections::BTreeMap;

use dereth_plugin_host_retail::image::Image;
use dereth_plugin_host_retail::table::Table;

use crate::mapped;

/// The installed client holds the client's own bytes at every patch of the client fixes, each
/// where the table says: the palette fix's two sites are stock, the fix on by default would patch
/// both, changing one byte at each, and the site and its bytes are those of the table.
/// Behaviour: plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended
#[test]
fn every_client_fix_patch_is_where_the_table_says_and_stock_in_the_installed_client() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    use dereth_plugin_host_retail::image::{patch_state, PatchState};
    use dereth_plugin_host_retail::table::Kind;
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let img = Image {
        base: table.client.image_base,
        bytes: &image,
    };
    let patches: Vec<_> = table
        .entries
        .iter()
        .filter(|e| e.kind == Kind::Patch && e.group == "palette-leak")
        .collect();
    assert_eq!(patches.len(), 2);
    for e in &patches {
        assert_eq!(patch_state(&img, e), Some(PatchState::Stock), "{}", e.name);
        let p = e.patch.as_ref().expect("its bytes");
        let o = (e.address + p.at - table.client.image_base) as usize;
        assert_eq!(&image[o..o + p.from.len()], p.from.as_slice(), "{}", e.name);
    }
    let palette = Switches::only("palette-leak");
    let planned = plan(&img, &table, &palette);
    assert_eq!(planned.writes.len(), 2, "{:?}", planned.log);
    for (at, bytes) in &planned.writes {
        let o = (*at - table.client.image_base) as usize;
        let differs = bytes
            .iter()
            .zip(&image[o..o + bytes.len()])
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differs, 1, "one byte changed at each site");
    }
}

/// The client's code section: where it starts, and its bytes, from the installed client's headers.
fn code_section(file: &[u8], image: &[u8], base: u32) -> (u32, Vec<u8>) {
    let u16_at = |o: usize| u16::from_le_bytes([file[o], file[o + 1]]) as usize;
    let u32_at =
        |o: usize| u32::from_le_bytes([file[o], file[o + 1], file[o + 2], file[o + 3]]) as usize;
    let pe = u32_at(0x3C);
    let sections = pe + 24 + u16_at(pe + 20);
    (0..u16_at(pe + 6))
        .map(|i| sections + 40 * i)
        .find(|&s| &file[s..s + 6] == b".text\0")
        .map(|s| {
            let (size, at) = (u32_at(s + 8), u32_at(s + 12));
            (
                base + u32::try_from(at).expect("an address"),
                image[at..at + size].to_vec(),
            )
        })
        .expect("a code section")
}

/// The large-address fix's places are exactly the client's padding to four bytes by a signed
/// remainder: a scan of the installed client's whole code for that shape, with the client's own
/// mask, finds the table's places, no more and no fewer; each is stock; and the fix, on by
/// default, clears the mask's sign bit at each, one byte a place.
/// Behaviour: plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended
#[test]
fn the_large_address_fix_patches_every_signed_padding_in_the_installed_client_and_nothing_else() {
    use dereth_plugin_host_retail::fixes::{find_shape, plan, Switches};
    use dereth_plugin_host_retail::image::{patch_set_states, PatchState};
    use dereth_plugin_host_retail::table::Kind;
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let img = Image {
        base,
        bytes: &image,
    };
    let set = table
        .entries
        .iter()
        .find(|e| e.kind == Kind::PatchSet && e.group == "large-address")
        .expect("the large-address fix's places");
    let p = set.patch.as_ref().expect("its bytes");
    let shape = set.shape.as_deref().expect("its shape");
    let (code_at, code) = code_section(&file, &image, base);
    let found = find_shape(shape, &code, code_at, p.from[0]);
    assert_eq!(found, set.sites, "the scan and the table differ");
    let states = patch_set_states(&img, set);
    assert!(states
        .iter()
        .all(|(_, s)| matches!(s, Some((_, PatchState::Stock)))));
    let large = Switches::only("large-address");
    let planned = plan(&img, &table, &large);
    assert_eq!(planned.writes.len(), set.sites.len(), "{:?}", planned.log);
    for (at, bytes) in &planned.writes {
        let o = (*at - base) as usize;
        assert_eq!(image[o], p.from[0]);
        assert_eq!(bytes, &p.to);
    }
}

/// The palette count's hooks are where the table says in the installed client: each of the two
/// return points it tells the modified-palette makers by lies right after a call to the palettes'
/// maker, inside that maker, before its patch; and the count of references it reads is the one the
/// makers raise (the patched instruction's operand).
/// Behaviour: plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended
#[test]
fn the_palette_counts_return_points_follow_a_call_to_the_palettes_maker_in_each_maker() {
    use dereth_plugin_host_retail::image::entry_matches;
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let img = Image {
        base,
        bytes: &image,
    };
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let made = entry("palette-made");
    let let_go = entry("palette-let-go");
    assert!(entry_matches(&img, made) && entry_matches(&img, let_go));
    for (value, maker) in [
        ("copy_return", "palette-copy-extra-reference"),
        ("swaps_return", "palette-copy-with-swaps-extra-reference"),
    ] {
        let back = made.value(value).expect(value);
        let maker = entry(maker);
        let patch = maker.patch.as_ref().expect("its patch");
        let site = maker.address + patch.at;
        assert!(maker.address < back && back < site, "{value}");
        let call = (back - 5 - base) as usize;
        assert_eq!(image[call], 0xE8, "{value}");
        let rel = i32::from_le_bytes([
            image[call + 1],
            image[call + 2],
            image[call + 3],
            image[call + 4],
        ]);
        assert_eq!(back.wrapping_add_signed(rel), made.address, "{value}");
        // The count the maker raises is the one the count reads.
        let count = let_go.field("count").expect("count");
        assert_eq!(u32::from(patch.from[2]), count, "{value}");
    }
}

/// The name of the system function the client calls through the pointer at `slot`: the client
/// binds those it calls so on first use, the pointer at first naming a stub that loads the
/// function by name (it pushes the pointer's own place and the name, then binds it); none when it
/// doesn't.
fn bound_at(image: &[u8], base: u32, slot: u32) -> Option<String> {
    let u32_at = |va: u32| {
        let o = va.checked_sub(base)? as usize;
        image
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let stub = u32_at(slot)?;
    let o = stub.checked_sub(base)? as usize;
    let code = image.get(o..o + 0x20)?;
    let push_slot = code
        .windows(5)
        .position(|w| w[0] == 0x68 && w[1..] == slot.to_le_bytes())?;
    let at = push_slot + 5;
    if code.get(at)? != &0x68 {
        return None;
    }
    let name = u32::from_le_bytes([code[at + 1], code[at + 2], code[at + 3], code[at + 4]]);
    let n = name.checked_sub(base)? as usize;
    let text = image.get(n..n + 64)?;
    let end = text.iter().position(|&b| b == 0)?;
    Some(String::from_utf8_lossy(&text[..end]).into_owned())
}

/// The shared-data fix's two places are what the table says in the installed client, each stock
/// and each changed by one byte. The single-instance place is the branch to the client's refusal
/// (the comparison with "it exists already" before it; the refusal's message falls through from it,
/// and its target is the not-running answer). The share mode is the third argument the client hands
/// the system's file opening, `CreateFileW` (seven pushes, the share mode third from the call,
/// after the name and the access), so read and write sharing is all it changes.
/// Behaviour: plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended
#[test]
fn the_shared_data_fixes_places_are_the_refusals_branch_and_the_data_files_share_mode() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    use dereth_plugin_host_retail::image::{patch_state, PatchState};
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let img = Image {
        base,
        bytes: &image,
    };
    let site = |name: &str| {
        let e = table.entry(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(patch_state(&img, e), Some(PatchState::Stock), "{name}");
        let p = e.patch.as_ref().expect("its bytes");
        (e.address + p.at, p.clone())
    };
    // The refusal's branch: `cmp eax, <it exists already>`, then `jne` over the message to the
    // not-running answer, `xor al, al`.
    let (refusal, p) = site("single-instance-refusal");
    let o = (refusal - base) as usize;
    assert_eq!(image[o - 5], 0x3D);
    assert_eq!(image[o], p.from[0]);
    let target = o + 2 + image[o + 1] as usize;
    assert_eq!(image[target..target + 2], [0x32, 0xC0]);
    let message = [0x68, 0xCC, 0x00, 0x00, 0x00];
    assert!(
        image[o + 2..target].windows(5).any(|w| w == message),
        "the refusal's message falls through"
    );
    // The share mode: `mov ecx, <share>`, then the call's seven pushes, the share third from it.
    let (share, p) = site("data-file-share-mode");
    let o = (share - base) as usize;
    assert_eq!(image[o - 1], 0xB9);
    assert_eq!(image[o], p.from[0]);
    let call = (o..o + 0x20)
        .find(|&k| image[k..k + 2] == [0xFF, 0x15])
        .expect("the call");
    let slot = u32::from_le_bytes([
        image[call + 2],
        image[call + 3],
        image[call + 4],
        image[call + 5],
    ]);
    let name = bound_at(&image, base, slot).expect("a bound system function");
    assert!(name.ends_with("CreateFileW"), "{name}");
    let between = &image[o + 4..call];
    assert_eq!(
        between,
        [0x6A, 0x00, 0x6A, 0x00, 0x52, 0x6A, 0x00, 0x51, 0x50, 0x8B, 0x44, 0x24, 0x2C, 0x50]
    );
    // On by default, one byte at each.
    let planned = plan(&img, &table, &Switches::only("shared-data"));
    assert_eq!(
        planned.writes,
        [(refusal, vec![0xEB]), (share, vec![0x03])],
        "{:?}",
        planned.log
    );
}

/// The name the client imports through the slot at `slot` of its import table; none when no
/// import uses that slot.
fn import_at(image: &[u8], base: u32, slot: u32) -> Option<String> {
    let u32_at = |o: usize| {
        image
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let pe = u32_at(0x3C)?;
    let mut d = u32_at(pe + 24 + 96 + 8)?;
    let slot = slot.checked_sub(base)? as usize;
    loop {
        let (names, iat) = (u32_at(d)?, u32_at(d + 16)?);
        if iat == 0 {
            return None;
        }
        let mut k = 0;
        while u32_at(iat + 4 * k)? != 0 {
            if iat + 4 * k == slot {
                let hint = u32_at(names + 4 * k)?;
                let name = image.get(hint + 2..)?;
                let end = name.iter().position(|&b| b == 0)?;
                return Some(String::from_utf8_lossy(&name[..end]).into_owned());
            }
            k += 1;
        }
        d += 20;
    }
}

/// The client paces itself while it isn't the application in use, by the active flag the table
/// names (`client-active`): the flag is read first and, off, the frame is slept out to 99 ms, so a
/// client behind draws about ten frames a second.
/// Behaviour: none (a test path of the host's own: a test's client kept behind)
#[test]
fn the_client_paces_itself_to_ten_frames_a_second_while_not_in_use() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    // The client's pacing: the active flag read first; not active, `99 - elapsed` slept.
    let active = entry("client-active");
    let anchor = active.anchor.as_ref().expect("its anchor");
    let f = at(anchor.address);
    assert_eq!(image[f], 0xA0);
    assert_eq!(word(f + 1), active.address);
    let body = &image[f..f + 0x38];
    let jne = body
        .iter()
        .position(|&b| b == 0x75)
        .expect("the branch on active");
    let over = jne + 2 + body[jne + 1] as usize;
    let paced = &body[jne + 2..over];
    assert!(
        paced.windows(3).any(|w| w == [0x83, 0xF8, 0x63]),
        "compared with 99"
    );
    assert!(
        paced
            .windows(5)
            .any(|w| w == [0xBE, 0x63, 0x00, 0x00, 0x00]),
        "99 less the time"
    );
    // Then `push esi; call [Sleep]`.
    assert_eq!(body[over], 0x56);
    assert_eq!(body[over + 1..over + 3], [0xFF, 0x15]);
    let slot = word(f + over + 3);
    assert_eq!(import_at(&image, base, slot).as_deref(), Some("Sleep"));
}

/// A test's client kept behind: the client's own window code is what the table says in the
/// installed client. It makes its window with "visible" in the style (`or eax, 0x10000000`) only
/// when it is to show it, the same flag its first showing is under, and passes that style to
/// `CreateWindowExA`; the patch clears the bit. Its first showing passes "shown normally" to `ShowWindow` (the patch passes
/// "shown at its normal size, not in use"), then it calls
/// `UpdateWindow`, then `SetForegroundWindow`, `SetActiveWindow` and `SetWindowPos` (the three
/// the jump passes over, to just past the last); and its two later placements pass flags to
/// `SetWindowPos` without "not activated". The five changes are a style bit, one byte, two bytes,
/// and a flag bit each.
/// Behaviour: none (a test path of the host's own: a test's client kept behind)
#[test]
fn a_tests_client_is_kept_behind_by_changing_only_its_own_window_calls() {
    use dereth_plugin_host_retail::fixes::{plan_test, START_BEHIND};
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let img = Image {
        base,
        bytes: &image,
    };
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    // The import called at `o` (`call [slot]`).
    let called = |o: usize| {
        assert_eq!(image[o..o + 2], [0xFF, 0x15], "a call at {o:#x}");
        import_at(&image, base, word(o + 2)).expect("an import")
    };
    let site = |name: &str| {
        let e = table.entry(name).unwrap_or_else(|| panic!("{name}"));
        let p = e.patch.as_ref().expect("its bytes");
        ((e.address + p.at - base) as usize, p.clone())
    };
    // `test al, al; mov [esp + style], edx; je past; mov eax, edx; or eax, 0x10000000;
    // mov [esp + style], eax`: the window's style, "visible" added under the flag read just
    // before (`mov al, [esp + flag]`), which is the flag the first showing reads too.
    let (o, p) = site("game-window-made-visible");
    assert_eq!(image[o - 4..o + 1], [0x0D, 0x00, 0x00, 0x00, 0x10]);
    assert_eq!(image[o - 12..o - 8], [0x89, 0x54, 0x24, 0x10]);
    assert_eq!(image[o + 1..o + 5], [0x89, 0x44, 0x24, 0x10]);
    assert_eq!(
        (p.from.as_slice(), p.to.as_slice()),
        (&[0x10][..], &[0x00][..])
    );
    let flag = &image[o - 0x25..o - 0x1E];
    assert_eq!(flag[..3], [0x8A, 0x84, 0x24]);
    let shown = table.entry("game-window-first-shown").expect("first shown");
    let s = (shown.address - base) as usize;
    assert_eq!(image[s..s + 7], *flag, "the same flag decides both");
    // The style is read back from the same place and pushed for `CreateWindowExA`, the next
    // window call.
    let create = (o..o + 0x200)
        .find(|&k| image[k..k + 2] == [0xFF, 0x15] && called(k) == "CreateWindowExA")
        .expect("the window is made");
    assert!(image[o..create]
        .windows(4)
        .any(|w| w == [0x8B, 0x54, 0x24, 0x10]));
    // `push 1; push hwnd; call [ShowWindow]`, which the patch makes "shown at its normal size, not
    // in use" (4): neither minimized nor made the window in use.
    let (o, p) = site("game-window-first-shown");
    assert_eq!(image[o - 1..o + 1], [0x6A, 0x01]);
    assert_eq!(called(o + 2), "ShowWindow");
    assert_eq!(p.to, [0x04]);
    // Then `call [UpdateWindow]`; at the patch, the three calls bringing it forward, each one
    // `mov reg, [hwnd]; push reg; call [..]`; the jump lands just past the last.
    let (o, p) = site("game-window-brought-forward");
    assert_eq!(called(o - 6), "UpdateWindow");
    assert_eq!(called(o + 7), "SetForegroundWindow");
    assert_eq!(called(o + 20), "SetActiveWindow");
    let target = o + 2 + p.to[1] as usize;
    assert_eq!(called(target - 6), "SetWindowPos");
    // The two placements: their flags pushed first, without "not activated" (0x10).
    for (name, call_after) in [("game-window-restyled", 12), ("game-window-placed", 0x18)] {
        let (o, p) = site(name);
        assert_eq!(image[o] & 0x10, 0, "{name}");
        assert_eq!(
            p.to[0],
            p.from[0]
                | 0x10
                | if name == "game-window-placed" {
                    0x04
                } else {
                    0
                }
        );
        assert_eq!(called(o + call_after), "SetWindowPos", "{name}");
    }
    let planned = plan_test(&img, &table, START_BEHIND);
    assert_eq!(planned.writes.len(), 5, "{:?}", planned.log);
}

/// The full-screen fallback's two redirects in the installed client: each replaces the client's
/// call of the sixteenth method of a graphics object (making the device, and resetting the
/// renderer's device) with the same arguments pushed and a call of the host's, which returns where
/// the client's call did, to the client's own check of the answer for a device lost for now.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn the_full_screen_fallbacks_calls_are_the_devices_own_and_their_answer_is_checked_by_the_client() {
    use dereth_plugin_host_retail::hooks::arm;
    const DEVICE_LOST: [u8; 4] = 0x8876_0868_u32.to_le_bytes();
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let renderer = table.entry("render-device").expect("the renderer");
    let device_field = renderer.field("device").expect("its device");
    // The client's own check of the answer, in the bytes after the call.
    let checks_lost = |back: usize| {
        image[back..back + 48]
            .windows(6)
            .any(|w| w[0] == 0x81 && w[1] & 0xF8 == 0xF8 && w[2..] == DEVICE_LOST)
    };

    // Resetting: the renderer's device, its method sixteen, two arguments.
    let e = table.entry("reset-device-call").expect("the reset");
    let p = e.patch.as_ref().expect("its bytes");
    let o = at(e.address);
    assert_eq!(image[o..o + 2], [0x8B, 0x0D], "the renderer read");
    assert_eq!(word(o + 2), renderer.address);
    assert_eq!(image[o + 6..o + 8], [0x8B, 0x81]);
    assert_eq!(word(o + 8), device_field);
    let site = o + p.at as usize;
    assert_eq!(image[site..site + p.from.len()], p.from[..]);
    assert_eq!(
        image[site + p.from.len() - 3..site + p.from.len()],
        [0xFF, 0x52, 0x40],
        "method sixteen"
    );
    assert_eq!(p.to[..], p.from[2..p.from.len() - 3], "the same two pushes");
    assert!(checks_lost(site + p.from.len()));

    // Making: the graphics object's method sixteen, the device going where the renderer keeps it.
    let e = table.entry("make-device-call").expect("the make");
    let p = e.patch.as_ref().expect("its bytes");
    let o = at(e.address);
    assert_eq!(
        image[o + 10..o + 12],
        [0x8D, 0x8E],
        "the made device's place"
    );
    assert_eq!(word(o + 12), device_field);
    let site = o + p.at as usize;
    assert_eq!(image[site..site + p.from.len()], p.from[..]);
    assert_eq!(
        image[site + p.from.len() - 3..site + p.from.len()],
        [0xFF, 0x52, 0x40],
        "method sixteen"
    );
    // Two loads pushed become two pushes of the same places, then the object.
    assert_eq!(p.from[..2], [0x8B, 0x8E]);
    assert_eq!(p.from[7..9], [0x8B, 0x8E]);
    assert_eq!(p.to[..2], [0xFF, 0xB6]);
    assert_eq!(p.to[6..8], [0xFF, 0xB6]);
    assert_eq!(p.to[2..6], p.from[2..6]);
    assert_eq!(p.to[8..12], p.from[9..13]);
    assert_eq!(p.to[12], 0x50);
    assert!(checks_lost(site + p.from.len()));

    // Both armed in the installed client.
    let ours = [
        ("make-device-call", 0x6000_B000),
        ("reset-device-call", 0x6000_C000),
    ]
    .into_iter()
    .chain(
        [
            "frame-presented",
            "line-typed",
            "scene-drawn",
            "message-arrived",
            "message-sending",
            "confirmation-asked",
            "fellowship-box-made",
            "plugin-list-asked",
            "plugin-asked",
            "player-moved",
            "palette-made",
            "palette-let-go",
            "game-window-messages",
            "drop-made",
        ]
        .into_iter()
        .zip((0..).map(|i| 0x6100_0000 + i * 0x1000)),
    )
    .collect();
    let armed = arm(
        &Image {
            base,
            bytes: &image,
        },
        &table,
        &ours,
        0x7000_0000,
    )
    .expect("the installed client passes the check");
    assert_eq!(
        armed
            .redirects
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["make-device-call", "reset-device-call"]
    );
}

/// The view fit's places in the installed client: the finder of the interface's elements is the
/// one the client calls on the keeper the table reads; the 3D view's number is the one the
/// layouts name before resizing and then moving an element through its methods at the places the
/// table gives; those two methods sit side by side, at those places, in one table of methods in
/// the client; and the display's size is what the client asks of the renderer the table reads.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fits_places_are_the_clients_own_and_are_used_as_the_client_uses_them() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let (code_at, code) = code_section(&file, &image, base);
    // The direct calls of `target` in the client's code, by where each is.
    let calls_of = |target: u32| -> Vec<usize> {
        (0..code.len().saturating_sub(5))
            .filter(|&o| {
                code[o] == 0xE8 && {
                    let rel =
                        u32::from_le_bytes([code[o + 1], code[o + 2], code[o + 3], code[o + 4]]);
                    code_at
                        .wrapping_add(u32::try_from(o).unwrap())
                        .wrapping_add(5)
                        .wrapping_add(rel)
                        == target
                }
            })
            .map(|o| at(code_at) + o)
            .collect()
    };

    // The finder: called once, on the keeper read through `ui-elements`, right after its anchor.
    let keeper = entry("ui-elements");
    let anchor = keeper.anchor.as_ref().expect("its anchor");
    let find = entry("find-ui-element");
    let callers = calls_of(find.address);
    assert_eq!(callers, [at(anchor.address) + 15], "the anchor's call");
    assert_eq!(word(at(anchor.address) + 2), keeper.address);

    // The 3D view's number, then the layouts' resizing and moving through the element's methods.
    let id_at = at(find.value_anchors["world_view"].address);
    assert_eq!(word(id_at + 1), find.value("world_view").unwrap());
    assert_eq!(image[id_at + 5], 0xE9, "on to the layouts' common code");
    let common = (id_at + 10).wrapping_add(word(id_at + 6) as usize);
    let resize = entry("view-resize");
    let moved = entry("view-move");
    let (r, m) = (
        resize.value("method").unwrap(),
        moved.value("method").unwrap(),
    );
    let slots: Vec<u8> = image[common..common + 48]
        .windows(3)
        .filter(|w| w[0] == 0xFF && (0x50..=0x57).contains(&w[1]))
        .map(|w| w[2])
        .collect();
    assert_eq!(
        slots,
        [u8::try_from(r * 4).unwrap(), u8::try_from(m * 4).unwrap()]
    );

    // The two methods side by side at those places in one table of methods.
    let pair: Vec<u8> = [moved.address, resize.address]
        .iter()
        .flat_map(|a| a.to_le_bytes())
        .collect();
    let found: Vec<usize> = image
        .windows(8)
        .enumerate()
        .filter(|(_, w)| *w == pair.as_slice())
        .map(|(o, _)| o)
        .collect();
    assert_eq!(found.len(), 1, "one table holds the pair");
    assert_eq!(r, m + 1, "the moving just before the resizing");

    // The display's size: asked of the renderer `render-device` reads.
    let renderer = entry("render-device").address;
    for name in ["display-width", "display-height"] {
        let on_renderer = calls_of(entry(name).address)
            .into_iter()
            .filter(|&o| image[o - 6..o - 4] == [0x8B, 0x0D] && word(o - 4) == renderer)
            .count();
        assert!(on_renderer > 0, "{name}");
    }
    // A test's change of the display: the client's own sizing, which the client calls itself.
    assert!(!calls_of(entry("force-display-size").address).is_empty());
}

/// The radar's places are the client's own: the interface names the radar by the table's number
/// just after the 3D view's; the radar's moving is at the table's place among the methods of one
/// table of methods, the place every element's moving has (the 3D view's among them), and a
/// method of that table calls the drawing of the radar's blips, which
/// reads the field's radius and the two coordinates of its middle at the table's places; each
/// call of an element's place on the screen adds its own edge to its holder's; and the call of
/// whether an element is shown asks the keeper the table reads, as the client asks it too.
/// Behaviour: plugins.retail.the-plugins-blips-are-drawn-on-the-retail-clients-radar
#[test]
fn the_radars_places_are_the_clients_own_and_read_as_the_client_reads_them() {
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let (code_at, code) = code_section(&file, &image, base);
    let in_code = |va: u32| va >= code_at && ((va - code_at) as usize) < code.len();
    // The direct calls a function at `va` makes in its first `n` bytes, by where each goes.
    let calls_from = |va: u32, n: usize| -> Vec<u32> {
        let o = at(va);
        (o..o + n)
            .filter(|&o| image[o] == 0xE8)
            .map(|o| {
                u32::try_from(o)
                    .unwrap()
                    .wrapping_add(base)
                    .wrapping_add(5)
                    .wrapping_add(word(o + 1))
            })
            .filter(|&t| in_code(t))
            .collect()
    };

    // The radar's number, pushed just after the 3D view's.
    let find = entry("find-ui-element");
    let id_at = at(find.value_anchors["radar"].address);
    assert_eq!(word(id_at + 1), find.value("radar").unwrap());
    assert_eq!(image[id_at - 18], 0x68);
    assert_eq!(word(id_at - 17), find.value("world_view").unwrap());

    // The radar's moving, at its place in exactly one table of methods.
    let radar = entry("radar-panel");
    let slot = radar.value("method").unwrap() as usize;
    let held: Vec<usize> = (0..image.len() - 4)
        .step_by(4)
        .filter(|&o| word(o) == radar.address)
        .collect();
    assert_eq!(held.len(), 1, "one table holds the radar's moving");
    let methods = held[0] - slot * 4;
    // The moving's place is the one every element's moving has, as the 3D view's has it (which
    // the layouts call there).
    assert_eq!(slot, entry("view-move").value("method").unwrap() as usize);
    // The radar's field: its radius over the range, then the middle's two coordinates.
    let field = |name: &str| radar.field(name).unwrap().to_le_bytes();
    let mut shape = vec![0xDB, 0x86];
    shape.extend(field("radius"));
    let reads: Vec<usize> = code
        .windows(shape.len())
        .enumerate()
        .filter(|(_, w)| *w == shape.as_slice())
        .map(|(o, _)| o)
        .collect();
    assert_eq!(reads.len(), 1, "the radius read once, as a whole number");
    let blips = code_at + u32::try_from(reads[0]).unwrap();
    let near = &code[reads[0]..reads[0] + 64];
    for (op, name) in [([0xD8, 0x86], "centre_x"), ([0xD8, 0xAE], "centre_y")] {
        let mut s = op.to_vec();
        s.extend(field(name));
        assert!(near.windows(6).any(|w| w == s.as_slice()), "{name}");
    }
    // A method of the radar's table calls the function the reads are in.
    let drawn = (0..120)
        .map(|k| word(methods + k * 4))
        .take_while(|&va| in_code(va))
        .flat_map(|va| calls_from(va, 64))
        .any(|t| t <= blips && blips < t + 0x400);
    assert!(drawn, "the radar's table draws its blips");

    // An element's place on the screen: its holder's, then its own edge added.
    for (name, add) in [
        ("element-screen-left", &[0x03, 0x46, 0x7C][..]),
        (
            "element-screen-top",
            &[0x03, 0x86, 0x80, 0x00, 0x00, 0x00][..],
        ),
    ] {
        let e = entry(name);
        assert!(
            calls_from(e.address, 48).contains(&e.address),
            "{name} goes up through its holders"
        );
        let o = at(e.address);
        assert!(
            image[o..o + 48].windows(add.len()).any(|w| w == add),
            "{name}"
        );
    }
    // Whether an element is shown asks the keeper, as the client asks it.
    let shown = entry("element-shown");
    assert_eq!(image[at(shown.address)], 0xA1);
    assert_eq!(word(at(shown.address) + 1), entry("ui-elements").address);
    let asked = (0..code.len() - 5)
        .filter(|&o| code[o] == 0xE8)
        .filter(|&o| {
            code_at
                .wrapping_add(u32::try_from(o).unwrap())
                .wrapping_add(5)
                .wrapping_add(u32::from_le_bytes([
                    code[o + 1],
                    code[o + 2],
                    code[o + 3],
                    code[o + 4],
                ]))
                == shown.address
        })
        .count();
    assert!(asked > 0, "the client asks it too");
}

/// The map's places are the client's own: the map's moving of its markers reads the area they go
/// on at the table's places, its player's marker's place too; the map's hearing of messages is at
/// the table's place among the methods of one table of methods, which also answers the map's type;
/// and the shipped layout gives the map's page the table's number and that type.
/// Behaviour: plugins.retail.the-plugins-map-marks-are-drawn-on-the-retail-clients-map
#[test]
fn the_maps_places_are_the_clients_own_and_read_as_the_client_reads_them() {
    use dereth_client_sdk::assets::Decode as _;
    let dir = dereth_dat::testing::dat_dir();
    let path = dir.join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let (code_at, code) = code_section(&file, &image, base);
    let in_code = |va: u32| va >= code_at && ((va - code_at) as usize) < code.len();

    // The map's method at its place in exactly one table of methods.
    let map = entry("map-panel");
    let slot = map.value("method").unwrap() as usize;
    let held: Vec<usize> = (0..image.len() - 4)
        .step_by(4)
        .filter(|&o| word(o) == map.address)
        .collect();
    assert_eq!(
        held.len(),
        1,
        "one table holds the map's hearing of messages"
    );
    let methods = held[0] - slot * 4;
    // That table answers the map's type: a method that is `mov eax, type; ret`.
    let types: Vec<u32> = (0..80)
        .map(|k| word(methods + k * 4))
        .take_while(|&va| in_code(va))
        .filter(|&va| image[at(va)] == 0xB8 && image[at(va) + 5] == 0xC3)
        .map(|va| word(at(va) + 1))
        .collect();
    assert_eq!(types.len(), 1, "{types:x?}");
    let map_type = types[0];

    // The area its markers go on, read from the table's places by the code that places them:
    // its left and top, then its right and bottom, as whole numbers off the map.
    let field = |name: &str| map.field(name).unwrap().to_le_bytes();
    let read = |reg: u8, name: &str| {
        let mut s = vec![0x8B, reg];
        s.extend(field(name));
        s
    };
    let placing: Vec<usize> = code
        .windows(6)
        .enumerate()
        .filter(|(_, w)| *w == read(0x81, "area_left").as_slice())
        .map(|(o, _)| o)
        .collect();
    assert!(!placing.is_empty(), "the area's left is read");
    let near = |o: usize, s: &[u8]| code[o..o + 64].windows(s.len()).any(|w| w == s);
    assert!(
        placing.iter().any(|&o| near(o, &read(0x99, "area_right"))
            && near(o, &read(0xA9, "area_bottom"))
            && near(o, &read(0x81, "area_top"))),
        "the area's four edges read together"
    );
    // The player's marker: found by its number as the map is made, and kept where the table
    // says (the first place written after the finding).
    let named = at(map.value_anchors["player_marker"].address);
    assert_eq!(word(named + 1), map.value("player_marker").unwrap());
    let call = (named..named + 32)
        .find(|&o| image[o] == 0xE8)
        .expect("the finding");
    let kept = (call + 5..call + 40)
        .find(|&o| image[o] == 0x89 && image[o + 1] == 0x86)
        .expect("where it is kept");
    assert_eq!(word(kept + 2), map.field("player_marker").unwrap());
    // The map's type answered at the place the radar's answers its own: the table starts where
    // every element's does.
    let radar = entry("radar-panel");
    let radar_methods = (0..image.len() - 4)
        .step_by(4)
        .find(|&o| word(o) == radar.address)
        .expect("the radar's table")
        - radar.value("method").unwrap() as usize * 4;
    let type_slot = |methods: usize| {
        (0..80)
            .take_while(|&k| in_code(word(methods + k * 4)))
            .find(|&k| {
                let va = word(methods + k * 4);
                image[at(va)] == 0xB8 && image[at(va) + 5] == 0xC3
            })
    };
    assert_eq!(type_slot(methods), type_slot(radar_methods));

    // The shipped layout: the map's page carries the table's number and the map's type.
    let number = entry("find-ui-element").value("map").unwrap();
    let store = dereth_client_sdk::dat::RetailDatStore::open_dir(&dir).expect("the data");
    let master = dereth_client_sdk::primitives::DataId(0x3900_0001);
    let types = dereth_client_sdk::assets::MasterProperty::decode_payload(
        master,
        &store.read_portal(master).expect("the properties"),
    )
    .expect("decoded")
    .property_types();
    // Every element of every layout: its type, and the element (of which layout) it is built
    // on when it names none of its own.
    type Elements = [(u32, dereth_client_sdk::assets::ui::ElementDesc)];
    fn gather(layout: u32, es: &Elements, out: &mut BTreeMap<(u32, u32), (u32, u32, u32)>) {
        for (_, e) in es {
            out.insert(
                (layout, e.element_id),
                (e.element_type, e.base_element, e.base_layout.0),
            );
            gather(layout, &e.children, out);
        }
    }
    let mut elements = BTreeMap::new();
    for id in store.local().iter_ids() {
        if !(0x2100_0000..0x2200_0000).contains(&id.0) {
            continue;
        }
        let bytes = store.local().read(id).expect("a layout");
        if let Ok(layout) =
            dereth_client_sdk::assets::LayoutDesc::decode_payload(id, &bytes, &types)
        {
            gather(id.0, &layout.elements, &mut elements);
        }
    }
    // The type an element has: its own, or the one it is built on's.
    let type_of = |mut at: (u32, u32)| {
        for _ in 0..16 {
            let &(ty, base, base_layout) = elements.get(&at)?;
            if ty != 0 {
                return Some(ty);
            }
            at = (if base_layout == 0 { at.0 } else { base_layout }, base);
        }
        None
    };
    let pages: Vec<(u32, Option<u32>)> = elements
        .keys()
        .filter(|(_, e)| *e == number)
        .map(|&k| (k.0, type_of(k)))
        .collect();
    assert!(!pages.is_empty(), "the map's page in the layouts");
    assert!(
        pages.iter().all(|(_, t)| *t == Some(map_type)),
        "{pages:x?}, the map's type {map_type:x}"
    );
}

/// The main chat's places in the installed client: its hearing of messages is at the table's place
/// among the methods of one table of methods, which answers the main chat's type, and the shipped
/// layout gives the main chat's panel the table's number and that type. The lines its bar keeps
/// to bring back are kept by one place in the client's code alone: right after the line entered
/// is run through the routine the host says its plugins' lines with (`say-line`), the line is put
/// at the list's end (the panel's own list, four bytes before the panel's element), and the list
/// is cut to a hundred. So a line the host says through that routine is never kept there.
/// Behaviour: plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command
#[test]
fn the_main_chats_kept_lines_are_kept_only_after_the_routine_plugins_lines_are_said_with() {
    use dereth_client_sdk::assets::Decode as _;
    let dir = dereth_dat::testing::dat_dir();
    let path = dir.join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let (code_at, code) = code_section(&file, &image, base);
    let in_code = |va: u32| va >= code_at && ((va - code_at) as usize) < code.len();

    // The main chat's method at its place in exactly one table of methods, which answers its type.
    let chat = entry("main-chat");
    let slot = chat.value("method").unwrap() as usize;
    let held: Vec<usize> = (0..image.len() - 4)
        .step_by(4)
        .filter(|&o| word(o) == chat.address)
        .collect();
    assert_eq!(held.len(), 1, "one table holds the main chat's method");
    let methods = held[0] - slot * 4;
    let types: Vec<u32> = (0..80)
        .map(|k| word(methods + k * 4))
        .take_while(|&va| in_code(va))
        .filter(|&va| image[at(va)] == 0xB8 && image[at(va) + 5] == 0xC3)
        .map(|va| word(at(va) + 1))
        .collect();
    assert_eq!(types.len(), 1, "{types:x?}");
    let chat_type = types[0];

    // The one place a line is kept: the call of `say-line`, the list's place taken, a call (the
    // list's end), and the count compared with a hundred.
    let say = entry("say-line").address;
    let history = chat.field("history").unwrap() + 4;
    let count = chat.field("history_count").unwrap() + 4;
    assert_eq!(
        count - history,
        8,
        "the count two words after the list's lines"
    );
    let mut keep = vec![0x8D, 0xBE];
    keep.extend(history.to_le_bytes());
    let mut bound = vec![0x83, 0xBE];
    bound.extend(count.to_le_bytes());
    bound.push(100);
    let kept: Vec<usize> = (0..code.len() - 5)
        .filter(|&o| code[o] == 0xE8)
        .filter(|&o| {
            let from = code_at + u32::try_from(o).expect("in the image") + 5;
            from.wrapping_add(u32::from_le_bytes([
                code[o + 1],
                code[o + 2],
                code[o + 3],
                code[o + 4],
            ])) == say
        })
        .filter(|&o| {
            let after = &code[o + 5..o + 48];
            let k = after.windows(keep.len()).position(|w| w == keep.as_slice());
            k.is_some_and(|k| {
                after[k + keep.len()..]
                    .windows(bound.len())
                    .any(|w| w == bound.as_slice())
                    && after[k + keep.len()..].contains(&0xE8)
            })
        })
        .collect();
    assert_eq!(
        kept.len(),
        1,
        "one place keeps an entered line, after running it"
    );
    // Nowhere else in the client's code is a line put on that list and the list cut: the one
    // place that does follows the running of the line.
    let keeps: Vec<usize> = code
        .windows(keep.len())
        .enumerate()
        .filter(|(_, w)| *w == keep.as_slice())
        .map(|(o, _)| o)
        .filter(|&o| {
            let after = &code[o + keep.len()..o + keep.len() + 24];
            after.contains(&0xE8) && after.windows(bound.len()).any(|w| w == bound.as_slice())
        })
        .collect();
    assert_eq!(keeps.len(), 1, "one place keeps a line");
    assert!(keeps[0] > kept[0] && keeps[0] < kept[0] + 48);

    // The shipped layout: the main chat's panel carries the table's number and the type.
    let number = entry("find-ui-element").value("main_chat").unwrap();
    let store = dereth_client_sdk::dat::RetailDatStore::open_dir(&dir).expect("the data");
    let master = dereth_client_sdk::primitives::DataId(0x3900_0001);
    let types = dereth_client_sdk::assets::MasterProperty::decode_payload(
        master,
        &store.read_portal(master).expect("the properties"),
    )
    .expect("decoded")
    .property_types();
    let mut found = Vec::new();
    for id in store.local().iter_ids() {
        if !(0x2100_0000..0x2200_0000).contains(&id.0) {
            continue;
        }
        let bytes = store.local().read(id).expect("a layout");
        if let Ok(layout) =
            dereth_client_sdk::assets::LayoutDesc::decode_payload(id, &bytes, &types)
        {
            let mut stack: Vec<&dereth_client_sdk::assets::ui::ElementDesc> =
                layout.elements.iter().map(|(_, e)| e).collect();
            while let Some(e) = stack.pop() {
                if e.element_id == number {
                    found.push((id.0, e.element_type));
                }
                stack.extend(e.children.iter().map(|(_, c)| c));
            }
        }
    }
    assert_eq!(found, [(0x2100_0006, chat_type)], "{found:x?}");

    // The floating main chat: its method at its place in one table of methods, which answers a
    // type of its own; the method goes straight on to the main chat's, as it is the main chat
    // made to float (and keeps its lines where the main chat does); and two other layouts give
    // its panels the table's numbers and that type.
    let floating = entry("floating-main-chat");
    let slot = floating.value("method").unwrap() as usize;
    let held: Vec<usize> = (0..image.len() - 4)
        .step_by(4)
        .filter(|&o| word(o) == floating.address)
        .collect();
    assert_eq!(held.len(), 1, "one table holds the floating chat's method");
    let answers: Vec<u32> = (0..80)
        .map(|k| word(held[0] - slot * 4 + k * 4))
        .take_while(|&va| in_code(va))
        .filter(|&va| image[at(va)] == 0xB8 && image[at(va) + 5] == 0xC3)
        .map(|va| word(at(va) + 1))
        .collect();
    assert_eq!(answers.len(), 1, "{answers:x?}");
    let floating_type = answers[0];
    assert_ne!(floating_type, chat_type);
    let jump = at(floating.address);
    assert_eq!(image[jump], 0xE9, "a jump");
    let to = floating
        .address
        .wrapping_add(5)
        .wrapping_add(word(jump + 1));
    assert_eq!(to, chat.address, "on to the main chat's own");
    let finder = entry("find-ui-element");
    let numbers = [
        finder.value("floating_main_chat").unwrap(),
        finder.value("floating_main_chat_2").unwrap(),
    ];
    // Every element of every layout: its type, and the element (of which layout) it is built on
    // when it names none of its own.
    type Elements = [(u32, dereth_client_sdk::assets::ui::ElementDesc)];
    fn gather(layout: u32, es: &Elements, out: &mut BTreeMap<(u32, u32), (u32, u32, u32)>) {
        for (_, e) in es {
            out.insert(
                (layout, e.element_id),
                (e.element_type, e.base_element, e.base_layout.0),
            );
            gather(layout, &e.children, out);
        }
    }
    let mut elements = BTreeMap::new();
    for id in store.local().iter_ids() {
        if !(0x2100_0000..0x2200_0000).contains(&id.0) {
            continue;
        }
        let bytes = store.local().read(id).expect("a layout");
        if let Ok(layout) =
            dereth_client_sdk::assets::LayoutDesc::decode_payload(id, &bytes, &types)
        {
            gather(id.0, &layout.elements, &mut elements);
        }
    }
    let type_of = |mut at: (u32, u32)| {
        for _ in 0..16 {
            let &(ty, base, base_layout) = elements.get(&at)?;
            if ty != 0 {
                return Some(ty);
            }
            at = (if base_layout == 0 { at.0 } else { base_layout }, base);
        }
        None
    };
    let mut floats: Vec<(u32, Option<u32>)> = elements
        .keys()
        .filter(|(_, e)| numbers.contains(e))
        .map(|&k| (k.1, type_of(k)))
        .collect();
    floats.sort_unstable();
    assert_eq!(
        floats,
        [
            (numbers[1], Some(floating_type)),
            (numbers[0], Some(floating_type))
        ],
        "{floats:x?}"
    );
}

/// The interface's drag ending in the installed client: it has one caller (the interface's one
/// release of the left button), and it reads what was carried and the element let go over at the
/// table's places, the latter deciding whether anything takes the drop.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn the_drags_ending_has_one_caller_and_reads_its_target_where_the_table_says() {
    let dir = dereth_dat::testing::dat_dir();
    let path = dir.join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let entry = table.entry("drop-made").expect("drop-made");
    let (code_at, code) = code_section(&file, &image, base);
    let callers: Vec<usize> = (0..code.len() - 5)
        .filter(|&o| code[o] == 0xE8)
        .filter(|&o| {
            let from = code_at + u32::try_from(o).expect("in the image") + 5;
            from.wrapping_add(u32::from_le_bytes([
                code[o + 1],
                code[o + 2],
                code[o + 3],
                code[o + 4],
            ])) == entry.address
        })
        .collect();
    assert_eq!(callers.len(), 1, "one release ends a drag");
    let body = &image[at(entry.address)..at(entry.address) + 96];
    let read = |field: &str| {
        let mut s = vec![0x8B];
        let v = entry.field(field).expect(field).to_le_bytes();
        (0x80..0xC0_u8)
            .filter(|m| m & 0x07 == 0x07)
            .map(|m| {
                s.truncate(1);
                s.push(m);
                s.extend(v);
                s.clone()
            })
            .any(|s| body.windows(s.len()).any(|w| w == s.as_slice()))
    };
    assert!(read("carried"), "what was carried, read at its place");
    assert!(read("target"), "the element let go over, read at its place");
    // Whether a drag is under way: a byte the ending clears, from the register it zeroed first
    // (`xor ebx, ebx`, then `mov byte [edi + place], bl`).
    let started = entry.field("started").expect("started").to_le_bytes();
    let mut clear = vec![0x88, 0x9F];
    clear.extend(started);
    let tail = &image[at(entry.address)..at(entry.address) + 0x100];
    assert!(
        tail[..16].windows(2).any(|w| w == [0x33, 0xDB]),
        "the ending zeroes its register first"
    );
    assert!(
        tail.windows(clear.len()).any(|w| w == clear.as_slice()),
        "the drag's under-way byte cleared at its place"
    );
}

/// The pack's grid in the installed client: a list of items, whose hearing of messages is at the
/// table's place among the methods of one table of methods, which answers the list's type; the
/// shipped layout gives the pack's grid the table's number and that type; and a list's slots are
/// read where the table says, the count beside the first.
/// Behaviour: plugins.retail.plugin-windows-are-drawn-over-the-retail-client-and-leave-its-device-as-it-was
#[test]
fn the_pack_grids_places_are_the_clients_own() {
    use dereth_client_sdk::assets::Decode as _;
    let dir = dereth_dat::testing::dat_dir();
    let file = std::fs::read(dir.join("acclient.exe")).expect("the client");
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let entry = |name: &str| table.entry(name).unwrap_or_else(|| panic!("{name}"));
    let (code_at, code) = code_section(&file, &image, base);
    let in_code = |va: u32| va >= code_at && ((va - code_at) as usize) < code.len();
    let list = entry("item-list");
    let slot = list.value("method").unwrap() as usize;
    let held: Vec<usize> = (0..image.len() - 4)
        .step_by(4)
        .filter(|&o| word(o) == list.address)
        .collect();
    assert_eq!(held.len(), 1, "one table holds the list's method");
    let types: Vec<u32> = (0..80)
        .map(|k| word(held[0] - slot * 4 + k * 4))
        .take_while(|&va| in_code(va))
        .filter(|&va| image[at(va)] == 0xB8 && image[at(va) + 5] == 0xC3)
        .map(|va| word(at(va) + 1))
        .collect();
    assert_eq!(types.len(), 1, "{types:x?}");
    let list_type = types[0];
    // The slots' first and their count read together.
    let first = list.field("items").unwrap().to_le_bytes();
    let count = list.field("items_count").unwrap().to_le_bytes();
    let together = code
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == first)
        .any(|(o, _)| {
            code[o.saturating_sub(24)..(o + 24).min(code.len())]
                .windows(4)
                .any(|w| w == count)
        });
    assert!(together, "a list's slots and their count read together");
    // The shipped layout: the pack's grid carries the table's number and the list's type.
    let number = entry("find-ui-element").value("pack_grid").unwrap();
    let store = dereth_client_sdk::dat::RetailDatStore::open_dir(&dir).expect("the data");
    let master = dereth_client_sdk::primitives::DataId(0x3900_0001);
    let types = dereth_client_sdk::assets::MasterProperty::decode_payload(
        master,
        &store.read_portal(master).expect("the properties"),
    )
    .expect("decoded")
    .property_types();
    type Elements = [(u32, dereth_client_sdk::assets::ui::ElementDesc)];
    fn gather(layout: u32, es: &Elements, out: &mut BTreeMap<(u32, u32), (u32, u32, u32)>) {
        for (_, e) in es {
            out.insert(
                (layout, e.element_id),
                (e.element_type, e.base_element, e.base_layout.0),
            );
            gather(layout, &e.children, out);
        }
    }
    let mut elements = BTreeMap::new();
    for id in store.local().iter_ids() {
        if !(0x2100_0000..0x2200_0000).contains(&id.0) {
            continue;
        }
        let bytes = store.local().read(id).expect("a layout");
        if let Ok(layout) =
            dereth_client_sdk::assets::LayoutDesc::decode_payload(id, &bytes, &types)
        {
            gather(id.0, &layout.elements, &mut elements);
        }
    }
    let type_of = |mut at: (u32, u32)| {
        for _ in 0..16 {
            let &(ty, base, base_layout) = elements.get(&at)?;
            if ty != 0 {
                return Some(ty);
            }
            at = (if base_layout == 0 { at.0 } else { base_layout }, base);
        }
        None
    };
    let grids: Vec<Option<u32>> = elements
        .keys()
        .filter(|(_, e)| *e == number)
        .map(|&k| type_of(k))
        .collect();
    assert!(!grids.is_empty(), "the pack's grid in the layouts");
    assert!(
        grids.iter().all(|t| *t == Some(list_type)),
        "{grids:x?}, the list's type {list_type:x}"
    );
}

/// The places a test's account of each drag's ending reads, in the installed client: an element's
/// number where the finding of an element by its number compares it, and the pointer's place where
/// the mouse handler stores a move's place, across then down.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn a_drops_account_reads_the_element_number_and_pointer_where_the_client_keeps_them() {
    let dir = dereth_dat::testing::dat_dir();
    let file = std::fs::read(dir.join("acclient.exe")).expect("the client");
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let at = |va: u32| (va - base) as usize;
    let find = table.entry("find-ui-element").expect("find-ui-element");
    let number = find.field("number").expect("number").to_le_bytes();
    let body = &image[at(find.address)..at(find.address) + 48];
    let mut compare = vec![0x39, 0x99];
    compare.extend(number);
    assert!(
        body.windows(compare.len()).any(|w| w == compare.as_slice()),
        "the finding compares each element's number at its place"
    );
    let input = table.entry("input-manager").expect("input-manager");
    let (px, py) = (
        u8::try_from(input.field("pointer_x").expect("x")).expect("small"),
        u8::try_from(input.field("pointer_y").expect("y")).expect("small"),
    );
    // A move's place stored: its across, read signed from the message and kept at its place, then
    // its down, kept at its own.
    let stored = [
        0x0F, 0xBF, 0x48, 0x0C, 0x89, 0x4E, px, 0x0F, 0xBF, 0x50, 0x0E,
    ];
    let (code_at, code) = code_section(&file, &image, base);
    let _ = code_at;
    let found: Vec<usize> = code
        .windows(stored.len())
        .enumerate()
        .filter(|(_, w)| *w == stored)
        .map(|(o, _)| o)
        .collect();
    assert_eq!(found.len(), 1, "one place stores a move's place");
    let tail = &code[found[0] + stored.len()..found[0] + stored.len() + 4];
    assert_eq!(tail, [0x5F, 0x89, 0x56, py], "the down stored at its place");
}

/// The fault the client fix `fellowship-withdrawal` mends is in the installed client: its handling
/// of the server's withdrawal of a question calls the function that tells the boxes by the notice
/// the table names, each subscribed panel in turn; two other places in the client subscribe to
/// that notice, each as `push notice; mov ecx, list; call [subscribe]`; and the fellowship panel's
/// set-up subscribes its part for notices (the table's `notices`) to nine notices in that same
/// way, one after another from the first the table names, and the withdrawal's is not among them.
/// So its invitation's box never hears that the question was taken back. A client whose panel
/// subscribed to it would close the box itself, and the fix would have nothing to do.
/// Behaviour: plugins.retail.the-fellowship-withdrawal-fix-closes-a-taken-back-invitations-box-and-sends-nothing
#[test]
fn the_installed_clients_fellowship_panel_never_hears_a_question_taken_back() {
    use dereth_plugin_host_retail::image::values_not_found;
    let path = dereth_dat::testing::dat_dir().join("acclient.exe");
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let table = Table::built_in().expect("the table");
    let image = mapped(&file);
    let base = table.client.image_base;
    let img = Image {
        base,
        bytes: &image,
    };
    let at = |va: u32| (va - base) as usize;
    let word = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let taken_back = table
        .entry("question-taken-back")
        .expect("question-taken-back");
    let made = table
        .entry("fellowship-box-made")
        .expect("fellowship-box-made");
    assert!(values_not_found(&img, taken_back).is_empty());
    assert!(values_not_found(&img, made).is_empty());
    let withdrawal = taken_back.value("withdrawal_notice").expect("its notice");

    // The take-back calls the teller (its only call, after its two words are pushed), whose
    // `push notice` follows its fetch of the notice's list: a call and `mov edx, [eax]`.
    let t = at(taken_back.address);
    assert_eq!(image[t + 10], 0xE8, "the take-back's call");
    let rel = i32::from_le_bytes([image[t + 11], image[t + 12], image[t + 13], image[t + 14]]);
    let teller = (t + 15).wrapping_add_signed(rel as isize);
    let push = at(taken_back.value_anchors["withdrawal_notice"].address);
    assert_eq!(push, teller + 7, "the teller pushes the notice");
    assert_eq!(image[teller], 0xE8);
    assert_eq!(image[teller + 5..teller + 7], [0x8B, 0x10]);

    // Every other `push notice` in the client subscribes a panel to it.
    let mut pushed = vec![0x68];
    pushed.extend(withdrawal.to_le_bytes());
    let subscribed: Vec<usize> = image
        .windows(10)
        .enumerate()
        .filter(|(o, w)| *o != push && w[..5] == pushed[..])
        .inspect(|(o, w)| {
            assert!(
                w[5] == 0x8B && w[7] == 0xFF && w[9] == 0x04,
                "a subscription at {o:x}: {w:02X?}"
            );
        })
        .map(|(o, _)| o)
        .collect();
    assert_eq!(subscribed.len(), 2, "{subscribed:x?}");

    // The fellowship panel's subscriptions: `lea ebx, [esi + notices]; push ebx`, then for each,
    // `push notice; mov ecx, edi; call [eax + 4]` (or `[edx + 4]`), the next after
    // `mov eax, [edi]` (or `mov edx, [edi]`) and `push ebx`.
    let first = at(made.value_anchors["first_notice"].address);
    let notices = made.field("notices").expect("notices").to_le_bytes();
    assert_eq!(
        image[first - 7..first],
        [0x8D, 0x9E, notices[0], notices[1], notices[2], notices[3], 0x53]
    );
    let mut heard = Vec::new();
    let mut p = first;
    loop {
        assert_eq!(image[p], 0x68, "a notice pushed at {p:x}");
        heard.push(word(p + 1));
        assert!(
            image[p + 5..p + 8] == [0x8B, 0xCF, 0xFF]
                && matches!(image[p + 8], 0x50 | 0x52)
                && image[p + 9] == 0x04,
            "subscribed at {p:x}"
        );
        p += 10;
        if image[p] == 0x8B && matches!(image[p + 1], 0x07 | 0x17) && image[p + 2] == 0x53 {
            p += 3;
        } else {
            break;
        }
    }
    assert_eq!(heard.len(), 9, "{heard:x?}");
    assert_eq!(Some(heard[0]), made.value("first_notice"));
    assert!(
        !heard.contains(&withdrawal),
        "the fellowship panel hears the withdrawal: {heard:x?}"
    );
}
