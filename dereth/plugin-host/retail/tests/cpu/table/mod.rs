//! Behaviour: none (the host's own hook table and its rules, and the check that this is the client)
//!
//! The built-in table reads and keeps its rules, a table that breaks one is refused, and the
//! check of a client image passes the table's client and refuses one that differs in its headers
//! or in a core entry.

use dereth_plugin_host_retail::image::{check, headers, Image, Refusal};
use dereth_plugin_host_retail::table::{Kind, Table, TABLE, USED};

use crate::common::image;

#[test]
fn the_built_in_table_reads_and_names_every_entry_in_kebab_case_behavior_words() {
    let t = Table::built_in().expect("the built-in table reads");
    assert_eq!(t.client.version, [0, 0, 11, 6096]);
    for e in &t.entries {
        assert!(
            e.name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{}",
            e.name
        );
        assert!(!e.what.contains("0x"), "{}", e.name);
        if e.kind == Kind::Detour {
            assert!(e.signature.len() >= e.steal, "{}", e.name);
        }
    }
    for u in USED {
        assert!(t.entry(u.name).is_some(), "{}", u.name);
    }
}

/// The built-in table with `from` replaced by `to`, read.
fn edited(from: &str, to: &str) -> Result<Table, String> {
    assert!(TABLE.contains(from), "{from:?} is not in the table");
    Table::parse(&TABLE.replacen(from, to, 1)).map_err(|e| e.to_string())
}

#[test]
fn a_table_that_breaks_a_rule_is_refused() {
    // A name used twice.
    let e = edited("name = \"say-line\"", "name = \"line-typed\"").unwrap_err();
    assert!(e.contains("named twice"), "{e}");
    // A name not in kebab-case.
    let e = edited("name = \"free-text\"", "name = \"FreeText\"").unwrap_err();
    assert!(e.contains("kebab-case"), "{e}");
    // A number in a description.
    let e = edited(
        "what = \"Lets go of a text value the client made.\"",
        "what = \"Lets go of the text at 0x10.\"",
    )
    .unwrap_err();
    assert!(e.contains("holds a number"), "{e}");
    // A detour that moves fewer bytes than a jump takes.
    let e = edited("steal = 7", "steal = 4").unwrap_err();
    assert!(e.contains("under a jump"), "{e}");
    // A detour that would move a byte its signature leaves open.
    let e = edited("steal = 5", "steal = 11").unwrap_err();
    assert!(e.contains("leaves open"), "{e}");
    // An entry the host uses, gone or called otherwise.
    let e = edited("name = \"ui-system\"", "name = \"interface-handler\"").unwrap_err();
    assert!(e.contains("which it lacks"), "{e}");
    let e = edited(
        "convention = \"cdecl\"\narguments = 0\nfields",
        "convention = \"thiscall\"\narguments = 0\nfields",
    )
    .unwrap_err();
    assert!(e.contains("the host calls chat-system"), "{e}");
}

#[test]
fn the_check_passes_the_tables_own_client() {
    let t = Table::built_in().unwrap();
    let b = image(&t);
    let img = Image {
        base: t.client.image_base,
        bytes: &b,
    };
    let h = headers(&img).expect("headers");
    assert_eq!(h.version, Some(t.client.version));
    let checked = check(&img, &t).expect("the client passes");
    assert_eq!(checked.matched.len(), t.entries.len());
}

#[test]
fn a_client_whose_headers_differ_is_not_the_client() {
    let t = Table::built_in().unwrap();
    let good = image(&t);
    let refused = |b: &[u8], base: u32| check(&Image { base, bytes: b }, &t).unwrap_err();
    // Loaded elsewhere.
    assert!(matches!(
        refused(&good, t.client.image_base + 0x1_0000),
        Refusal::NotTheClient(_)
    ));
    // Another link stamp, size or file version: each written where the headers keep it.
    let pe = u32::from_le_bytes([good[0x3C], good[0x3D], good[0x3E], good[0x3F]]) as usize;
    for at in [pe + 8, pe + 24 + 56] {
        let mut b = good.clone();
        b[at] ^= 1;
        assert!(
            matches!(refused(&b, t.client.image_base), Refusal::NotTheClient(_)),
            "{at}"
        );
    }
    let mut b = good.clone();
    let mark = 0xFEEF_04BD_u32.to_le_bytes();
    let fixed = b.windows(4).position(|w| w == mark).expect("the version");
    b[fixed + 12] ^= 1;
    match refused(&b, t.client.image_base) {
        Refusal::NotTheClient(why) => assert!(why.contains("file version"), "{why}"),
        other => panic!("{other:?}"),
    }
    // Not a program at all.
    assert_eq!(
        refused(&vec![0; good.len()], t.client.image_base),
        Refusal::NotAProgram
    );
}

