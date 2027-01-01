//! The rules a world goes by in each month: which of the game's systems are on, what its era says,
//! and what its own `rules` row says over both.

use std::collections::BTreeMap;

use dereth_pack::lineage::Lineage;

use crate::laws::Says;
use crate::meaning::Meaning;
use crate::months::Months;
use crate::run::Read;
use crate::store::{layer_place, ItemId};
use crate::track::Track;
use crate::value::Val;

/// The kind of row that holds a world's own rules, and what it calls the table of its systems.
pub(crate) const RULES: &str = "rules";
const SYSTEMS: &str = "features.";

/// The systems a world's patches turn on and off, and the eras they start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Systems {
    /// The era from each of these layers on.
    eras: Vec<(u16, String)>,
    /// Of each system a patch names, whether it is on from each of these layers on.
    dated: BTreeMap<String, Vec<(u16, bool)>>,
    /// How the world knows that a patch turned a system, where its file of them says so.
    known: BTreeMap<(String, u16), Known>,
}

/// How a world knows that a patch turned a system on or off, as its own file of them has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// How sure it is: `dated`, when a page of the time names it.
    pub sure: String,
    /// The page that does.
    pub page: String,
    /// What the change was, or why it is thought to be of that patch.
    pub notes: String,
}

/// The file beside a world's that says how it knows of its systems.
const KNOWN: &str = "FEATURES.toml";

/// What the file `text` says of each system and patch.
fn known(lineage: &Lineage, text: &str) -> BTreeMap<(String, u16), Known> {
    let Ok(file) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    let all = file.get("feature").and_then(toml::Value::as_array);
    let one = |t: &toml::Value| {
        let says = |of: &str| Some(t.get(of)?.as_str()?.to_owned());
        let patch = says("patch")?;
        let layer = lineage.layers.iter().position(|l| l.id == patch)?;
        let known = Known {
            sure: says("confidence").unwrap_or_default(),
            page: says("evidence").unwrap_or_default(),
            notes: says("notes").unwrap_or_default(),
        };
        Some(((says("name")?, layer_place(layer)), known))
    };
    all.into_iter().flatten().filter_map(one).collect()
}

impl Systems {
    /// Those of `lineage`, whose base's file says the era it starts in.
    pub fn of(lineage: &Lineage, meaning: &Meaning) -> Self {
        let mut out = Self::default();
        let base = std::fs::read_to_string(&lineage.base_file).ok();
        let base = base.and_then(|t| t.parse::<toml::Table>().ok());
        if let Some(era) = base.as_ref().and_then(|t| t.get("era")?.as_str()) {
            out.eras.push((0, era.to_owned()));
        }
        let file = lineage.layers.first().map(|l| l.dir.join(KNOWN));
        let file = file.and_then(|p| std::fs::read_to_string(p).ok());
        out.known = file.map_or_else(BTreeMap::new, |text| known(lineage, &text));
        // A system any patch names is on when a patch has turned it on, whatever the eras say.
        let first = out.eras.first().map(|e| e.1.clone()).unwrap_or_default();
        for (n, l) in lineage.layers.iter().enumerate() {
            let Some(f) = &l.features else { continue };
            for (name, on) in
                f.on.iter()
                    .map(|s| (s, true))
                    .chain(f.off.iter().map(|s| (s, false)))
            {
                let steps = out.dated.entry(name.clone()).or_insert_with(|| {
                    let was = meaning.era(&first, &format!("{SYSTEMS}{name}"));
                    vec![(0, was == Some(Val::Bool(true)))]
                });
                steps.push((layer_place(n), on));
            }
            out.eras
                .extend(f.era.iter().map(|e| (layer_place(n), e.clone())));
        }
        // One that the world this one begins in turns on later isn't on yet, whatever the era says.
        for name in (lineage.later.iter()).flat_map(|(_, f)| f.on.iter().chain(&f.off)) {
            let was = || meaning.era(&first, &format!("{SYSTEMS}{name}"));
            (out.dated.entry(name.clone()))
                .or_insert_with(|| vec![(0, was() == Some(Val::Bool(true)))]);
        }
        out
    }

    /// The rule `name` at layer `at`, where a world says nothing of it itself.
    fn at<'a>(&self, meaning: &'a Meaning, name: &str, at: u16) -> Option<Val<'a>> {
        self.beneath(meaning, name, at).0
    }

    /// How the world knows that the patch of layer `at` turned the system whose rule is `name`.
    pub fn known(&self, name: &str, at: u16) -> Option<&Known> {
        let system = name.strip_prefix(SYSTEMS)?;
        self.known.get(&(system.to_owned(), at))
    }

    /// The same, and who says so.
    pub fn beneath<'a>(
        &self,
        meaning: &'a Meaning,
        name: &str,
        at: u16,
    ) -> (Option<Val<'a>>, Says) {
        fn last<T>(steps: &[(u16, T)], at: u16) -> Option<&(u16, T)> {
            steps.iter().rev().find(|s| s.0 <= at)
        }
        let dated = name.strip_prefix(SYSTEMS).and_then(|s| self.dated.get(s));
        if let Some((from, on)) = dated.and_then(|d| last(d, at)) {
            let says = if *from == 0 { Says::Era } else { Says::Patch };
            return (Some(Val::Bool(*on)), says);
        }
        let era = last(&self.eras, at).and_then(|e| meaning.era(&e.1, name));
        match era {
            Some(v) => (Some(v), Says::Era),
            None => (meaning.server(name), Says::Server),
        }
    }
}

/// The months each of the tests a schema's meanings ask of a world's rules holds in
/// ([`Meaning::rules`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rules(Vec<Months>);

impl Rules {
    /// Those of the world `read`.
    pub fn of<R: Read>(read: &R) -> Self {
        let annals = read.annals();
        let meaning = &annals.schema.meaning;
        let mut track = Track::default();
        if let Some(item) = Self::item(read) {
            track.of(read, item, |_| true);
        }
        let layers = layer_place(annals.layers.len());
        let holds = meaning.rules().iter().map(|(name, want)| {
            let own = read.find_name(name);
            let mut out = Months::default();
            for at in 0..layers {
                let own = own.and_then(|n| track.at(n, at)).map(|v| read.value(v));
                if want.takes(own.or_else(|| annals.systems.at(meaning, name, at))) {
                    out.add(at, at + 1);
                }
            }
            out
        });
        Self(holds.collect())
    }

    /// The item whose rows are the world's own rules.
    pub fn item<R: Read>(read: &R) -> Option<ItemId> {
        let schema = &read.annals().schema;
        let kind = schema.kind(RULES)?;
        read.find_item(kind, &schema.kinds[usize::from(kind)].item)
    }

    /// The months the test at `test` holds in.
    pub fn months(&self, test: usize) -> &Months {
        const NONE: &Months = &Months::NONE;
        self.0.get(test).unwrap_or(NONE)
    }
}
