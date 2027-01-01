//! Where to go: what the month did, what the person changed, and the world by what is in it.

use std::path::{Path, PathBuf};

use egui::Ui;
use lyceum_annals::ask::When;
use lyceum_annals::laws;
use lyceum_annals::tell::{many, number};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::{Icon, Mark};

use crate::art::Sort;
use crate::census::Census;
use crate::draw;
use crate::hands::Part;
use crate::page::{look, Asked, Page, Rules};
use crate::panel::{Now, Wish};
use crate::shelf::{Piece, Which};

/// The list at the left.
#[derive(Debug, Default)]
pub(crate) struct Nav {
    list: ListState,
    /// The kinds whose types are folded away.
    closed: Vec<u8>,
}

/// Where a line leads.
#[derive(Clone, PartialEq)]
enum To {
    Page(Page),
    /// Another piece of work.
    Work(Which),
}

/// What starting a new piece of work does.
pub(crate) const NEW: &str =
    "Start an empty change set. You can switch back to the current one at any time.";

/// A line of it.
struct Line {
    words: String,
    /// What it does, where its words don't say all of it.
    tip: Option<&'static str>,
    n: Option<u32>,
    mark: Option<Mark>,
    /// The world has what it is about by now.
    landed: bool,
    /// How far in it is: a heading, a kind, a type of it.
    deep: u8,
    to: Option<To>,
    /// The kind it opens and closes.
    folds: Option<u8>,
}

impl Line {
    fn head(words: &str) -> Self {
        Self {
            words: words.to_owned(),
            tip: None,
            n: None,
            mark: None,
            landed: false,
            deep: 0,
            to: None,
            folds: None,
        }
    }

    fn page(words: impl Into<String>, n: u32, to: Page) -> Self {
        Self {
            words: words.into(),
            tip: None,
            n: Some(n),
            mark: None,
            landed: false,
            deep: 1,
            to: Some(To::Page(to)),
            folds: None,
        }
    }

    /// The line that starts a new piece of work.
    fn new_work() -> Self {
        Self {
            tip: Some(NEW),
            ..Self::work("New Change Set", Which::New)
        }
    }

    fn work(words: impl Into<String>, which: Which) -> Self {
        Self {
            words: words.into(),
            deep: 1,
            to: Some(To::Work(which)),
            ..Self::head("")
        }
    }

    fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }
}

/// The person's changes, or those they were sent, and the other pieces of work there are.
fn works(now: &Now<'_>, out: &mut Vec<Line>) {
    let plain = |words: &str, to| Line {
        n: None,
        ..Line::page(words, 0, to)
    };
    let acts = u32::try_from(now.picture.work.acts().len()).unwrap_or(u32::MAX);
    let received = now.picture.theirs.is_some();
    if received {
        out.push(Line::head(if now.picture.is_own() {
            "From your older copy"
        } else {
            "Sent to you"
        }));
        out.push(plain("Review", Page::Review));
        out.push(Line::page("All Changes", acts, Page::Changes));
        out.push(plain("Finish Review", Page::Send));
    } else {
        out.push(Line::head("Your changes"));
        out.push(Line::page("All Changes", acts, Page::Changes));
        if acts > 0 {
            out.push(plain("Send for Review", Page::Send));
        }
        if now.sent.answer.is_some() {
            out.push(plain("Review Results", Page::Answer));
        }
        if acts > 0 {
            out.push(Line::new_work());
        }
    }
    let other = |p: &Piece| Line {
        n: u32::try_from(p.changes).ok(),
        landed: (now.landed).is_some_and(|l| l.get(&p.name).is_some_and(|l| l.is_all())),
        ..Line::work(p.words(now.world), Which::This(p.name.clone()))
    };
    let (sent, own): (Vec<_>, Vec<_>) = now.others.iter().partition(|p| p.received);
    if !sent.is_empty() {
        out.push(Line::head(if received && !now.picture.is_own() {
            "Also sent to you"
        } else {
            "Sent to you"
        }));
        out.extend(sent.into_iter().map(other));
    }
    let (own, elsewhere): (Vec<_>, Vec<_>) = own.into_iter().partition(|p| p.other.is_none());
    if received || !own.is_empty() {
        out.push(Line::head(if received {
            "Your change sets"
        } else {
            "Other change sets"
        }));
    }
    if received {
        out.push(Line::new_work());
    }
    out.extend(own.into_iter().map(other));
    if now.olds || !now.others.is_empty() {
        out.push(plain("All Change Sets", Page::Shelf));
    }
    let mut at = None;
    for p in elsewhere {
        if at != p.other.as_ref() {
            at = p.other.as_ref();
            let folder = at.map(|a| ending(a, 24)).unwrap_or_default();
            out.push(Line::head(&format!("Started in {folder}")));
        }
        out.push(other(p));
    }
}