#[test]
fn a_core_entry_that_does_not_match_keeps_the_host_off() {
    let t = Table::built_in().unwrap();
    for name in ["frame-presented", "screen-now", "free-text"] {
        let mut b = image(&t);
        let e = t.entry(name).unwrap();
        let at = e.anchor.as_ref().map_or(e.address, |a| a.address);
        let o = (at - t.client.image_base) as usize;
        b[o] ^= 0xFF;
        assert_eq!(
            check(
                &Image {
                    base: t.client.image_base,
                    bytes: &b
                },
                &t
            ),
            Err(Refusal::CoreEntry(name.to_owned()))
        );
    }
    // A read whose anchor names another place.
    let mut b = image(&t);
    let a = t.entry("screen-now").unwrap().anchor.clone().unwrap();
    let o = (a.address - t.client.image_base + a.operand) as usize;
    b[o] ^= 4;
    assert_eq!(
        check(
            &Image {
                base: t.client.image_base,
                bytes: &b
            },
            &t
        ),
        Err(Refusal::CoreEntry("screen-now".to_owned()))
    );
}

/// The switches with every fix but the palette fix off.
fn palette_only() -> dereth_plugin_host_retail::fixes::Switches {
    dereth_plugin_host_retail::fixes::Switches::only("palette-leak")
}

/// The palette fix's sites in the table's client, each with where its patch goes in the image.
fn palette_sites(t: &Table) -> Vec<(u32, usize, dereth_plugin_host_retail::table::PatchBytes)> {
    let sites: Vec<_> = t
        .entries
        .iter()
        .filter(|e| e.kind == Kind::Patch && e.group == "palette-leak")
        .map(|e| {
            let p = e.patch.clone().expect("a patch's bytes");
            let site = e.address + p.at;
            (site, (site - t.client.image_base) as usize, p)
        })
        .collect();
    assert_eq!(sites.len(), 2);
    sites
}

/// The palette fix, on by default, writes its bytes at both its sites while they hold the
/// client's own, changing the first byte of each and nothing else.
#[test]
fn the_palette_fix_patches_both_its_sites_holding_the_clients_own_bytes() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    let t = Table::built_in().unwrap();
    let b = image(&t);
    let img = Image {
        base: t.client.image_base,
        bytes: &b,
    };
    assert!(Switches::default().is_on("palette-leak"));
    let planned = plan(&img, &t, &palette_only());
    let sites = palette_sites(&t);
    assert_eq!(
        planned.writes,
        sites
            .iter()
            .map(|(site, _, p)| (*site, p.to.clone()))
            .collect::<Vec<_>>()
    );
    for (_, _, p) in &sites {
        assert_ne!(p.from[0], p.to[0]);
        assert_eq!(p.from[1..], p.to[1..]);
    }
    assert!(
        planned.log.contains(
            &"client fix palette-leak: on, 2 patched, 0 fixed already, 0 left alone".to_owned()
        ),
        "{:?}",
        planned.log
    );
}

