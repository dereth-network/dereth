//! What else a person may look for a field by who doesn't know its name.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use lyceum_annals::meaning::spaced;
use lyceum_annals::{Schema, Type};

use super::groups::has;

/// Other words for the field `name` of things of `kind`: what it holds, what the world's tools say
/// it is for, and what people call such fields.
pub(crate) fn also(schema: &Schema, kind: u8, name: &str) -> String {
    static ALL: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let all = toml::from_str(include_str!("also.toml"));
        all.expect("the file is the program's own, and a test reads it")
    });
    let holds = match schema.type_of(kind, name, &[]) {
        Some(Type::Text) => "text words",
        Some(Type::YesNo) => "yes no",
        Some(Type::Time) => "time date",
        _ => "",
    };
    let said = spaced(name.rsplit('.').next().unwrap_or(name)).to_lowercase();
    let table = name.split_once('.').map_or("", |(table, _)| table);
    let mut words = vec![holds, table, schema.about(kind, name).unwrap_or_default()];
    let of = all.iter().filter(|(f, _)| has(&said, f));
    words.extend(of.map(|(_, w)| w.as_str()));
    words.retain(|w| !w.is_empty());
    words.join(" ")
}
