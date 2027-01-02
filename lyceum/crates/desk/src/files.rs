//! The data files of the world's months, as all of the window shares them: which are here, what
//! each month changed in them, and what they have.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, OnceLock};

use dereth_assets::tables::{SpellBase, SpellTable};
use dereth_assets::Decode as _;
use dereth_datfetch::sources::Iterations;
use dereth_datfetch::Catalogue;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use egui::Ui;
use lyceum_annals::faults::Wrong;
use lyceum_annals::records::{missing, Record};
use lyceum_annals::tell::number;
use lyceum_annals::{ItemId, Read as _, Val};
use lyceum_dats::{File, Index, Month, Months, Places, State};
use lyceum_widgets::theme::{self, Look, PAD};

use crate::art::Art;
use crate::bring::{self, Flaw};
use crate::desk::{Gets, Others};
use crate::doer::Picture;
use crate::job::Slot;
use crate::lend::Lending;
use crate::panel::Now;

/// The files of the months of an open world. Nobody looks for them until something asks.
#[derive(Debug, Default)]
pub(crate) struct Files {
    places: Option<Places>,
    months: RefCell<Slot<(), Arc<Months>>>,
    /// The same, for the thread of the changes.
    there: There,
    /// What the months have of the world's own, by the picture it is of, as a number that is
    /// another whenever something of it is.
    laid: RefCell<Slot<Its, u64>>,
    /// What is wrong with it: by the month, the picture, and whether the month's files are here.
    wrong: RefCell<Slot<(usize, Its, bool), Flaws>>,
    /// The land there was when these were made: the months have that one from the first, or one
    /// that was saved since.
    first: u64,
    /// The months something can be borrowed from.
    pub lends: RefCell<Lending>,
}

/// What is wrong with the world's own artwork in a month.
pub(crate) type Flaws = Arc<Vec<Flaw>>;

/// The months' files, once there are any.
pub(crate) type There = Arc<OnceLock<Arc<Months>>>;

impl Files {
    /// Those that are had from `places`; none at all without. Another world is read by `others`,
    /// and what its later months need is got by `gets`. The world's land is `first`.
    pub fn new(places: Option<Places>, others: Others, gets: Option<Gets>, first: u64) -> Self {
        Self {
            lends: RefCell::new(Lending::new(places.clone(), others, gets)),
            places,
            months: RefCell::default(),
            there: There::default(),
            laid: RefCell::default(),
            wrong: RefCell::default(),
            first,
        }
    }

    /// Where the months' files will be, for the thread of the changes.
    pub fn shared(&self) -> There {
        Arc::clone(&self.there)
    }

    /// Has the months have what the world brings of its own as it is with the changes in, and says
    /// which that is: another number, when anything of it is another.
    pub fn lay(&self, now: &Now<'_>) -> u64 {
        let mut laid = self.laid.borrow_mut();
        let picture = now.picture;
        let of = of(picture);
        // As it is saved, the months have it from the first.
        if of == (0, self.first) && laid.get().is_none() {
            return 0;
        }
        if let Some(months) = self.there.get() {
            let (months, picture) = (Arc::clone(months), Arc::clone(picture));
            laid.want(now.jobs, &of, move || {
                let own = picture.own().own.clone();
                let digest = own.last().and_then(|u| own.digest(u));
                months.bring(own);
                digest.map_or(1, |d| hash(&(d, of.1)))
            });
        }
        laid.get().copied().unwrap_or(0)
    }

    /// What is wrong with the world's own artwork in the month that is worked in; nothing until it
    /// was looked at, and while another month's is. Of a picture before this one, until this one's
    /// is known.
    pub fn wrong(&self, now: &Now<'_>) -> Option<Flaws> {
        let months = self.months(now);
        let (picture, at) = (now.picture, now.at);
        let of = of(picture);
        let _ = self.lay(now);
        let laid = self.laid.borrow();
        let laid = laid.has(&of) || of == (0, self.first) && laid.get().is_none();
        // Without their files only what doesn't read is known.
        let given = self.are_given();
        let mut wrong = self.wrong.borrow_mut();
        if !given || (months.is_some() && laid) {
            let here = months.filter(|m| lack(m, at, "").is_none());
            let picture = Arc::clone(picture);
            wrong.want(now.jobs, &(at, of, here.is_some()), move || {
                Arc::new(bring::wrong(&picture, here.as_deref(), at))
            });
        }
        let same = wrong.key().is_some_and(|k| k.0 == at);
        wrong.get().filter(|_| same).cloned()
    }

