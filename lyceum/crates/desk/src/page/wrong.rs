//! What may be wrong in a month: artwork of the world's own that no record can be made of, things it names and hasn't got, skills the game hasn't got yet,
//! two of one thing on one spot, what has no model, and what nothing gives. The official months
//! have thousands of these; one that a world on file has too was so in the game itself, more often
//! than not.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::Ui;
use lyceum_annals::tell::{called, number};
use lyceum_annals::{Fault, ItemId, Read};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::menu;
use lyceum_widgets::theme::{self, Look, Mark, PAD};
use lyceum_widgets::tick::tick;
use rayon::prelude::*;

use super::changes::when;
use super::{Among, Looked, Page};
use crate::art::Sort;
use crate::bring::Flaw;
use crate::doer::Picture;
use crate::draw;
use crate::hangs::Hang;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::verbs::{self, PUT_ON_GROUND};

/// The kind that is no fault of a thing's.
const ARTWORK: &str = "artwork";

/// The kind of what an update of the world's own changed the ground under.
const GROUND: &str = "ground";

/// The kinds of wrong in the order they are shown, by [`lyceum_annals::faults::Wrong::word`]: the
/// surest first.
const KINDS: [(&str, &str); 10] = [
    (ARTWORK, "Artwork"),
    (GROUND, "Above or below ground"),
    ("missing", "Missing reference"),
    ("no-model", "No model"),
    ("unfinished", "Unfinished"),
    ("not-in-game", "Not in the game"),
    ("twice", "Duplicate placement"),
    ("apart", "Linked across landblocks"),
    ("misnamed", "Name mismatch"),
    ("ungiven", "Unused"),
];

/// What a list is of: the month, the picture, what is wrong with the artwork, and what doesn't stand
/// on the ground any more.
type Key = (usize, u64, Option<Arc<Vec<Flaw>>>, Option<Arc<Vec<Hang>>>);

/// The page of them.
#[derive(Debug, Default)]
pub(crate) struct Wrongs {
    /// All there are in any month, for the world with the changes as they were.
    all: Slot<u64, Arc<Vec<Fault>>>,
    /// Those of a month.
    here: Slot<Key, Vec<Row>>,
    /// The picture they are of.
    of: Option<u64>,
    /// The one kind that is shown, by its place; else all of them.
    kind: Option<usize>,
    /// Whether those that a world on file has too are shown.
    known: bool,
    /// What is shown, by its place in `here`, and what for.
    shown: Vec<usize>,
    shown_for: Option<(Key, Option<usize>, bool)>,
    list: ListState,
}

/// What is wrong: something of a thing's, or a look of the world's own, when there is a page of it.
#[derive(Debug)]
enum Of {
    Thing(Fault),
    Artwork(Option<Looked>),
    /// A placement the ground was changed under.
    Ground(ItemId),
}

/// Something wrong in the month.
#[derive(Debug)]
struct Row {
    of: Of,
    /// Its place in [`KINDS`].
    kind: usize,
    /// Whether a world on file has it too.
    known: bool,
    title: String,
    said: String,
}

impl Wrongs {
    pub fn ask_again(&mut self) {
        self.of = None;
    }