/// A site that holds the fix already (this host's bytes, or another patcher's that the table
/// knows) is left as it is; one holding anything else, or whose signature doesn't match, is left
/// alone and said; and switched off, the fix writes nothing anywhere.
#[test]
fn a_patch_takes_fixed_sites_as_they_are_and_leaves_unknown_ones_alone() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    let t = Table::built_in().unwrap();
    let sites = palette_sites(&t);
    let planned = |edit: &dyn Fn(&mut Vec<u8>), switches: &Switches| {
        let mut b = image(&t);
        edit(&mut b);
        plan(
            &Image {
                base: t.client.image_base,
                bytes: &b,
            },
            &t,
            switches,
        )
    };
    let on = palette_only();
    // Ours at one, another patcher's at the other: nothing written, both said.
    let p = planned(
        &|b| {
            let (_, o, p) = &sites[0];
            b[*o..*o + p.to.len()].copy_from_slice(&p.to);
            let (_, o, p) = &sites[1];
            b[*o..*o + p.also_fixed[0].len()].copy_from_slice(&p.also_fixed[0]);
        },
        &on,
    );
    assert!(p.writes.is_empty(), "{:?}", p.writes);
    assert!(p.log.contains(
        &"client fix palette-leak: on, 0 patched, 2 fixed already, 0 left alone".to_owned()
    ));
    // Bytes it doesn't know at one, its signature broken at the other: both left alone.
    let p = planned(
        &|b| {
            let (_, o, _) = &sites[0];
            b[*o + 1] ^= 0x01;
            let e = t.entry("palette-copy-with-swaps-extra-reference").unwrap();
            b[(e.address - t.client.image_base) as usize] ^= 0xFF;
        },
        &on,
    );
    assert!(p.writes.is_empty(), "{:?}", p.writes);
    assert_eq!(
        p.log
            .iter()
            .filter(|l| l.ends_with("does not hold the bytes it expects, and is left alone"))
            .count(),
        2,
        "{:?}",
        p.log
    );
    // Off: nothing written, the stock sites as they are.
    let mut off = palette_only();
    off.set("palette-leak", false).unwrap();
    let p = planned(&|_| {}, &off);
    assert!(p.writes.is_empty());
    assert_eq!(
        p.log,
        [
            "client fix palette-leak: off",
            "client fix large-address: off",
            "client fix shared-data: off",
            "client fix close-on-disconnect: off",
            "client fix full-screen-fallback: off",
            "client fix view-fit: off",
            "client fix fellowship-withdrawal: off",
        ]
    );
    // And a fix there isn't can't be switched.
    assert!(off.set("faster", true).is_err());
}

/// A patch is held to its rules: one of the client fixes', its bytes all one length and changing
/// something, and left open in its signature, inside it.
#[test]
fn a_patch_that_breaks_a_rule_is_refused() {
    for (from, to, says) in [
        (
            "group = \"palette-leak\"",
            "group = \"faster\"",
            "not one of the client fixes",
        ),
        ("to = \"85 40 24\"", "to = \"85 40\"", "not all one length"),
        (
            "also_fixed = [\"90 90 90\"]\nwhat = \"Makes a modified",
            "also_fixed = [\"90 90\"]\nwhat = \"Makes a modified",
            "not all one length",
        ),
        ("to = \"85 40 24\"", "to = \"FF 40 24\"", "changes nothing"),
        (
            "at = 0x1E",
            "at = 0x1C",
            "fixes the bytes its patch changes",
        ),
        ("at = 0x1E", "at = 0x30", "outside its signature"),
        (
            "from = \"FF 40 24\"",
            "from = \"FF ?? 24\"",
            "leaves a byte open",
        ),
    ] {
        let e = edited(from, to).unwrap_err();
        assert!(e.contains(says), "{to}: {e}");
    }
}

/// The large-address fix's place, as the table's client holds it at `site` in the image `b`: its
/// shape, the client's own byte at the mask's top, and where that is.
fn padding_site(t: &Table, site: u32) -> usize {
    (site - t.client.image_base) as usize + 5
}