/// The path of a folder, of which the first part is left out where it is longer than `most`.
fn ending(path: &Path, most: usize) -> String {
    let whole = path.display().to_string();
    if whole.chars().count() <= most {
        return whole;
    }
    let mut out = PathBuf::new();
    for part in path.iter().rev() {
        let longer = Path::new(part).join(&out);
        if out != Path::new("") && longer.as_os_str().len() > most {
            break;
        }
        out = longer;
    }
    // Joined to nothing, a path ends with the sign between two folders.
    let out = out.components().collect::<PathBuf>();
    format!("…{}{}", std::path::MAIN_SEPARATOR, out.display())
}

impl Nav {
    /// The list, while `here` is the page that is shown.
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>, here: &Page) {
        let lines = self.lines(now);
        let here = |l: &Line| match (&l.to, here) {
            (Some(To::Page(Page::Game(_))), Page::Game(_)) => true,
            (Some(To::Page(p)), here) => p == here,
            _ => false,
        };
        let answer = List::new("where", lines.len())
            .icons()
            .places(lines.iter().position(here))
            .show(ui, &mut self.list, |i| {
                let l = &lines[i];
                let e = Entry::new(l.words.as_str());
                let e = match l.deep {
                    0 => e.head(),
                    1 => e,
                    _ => Entry::new(format!("   {}", l.words)),
                };
                let e = match (l.folds, l.mark) {
                    (Some(k), _) if self.closed.contains(&k) => e.icon(Icon::Right),
                    (Some(_), _) => e.icon(Icon::Down),
                    (None, Some(m)) => e.icon(Icon::of(m)),
                    (None, None) if l.landed => e.icon(Icon::Check),
                    (None, None) => e,
                };
                let e = match l.tip {
                    Some(tip) => e.tip(tip),
                    None => e,
                };
                match l.n {
                    _ if l.landed => e.note("merged"),
                    Some(n) => e.note(number(n as usize)),
                    None => e,
                }
            });
        if now.hands.go_to(Part::Where) {
            now.hands.are_there();
            answer.response.request_focus();
        }
        let press = answer.response.clicked();
        let Some(l) = lines.get(self.list.cursor()) else {
            return;
        };
        let on_shape = answer
            .response
            .interact_pointer_pos()
            .is_some_and(|p| p.x < answer.response.rect.min.x + 26.0);
        if let Some(k) = l.folds.filter(|_| press && on_shape) {
            match self.closed.iter().position(|c| *c == k) {
                Some(i) => drop(self.closed.remove(i)),
                None => self.closed.push(k),
            }
            ui.ctx().request_repaint();
            return;
        }
        if press && answer.opened.is_none() {
            // The person looks at one after the other.
            now.hands.stay();
        }
        if press || answer.opened.is_some() {
            let beside = ui.input(|i| i.modifiers.command);
            match &l.to {
                Some(To::Page(page)) if beside => now.wish(Wish::Beside(page.clone())),
                Some(To::Page(page)) => now.wish(Wish::Open(page.clone())),
                Some(To::Work(which)) => now.wish(Wish::Work(which.clone())),
                None => {}
            }
        }
    }

    fn lines(&self, now: &Now<'_>) -> Vec<Line> {
        let schema = now.schema();
        let mut out = vec![Line::head(now.month(now.at))];
        let census = now.census;
        // Until the month is counted the lines are those of the month before, without its numbers.
        let is_here = census.is_some_and(|c| c.at == now.at);
        let counted = |line: Line| Line {
            n: line.n.filter(|_| is_here),
            ..line
        };
        let all = census.map(Census::all).unwrap_or_default();
        out.push(Line {
            n: None,
            ..Line::page("Overview", 0, Page::Month)
        });
        out.push(Line {
            n: None,
            ..Line::page("Map", 0, Page::Map(Asked::default()))
        });
        for (when, words, mark) in [
            (When::New, "Added", Mark::New),
            (When::Changed, "Changed", Mark::Changed),
            (When::Out, "Removed", Mark::Gone),
        ] {
            let to = Page::list(format!("is:{}", when.word()));
            out.push(counted(Line::page(words, all.of(when), to)).mark(mark));
        }
        if laws::kind(&now.world.annals).is_some() {
            out.push(Line {
                n: None,
                ..Line::page("Era features / rules", 0, Page::Game(Rules::All))
            });
        }
        out.push(Line {
            n: None,
            ..Line::page("Possible Problems", 0, Page::Wrong)
        });
        if now.play.is_some() {
            out.push(Line {
                n: None,
                ..Line::page("Play", 0, Page::Play)
            });
        }
        works(now, &mut out);
        if look::why_not(now).is_none() {
            out.push(Line::head("Artwork"));
            let art = now.picture.art();
            for sort in Sort::ALL {
                let all = art.listed(sort).into_iter();
                let n = all.filter(|o| usize::from(o.place.layer) <= now.at);
                let n = u32::try_from(n.count()).unwrap_or(u32::MAX);
                out.push(Line::page(sort.words(), n, Page::Art(sort)));
            }
        }
        out.push(Line::head("All content"));
        let Some(census) = census else { return out };
        let mut kinds: Vec<(u8, u32)> = (0_u8..)
            .zip(&census.kinds)
            .map(|(k, c)| (k, c.here()))
            .filter(|k| k.1 > 0)
            .collect();
        // What others are one of first, then those with names, then the most.
        kinds.sort_by_key(|(k, n)| {
            let class = schema.classes() == Some(*k);
            (!class, schema.names_by(*k).is_none(), std::cmp::Reverse(*n))
        });
        for (k, n) in kinds {
            let name = &schema.kinds[usize::from(k)].name;
            let of: Vec<(i64, u32)> = census
                .types
                .range((k, i64::MIN)..=(k, i64::MAX))
                .map(|((_, t), c)| (*t, c.here()))
                .filter(|t| t.1 > 0)
                .collect();
            let to = Page::list(format!("kind:{name}"));
            out.push(Line {
                folds: (!of.is_empty()).then_some(k),
                ..counted(Line::page(draw::kind_words(schema, k), n, to))
            });
            if of.is_empty() || self.closed.contains(&k) {
                continue;
            }
            let words = match schema.type_of(k, "type", &[]) {
                Some(lyceum_annals::Type::Name(e)) => schema.meaning.named(e),
                _ => None,
            };
            let mut of: Vec<(String, u32)> = of
                .into_iter()
                .map(|(t, n)| (words.map_or_else(|| t.to_string(), |e| e.word(t)), n))
                .collect();
            of.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            for (word, n) in of {
                let to = Page::list(format!("kind:{name} type = \"{word}\""));
                out.push(Line {
                    deep: 2,
                    ..counted(Line::page(many(&word), n, to))
                });
            }
        }
        out
    }
}
