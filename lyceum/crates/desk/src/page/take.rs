//! Taking in files that people share: which they are, what each thing in them would become in the
//! month being worked in, and what of them can't be taken. Nothing is changed until the person says
//! so, and then all of it is one change.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{vec2, Label, RichText, Ui};
use lyceum_annals::characters::{origin, touched};
use lyceum_annals::parcel::prose;
use lyceum_annals::taken::{self, Becomes, One};
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Act, ItemId, Read as _, View, What};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Icon;
use lyceum_window::Browse;

use super::Page;
use crate::desk::Given;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;

/// Where what a file has of a list goes, when it is for a thing that has some of it.
const PLACES: [&str; 2] = ["Replace existing", "Add to existing"];

/// The page files are taken in on.
#[derive(Debug)]
pub(crate) struct Taking {
    /// The files and the folders that were given.
    pub files: Vec<PathBuf>,
    /// The thing a file is for that doesn't say which.
    into: Option<ItemId>,
    after: bool,
    /// How often they were to be read again.
    again: u32,
    read: Slot<Asks, Result<Found, String>>,
    list: ListState,
    form: FormState,
}

/// What the answer depends on: the files and how often they were read, the month, the picture, and
/// what was said of a file that names no thing.
#[derive(Clone, Debug, PartialEq)]
struct Asks {
    files: Vec<PathBuf>,
    again: u32,
    at: usize,
    revision: u64,
    into: Option<ItemId>,
    after: bool,
}

/// What the files come to.
#[derive(Debug)]
struct Found {
    /// All of it as one change; nothing, when nothing is to be changed.
    what: Option<What>,
    rows: Vec<Row>,
    /// How many things there are that become otherwise, and how many lines weren't taken.
    things: usize,
    left: usize,
    /// A file is for a thing it doesn't name.
    asks: bool,
    /// A file says a part of a thing, which goes in the place of what there is or after it.
    parts: bool,
}

/// A line of the list.
#[derive(Debug)]
struct Row {
    text: String,
    second: String,
    note: String,
    is: Is,
}

#[derive(Debug)]
enum Is {
    /// The file those below it are of.
    File,
    /// A thing, and the one of the world's that it is.
    Thing(Icon, Option<ItemId>),
    /// Something to be told.
    Told(Icon),
}

/// The file or the folder a person means by `text`: as it is copied it has quotes around it.
pub(super) fn path(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text.trim().trim_matches('"'));
    match path.exists() {
        true => Ok(path),
        false => Err("file or folder not found".to_owned()),
    }
}