/// The client's padding to four bytes by a signed remainder is recognized whatever register it
/// masks (the short form for the first), whatever few instructions come between the mask and the
/// skip of its fix-up, with or without a `pop`, and with a short or a near jump past the padding;
/// a remainder that is used otherwise (no jump on zero), a fix-up of another register, or another
/// mask is not; and a scan finds just the client's own (its mask's sign bit kept) at their
/// addresses.
#[test]
fn the_signed_padding_shape_is_recognized_and_nothing_like_it() {
    use dereth_plugin_host_retail::fixes::{find_shape, shape_byte, SIGNED_REMAINDER_BY_FOUR};
    let shape = |mask: &[u8], gap: &[u8], register: u8, pop: bool, near: bool| {
        let mut c = mask.to_vec();
        c.extend_from_slice(gap);
        c.extend_from_slice(&[
            0x79,
            0x05,
            0x48 + register,
            0x83,
            0xC8 + register,
            0xFC,
            0x40 + register,
        ]);
        if pop {
            c.push(0x5E);
        }
        if near {
            c.extend_from_slice(&[0x0F, 0x84, 0x10, 0x00, 0x00, 0x00]);
        } else {
            c.extend_from_slice(&[0x74, 0x1B]);
        }
        c.extend_from_slice(&[0x90; 8]);
        c
    };
    let top = |c: &[u8]| shape_byte(SIGNED_REMAINDER_BY_FOUR, c);
    // The first register's short form, its mask's top byte fifth.
    assert_eq!(
        top(&shape(
            &[0x25, 0x03, 0x00, 0x00, 0x80],
            &[],
            0,
            false,
            false
        )),
        Some(4)
    );
    for register in 0..8u8 {
        let mask = [0x81, 0xE0 + register, 0x03, 0x00, 0x00, 0x80];
        for gap in [
            &[][..],
            &[0x8B, 0xC8][..],
            &[0x8B, 0x4C, 0x24, 0x10, 0x90][..],
        ] {
            for (pop, near) in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(
                    top(&shape(&mask, gap, register, pop, near)),
                    Some(5),
                    "{register} {gap:?} {pop} {near}"
                );
            }
        }
        // Patched, it is the same shape.
        let patched = [0x81, 0xE0 + register, 0x03, 0x00, 0x00, 0x00];
        assert_eq!(top(&shape(&patched, &[], register, false, false)), Some(5));
    }
    // Not padding: no jump on zero after it, a fix-up of another register, another mask, a
    // skip too far after the mask.
    let mut no_jump = shape(&[0x81, 0xE1, 0x03, 0x00, 0x00, 0x80], &[], 1, false, false);
    no_jump[13] = 0x75;
    assert_eq!(top(&no_jump), None);
    assert_eq!(
        top(&shape(
            &[0x81, 0xE1, 0x03, 0x00, 0x00, 0x80],
            &[],
            2,
            false,
            false
        )),
        None
    );
    assert_eq!(
        top(&shape(
            &[0x81, 0xE1, 0x07, 0x00, 0x00, 0x80],
            &[],
            1,
            false,
            false
        )),
        None
    );
    assert_eq!(
        top(&shape(
            &[0x81, 0xE1, 0x03, 0x00, 0x00, 0x80],
            &[0x90; 13],
            1,
            false,
            false
        )),
        None
    );
    // A scan finds the client's own, the sign bit kept, at their addresses.
    let mut block = vec![0xCC; 4];
    block.extend(shape(
        &[0x81, 0xE2, 0x03, 0x00, 0x00, 0x80],
        &[],
        2,
        false,
        false,
    ));
    let second = block.len();
    block.extend(shape(
        &[0x25, 0x03, 0x00, 0x00, 0x80],
        &[0x8B, 0xC8],
        0,
        true,
        true,
    ));
    block.extend(shape(
        &[0x81, 0xE3, 0x03, 0x00, 0x00, 0x00],
        &[],
        3,
        false,
        false,
    ));
    block.extend(no_jump);
    let at = |o: usize| 0x1000 + u32::try_from(o).unwrap();
    assert_eq!(
        find_shape(SIGNED_REMAINDER_BY_FOUR, &block, 0x1000, 0x80),
        [at(4), at(second)]
    );
}