    /// Shows nothing but what doesn't stand on the ground any more.
    pub fn off_the_ground(&mut self) {
        self.kind = KINDS.iter().position(|k| k.0 == GROUND);
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let picture = now.picture;
        let of = *self.of.get_or_insert(picture.revision);
        let same = of == picture.revision;
        if same {
            let picture = Arc::clone(picture);
            self.all.want(now.jobs, &of, move || {
                let all = picture.refs().all_faults(&picture.view(), &picture.words);
                Arc::new(all)
            });
        }
        if let (true, Some(all)) = (same && self.all.has(&of), self.all.get()) {
            let (picture, all, at) = (Arc::clone(picture), Arc::clone(all), now.at);
            let (artwork, hangs) = (now.files.wrong(now), now.hangs.get(now));
            self.here.want(
                now.jobs,
                &(at, of, artwork.clone(), hangs.clone()),
                move || {
                    let mut out = artwork.map_or_else(Vec::new, |a| of_artwork(&picture, &a));
                    out.extend(hangs.iter().flat_map(|h| off_the_ground(&picture, h, at)));
                    out.extend(rows(&picture, &all, at));
                    out
                },
            );
        }
        let look = Look::of(ui);
        let (head, rest) = draw::cut(ui.max_rect(), 106.0);
        let mut top = draw::area(ui, head.shrink2(egui::vec2(PAD + 4.0, 5.0)));
        top.spacing_mut().item_spacing.y = 2.0;
        let title = format!("Content with possible problems in {}", now.month(now.at));
        draw::say(&mut top, title, theme::title(), look.text);
        let key = self.here.key().cloned().filter(|k| k.0 == now.at);
        let (Some(key), Some(rows)) = (key, self.here.get()) else {
            draw::weak(&mut top, "Loading…");
            return;
        };
        let counts = |known: bool| {
            let mut n = [0_usize; KINDS.len()];
            for r in rows.iter().filter(|r| known || !r.known) {
                n[r.kind] += 1;
            }
            n
        };
        let own_land = now.world.annals.own_land;
        let known = if own_land {
            format!("in {}", now.month(0))
        } else {
            "in reference world".to_owned()
        };
        let hidden = rows.iter().filter(|r| r.known).count();
        let mut again = false;
        top.horizontal(|ui| {
            if hidden > 0 {
                let n = number(hidden);
                let (words, hint) = if own_land {
                    let words = format!("Show {n} more already present in {}", now.month(0));
                    (words, "Problems in what the world begins with.")
                } else {
                    let words = format!("Show {n} more already present in our reference worlds");
                    let hint =
                        "Reference worlds are months with complete data. Problems that also \
                                exist there were most likely in the original game.";
                    (words, hint)
                };
                tick(ui, &mut self.known, &words).on_hover_text(hint);
            } else {
                draw::weak(ui, "Worth checking before anyone plays this month");
            }
            if !same {
                let r = draw::link(ui, "Refresh");
                let r = r.on_hover_text("Out of date. Press F5 to refresh.");
                again = r.clicked();
            }
        });
        let counts = counts(self.known);
        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let all: usize = counts.iter().sum();
            if draw::choice(ui, "All", all, self.kind.is_none(), None).clicked() {
                self.kind = None;
            }
            for (i, (_, words)) in KINDS.iter().enumerate() {
                if counts[i] > 0 {
                    let on = self.kind == Some(i);
                    if draw::choice(ui, words, counts[i], on, None).clicked() {
                        self.kind = (!on).then_some(i);
                    }
                }
            }
        });
        if again {
            self.of = None;
            ui.ctx().request_repaint();
        }
        let shown_for = Some((key, self.kind, self.known));
        if self.shown_for != shown_for {
            self.shown_for = shown_for;
            let is_shown =
                |r: &Row| (self.known || !r.known) && self.kind.is_none_or(|k| r.kind == k);
            let all = rows.iter().enumerate().filter(|(_, r)| is_shown(r));
            self.shown = all.map(|(i, _)| i).collect();
            self.list = ListState::default();
        }
        // One kind of them can be mended together: as a list, whose rules are for all of it.
        let things = || {
            let all = self.shown.iter().map(|i| &rows[*i]);
            all.filter(|r| matches!(r.of, Of::Thing(_) | Of::Ground(_)))
        };
        let off: Vec<ItemId> = self
            .shown
            .iter()
            .filter_map(|i| rows[*i].ground())
            .collect();
        top.horizontal(|ui| {
            if things().count() > 1 {
                let r = draw::link(ui, "Show in List");
                let r = r.on_hover_text("Compare them, or edit many at once");
                if r.clicked() {
                    let title = self.kind.map_or("Possible Problems", |k| KINDS[k].1);
                    now.wish(Wish::Beside(Page::of(among(now, title, things()))));
                }
            }
            if !off.is_empty() {
                let words = match off.len() {
                    1 => "1 placement is above or below the changed ground".to_owned(),
                    n => format!(
                        "{} placements are above or below the changed ground",
                        number(n)
                    ),
                };
                draw::weak(ui, words);
                let (words, hint) = match off.len() {
                    1 => (
                        PUT_ON_GROUND,
                        "Moves it up or down to where the ground is now",
                    ),
                    _ => (
                        "Put All on the Ground",
                        "Moves them up or down to where the ground is now. To choose some, use \
                         Show in List or the map.",
                    ),
                };
                if draw::link(ui, words).on_hover_text(hint).clicked() {
                    now.hangs.put(now, &off);
                    // What is mended goes from the list.
                    self.of = None;
                }
            }
        });
        let mut below = draw::area(ui, rest);
        let answer = List::new("wrong", self.shown.len())
            .two_lines()
            .empty("No problems found")
            .show(&mut below, &mut self.list, |i| {
                let r = &rows[self.shown[i]];
                let entry = Entry::new(r.title.as_str()).second(r.said.as_str());
                if r.known {
                    entry.note(known.as_str()).weak()
                } else {
                    entry.mark(Mark::Ask)
                }
            });
        now.hands.first(answer.response.id);
        // Where the keys are, what is chosen is shown.
        let went = answer.moved || now.hands.came(&answer.response);
        let pressed = answer.response.clicked() || answer.opened.is_some();
        match self.shown.get(self.list.cursor()).map(|i| &rows[*i].of) {
            Some(Of::Thing(fault)) if went || pressed => now.wish(Wish::Choose(fault.item)),
            Some(Of::Ground(item)) if went || pressed => now.wish(Wish::Choose(*item)),
            // That is a page, which only a press opens.
            Some(Of::Artwork(Some(look))) if pressed => {
                now.wish(Wish::Beside(Page::Look(look.clone())));
            }
            _ => {}
        }
        let on = match self.shown.get(self.list.cursor()).map(|i| &rows[*i].of) {
            Some(Of::Thing(fault)) => Some(fault.item),
            Some(Of::Ground(item)) => Some(*item),
            _ => None,
        };
        if let Some(item) = on {
            menu::on(&answer.response, |ui| verbs::menu(ui, now, &[item]));
        }
    }
}