impl Taking {
    pub fn new(files: Vec<PathBuf>) -> Self {
        Self {
            files,
            into: None,
            after: false,
            again: 0,
            read: Slot::default(),
            list: ListState::default(),
            form: FormState::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let rect = ui.max_rect();
        let mut top = draw::area(ui, rect.shrink2(vec2(PAD + 4.0, 10.0)));
        top.spacing_mut().item_spacing.y = 6.0;
        draw::say(&mut top, "Import Files", theme::title(), look.text);
        let Some(shared) = now.shared else {
            draw::weak(&mut top, "This world doesn't support importing files.");
            return;
        };
        let words = format!(
            "{}. Drop files or a folder on this window, or browse for files. You'll see a preview \
             before anything is changed.",
            draw::capital(&shared.sorts)
        );
        let words = RichText::new(words).font(theme::text()).color(look.weak);
        top.add(Label::new(words).wrap().selectable(false));
        self.form.about("files that are shared");
        (self.form.names, self.form.from) = (100.0, 0.0);
        let field = Field::new("file", "File or folder")
            .hint("Path of the file or folder")
            .nothing("File or folder path");
        let all = Browse {
            title: "Import Files".to_owned(),
            many: true,
            ..Browse::default()
        };
        let mut more = paths::asked(&mut top, now, &mut self.form, (field, ""), all, path);
        more.retain(|p| !self.files.contains(p));
        if !more.is_empty() {
            let files = self.files.iter().cloned().chain(more).collect();
            now.wish(Wish::Open(Page::Take(files)));
        }
        if self.files.is_empty() {
            return;
        }
        if self.into.is_none() {
            self.into = now.thing;
        }
        self.ask(now);
        let found = match self.read.get() {
            Some(Ok(found)) => found,
            Some(Err(why)) => {
                let words = RichText::new(why).font(theme::text()).color(look.ask.ink);
                top.add(Label::new(words).wrap());
                return;
            }
            None => {
                draw::weak(&mut top, "Reading files…");
                return;
            }
        };
        if found.asks {
            into(&mut top, now, &mut self.into);
        }
        if found.parts {
            let place = Field::new("place", shared.goes.as_str()).one_of(
                &mut top,
                &mut self.form,
                usize::from(self.after),
                &PLACES,
            );
            if let Some(n) = place.set {
                self.after = n == 1;
            }
        }
        let (does, again, clear) = buttons(&mut top, now, found);
        if let Some(what) = does {
            now.act(what, true);
        }
        self.again += u32::from(again);
        if clear {
            now.wish(Wish::Open(Page::Take(Vec::new())));
        }
        let (_, rest) = draw::cut(rect, top.min_rect().height() + 18.0);
        let mut below = draw::area(ui, rest);
        let rows = &found.rows;
        let answer = List::new("what the files say", rows.len())
            .two_lines()
            .icons()
            .show(&mut below, &mut self.list, |i| {
                let r = &rows[i];
                let entry = Entry::new(r.text.as_str()).note(r.note.as_str());
                match r.is {
                    Is::File => entry.head(),
                    Is::Thing(icon, _) | Is::Told(icon) => {
                        entry.second(r.second.as_str()).icon(icon)
                    }
                }
            });
        now.hands.first(answer.response.id);
        if let Some(Is::Thing(_, Some(item))) =
            answer.opened.and_then(|i| rows.get(i)).map(|r| &r.is)
        {
            now.wish(Wish::Choose(*item));
        }
    }

    /// Has the files read for the month and the picture there are now.
    fn ask(&mut self, now: &Now<'_>) {
        let Some(shared) = now.shared else { return };
        let asks = Asks {
            files: self.files.clone(),
            again: self.again,
            at: now.at,
            revision: now.picture.revision,
            into: self.into,
            after: self.after,
        };
        let (read, picture) = (Arc::clone(&shared.read), Arc::clone(now.picture));
        let of = asks.clone();
        self.read.want(now.jobs, &asks, move || {
            let view = picture.view();
            let files = read(&view, &picture.words, of.at, &of.files)?;
            let into = of.into.map(|i| view.item_name(i).to_owned());
            Ok(find(&picture, &of, &files, into.as_deref()))
        });
    }
}

/// Says which thing a file is for that names none, and lets the person make it the one they have
/// chosen.
fn into(ui: &mut Ui, now: &Now<'_>, into: &mut Option<ItemId>) {
    let look = Look::of(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        draw::weak(ui, "Weenie for emotes without a WCID:");
        let of = into.and_then(|i| now.look(i));
        match of {
            Some(thing) => drop(draw::say(
                ui,
                thing.title.as_str(),
                theme::bold(),
                look.text,
            )),
            None => drop(draw::weak(ui, "none yet. Select a weenie first.")),
        }
        let chosen = now.thing.filter(|t| Some(*t) != *into);
        if let Some(thing) = chosen.and_then(|t| now.look(t)) {
            if draw::link(ui, &format!("Use {}", thing.title)).clicked() {
                *into = Some(thing.item);
            }
        }
    });
}

/// The change to be made if the person says so, whether they want the files read again, and whether
/// they want others.
fn buttons(ui: &mut Ui, now: &Now<'_>, found: &Found) -> (Option<What>, bool, bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let month = now.month(now.at);
        let words = match found.things {
            0 => "Import".to_owned(),
            n => format!("Import {} into {month}", count(n, "entry")),
        };
        // What is shown is of an older picture while the files are read again.
        let can = found.what.is_some() && !now.waits;
        let does = draw::main_button(ui, &words, can).clicked();
        let again = draw::link(ui, "Reload Files").clicked();
        let clear = draw::link(ui, "Select Other Files").clicked();
        match (found.things, found.left) {
            (0, 0) => drop(draw::weak(
                ui,
                "No changes. The world already has all of this.",
            )),
            (_, 0) => {}
            (_, 1) => drop(draw::weak(ui, "1 part can't be imported")),
            (_, n) => drop(draw::weak(
                ui,
                format!("{} parts can't be imported", number(n)),
            )),
        }
        (found.what.clone().filter(|_| does), again, clear)
    })
    .inner
}