/// The large-address fix, on by default, clears the mask's sign bit at every one of its places
/// that holds the client's own; one cleared already is left as it is; one with another byte there,
/// or not of the shape, is left alone and said (a few lines, then a count); and switched off, it
/// writes nothing.
#[test]
fn the_large_address_fix_patches_each_padding_place_by_the_same_rules() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    let t = Table::built_in().unwrap();
    let set = t
        .entries
        .iter()
        .find(|e| e.kind == Kind::PatchSet)
        .expect("the large-address fix's places")
        .clone();
    let n = set.sites.len();
    assert!(n > 100, "{n}");
    let only = Switches::only("large-address");
    let planned = |edit: &dyn Fn(&mut Vec<u8>), switches: &Switches| {
        let mut b = image(&t);
        edit(&mut b);
        plan(
            &Image {
                base: t.client.image_base,
                bytes: &b,
            },
            &t,
            switches,
        )
    };
    let p = planned(&|_| {}, &only);
    assert_eq!(
        p.writes,
        set.sites
            .iter()
            .map(|&s| (s + 5, vec![0x00]))
            .collect::<Vec<_>>()
    );
    assert!(p.log.contains(&format!(
        "client fix large-address: on, {n} patched, 0 fixed already, 0 left alone"
    )));
    // One cleared already, one with another byte, one not of the shape, and nine more of those.
    let p = planned(
        &|b| {
            b[padding_site(&t, set.sites[0])] = 0x00;
            b[padding_site(&t, set.sites[1])] = 0x40;
            b[(set.sites[2] - t.client.image_base) as usize] = 0x90;
            for &s in &set.sites[3..12] {
                b[padding_site(&t, s)] = 0x7F;
            }
        },
        &only,
    );
    assert_eq!(p.writes.len(), n - 12);
    assert!(!p.writes.iter().any(|&(at, _)| at == set.sites[0] + 5));
    let alone: Vec<_> = p
        .log
        .iter()
        .filter(|l| l.ends_with("does not hold the bytes it expects, and is left alone"))
        .collect();
    assert_eq!(alone.len(), 8, "{:?}", p.log);
    assert!(p
        .log
        .contains(&"client fix large-address: 3 more left alone".to_owned()));
    assert!(p.log.contains(&format!(
        "client fix large-address: on, {} patched, 1 fixed already, 11 left alone",
        n - 12
    )));
    // Off.
    let mut off = only.clone();
    off.set("large-address", false).unwrap();
    assert!(planned(&|_| {}, &off).writes.is_empty());
}

/// A patch set is held to its rules: one of the client fixes', a shape the host knows, one byte
/// changed to another and nothing else, and its places in order, each once.
#[test]
fn a_patch_set_that_breaks_a_rule_is_refused() {
    for (from, to, says) in [
        (
            "group = \"large-address\"",
            "group = \"faster\"",
            "not one of the client fixes",
        ),
        (
            "shape = \"signed-remainder-by-four\"",
            "shape = \"any\"",
            "not one the host knows",
        ),
        ("from = \"80\"", "from = \"80 00\"", "one byte to another"),
        ("to = \"00\"", "to = \"80\"", "one byte to another"),
        (
            "from = \"80\"",
            "from = \"80\"\nalso_fixed = [\"40\"]",
            "one byte to another",
        ),
    ] {
        let e = edited(from, to).unwrap_err();
        assert!(e.contains(says), "{to}: {e}");
    }
    // Its first two places swapped, or the first twice.
    let line = TABLE
        .split("sites = [\n")
        .nth(1)
        .and_then(|rest| rest.lines().next())
        .expect("the places' first line");
    let places: Vec<&str> = line.trim().split(", ").collect();
    let (one, two) = (places[0], places[1]);
    for twisted in [format!("{two}, {one}"), format!("{one}, {one}")] {
        let e = edited(&format!("{one}, {two}"), &twisted).unwrap_err();
        assert!(e.contains("not in order"), "{twisted}: {e}");
    }
}

/// Each of the screens the host tells apart is checked where the client queues it; one not found
/// there is left out alone, the host still made, and a table that anchors a value it hasn't is
/// refused.
#[test]
fn every_screen_value_is_checked_and_one_not_found_is_left_out_alone() {
    use dereth_plugin_host_retail::image::table_values_not_found;
    let t = Table::built_in().unwrap();
    let image_of = |b: &[u8]| -> Vec<(String, String)> {
        table_values_not_found(
            &Image {
                base: t.client.image_base,
                bytes: b,
            },
            &t,
        )
    };
    let good = image(&t);
    assert!(image_of(&good).is_empty());
    for value in ["in_world", "character_list", "disconnected"] {
        let a = t.entry("screen-now").unwrap().value_anchors[value].clone();
        let mut b = good.clone();
        let o = (a.address - t.client.image_base + a.operand) as usize;
        b[o] ^= 1;
        assert_eq!(
            image_of(&b),
            [("screen-now".to_owned(), value.to_owned())],
            "{value}"
        );
        // Left out, the host is still made, and the other values stand.
        let mut left = t.clone();
        left.leave_out_value("screen-now", value);
        assert!(
            dereth_plugin_host_retail::hooks::Hooks::with_packages(&left, None, Vec::new()).is_ok()
        );
        assert_eq!(left.entry("screen-now").unwrap().values.len(), 2);
    }
    // An anchor for a value the entry hasn't.
    let text = TABLE.replacen("disconnected = { address", "elsewhere = { address", 1);
    let e = Table::parse(&text).unwrap_err();
    assert!(
        e.to_string()
            .contains("anchors a value it has not, elsewhere"),
        "{e}"
    );
}

