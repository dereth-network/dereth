//! A small game's rows, and worlds of them made by chance.

use std::fmt::Write as _;

use crate::scratch::Scratch;

/// Two kinds of row: things, with two maps and a list, and spots, which stand in a landblock.
pub const SCHEMA: &str = r#"{ "rows": {
    "spot": { "item": "spot {guid:#06X}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
              "fields": { "guid": "hex", "cell": "hex", "class": "int" } },
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
               "fields": { "id": "int", "name": "text", "price": "float" },
               "maps": { "int": { "key": "text", "value": "int" },
                         "skill": { "key": "text", "fields": { "sac": "int", "level": "int" } } },
               "lists": { "wares": { "fields": { "class": "int" } } } }
} }"#;

/// Numbers by chance, the same for the same seed.
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// A number below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % n
    }

    /// Once in `n` times.
    pub fn once_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

const THINGS: usize = 5;
const SPOTS: usize = 3;

/// An item's name, and the start of its row.
fn item(c: &mut Chance) -> (String, String) {
    if c.once_in(3) {
        let g = c.below(SPOTS) + 1;
        let cell = (c.below(2) + 1) << 16 | 1;
        (
            format!("spot {g:#06X}"),
            format!("[[spot]]\nguid = {g}\ncell = {cell:#X}\n"),
        )
    } else {
        let n = c.below(THINGS) + 1;
        (format!("thing {n}"), format!("[[thing]]\nid = {n}\n"))
    }
}

/// The rest of a row: some fields set from a few values each, some unset.
fn fields(c: &mut Chance, row: &mut String, whole: bool) {
    let thing = row.starts_with("[[thing]]");
    let mut unset = Vec::new();
    let mut say = |c: &mut Chance, name: &str, value: String, row: &mut String| {
        if c.once_in(2) {
            writeln!(row, "{name} = {value}").unwrap();
        } else if !whole && c.once_in(4) {
            unset.push(format!("\"{}\"", name.replace(" . ", ".")));
        }
    };
    if thing {
        let v = c.below(3);
        say(c, "name", format!("\"name {v}\""), row);
        let v = c.below(3);
        say(
            c,
            "wares",
            format!("[{{ class = {v} }}, {{ class = 7 }}]"),
            row,
        );
        for f in ["int.a", "int.b", "int.c"] {
            let v = c.below(3);
            say(c, f, format!("{v}"), row);
        }
    } else {
        let v = c.below(3);
        say(c, "class", format!("{v}"), row);
    }
    if !unset.is_empty() {
        writeln!(row, "remove_fields = [{}]", unset.join(", ")).unwrap();
    }
    if c.once_in(4) {
        writeln!(row, "prov = {{ from = \"authored\", by = \"someone\" }}").unwrap();
    }
}

/// A folder of rows at `dir`: a pack's, or (`whole`) a known world's, each item at most once.
fn rows(c: &mut Chance, s: &Scratch, dir: &str, whole: bool, twice: bool) {
    let mut text = String::new();
    let mut had: Vec<String> = Vec::new();
    for _ in 0..(if whole { 9 } else { c.below(6) + 1 }) {
        let (name, mut row) = item(c);
        // One pack may set an item twice, by mistake.
        if had.contains(&name) && (whole || !twice || !c.once_in(6)) {
            continue;
        }
        had.push(name);
        fields(c, &mut row, whole);
        text.push_str(&row);
    }
    if !whole {
        for _ in 0..c.below(3) {
            writeln!(text, "[[remove]]\nitems = [\"{}\"]", item(c).0).unwrap();
        }
    }
    s.put(&format!("{dir}/rows.toml"), &text);
}

