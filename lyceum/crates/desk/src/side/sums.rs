//! What a creature comes to in the game, beside what its row has of its own: its skills with what
//! its attributes add, and the chance of each spell it knows.
//!
//! What the attributes add to a skill the data files of the month say, and they said it otherwise in
//! other years: until the files are here, and where they lack a skill, nothing is told of it.

use std::collections::{BTreeMap, HashMap};

use dereth_assets::tables::{SkillBase, SkillTable};
use dereth_assets::Decode as _;
use dereth_primitives::DataId;
use dereth_rules::creature::{attribute_share, casting_likelihood, is_usable};
use egui::{pos2, vec2, Align2, Rect, Sense, Ui, UiBuilder, WidgetInfo, WidgetType};
use lyceum_annals::{ItemId, Read as _, Val, View};
use lyceum_dats::{File, Month, Whose};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look};

use crate::files::{here, Here};
use crate::job::Slot;
use crate::panel::Now;
use crate::thing::{value, Thing};

/// The tables of a row that has them: its attributes, its skills and the spells it knows.
const ATTRIBUTE: &str = "attribute";
const SKILL: &str = "skill";
const SPELLS: &str = "spell_book";
/// The part of a skill that says how it is trained.
const TRAINING: &str = "sac";
/// Where the files have the skills.
const SKILLS: DataId = DataId(0x0E00_0004);
/// The room it takes beside a value, and that of the words before a number.
pub(super) const ROOM: f32 = 90.0;
const WORDS: f32 = 34.0;

/// The skills in the files of a month, and whose files they are.
#[derive(Debug)]
struct Files {
    skills: BTreeMap<u32, SkillBase>,
    whose: Whose,
}

impl Files {
    fn of(month: &Month, whose: Whose) -> Option<Self> {
        let bytes = month.read(File::Portal, SKILLS)?;
        let table = SkillTable::decode_payload_in(month.era(), SKILLS, &bytes).ok()?;
        Some(Self {
            skills: table.skills,
            whose,
        })
    }
}

/// What stands beside a value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Beside {
    /// What it comes to with the share its attributes add, to be typed as well.
    All { share: i64, all: i64, why: String },
    /// Only words.
    Words { words: String, why: String },
}

/// Of which thing the sums are, in which picture and month, and by which files.
type Of = (ItemId, u64, usize, Option<Here>);

/// The sums of the thing in the form.
#[derive(Debug, Default)]
pub(super) struct Sums {
    files: Slot<Here, Option<Files>>,
    of: Option<Of>,
    beside: HashMap<String, Beside>,
}

impl Sums {
    /// What stands beside the field `field`.
    pub fn beside(&self, field: &str) -> Option<&Beside> {
        self.beside.get(field)
    }

    /// Works them out again where `thing` or the files are others.
    pub fn read(&mut self, now: &Now<'_>, thing: &Thing) {
        let view = now.view();
        let names = || thing.state.fields.iter().map(|f| view.name(f.name));
        let is_creature = names().any(|f| entry(f, ATTRIBUTE).is_some());
        if is_creature && names().any(|f| entry(f, SKILL).is_some()) {
            if let Some(months) = now.files.months(now) {
                let at = thing.month;
                self.files.want(now.jobs, &here(&months, at), move || {
                    let (month, whose) = months.nearest(at).ok()?;
                    Files::of(&month, whose)
                });
            }
        }
        let files = self.files.key().filter(|k| k.0 == thing.month).copied();
        let of = (thing.item, now.picture.revision, thing.month, files);
        if self.of == Some(of) {
            return;
        }
        self.of = Some(of);
        self.beside.clear();
        let files = self.files.get().filter(|_| files.is_some());
        let files = files.and_then(Option::as_ref);
        for field in names() {
            let beside = match files.filter(|_| entry(field, SKILL).is_some()) {
                Some(files) => skill(now, &view, thing, field, files),
                None => share(now, &view, thing, field),
            };
            // Only a creature casts what it knows by chance.
            let beside =
                beside.or_else(|| chance(now, &view, thing, field).filter(|_| is_creature));
            if let Some(b) = beside {
                self.beside.insert(field.to_owned(), b);
            }
        }
    }
}

/// The entry of the table `table` that the field `field` is.
fn entry<'a>(field: &'a str, table: &str) -> Option<&'a str> {
    field.strip_prefix(table)?.strip_prefix('.')
}

/// The number a person reads for the field `field` of `thing`.
fn number(now: &Now<'_>, view: &View<'_>, thing: &Thing, field: &str) -> Option<i64> {
    let row = |f: &str| value(view, &thing.state, f);
    now.schema().score(thing.kind, field)?.of(row(field)?, &row)
}