/// The shared-data fix, on by default, changes one byte at each of its two places while they hold
/// the client's own (the refusal's branch made a jump on, the data files' share mode widened to
/// reading and writing); a place fixed already is left as it is, one with other bytes is left alone
/// and said, and switched off it writes nothing.
#[test]
fn the_shared_data_fix_patches_its_two_places_by_the_same_rules() {
    use dereth_plugin_host_retail::fixes::{plan, Switches};
    let t = Table::built_in().unwrap();
    assert!(Switches::default().is_on("shared-data"));
    let places: Vec<(u32, usize, Vec<u8>, Vec<u8>)> =
        ["single-instance-refusal", "data-file-share-mode"]
            .iter()
            .map(|n| {
                let e = t.entry(n).unwrap();
                assert_eq!(e.group, "shared-data");
                let p = e.patch.clone().unwrap();
                let site = e.address + p.at;
                (site, (site - t.client.image_base) as usize, p.from, p.to)
            })
            .collect();
    let planned = |edit: &dyn Fn(&mut Vec<u8>), switches: &Switches| {
        let mut b = image(&t);
        edit(&mut b);
        plan(
            &Image {
                base: t.client.image_base,
                bytes: &b,
            },
            &t,
            switches,
        )
    };
    let only = Switches::only("shared-data");
    let p = planned(&|_| {}, &only);
    assert_eq!(
        p.writes,
        places
            .iter()
            .map(|(site, _, _, to)| (*site, to.clone()))
            .collect::<Vec<_>>()
    );
    for (_, _, from, to) in &places {
        assert_eq!((from.len(), to.len()), (1, 1));
        assert_ne!(from, to);
    }
    // Fixed already at one, other bytes at the other.
    let p = planned(
        &|b| {
            b[places[0].1] = places[0].3[0];
            b[places[1].1] = 0x07;
        },
        &only,
    );
    assert!(p.writes.is_empty(), "{:?}", p.writes);
    assert!(p.log.contains(
        &"client fix shared-data: on, 0 patched, 1 fixed already, 1 left alone".to_owned()
    ));
    // Off.
    let mut off = only.clone();
    off.set("shared-data", false).unwrap();
    assert!(planned(&|_| {}, &off).writes.is_empty());
}

/// A test's client kept behind (`--start-behind`) has the client make its game window hidden,
/// changes its own first showing of it to its normal size and not in use, jumps over its own
/// bringing of it forward, and has its own later placements of it neither activate it nor change
/// its order: five changes, planned
/// by the fixes' rules, and none of them is a fix of the player's (no switch plans them).
#[test]
fn a_tests_start_behind_changes_only_the_clients_own_showing_and_bringing_forward() {
    use dereth_plugin_host_retail::fixes::{plan, plan_test, Switches, FIXES, START_BEHIND};
    let t = Table::built_in().unwrap();
    let b = image(&t);
    let img = Image {
        base: t.client.image_base,
        bytes: &b,
    };
    let names: Vec<&str> = t
        .entries
        .iter()
        .filter(|e| e.group == START_BEHIND)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "game-window-made-visible",
            "game-window-first-shown",
            "game-window-brought-forward",
            "game-window-restyled",
            "game-window-placed"
        ]
    );
    let planned = plan_test(&img, &t, START_BEHIND);
    assert_eq!(planned.writes.len(), 5, "{:?}", planned.log);
    // Made without "visible" (its top byte cleared); shown at its normal size and not in use (4),
    // not minimized (7) or made the one in use; the three bringing it forward jumped over;
    // activation and order left out of the two placements.
    let bytes: Vec<Vec<u8>> = planned.writes.iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(
        bytes,
        [
            vec![0x00],
            vec![0x04],
            vec![0xEB, 0x3E],
            vec![0x37],
            vec![0x14]
        ]
    );
    // Not a fix of the player's: no switch, on or off, plans any of them.
    assert!(!FIXES.iter().any(|f| f.name == START_BEHIND));
    let mut all = Switches::default();
    for f in FIXES {
        all.set(f.name, true).unwrap();
    }
    let sites: Vec<u32> = planned.writes.iter().map(|&(at, _)| at).collect();
    assert!(!plan(&img, &t, &all)
        .writes
        .iter()
        .any(|(at, _)| sites.contains(at)));
}

