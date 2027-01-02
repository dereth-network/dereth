//! Which of the settings ACE stores its operator chose. ACE writes every one it has into the shard,
//! so a stored value is a choice only when it is none of the defaults ACE ever had for it.

use std::collections::BTreeMap;

use empyrean_content::import::players::moved::Setting;
use empyrean_world::managers::property_manager::default_property_manager::{
    DEFAULT_BOOLEAN_PROPERTIES, DEFAULT_DOUBLE_PROPERTIES, DEFAULT_LONG_PROPERTIES,
    DEFAULT_STRING_PROPERTIES,
};

/// ACE's defaults where they aren't Empyrean's, or changed over the years: every one it had.
const ACE: &[(&str, &[&str])] = &[
    ("fellow_kt_killer", &["true"]),
    ("spellcast_max_angle", &["20", "5"]),
    ("content_folder", &["Content", ".\\Content"]),
    ("dat_older_warning_msg", &["Your DAT files are incomplete.\nThis server does not support dynamic DAT updating at this time.\nPlease visit https://emulator.ac/how-to-play to download the complete DAT files."]),
    ("dat_newer_warning_msg", &["Your DAT files are newer than expected.\nPlease visit https://emulator.ac/how-to-play to download the correct DAT files."]),
];

/// Settings ACE had once and has no more, with their defaults.
const GONE: &[(&str, &[&str])] = &[
    ("equipmentsetid_enabled", &["true", "false"]),
    ("equipmentsetid_name_decoration", &["false"]),
    ("equipmentsetid_drop_rate", &["1"]),
    ("legacy_loot_system", &["false"]),
    ("updated_loot_system", &["false"]),
    ("olthoi_play_enabled", &["false"]),
    ("log_audit", &["true"]),
    ("jump_loot", &["false"]),
    ("dat_warning_msg", &["Your DAT files are incomplete.\nACEmulator does not support dynamic DAT updating at this time.\nPlease visit https://emulator.ac/how-to-play to download the complete DAT files."]),
];

/// A setting of the operator's, or one whose default is another here.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub name: String,
    /// What the shard has.
    pub value: Setting,
    /// Empyrean's default.
    pub default: Setting,
}

/// The stored settings, told apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// Those the operator changed. They stay as they are.
    pub changed: Vec<Chosen>,
    /// Those left at an ACE default that isn't Empyrean's. They follow Empyrean's now.
    pub other_default: Vec<Chosen>,
    /// Those with a value of the operator's that Empyrean doesn't have.
    pub unknown: Vec<(String, Setting)>,
    /// Those at a default, which aren't stored any more.
    pub defaults: BTreeMap<String, Setting>,
}

/// Empyrean's default of `name`.
fn ours(name: &str) -> Option<Setting> {
    let bools = DEFAULT_BOOLEAN_PROPERTIES.get(name);
    let longs = DEFAULT_LONG_PROPERTIES.get(name);
    let doubles = DEFAULT_DOUBLE_PROPERTIES.get(name);
    let texts = DEFAULT_STRING_PROPERTIES.get(name);
    bools
        .map(|p| Setting::Bool(p.item))
        .or_else(|| longs.map(|p| Setting::Long(p.item)))
        .or_else(|| doubles.map(|p| Setting::Double(p.item)))
        .or_else(|| texts.map(|p| Setting::Text(p.item.clone())))
}

/// Tells the settings in `stored` apart.
pub fn sort(stored: BTreeMap<String, Setting>) -> Settings {
    let listed = |of: &[(&str, &'static [&'static str])], name: &str| {
        of.iter().find(|(n, _)| *n == name).map(|(_, d)| *d)
    };
    let mut out = Settings::default();
    for (name, value) in stored {
        // A dump on Windows can have the line ends of its system.
        let text = value.to_string().replace("\r\n", "\n");
        let Some(default) = ours(&name) else {
            if !listed(GONE, &name).is_some_and(|d| d.contains(&text.as_str())) {
                out.unknown.push((name, value));
            }
            continue;
        };
        let was_default = match listed(ACE, &name) {
            Some(defaults) => defaults.contains(&text.as_str()),
            None => value == default,
        };
        if was_default {
            if value != default && !name.starts_with("dat_") {
                out.other_default.push(Chosen {
                    name: name.clone(),
                    value: value.clone(),
                    default,
                });
            }
            out.defaults.insert(name, value);
        } else {
            out.changed.push(Chosen {
                name,
                value,
                default,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_operator_changed_counts_as_changed() {
        let stored = [
            ("fellow_kt_killer", Setting::Bool(true)),
            ("spellcast_max_angle", Setting::Double(5.0)),
            ("server_motd", Setting::Text(String::new())),
            ("xp_modifier", Setting::Double(3.0)),
            ("log_audit", Setting::Bool(true)),
            ("bank_enabled", Setting::Bool(true)),
        ];
        let s = sort(stored.map(|(k, v)| (k.to_owned(), v)).into());
        let names = |c: &[Chosen]| c.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s.changed), ["xp_modifier"]);
        assert_eq!(
            names(&s.other_default),
            ["fellow_kt_killer", "spellcast_max_angle"]
        );
        assert_eq!(
            s.unknown,
            [("bank_enabled".to_owned(), Setting::Bool(true))]
        );
        let defaults: Vec<&str> = s.defaults.keys().map(String::as_str).collect();
        assert_eq!(
            defaults,
            ["fellow_kt_killer", "server_motd", "spellcast_max_angle"]
        );
    }

    /// A name here that Empyrean doesn't have would hide a setting of the operator's.
    #[test]
    fn every_listed_default_is_of_a_setting_there_is_or_was() {
        for (name, _) in ACE {
            assert!(ours(name).is_some(), "{name}");
        }
        for (name, _) in GONE {
            assert!(ours(name).is_none(), "{name}");
        }
    }
}