impl Row {
    /// The placement it is about, when the ground was changed under that.
    const fn ground(&self) -> Option<ItemId> {
        match self.of {
            Of::Ground(item) => Some(item),
            _ => None,
        }
    }
}

/// The things of `rows`, called `title` together, with the fields that are wrong.
fn among<'a>(now: &Now<'_>, title: &str, rows: impl Iterator<Item = &'a Row>) -> Among {
    let view = now.view();
    let (mut items, mut fields) = (Vec::new(), BTreeSet::new());
    let mut had = BTreeSet::new();
    for r in rows {
        let (item, field) = match &r.of {
            Of::Thing(fault) => (fault.item, fault.field.map(|f| view.name(f))),
            Of::Ground(item) => {
                let stands = view.annals.schema.stands(view.kind_of(*item));
                (*item, stands.map(|s| s[1]))
            }
            Of::Artwork(_) => continue,
        };
        if had.insert(item) {
            items.push(item);
        }
        fields.extend(field.map(str::to_owned));
    }
    Among {
        title: title.to_owned(),
        items,
        fields: fields.into_iter().take(4).collect(),
        ..Among::default()
    }
}

/// What is wrong with the world's own artwork, called as a person calls it.
fn of_artwork(picture: &Picture, all: &[Flaw]) -> Vec<Row> {
    let art = picture.art();
    let kind = KINDS.iter().position(|k| k.0 == ARTWORK).unwrap_or(0);
    let row = |w: &Flaw| {
        let own = w.place.as_ref().zip(w.name.as_ref());
        let own = own.and_then(|(place, name)| art.named(place, name));
        let file = w.place.as_ref().and_then(|p| p.path.rsplit('/').next());
        let look = own.filter(|o| o.sort == Sort::Look);
        let look = look.map(|o| Looked::Own(o.place.clone(), o.name.clone()));
        Row {
            of: Of::Artwork(look),
            kind,
            known: false,
            title: match own {
                Some(own) => own.title.clone(),
                None => file.unwrap_or("Artwork").to_owned(),
            },
            said: draw::capital(&w.said),
        }
    };
    all.iter().map(row).collect()
}

/// What `all` say doesn't stand on the ground any more in the month at `at`, the farthest off first.
fn off_the_ground(picture: &Picture, all: &[Hang], at: usize) -> Vec<Row> {
    let view = picture.view();
    let kind = KINDS.iter().position(|k| k.0 == GROUND).unwrap_or(0);
    let mut all: Vec<&Hang> = all.iter().collect();
    all.sort_by(|a, b| b.by.abs().total_cmp(&a.by.abs()));
    let row = |h: &&Hang| {
        let way = if h.by > 0.0 { "above" } else { "below" };
        let by = match h.since == at {
            true => "this update".to_owned(),
            false => picture.world.months[h.since].name.clone(),
        };
        Row {
            of: Of::Ground(h.item),
            kind,
            known: false,
            title: called(&view, &picture.words, h.item, at),
            said: format!("{:.1} m {way} the ground, changed by {by}", h.by.abs()),
        }
    };
    all.iter().map(row).collect()
}

/// Those of `all` that are so in the month at `at`, the surest first, and of one kind those of one
/// field and thing together.
fn rows(picture: &Picture, all: &[Fault], at: usize) -> Vec<Row> {
    let (view, words, annals) = (picture.view(), &picture.words, &picture.world.annals);
    let mut out: Vec<Row> = all
        .par_iter()
        .filter(|f| f.months.has(at))
        .filter_map(|f| {
            let word = f.wrong.word();
            let kind = KINDS.iter().position(|k| k.0 == word)?;
            let what = draw::capital(&f.say(&view, picture.refs(), words));
            Some(Row {
                kind,
                known: !annals.on_file(f, at).is_empty(),
                title: called(&view, words, f.item, at),
                said: format!("{what}, {}", when(&picture.world, &f.months)),
                of: Of::Thing(f.clone()),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        let field = |r: &Row| match &r.of {
            Of::Thing(fault) => fault.field,
            Of::Artwork(_) | Of::Ground(_) => None,
        };
        let key = |r: &Row| (r.kind, field(r));
        (key(a).cmp(&key(b))).then_with(|| (&a.title, &a.said).cmp(&(&b.title, &b.said)))
    });
    out
}