/// The table with line `key = ...` of entry `name` changed by `change` (given the line's value),
/// or, for a key the entry hasn't, the line `change("")` added after its kind.
fn entry_edited(name: &str, key: &str, change: impl Fn(&str) -> String) -> Result<Table, String> {
    let head = format!("name = \"{name}\"\n");
    let start = TABLE.find(&head).expect("the entry") + head.len();
    let end = TABLE[start..]
        .find("\n\n")
        .map_or(TABLE.len(), |e| start + e);
    let mut lines: Vec<String> = TABLE[start..end].lines().map(str::to_owned).collect();
    let prefix = format!("{key} = ");
    match lines.iter().position(|l| l.starts_with(&prefix)) {
        Some(i) => lines[i] = format!("{prefix}{}", change(&lines[i][prefix.len()..])),
        None => {
            let kind = lines.iter().position(|l| l.starts_with("kind = ")).unwrap();
            lines.insert(kind + 1, format!("{prefix}{}", change("")));
        }
    }
    let text = format!("{}{}{}", &TABLE[..start], lines.join("\n"), &TABLE[end..]);
    Table::parse(&text).map_err(|e| e.to_string())
}

/// A redirect that breaks a rule is refused: its pushes and a call must fill exactly the bytes it
/// replaces, its signature must hold those bytes as they are, it gives its host function's
/// arguments and no convention, and it is one of the client fixes'.
#[test]
fn a_redirect_that_breaks_a_rule_is_refused() {
    const R: &str = "reset-device-call";
    // Pushes and a call one byte short of what they replace.
    let e = entry_edited(R, "to", |v| format!("{}\"", &v[..v.len() - 4])).unwrap_err();
    assert!(e.contains("in the room of what it replaces"), "{e}");
    // A signature that leaves the replaced call's last byte open.
    let e = entry_edited(R, "signature", |v| format!("{}??\"", &v[..v.len() - 3])).unwrap_err();
    assert!(e.contains("does not hold the call it replaces"), "{e}");
    // A replaced call past the end of its signature.
    let e = entry_edited(R, "at", |v| {
        let at = u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap();
        format!("{}", at + 1)
    })
    .unwrap_err();
    assert!(e.contains("outside its signature"), "{e}");
    // A convention given.
    let e = entry_edited(R, "convention", |_| "\"cdecl\"".to_owned()).unwrap_err();
    assert!(e.contains("and no convention"), "{e}");
    // Not one of the client fixes'.
    let e = entry_edited(R, "group", |_| "\"ui.window\"".to_owned()).unwrap_err();
    assert!(e.contains("not one of the client fixes"), "{e}");
}