    /// Which the months have now.
    pub fn laid(&self) -> u64 {
        self.laid.borrow().get().copied().unwrap_or(0)
    }

    /// Which land of the world's own the months have now ([`World::land`](crate::world::World)).
    pub fn land(&self) -> u64 {
        self.laid.borrow().key().map_or(self.first, |of| of.1)
    }

    /// Whether there can be any.
    pub fn are_given(&self) -> bool {
        self.places.is_some()
    }

    /// The months' files, once it was seen what there is of them.
    pub fn months(&self, now: &Now<'_>) -> Option<Arc<Months>> {
        let places = self.places.as_ref()?;
        let mut months = self.months.borrow_mut();
        if months.get().is_none() {
            let (places, world) = (places.clone(), Arc::clone(&now.picture.world));
            let waker = now.jobs.waker().clone();
            let there = Arc::clone(&self.there);
            months.want(now.jobs, &(), move || {
                let layers = world.annals.layers.iter().map(|l| l.files.clone());
                let layers: Vec<_> = layers.collect();
                let months = Months::new(&layers, places, move || waker.wake());
                months.bring(world.own().own.clone());
                let months = Arc::new(months);
                let _ = there.set(Arc::clone(&months));
                months
            });
        }
        months.get().cloned()
    }

    /// The same, for whoever doesn't look for them.
    pub fn there(&self) -> Option<Arc<Months>> {
        self.months.borrow().get().cloned()
    }

    /// Whether any are being made, or got.
    pub fn is_busy(&self) -> bool {
        self.there().is_some_and(|m| m.is_busy()) || self.lends.borrow().is_busy()
    }

    /// What the months changed in the files, as far as that is known.
    pub fn index(&self, now: &Now<'_>) -> Option<Arc<Index>> {
        self.months(now).map(|m| m.index())
    }
}

/// Which the artwork of a picture is, nought as it is saved, and which the land.
type Its = (u64, u64);

fn of(picture: &Picture) -> Its {
    let artwork = match picture.work.has_files() {
        true => picture.revision + 1,
        false => 0,
    };
    (artwork, picture.world.land())
}

fn hash(what: &(String, u64)) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

/// Whether the month at `at` and the one before it have their own files here, so that they can be
/// laid side by side.
pub(crate) fn both_here(months: &Months, at: usize) -> bool {
    let before = at.checked_sub(1);
    before.is_some_and(|b| [b, at].iter().all(|m| months.state(*m) == State::Own))
}

/// The files of the month before the one at `at` and its own, when both are here.
pub(crate) fn both_of(months: &Months, at: usize) -> Option<(Arc<Month>, Arc<Month>)> {
    let own = |at: usize| months.own(at).ok().flatten();
    let before = at.checked_sub(1).filter(|_| both_here(months, at))?;
    own(before).zip(own(at))
}

/// A month's files, for the view and what reads pictures with it.
pub(crate) struct Of(pub Arc<Month>);

impl lyceum_stage::Files for Of {
    fn portal(&self, id: DataId) -> Option<Vec<u8>> {
        self.0.read(File::Portal, id)
    }

    fn cell(&self, id: DataId) -> Option<Vec<u8>> {
        self.0.read(File::Cell, id)
    }

    fn era(&self, _: DataId) -> ContainerEra {
        self.0.era()
    }

    fn cell_era(&self) -> ContainerEra {
        self.0.era()
    }
}

/// Where the files have the spells.
pub(crate) const SPELLS: DataId = DataId(0x0E00_000E);

/// The spells there are in the files of `month`, by their numbers.
pub(crate) fn spells(month: &Month) -> BTreeMap<u32, SpellBase> {
    let bytes = month.read(File::Portal, SPELLS);
    let read = |b: Vec<u8>| SpellTable::decode_payload_in(month.era(), SPELLS, &b).ok();
    bytes
        .and_then(read)
        .map_or_else(BTreeMap::new, |t| t.spells)
}

