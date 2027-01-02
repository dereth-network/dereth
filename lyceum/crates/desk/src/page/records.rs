//! What a month changed in the client's data files, a line for each sort of record: its lands and
//! rooms, its models, pictures and sounds, and the words and layouts of its interface.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use egui::Ui;
use lyceum_annals::records::Record;
use lyceum_annals::tell::number;
use lyceum_annals::{Atlas, ItemId, NameId, Read};
use lyceum_dats::{File, Index, LandDid, Month, Months};
use lyceum_widgets::list::Entry;
use lyceum_widgets::{Icon, Mark};
use rayon::prelude::*;

use super::{Among, Page};
use crate::doer::Picture;
use crate::draw;
use crate::files::{both_here, both_of, lack, record_in, Act};
use crate::job::Slot;
use crate::map::changed::{self, Area};
use crate::own_land;
use crate::panel::{Now, Wish};

/// How many of many are named.
const FEW: usize = 6;

/// What the records whose numbers begin alike are, by those beginnings: one of them, and many.
/// Whatever is in none of these is a table.
const SORTS: [(&[u8], &str, &str); 13] = [
    (&[0x02], "model", "models"),
    (&[0x01], "model part", "model parts"),
    (&[0x05, 0x06, 0x08], "texture", "textures"),
    (&[0x0D], "room model", "room models"),
    (&[0x03, 0x09], "animation", "animations"),
    (&[0x10], "clothing table", "clothing tables"),
    (&[0x04, 0x0F], "color palette", "color palettes"),
    (&[0x0A, 0x20], "sound", "sounds"),
    (&[0x32, 0x33, 0x34], "effect", "effects"),
    (&[0x12], "scenery set", "scenery sets"),
    (&[0x21], "UI layout", "UI layouts"),
    (&[0x23], "string table", "string tables"),
    (&[], "table", "tables"),
];

/// Which of [`SORTS`] the record `id` is of.
fn sort_of(id: u32) -> usize {
    let begins = id.to_be_bytes()[0];
    let found = SORTS.iter().position(|(all, ..)| all.contains(&begins));
    found.unwrap_or(SORTS.len() - 1)
}

/// A line of them.
#[derive(Debug)]
struct Line {
    mark: Option<Mark>,
    words: String,
    more: String,
    opens: Opens,
}

/// Where a press on a line leads.
#[derive(Debug)]
enum Opens {
    Nothing,
    /// These landblocks, on the map.
    Land(Vec<u16>),
    /// The rooms of this one.
    Rooms(u16),
    /// The things that name one of the records, with the fields that do.
    Things(Vec<ItemId>, Vec<String>),
}

/// What a month changed in the files.
#[derive(Debug, Default)]
pub(crate) struct Records {
    lines: Vec<Line>,
    pub count: usize,
    /// It is the land of one of the world's own updates, whose landblocks are counted.
    own: bool,
}

impl Records {
    /// The land that the world's own update at `at` changes, place by place, and the dungeons it
    /// builds.
    fn own(picture: &Picture, months: &Months, at: usize) -> Self {
        let annals = &picture.world.annals;
        let (land, known) = own_land::changed(annals, months, at);
        let names =
            (!land.areas.is_empty()).then(|| Atlas::of(&picture.view(), at, &BTreeMap::new()));
        let dungeons = annals.landblocks(at).into_iter();
        let dungeons: BTreeMap<u16, String> = dungeons
            .filter_map(|l| Some((l.block, l.dungeon?)))
            .collect();
        let line = |area: &Area| {
            let (first, did) = (area.blocks[0], &area.did);
            let rooms = !did.is_open();
            let deep = dungeons.get(&first).filter(|_| rooms);
            let is_new = rooms && did.rooms.changed + did.rooms.gone == 0;
            let did = match area.blocks.iter().all(|b| known.contains(b)) {
                true => draw::capital(&changed::says(did)),
                false => String::new(),
            };
            let (words, more) = match (deep, rooms) {
                (Some(name), _) => (format!("Dungeon: {name} ({first:04X})"), did),
                (None, true) => (format!("Rooms of landblock {first:04X}"), did),
                (None, false) => {
                    let all = area.blocks.iter().map(|b| format!("{b:04X}"));
                    let all = match area.blocks.len() {
                        1 => String::new(),
                        n => format!("Landblocks {}", named(all, n)),
                    };
                    let parts = [did, all].into_iter().filter(|p| !p.is_empty());
                    let more = parts.collect::<Vec<_>>().join(". ");
                    (area.called(names.as_ref()), more)
                }
            };
            Line {
                mark: Some(if is_new { Mark::New } else { Mark::Changed }),
                words,
                more,
                opens: match rooms {
                    true => Opens::Rooms(first),
                    false => Opens::Land(area.blocks.clone()),
                },
            }
        };
        Self {
            lines: land.areas.iter().map(line).collect(),
            count: land.blocks.len(),
            own: true,
        }
    }