/// What `files` come to, a line for each thing and for each part that is told of.
fn find(picture: &crate::doer::Picture, of: &Asks, files: &[Given], into: Option<&str>) -> Found {
    let view = picture.view();
    let read: Vec<&taken::File> = files.iter().filter_map(|f| f.1.as_ref().ok()).collect();
    let (what, ones) = taken::all(&view, of.at, &read, into, of.after);
    let things = || read.iter().flat_map(|f| &f.things);
    let asks = things().any(|t| t.item.is_none());
    let parts = things().any(|t| !t.whole);
    // What they are called is what they are called once it is done.
    let done = done(picture, of.at, what.as_ref(), &ones);
    let otherwise = |o: &&One| matches!(o.becomes, Becomes::New | Becomes::Changes(_));
    let mut out = Found {
        things: ones.iter().filter(otherwise).count(),
        what,
        rows: Vec::new(),
        left: 0,
        asks,
        parts,
    };
    let mut nth = 0;
    for (path, file) in files {
        let name = path.file_name().unwrap_or(path.as_os_str());
        out.rows.push(Row {
            text: prose(&name.to_string_lossy()).replace('\n', " "),
            second: String::new(),
            note: folder(path),
            is: Is::File,
        });
        let file = match file {
            Ok(file) => file,
            Err(why) => {
                out.left += 1;
                out.rows.push(Row {
                    text: "Couldn't read this file".to_owned(),
                    second: prose(why),
                    note: "skipped".to_owned(),
                    is: Is::Told(Icon::Cross),
                });
                continue;
            }
        };
        for (one, done) in ones.iter().zip(&done).filter(|o| o.0.file == nth) {
            out.left += usize::from(matches!(one.becomes, Becomes::Not(_)));
            out.rows.push(thing(&view, one, done.title.as_deref()));
            if let Some((text, second)) = done.characters.clone() {
                out.rows.push(Row {
                    text,
                    second,
                    note: "check this".to_owned(),
                    is: Is::Told(Icon::Ask),
                });
            }
        }
        for r in &file.remarks {
            out.left += usize::from(r.left);
            let (icon, note) = match r.left {
                true => (Icon::Cross, "skipped"),
                false => (Icon::Ask, "check this"),
            };
            let line = match r.line {
                0 => String::new(),
                n => format!(", line {}", number(n)),
            };
            out.rows.push(Row {
                text: format!("{}{line}", prose(&r.what)),
                second: draw::capital(&prose(&r.why)),
                note: note.to_owned(),
                is: Is::Told(icon),
            });
        }
        nth += 1;
    }
    out
}

/// A thing of a file as it is once the files are taken in.
struct Done {
    title: Option<String>,
    /// That characters are made from it, and what that means for them.
    characters: Option<(String, String)>,
}

/// Each of `ones` in the month at `at` with `what` done.
fn done(picture: &crate::doer::Picture, at: usize, what: Option<&What>, ones: &[One]) -> Vec<Done> {
    let annals = &picture.world.annals;
    let before = picture.view();
    let mut work = picture.work.clone();
    if let Some(what) = what {
        let act = Act {
            month: annals.layers[at].id.clone(),
            what: what.clone(),
            ..Act::default()
        };
        // What can't be done is told when the person does it.
        let _ = work.act_on(annals, act);
    }
    let view = work.over(annals);
    let words = annals.words().with(&view);
    let one = |o: &One| {
        let item = view.item(&o.item);
        let changed = matches!(o.becomes, Becomes::New | Becomes::Changes(_));
        let characters = item.filter(|_| changed).and_then(|i| {
            let was = before.item(&o.item).and_then(|i| origin(&before, i, at));
            let it = touched(was.as_ref(), origin(&view, i, at).as_ref())?;
            Some(it.said(&view, &words, i, at))
        });
        Done {
            title: item.map(|i| words.title(&view, i, at)),
            characters,
        }
    };
    ones.iter().map(one).collect()
}

/// The line of a thing of a file.
fn thing(view: &View<'_>, one: &One, title: Option<&str>) -> Row {
    let there = view.item(&one.item);
    let (icon, note, why) = match &one.becomes {
        Becomes::New => (Icon::Plus, one.becomes.say(), None),
        Becomes::Changes(_) => (Icon::Dot, one.becomes.say(), None),
        Becomes::Same => (Icon::Check, one.becomes.say(), None),
        Becomes::Not(why) => (Icon::Cross, "skipped".to_owned(), Some(why)),
    };
    let item = match one.item.as_str() {
        "" => "Emotes without a WCID",
        item => item,
    };
    Row {
        text: title.map_or_else(|| prose(item), str::to_owned),
        second: match why {
            Some(why) => draw::capital(&prose(why)),
            None => prose(item),
        },
        note,
        is: Is::Thing(icon, there),
    }
}

/// The folder the file at `path` is in.
fn folder(path: &Path) -> String {
    let folder = path.parent().map(|p| p.display().to_string());
    prose(&folder.unwrap_or_default()).replace('\n', " ")
}