/// The record that a field, by its name, names with `value`.
pub(crate) fn record_in(field: &str, value: Val<'_>) -> Option<Record> {
    let id = u32::try_from(value.int()?).ok()?;
    // What a client shows and plays. Other numbers under `did.` are of spells and treasure, of
    // motions, and of tables only a server has (0x0E, 0x38); and one that ends in nothing but
    // zeros is of nothing.
    let sort = matches!(id >> 24, 0x01..=0x0D | 0x0F..=0x11 | 0x20 | 0x30 | 0x32..=0x34);
    let portal = sort && id & 0x00FF_FFFF != 0;
    // The cells of the land itself are in no record.
    let room = (0x0100..0xFFFE).contains(&(id & 0xFFFF));
    match field {
        "cell" if room => Some(Record::Cell(id)),
        f if f.starts_with("did.") && portal => Some(Record::Portal(id)),
        _ => None,
    }
}

/// The record that a field names with `value`, and which months' files have it, once it is known
/// what each month changed in them. One of the world's `own` is there from its month on.
pub(crate) fn had(
    index: &Index,
    own: &Art,
    field: &str,
    value: Val<'_>,
) -> Option<(Record, lyceum_annals::Months)> {
    let record = record_in(field, value)?;
    if let Some(from) = own.since(record) {
        return Some((record, lyceum_annals::Months::run(from, u16::MAX)));
    }
    let file = match record {
        Record::Portal(_) => File::Portal,
        Record::Cell(_) => File::Cell,
    };
    let place = |at: usize| u16::try_from(at).unwrap_or(u16::MAX);
    let mut out = lyceum_annals::Months::NONE;
    for (from, until) in index.had(file, DataId(record.id()))? {
        out.add(place(from), place(until));
    }
    Some((record, out))
}

/// A thing in a picture and a month, by an index of this version.
type Asked = (ItemId, u64, usize, (usize, usize));

/// What a thing names that the files of the month that is worked in haven't got: each line, and all
/// of it.
#[derive(Debug, Default)]
pub(crate) struct Missing(Slot<Asked, Vec<(String, String)>>);

impl Missing {
    /// Says it of `item`, a line for all that is missing for the same time: when the files have
    /// it, and what it is.
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>, item: ItemId) {
        let Some(index) = now.files.index(now) else {
            return;
        };
        let (picture, at) = (Arc::clone(now.picture), now.at);
        let key = (item, picture.revision, at, index.version());
        self.0.want(now.jobs, &key, move || {
            let view = picture.view();
            let mut lines: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in missing(&view, item, &|field, value| {
                had(&index, picture.art(), field, value)
            }) {
                let Wrong::NotInFiles { record, has } = &f.wrong else {
                    continue;
                };
                if f.months.has(at) {
                    let kind = view.kind_of(f.item);
                    let field = f.field.map(|n| view.name(n)).unwrap_or_default();
                    let field = picture.words.field(&view, kind, field, at);
                    let when = absent(has, at, |m| picture.world.months[m].name.as_str());
                    let what = format!("{field} 0x{:08X}", record.id());
                    lines.entry(when).or_default().push(what);
                }
            }
            let line = |(when, all): (String, Vec<String>)| {
                (
                    format!("{when}: {}", all.join(", ")),
                    format!("{when}:\n{}", all.join("\n")),
                )
            };
            lines.into_iter().map(line).collect()
        });
        let said = self.0.get().filter(|_| self.0.has(&key));
        for (words, all) in said.into_iter().flatten() {
            ui.horizontal(|ui| {
                ui.add_space(PAD);
                let ink = Look::of(ui).ask.ink;
                let words = egui::RichText::new(words).font(theme::text()).color(ink);
                let line = egui::Label::new(words).selectable(false).truncate();
                ui.add(line).on_hover_text(all);
            });
        }
    }
}

/// A month, and how many others were made on this computer when it hadn't its own files yet, or
/// not those of a month it borrows from: with one more, the nearest may be nearer.
pub(crate) type Here = (usize, Option<usize>);

/// The same, and which the world's own artwork and land in them are.
pub(crate) type Laid = (Here, u64);

pub(crate) fn here(months: &Months, at: usize) -> Here {
    let own = months.state(at) == State::Own && months.borrowed(at).is_none();
    (at, (!own).then(|| months.made()))
}