    /// What the month at `at` changed, when `index` knows; of the land by the files of that month
    /// and of the one before, when they are here.
    fn of(
        picture: &Picture,
        index: &Index,
        at: usize,
        both: Option<(&Month, &Month)>,
    ) -> Option<Self> {
        // The first month is where the files begin.
        let did = index.month(at).filter(|_| at > 0)?;
        let mut out = Self::default();
        if did.anew {
            out.lines.push(Line {
                mark: None,
                words: "The DAT files were rebuilt in a different format".to_owned(),
                more: "For files that already existed, only terrain changes can be shown"
                    .to_owned(),
                opens: Opens::Nothing,
            });
        }
        let cell = did.of(File::Cell);
        let sorts = [
            (Mark::New, &cell.new),
            (Mark::Changed, &cell.changed),
            (Mark::Gone, &cell.gone),
        ];
        out.count = sorts.iter().map(|s| s.1.len()).sum();
        let is_ground: fn(&LandDid) -> bool = LandDid::is_ground;
        for (low, words, is) in [
            (0xFFFF, "with changed terrain", is_ground),
            (
                0xFFFE,
                "with changed buildings or objects",
                LandDid::is_stands,
            ),
        ] {
            let all = sorts.iter().flat_map(|s| s.1.iter());
            let all = all.map(|id| id.raw()).filter(|id| id & 0xFFFF == low);
            let mut blocks: BTreeSet<u16> = all.map(block).collect();
            blocks.retain(|b| is(&LandDid::of(cell, *b, both)));
            if !blocks.is_empty() {
                let n = blocks.len();
                let many = if n == 1 { "landblock" } else { "landblocks" };
                out.lines.push(Line {
                    mark: Some(Mark::Changed),
                    words: format!("{} {many} {words}", number(n)),
                    more: named(blocks.iter().map(|b| format!("{b:04X}")), n),
                    opens: Opens::Land(blocks.into_iter().collect()),
                });
            }
        }
        for (mark, ids) in sorts {
            let rooms = ids
                .iter()
                .map(|id| id.raw())
                .filter(|id| id & 0xFFFF < 0xFFFE);
            let mut blocks: BTreeMap<u16, usize> = BTreeMap::new();
            for id in rooms {
                *blocks.entry(block(id)).or_default() += 1;
            }
            let n: usize = blocks.values().sum();
            if n > 0 {
                let mut most: Vec<(&u16, &usize)> = blocks.iter().collect();
                most.sort_by_key(|(block, n)| (std::cmp::Reverse(**n), **block));
                let most = most.iter().map(|(block, n)| format!("{block:04X} ({n})"));
                out.lines.push(Line {
                    mark: Some(mark),
                    words: does(n, ("room", "rooms"), mark),
                    more: format!("In {}", named(most, blocks.len())),
                    opens: Opens::Land(blocks.into_keys().collect()),
                });
            }
        }
        out.named(picture, [File::Portal, File::Local].map(|f| did.of(f)), at);
        Some(out)
    }

