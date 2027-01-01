//! What the numbers of a death treasure stand for: which of the server's own mixes its items are
//! drawn from, and whom they are made for, each said with its shares, the likeliest first.

use std::collections::BTreeMap;

use empyrean_world::ace_loot_rows::{ace_heritages, ace_heritages_worn, ace_mixes};

/// The enums of these numbers: the mixes of items, magic items and mundane items, by the group
/// their rows name, and the heritages.
const MIXES: [(&str, &str); 3] = [
    ("LootItems", "Item"),
    ("LootMagicItems", "MagicItem"),
    ("LootMundaneItems", "MundaneItem"),
];
pub const HERITAGES: &str = "LootHeritages";

/// What a person calls the kinds of item, by their names in rows.
const KINDS: &[(&str, &str)] = &[
    ("Pyreal", "pyreals"),
    ("Gem", "gems"),
    ("Jewelry", "jewelry"),
    ("ArtObject", "art"),
    ("Weapon", "weapons"),
    ("Armor", "armor"),
    ("Clothing", "clothing"),
    ("Scroll", "scrolls"),
    ("Caster", "casters"),
    ("ManaStone", "mana stones"),
    ("Consumable", "food and drink"),
    ("HealKit", "healing kits"),
    ("Lockpick", "lockpicks"),
    ("SpellComponent", "spell components"),
    ("SocietyArmor", "society armor"),
    ("SocietyBreastplate", "society breastplates"),
    ("SocietyGauntlets", "society gauntlets"),
    ("SocietyGirth", "society girths"),
    ("SocietyGreaves", "society greaves"),
    ("SocietyHelm", "society helms"),
    ("SocietyPauldrons", "society pauldrons"),
    ("SocietyTassets", "society tassets"),
    ("SocietyVambraces", "society vambraces"),
    ("SocietySollerets", "society sollerets"),
    ("Cloak", "cloaks"),
    ("PetDevice", "pet devices"),
    ("EncapsulatedSpirit", "encapsulated spirits"),
    // Whom a thing is made for.
    ("Gharundim", "Gharu'ndim"),
    ("CelestialHand", "Celestial Hand"),
    ("EldrytchWeb", "Eldrytch Web"),
    ("RadiantBlood", "Radiant Blood"),
];

/// `all`, each with its share, in words: `30% weapons, 20% scrolls`; one alone by its name.
fn shares(all: &[(String, f64)]) -> String {
    let called = |n: &str| {
        let word = KINDS.iter().find(|(k, _)| *k == n);
        word.map_or_else(|| n.to_owned(), |(_, w)| (*w).to_owned())
    };
    if let [(one, _)] = all {
        return called(one);
    }
    let whole: f64 = all.iter().map(|(_, p)| p).sum();
    let mut all: Vec<(String, f64)> = all
        .iter()
        .map(|(n, p)| (called(n), (p / whole * 1000.0).round() / 10.0))
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    let all: Vec<String> = all.iter().map(|(n, p)| format!("{p}% {n}")).collect();
    all.join(", ")
}

/// What each number stands for, by enum.
#[must_use]
pub fn words() -> BTreeMap<&'static str, BTreeMap<u32, String>> {
    let mut out: BTreeMap<&str, BTreeMap<u32, String>> = BTreeMap::new();
    for m in ace_mixes() {
        let Some((of, _)) = MIXES.iter().find(|(_, group)| *group == m.group) else {
            continue;
        };
        let all: Vec<(String, f64)> = m
            .entries
            .into_iter()
            .map(|e| (e.kind, f64::from(e.weight)))
            .collect();
        out.entry(of).or_default().insert(m.selection, shares(&all));
    }
    for all in out.values_mut() {
        all.insert(0, "nothing".to_owned());
    }
    let all: BTreeMap<u32, String> = (1..)
        .zip(ace_heritages().iter().map(|h| shares(h)))
        .collect();
    let mut made_for = all.clone();
    for (n, word) in &mut made_for {
        // One is of other shares for what is worn.
        let worn = ace_heritages_worn(*n);
        if let Some(of) = all.get(&worn).filter(|_| worn != *n) {
            word.push_str(&format!("; armor and clothing {of}"));
        }
    }
    // A number that is none of these is any of the first three.
    made_for.insert(0, "Aluvian, Gharu'ndim or Sho, each as likely".to_owned());
    out.insert(HERITAGES, made_for);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mix_says_what_it_is_drawn_from_the_likeliest_first() {
        let all = words();
        assert_eq!(all["LootItems"][&1], "weapons");
        assert_eq!(
            all["LootItems"][&10],
            "30% weapons, 30% armor, 20% scrolls, 20% pet devices"
        );
        assert_eq!(all["LootMagicItems"].len(), 25);
        assert_eq!(all["LootMagicItems"][&13], "society breastplates");
        assert_eq!(all["LootMundaneItems"][&0], "nothing");
        assert_eq!(
            all["LootMundaneItems"][&8],
            "34% pyreals, 33% mana stones, 33% spell components"
        );
        assert_eq!(all[HERITAGES][&4], "75% Aluvian, 25% Gharu'ndim");
        assert_eq!(all[HERITAGES][&24], "Radiant Blood");
        // The commonest of them all.
        assert_eq!(
            all[HERITAGES][&19],
            "34% Aluvian, 33% Gharu'ndim, 33% Sho; armor and clothing 25% Aluvian, \
             25% Gharu'ndim, 25% Sho, 25% Viamontian"
        );
        // Every kind has a word of its own, and every share is told.
        for (of, all) in &all {
            for (n, w) in all {
                assert!(!w.contains("  ") && !w.contains(" 0%"), "{of} {n}: {w}");
                let own = |c: char| c.is_ascii_uppercase();
                assert!(*of == HERITAGES || !w.contains(own), "{of} {n}: {w}");
            }
        }
    }
}