/// Why the files of the month at `at` haven't got what those of the months `has` have; `called`
/// is how a month is called.
fn absent<'a>(has: &lyceum_annals::Months, at: usize, called: impl Fn(usize) -> &'a str) -> String {
    let next = has.runs().map(|r| usize::from(r.0)).find(|f| *f > at);
    // A run ends before its last number.
    let last = has.runs().map(|r| usize::from(r.1.saturating_sub(1)));
    let last = last.take_while(|u| *u < at).last();
    match (next, last) {
        (Some(m), _) => format!("Not in the DAT files until {}", called(m)),
        (None, Some(m)) => format!("Not in the DAT files after {}", called(m)),
        (None, None) => "Never in the DAT files".to_owned(),
    }
}

/// What there is to say of a month's files.
#[derive(Clone, Debug)]
pub struct Said {
    pub words: String,
    /// What a person can do about it.
    pub act: Option<Act>,
}

/// The month at `at` and the one before it.
pub(crate) fn with_last(at: usize) -> Vec<usize> {
    std::iter::once(at).chain(at.checked_sub(1)).collect()
}

/// What is said of a world on a land of its own that isn't here, and what to do about it.
pub(crate) const NO_LAND: &str =
    "this world's own land isn't on this computer. Build it in the launcher's Library";

/// Whether nothing can be stood on the ground of the month that is worked in: the world is on a
/// land of its own, and it isn't known here how high that is.
pub(crate) fn lacks_land(now: &Now<'_>) -> bool {
    let here = || now.files.there().map(|m| m.state(now.at)) == Some(State::Own);
    now.world.annals.own_land && !here()
}

/// Why the month at `at`, which a person calls `month`, hasn't its own files here, and what can be
/// done about it; nothing when it has.
#[must_use]
pub fn lack(months: &Months, at: usize, month: &str) -> Option<Said> {
    let (words, act) = match months.state(at) {
        State::Own => return None,
        State::Making { .. } if !months.is_wanted(at) => (
            format!("{month}'s DAT files can be built from files on this computer"),
            Some(Act::Make),
        ),
        State::Making { done, of } => (
            format!("Building {month}'s DAT files: {done} of {of}"),
            None,
        ),
        State::Needs { bytes } => (
            format!(
                "Building {month}'s DAT files needs a {} download",
                size(bytes)
            ),
            months.can_get().then_some(Act::Get),
        ),
        State::Getting { done, of } => (
            format!(
                "Downloading data for {month}: {} of {}",
                size(done),
                size(of)
            ),
            Some(Act::Stop),
        ),
        State::Failed(why) => (
            format!("Couldn't build {month}'s DAT files: {why}"),
            Some(Act::Again),
        ),
        State::NoPair {
            portal,
            cell,
            local,
        } => (lacks_pair(month, portal, cell, local), None),
        State::NoLand => (NO_LAND.to_owned(), Some(Act::Look)),
        State::Never(why) if months.is_own_land() => {
            (format!("this world's own land can't be read: {why}"), None)
        }
        State::Never(why) => (format!("{month}'s DAT files can't be built: {why}"), None),
    };
    Some(Said { words, act })
}

/// That files which the looks that the month at `at` borrows are in aren't here, and what can be
/// done about it; nothing when they all are.
#[must_use]
pub fn lack_borrowed(months: &Months, at: usize, month: &str) -> Option<Said> {
    let (words, act) = match months.borrowed(at)? {
        State::Needs { bytes } => (
            format!("What {month} borrows needs a {} download", size(bytes)),
            months.can_get().then_some(Act::Get),
        ),
        State::Getting { done, of } => (
            format!(
                "Downloading what {month} borrows: {} of {}",
                size(done),
                size(of)
            ),
            Some(Act::Stop),
        ),
        State::Failed(why) => (
            format!("Couldn't get what {month} borrows: {why}"),
            Some(Act::Again),
        ),
        State::Never(why) => (format!("What {month} borrows is missing: {why}"), None),
        _ => return None,
    };
    Some(Said { words, act })
}