    /// The lines of what was changed in the files whose records are of many sorts.
    fn named(&mut self, picture: &Picture, files: [&lyceum_dats::Did; 2], at: usize) {
        let marks = [Mark::New, Mark::Changed, Mark::Gone];
        let all = files.map(|did| [&did.new, &did.changed, &did.gone]);
        let mut sorts: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
        for (m, ids) in all.iter().flat_map(|did| did.iter().enumerate()) {
            self.count += ids.len();
            for id in ids.iter().map(|id| id.raw()) {
                sorts.entry((sort_of(id), m)).or_default().push(id);
            }
        }
        // What was taken out is named by nothing any more, or by what is wrong to.
        let is_new = |id: u32| {
            let id = dereth_primitives::DataId(id);
            files
                .iter()
                .any(|did| did.new.has(id) || did.changed.has(id))
        };
        let mut users = users(picture, at, &is_new);
        for ((sort, m), ids) in sorts {
            let mut uses: Vec<(ItemId, NameId)> = Vec::new();
            for id in &ids {
                uses.extend(users.remove(id).unwrap_or_default());
            }
            uses.sort_unstable();
            let view = picture.view();
            let fields: BTreeSet<NameId> = uses.iter().map(|u| u.1).collect();
            let fields = fields.iter().map(|f| view.name(*f).to_owned()).collect();
            let mut items: Vec<ItemId> = uses.into_iter().map(|u| u.0).collect();
            items.dedup();
            let title = |i: &ItemId| picture.words.title(&view, *i, at);
            let (_, one, many) = SORTS[sort];
            let (more, opens) = if items.is_empty() {
                let ids = named(ids.iter().map(|id| format!("0x{id:08X}")), ids.len());
                (ids, Opens::Nothing)
            } else {
                let who = named(items.iter().map(title), items.len());
                (format!("Used by {who}"), Opens::Things(items, fields))
            };
            self.lines.push(Line {
                mark: Some(marks[m]),
                words: does(ids.len(), (one, many), marks[m]),
                more,
                opens,
            });
        }
    }
}

/// The landblock of the record `id` of the cell file.
const fn block(id: u32) -> u16 {
    // LINT-OK: the high half of its number.
    #[allow(clippy::cast_possible_truncation)]
    let block = (id >> 16) as u16;
    block
}

/// How many of what were made new, changed or taken out.
pub(crate) fn does(n: usize, (one, many): (&str, &str), mark: Mark) -> String {
    let what = if n == 1 { one } else { many };
    let does = match mark {
        Mark::New => "added",
        Mark::Gone => "removed",
        _ => "changed",
    };
    format!("{} {what} {does}", number(n))
}

/// The first of `all`, which are `n`, and how many more there are.
fn named(all: impl Iterator<Item = String>, n: usize) -> String {
    let some: Vec<String> = all.take(FEW).collect();
    let more = match n.saturating_sub(some.len()) {
        0 => String::new(),
        more => format!(" and {} more", number(more)),
    };
    format!("{}{more}", some.join(", "))
}