/// A test's watch names the client's calls a message came through from the values on the stack
/// that point into its code, keeping only a chain: the nearest a call into the system (through an
/// import or a pointer), each further one a direct call of the function holding the one before.
/// Stale values left by calls that have returned are passed over: one after a direct call nearer
/// than the call into the system, and one after an import's call further out. For a function of
/// the client's a hook stands in for, the nearest is a direct call of it instead.
#[test]
fn a_tests_watch_names_only_the_chain_of_calls_a_message_came_through() {
    use dereth_plugin_host_retail::image::{call_before, chain, chain_into, Call};
    use std::collections::HashMap;
    let mut code: HashMap<usize, u8> = HashMap::new();
    let mut put = |at: usize, bytes: &[u8]| {
        for (k, &b) in bytes.iter().enumerate() {
            code.insert(at + k, b);
        }
    };
    let near = |from: usize, to: usize| {
        let rel = u32::try_from(to)
            .unwrap()
            .wrapping_sub(u32::try_from(from + 5).unwrap());
        let mut b = vec![0xE8];
        b.extend_from_slice(&rel.to_le_bytes());
        b
    };
    // The window's maker starts at 0x1000; it calls the system through an import, returning at
    // 0x1200. A stale return from a direct call elsewhere (0x0F00, calling 0x5000), nearer on the
    // stack; a stale return from an import's call (0x3000); then the maker's caller (0x2005,
    // calling 0x1000).
    put(0x0F00 - 5, &near(0x0F00 - 5, 0x5000));
    put(0x1200 - 6, &[0xFF, 0x15, 0x00, 0x30, 0x79, 0x00]);
    put(0x3000 - 6, &[0xFF, 0x15, 0x04, 0x30, 0x79, 0x00]);
    put(0x2005 - 5, &near(0x2005 - 5, 0x1000));
    put(0x9200 - 6, &[0xFF, 0x15, 0x08, 0x30, 0x79, 0x00]);
    // A direct call, from the maker, of a function of the client's a hook stands in for (0x8000).
    put(0x1100 - 5, &near(0x1100 - 5, 0x8000));
    let byte = |a: usize| code.get(&a).copied().unwrap_or(0x90);
    assert_eq!(
        call_before(|k| byte(0x2005 - k), 0x2005),
        Call::Direct(0x1000)
    );
    assert_eq!(call_before(|k| byte(0x1200 - k), 0x1200), Call::Indirect);
    assert_eq!(call_before(|k| byte(0x1300 - k), 0x1300), Call::None);
    let stack = [0x0F00, 0x1200, 0x1300, 0x3000, 0x2005];
    assert_eq!(chain(stack, byte, 4), [0x1200, 0x2005]);
    // A direct call of a function that doesn't hold the one before is not the caller.
    assert_eq!(chain([0x1200, 0x0F00], byte, 4), [0x1200]);
    // Nor is one of a function too far before it to hold it.
    assert_eq!(chain([0x9200, 0x2005], byte, 4), [0x9200]);
    // Nothing until a call into the system.
    assert!(chain([0x0F00, 0x2005], byte, 4).is_empty());
    assert_eq!(chain(stack, byte, 1), [0x1200]);
    // Into a hooked function: the nearest is a direct call of it, the rest as before.
    assert_eq!(
        chain_into([0x0F00, 0x1100, 0x3000, 0x2005], byte, 4, 0x8000),
        [0x1100, 0x2005]
    );
    assert!(chain_into([0x1200, 0x2005], byte, 4, 0x8000).is_empty());
}

/// The fellowship invitation's box a plugin answered is closed with the panel's claim on it let go
/// first: the panel, hearing its box closed while it still keeps it, would answer the question
/// itself with the box's own answer, a No after the plugin's Yes. Here the client's close stands in
/// for the panel: it sends that No only if the panel still keeps the box. A box kept for another
/// question, or none, is left alone.
#[test]
fn a_fellowship_box_is_let_go_by_its_panel_before_it_closes_so_nothing_more_is_sent() {
    use dereth_plugin_host_retail::hooks::close_fellowship_box;
    use std::cell::RefCell;
    use std::collections::HashMap;
    const PANEL: usize = 0x1000;
    const FIELDS: (usize, usize) = (0x608, 0x604);
    let run = |dialog: usize, question: usize, context: u32| {
        let memory = RefCell::new(HashMap::from([
            (PANEL + FIELDS.0, dialog),
            (PANEL + FIELDS.1, question),
        ]));
        let sent = RefCell::new(Vec::new());
        let closed = RefCell::new(Vec::new());
        let read = |a: usize| memory.borrow().get(&a).copied().unwrap_or(0);
        let done = close_fellowship_box(
            read,
            |a, v| {
                memory.borrow_mut().insert(a, v);
            },
            |d| {
                closed.borrow_mut().push(d);
                // The panel hears its box closed: still its box, it answers No itself.
                if read(PANEL + FIELDS.0) == d {
                    sent.borrow_mut().push((4, read(PANEL + FIELDS.1), 0));
                }
            },
            PANEL,
            FIELDS,
            context,
        );
        let left = (read(PANEL + FIELDS.0), read(PANEL + FIELDS.1));
        (done, closed.into_inner(), sent.into_inner(), left)
    };
    // The box for question 1 closed, the panel let go first: nothing sent, nothing kept.
    assert_eq!(run(0x77, 1, 1), (true, vec![0x77], vec![], (0, 0)));
    // A box kept for another question, or none, left alone.
    assert_eq!(run(0x77, 2, 1), (false, vec![], vec![], (0x77, 2)));
    assert_eq!(run(0, 0, 1), (false, vec![], vec![], (0, 0)));
}