/// What the attributes add to the skill `field` of `thing`, by `files`.
fn skill(
    now: &Now<'_>,
    view: &View<'_>,
    thing: &Thing,
    field: &str,
    files: &Files,
) -> Option<Beside> {
    let schema = now.schema();
    let id = |table: &str, name: &str| {
        let n = schema.entries_of(thing.kind, table)?.value(name)?;
        u32::try_from(n).ok()
    };
    let skill = files.skills.get(&id(SKILL, entry(field, SKILL)?)?)?;
    let training = value(view, &thing.state, field)?.table()?.get(TRAINING);
    let training = training.and_then(Val::int).unwrap_or(0);
    if !is_usable(skill, u32::try_from(training).ok()?) {
        return None;
    }
    let attributes = schema.entries_of(thing.kind, ATTRIBUTE)?;
    let named = |n: u32| attributes.name(n.into());
    let of = |n: u32| {
        let has = number(now, view, thing, &format!("{ATTRIBUTE}.{}", named(n)?))?;
        u32::try_from(has).ok()
    };
    let formula = &skill.formula;
    let share = i64::from(attribute_share(formula, |n| of(n).unwrap_or(0)));
    if share == 0 {
        return None;
    }
    let own = number(now, view, thing, field)?;
    let mut from: Vec<&str> = [formula.attr1, formula.attr2]
        .into_iter()
        // Nought is no attribute.
        .filter(|n| *n != 0)
        .filter_map(named)
        .collect();
    from.dedup();
    let mut why = format!("{own} base + {share} from {}", from.join(" and "));
    match files.whose {
        Whose::Own => {}
        Whose::Month(m) => {
            why = format!(
                "{why} (using the DAT files of {}, the closest available)",
                now.month(m)
            );
        }
        Whose::Pair(_) => why.push_str(" (using the closest DAT files available)"),
    }
    Some(Beside::All {
        share,
        all: own.saturating_add(share),
        why,
    })
}

/// The chance that the spell `field` of `thing` is written with; nothing where neither the page
/// nor the server's tools say it.
fn chance(now: &Now<'_>, view: &View<'_>, thing: &Thing, field: &str) -> Option<Beside> {
    entry(field, SPELLS)?;
    let written = match value(view, &thing.state, field)? {
        Val::Float(n) => n,
        #[allow(clippy::cast_precision_loss)] // a small number
        v => v.int()? as f64,
    };
    let is_old = written < 2.0;
    let chance = if written > 2.0 {
        casting_likelihood(written)
    } else {
        now.schema().pages.map(|p| p.chance(written))
    };
    let chance = chance.map(|c| format!("{}%", (c * 10_000.0).round() / 100.0));
    let old = is_old.then_some("old format");
    let words: Vec<&str> = chance.as_deref().into_iter().chain(old).collect();
    let why = match (&chance, is_old) {
        (None, false) => return None,
        (_, true) => {
            "Enter 2 plus the chance: 2.05 is a 5% chance. Values below 2 are an old format."
        }
        (Some(_), _) => "Enter 2 plus the chance: 2.05 is a 5% chance.",
    };
    Some(Beside::Words {
        words: words.join(", "),
        why: why.to_owned(),
    })
}

/// What a number that is read with its share has of its own.
fn share(now: &Now<'_>, view: &View<'_>, thing: &Thing, field: &str) -> Option<Beside> {
    let score = now.schema().score(thing.kind, field)?;
    let row = |f: &str| value(view, &thing.state, f);
    let (from, share) = (score.from()?, score.least(&row));
    if share == 0 {
        return None;
    }
    let own = number(now, view, thing, field)?.saturating_sub(share);
    let from = now.schema().word(from);
    Some(Beside::Words {
        words: format!("{own} base"),
        why: format!("{own} base + {share} from {from}"),
    })
}

impl Beside {
    /// Draws it in `room`, beside the value of the field `field` that is called `title`. What the
    /// field shall have of its own, when the person typed what it shall come to; and whether the
    /// keys are in it.
    pub fn show(
        &self,
        ui: &mut Ui,
        form: &mut FormState,
        room: Rect,
        (field, title): (&str, &str),
        is_here: bool,
    ) -> (Option<i64>, bool) {
        let (words, why, all) = match self {
            Self::All { all, share, why } => ("total", why, Some((*all, *share))),
            Self::Words { words, why } => (words.as_str(), why, None),
        };
        let (look, id) = (Look::of(ui), ui.id().with((field, "beside")));
        let ink = look.weak;
        let galley = ui
            .painter()
            .layout_no_wrap(words.to_owned(), theme::small(), ink);
        let at = Align2::LEFT_CENTER.align_size_within_rect(galley.size(), room);
        let said = format!("{title}: {}", if all.is_some() { why } else { words });
        ui.interact(at.intersect(room), id, Sense::hover())
            .on_hover_text(why)
            .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
        ui.painter()
            .with_clip_rect(room)
            .galley(at.min, galley, ink);
        let Some((all, share)) = all else {
            return (None, false);
        };
        let left = pos2(room.min.x + WORDS, room.min.y);
        let rect = Rect::from_min_size(left, vec2(room.max.x - left.x, room.height()));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
        let mut f = Field::new(format!("{field} in all"), format!("{title}, total")).hint(why);
        if !is_here {
            f = f.locked();
        }
        let answer = f.text_as(&mut ui, form, &all.to_string(), |text| {
            let text = text.trim();
            let n: i64 = (text.parse()).map_err(|_| format!("{text} isn't a whole number"))?;
            match n.checked_sub(share).filter(|own| *own >= 0) {
                Some(own) => Ok(own),
                None => Err(format!(
                    "must be at least {share}, which its attributes already give"
                )),
            }
        });
        (answer.set.filter(|own| *own != all - share), answer.here)
    }
}