/// The things of the month at `at` that name a record of the file of models that `is` one of
/// those looked for, by that record, each with the field that does.
pub(crate) fn users(
    picture: &Picture,
    at: usize,
    is: &(dyn Fn(u32) -> bool + Sync),
) -> HashMap<u32, Vec<(ItemId, NameId)>> {
    let view = picture.view();
    let annals = view.annals;
    let kinds = (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    let mut items: Vec<ItemId> = kinds.flat_map(|k| annals.of_kind(k)).copied().collect();
    items.extend(view.draft.made(annals));
    let found: Vec<(u32, (ItemId, NameId))> = items
        .par_chunks(1024)
        .flat_map_iter(|run| {
            let mut out = Vec::new();
            for item in run {
                for s in &view.state(*item, at).fields {
                    let record = record_in(view.name(s.name), view.value(s.value));
                    if let Some(Record::Portal(id)) = record.filter(|r| is(r.id())) {
                        out.push((id, (*item, s.name)));
                    }
                }
            }
            out
        })
        .collect();
    let mut out: HashMap<u32, Vec<(ItemId, NameId)>> = HashMap::new();
    for (id, by) in found {
        out.entry(id).or_default().push(by);
    }
    out
}

/// The part of a month's page that is about the files.
#[derive(Debug, Default)]
pub(crate) struct Held {
    records: Slot<(usize, u64, bool, bool, u64), Option<Records>>,
    /// The picture they were looked up in: what is typed doesn't change them.
    of: Option<(usize, u64)>,
    /// Why they can't be told, and what can be done about it for which month.
    lack: Option<(String, Option<(Act, usize)>)>,
}

impl Held {
    /// Has what the month that is worked in changed looked up.
    pub fn ask(&mut self, now: &Now<'_>) {
        self.lack = None;
        // No month changes a land of the world's own.
        let changes = !now.world.annals.own_land;
        let Some(months) = now.files.months(now).filter(|_| changes) else {
            return;
        };
        let revision = match self.of {
            Some((at, revision)) if at == now.at => revision,
            _ => now.picture.revision,
        };
        self.of = Some((now.at, revision));
        let index = months.index();
        let known = index.month(now.at).is_some();
        let own = own_land::is_own(&now.world.annals, now.at);
        let known = own || known;
        let (picture, at) = (Arc::clone(now.picture), now.at);
        let its = Arc::clone(&months);
        let is_here = both_here(&its, at);
        let _ = now.files.lay(now);
        let key = (at, revision, known, is_here, now.files.land());
        self.records.want(now.jobs, &key, move || {
            if own {
                return Some(Records::own(&picture, &its, at));
            }
            let both = both_of(&its, at);
            let both = both.as_ref().map(|(b, n)| (&**b, &**n));
            Records::of(&picture, &index, at, both)
        });
        if !known && at > 0 {
            // What a month changed is known by its files and those of the month before.
            let both = [at, at - 1].into_iter();
            let lacks = both.filter_map(|m| Some((m, lack(&months, m, now.month(m))?)));
            let first = lacks.into_iter().next();
            self.lack = Some(match first {
                Some((m, said)) => (draw::capital(&said.words), said.act.map(|act| (act, m))),
                None if months.is_wanted(at) => ("Comparing…".to_owned(), None),
                None => (String::new(), Some((Act::Make, at))),
            });
        }
    }

    /// The changes made since are to be looked at too.
    pub fn ask_again(&mut self) {
        self.of = None;
    }

    fn told(&self, at: usize) -> Option<&Records> {
        let here = self.records.key().is_some_and(|k| k.0 == at);
        self.records.get().filter(|_| here)?.as_ref()
    }

    /// How many records the month at `at` changed, when that is known.
    pub fn count(&self, at: usize) -> usize {
        self.told(at).map_or(0, |r| r.count)
    }

    /// Whether that is the land of one of the world's own updates.
    pub fn is_own(&self, at: usize) -> bool {
        self.told(at).is_some_and(|r| r.own)
    }

    /// How many lines there are for the month at `at`, with the heading.
    pub fn len(&self, at: usize) -> usize {
        match self.told(at) {
            Some(r) => 1 + r.lines.len().max(1),
            None if self.lack.is_some() => 2,
            None => 0,
        }
    }

    pub fn entry(&self, at: usize, i: usize) -> Entry<'static> {
        const TITLE: &str = "DAT file changes";
        let told = self.told(at);
        let own = told.is_some_and(|r| r.own);
        if i == 0 {
            let title = match told {
                Some(r) if r.own => match r.count {
                    0 => "Land changes".to_owned(),
                    1 => "Land changes (1 landblock)".to_owned(),
                    n => format!("Land changes ({} landblocks)", number(n)),
                },
                Some(r) if r.count > 0 => format!("{TITLE} ({})", number(r.count)),
                _ => TITLE.to_owned(),
            };
            return Entry::new(title).head();
        }
        let Some(line) = told.map(|r| r.lines.get(i - 1)) else {
            let (why, act) = self.lack.clone().unwrap_or_default();
            let act = act.map(|(act, _)| act.words().to_owned());
            let more = [Some(why).filter(|w| !w.is_empty()), act];
            let more = more.into_iter().flatten().collect::<Vec<_>>().join(". ");
            return Entry::new("This month's DAT file changes aren't known").second(more);
        };
        let Some(line) = line else {
            let none = match own {
                true => "No land changes in this update",
                false => "No DAT file changes this month",
            };
            return Entry::new(none).second("");
        };
        let entry = Entry::new(line.words.clone()).second(line.more.clone());
        match line.mark {
            Some(mark) => entry.icon(Icon::of(mark)),
            None => entry,
        }
    }

    /// Line `i` was pressed.
    pub fn press(&self, ui: &Ui, now: &Now<'_>, i: usize) {
        let Some(told) = self.told(now.at) else {
            if let Some((_, Some((act, at)))) = &self.lack {
                act.does(now, *at);
            }
            return;
        };
        let Some(line) = i.checked_sub(1).and_then(|i| told.lines.get(i)) else {
            return;
        };
        match &line.opens {
            Opens::Nothing => {}
            Opens::Land(blocks) => now.wish(Wish::Land(blocks.clone())),
            Opens::Rooms(block) => now.wish(Wish::Rooms(*block)),
            Opens::Things(items, fields) => {
                let page = Page::of(Among {
                    title: line.words.clone(),
                    items: items.clone(),
                    fields: fields.clone(),
                    ..Among::default()
                });
                let beside = ui.input(|i| i.modifiers.command);
                now.wish(if beside {
                    Wish::Beside(page)
                } else {
                    Wish::Open(page)
                });
            }
        }
    }
}