/// That the data files a month is made over aren't here: by the name the launcher's Library has for
/// them, where they can be downloaded, or by their iterations when it has none.
fn lacks_pair(month: &str, portal: u32, cell: u32, local: Option<u32>) -> String {
    static SETS: LazyLock<Catalogue> = LazyLock::new(Catalogue::built_in);
    let of = Iterations {
        portal: Some(portal),
        cell: Some(cell),
        local,
        ..Iterations::default()
    };
    if let Some(set) = SETS.sets.iter().find(|s| s.iterations == of) {
        return format!(
            "Building {month}'s DAT files needs the {} DAT files. Download them in the launcher's \
             Library",
            set.label
        );
    }
    let of = match local {
        Some(local) => format!("portal {portal}, cell {cell} and language {local}"),
        None => format!("portal {portal} and cell {cell}"),
    };
    format!("Building {month}'s DAT files needs DAT files that aren't on this computer: {of}")
}

/// What a person can have done for a month's own files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Make,
    Get,
    Stop,
    Again,
    /// Look on the disk for what another program may have made there since.
    Look,
}

impl Act {
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Make => "Build",
            Self::Get => "Download",
            Self::Stop => "Stop",
            Self::Again => "Try Again",
            Self::Look => "Check Again",
        }
    }

    pub(crate) fn does(self, now: &Now<'_>, at: usize) {
        if let Some(months) = now.files.there() {
            // With the month before, it is known what this one did to them.
            self.on(&months, at, &with_last(now.at));
        }
    }

    /// Does it for the month of `months` at `at`; those at `makes` are made.
    pub fn on(self, months: &Months, at: usize, makes: &[usize]) {
        match self {
            Self::Make => months.want(makes),
            Self::Get | Self::Again => months.get(at),
            Self::Stop => months.stop(),
            Self::Look => months.look_again(),
        }
    }
}

/// So many bytes, as a person reads it.
pub(crate) fn size(bytes: u64) -> String {
    let whole = usize::try_from(bytes.div_ceil(1_000_000)).unwrap_or(usize::MAX);
    format!("{} MB", number(whole))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: none (tooling: what the editor says of files that aren't here).
    #[test]
    fn the_files_a_month_is_made_over_are_named_as_in_the_launchers_library() {
        let said = |portal, cell, local| lacks_pair("January 2005", portal, cell, local);
        let library = "DAT files. Download them in the launcher's Library";
        let needs = "Building January 2005's DAT files needs";
        assert_eq!(
            said(2112, 1593, None),
            format!("{needs} the Infiltration {library}")
        );
        assert_eq!(
            said(2072, 982, Some(994)),
            format!("{needs} the End of Retail {library}")
        );
        // Files the Library doesn't offer.
        assert_eq!(
            said(40, 29, None),
            format!("{needs} DAT files that aren't on this computer: portal 40 and cell 29")
        );
    }

    /// Behaviour: none (tooling: what the editor says of a record the client's files lack).
    #[test]
    fn a_record_that_left_the_files_is_said_to_be_there_until_its_last_month() {
        let mut has = lyceum_annals::Months::NONE;
        // In the files of the months 0, 1 and 2, and again of the month 5.
        has.add(0, 3);
        has.add(5, 6);
        let names = [
            "November", "December", "January", "February", "March", "April", "May",
        ];
        let said = |at| absent(&has, at, |m| names[m]);
        assert_eq!(said(3), "Not in the DAT files until April");
        assert_eq!(said(6), "Not in the DAT files after April");
        let mut once = lyceum_annals::Months::NONE;
        once.add(0, 3);
        for at in [3, 4] {
            let said = absent(&once, at, |m| names[m]);
            assert_eq!(said, "Not in the DAT files after January");
        }
    }

    #[test]
    fn only_what_a_client_reads_is_a_record_of_its_files() {
        let of = |field: &str, n: i64| record_in(field, Val::Int(n));
        let axe = 0x0200_0009;
        assert_eq!(of("did.Setup", axe), Some(Record::Portal(0x0200_0009)));
        assert_eq!(of("int.Value", axe), None);
        // A spell, a table of the server's, and nothing at all.
        for n in [2673, 0x3800_0032, 0x0400_0000, -1] {
            assert_eq!(of("did.Any", n), None, "{n:X}");
        }
        assert_eq!(of("cell", 0x5679_0100), Some(Record::Cell(0x5679_0100)));
        assert_eq!(of("cell", 0x5679_0012), None, "on the land");
        assert_eq!(record_in("did.Setup", Val::Bool(true)), None);
    }
}