/// Which of the packs `names` wins over which.
fn overrides(c: &mut Chance, names: &[String]) -> String {
    let mut out = String::new();
    // One word at most on each two packs.
    let mut said = Vec::new();
    for _ in 0..c.below(4) {
        let (a, b) = (c.below(names.len()), c.below(names.len()));
        if a == b || said.contains(&(a.min(b), a.max(b))) {
            continue;
        }
        said.push((a.min(b), a.max(b)));
        write!(
            out,
            "[[override]]\npack = \"{}\"\nover = \"{}\"\n",
            names[a], names[b]
        )
        .unwrap();
        match c.below(3) {
            0 => {}
            1 => writeln!(out, "items = [\"{}\", \"{}\"]", item(c).0, item(c).0).unwrap(),
            _ => writeln!(out, "items = [\"landblock 000{}\"]", c.below(2) + 1).unwrap(),
        }
    }
    out
}

/// A world of `layers` patches by chance: its files in `s`, and the folder `known/<layer>` of each
/// checkpoint's known world.
pub fn world(seed: u64, layers: usize, s: &Scratch) {
    world_of(seed, layers, s, true);
}

/// [`world`], whose packs may set an item twice only when `twice`.
pub fn world_of(seed: u64, layers: usize, s: &Scratch, twice: bool) {
    let mut c = Chance::new(seed);
    // The base's first pack is a known world: whole rows, each item once.
    let packs = |c: &mut Chance, at: &str, base: bool| -> Vec<String> {
        (0..c.below(3) + usize::from(base))
            .map(|n| {
                let name = format!("pack-{n}");
                rows(c, s, &format!("{at}{name}"), base && n == 0, twice);
                name
            })
            .collect()
    };
    let base = packs(&mut c, "", true);
    // Every other world is one a program wrote packs of.
    if seed % 2 == 1 {
        s.put(
            "pack-0/pack.toml",
            "name = \"pack-0\"\nprov = { from = \"source\", source = \"elsewhere\", revision = \"1\" }\n",
        );
    }
    let list = |names: &[String]| {
        names
            .iter()
            .map(|n| format!("\"{n}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let ids: Vec<String> = (0..layers)
        .map(|n| format!("2001-{:02}-patch", n + 1))
        .collect();
    s.put(
        "world.toml",
        &format!(
            "format_version = 1\nname = \"toy\"\npacks = [{}]\nlineage = [{}]\n{}",
            list(&base),
            list(&ids),
            overrides(&mut c, &base)
        ),
    );
    // The packs of the layers before.
    let mut before = base;
    for (n, id) in ids.iter().enumerate() {
        let at = format!("patches/{id}");
        let names = packs(&mut c, &format!("{at}/packs/"), false);
        let over = if names.is_empty() {
            String::new()
        } else {
            overrides(&mut c, &names)
        };
        let after = n.checked_sub(1).map_or("", |b| ids[b].as_str());
        s.put(
            &format!("{at}/patch.toml"),
            &format!(
                "format_version = 1\nid = \"{id}\"\ntitle = \"Patch {n}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [{}]\n{over}",
                &id[..7],
                list(&names)
            ),
        );
        if c.once_in(3) {
            s.put(
                &format!("{at}/checkpoint.toml"),
                "source = \"KNOWN\"\nrevision = \"1\"\n",
            );
            rows(&mut c, s, &format!("known/{id}"), true, twice);
            // What each acknowledgement names, once.
            let mut drift: std::collections::BTreeMap<String, &str> = <_>::default();
            for _ in 0..c.below(6) {
                let take = ["keep", "snapshot"][c.below(2)];
                let named = match c.below(4) {
                    0 if n > 0 => format!("layer = \"{}\"\n", ids[c.below(n)]),
                    3 => format!("pack = \"{}\"\n", before[c.below(before.len())]),
                    1 => {
                        let f = ["name", "int.a", "wares", "class"][c.below(4)];
                        format!("item = \"{}\"\nfield = \"{f}\"\n", item(&mut c).0)
                    }
                    _ => format!("item = \"{}\"\n", item(&mut c).0),
                };
                drift.insert(named, take);
            }
            let drift: String = drift
                .iter()
                .map(|(named, take)| format!("[[drift]]\n{named}take = \"{take}\"\n"))
                .collect();
            if !drift.is_empty() {
                s.put(&format!("{at}/drift.toml"), &drift);
            }
        }
        before.extend(names);
    }
}
