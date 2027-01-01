//! The changes on their way to whoever keeps the world: what they are called and why, what has to
//! be settled before they go, what others will read of them, and the ways there are.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Color32, FontId, Label, RichText, ScrollArea, Ui};
use lyceum_annals::change::Terms;
use lyceum_annals::merges;
use lyceum_annals::repository::{Whose, RELEASE};
use lyceum_annals::save::folders;
use lyceum_annals::tell::{and_files, count, files_of, number};
use lyceum_annals::Open;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::tick::tick;
use lyceum_widgets::Icon;

use super::change::{how, put};
use super::finish::Finish;
use super::{answer, sets, Are, Page};
use crate::doer::{Order, Picture, Saved, Wrote};
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::shelf::Which;

/// So many lines of what others will read are shown; the rest is for whoever copies it.
const LINES: usize = 1500;

/// The page changes are sent from.
#[derive(Debug, Default)]
pub(crate) struct Sending {
    ready: Slot<Of, Arc<Ready>>,
    form: FormState,
    panes: Panes,
    laid: Option<Laid>,
    /// The person comes here to write into the world's files.
    comes: bool,
    /// Writing into the world's files was asked for, and waits to be meant.
    asked: bool,
    writes: Writes,
    /// The end of the review, when someone else sent them.
    finish: Finish,
    merged: Merged,
}

/// Which picture, and which file made of it.
type Of = (u64, Option<(u32, bool)>);

/// What the changes come to before they go.
#[derive(Debug)]
struct Ready {
    /// The picture it is of.
    revision: u64,
    things: usize,
    files: usize,
    months: usize,
    /// How many changes conflict with the world, or can't be done.
    open: usize,
    /// How many things the changes make wrong, and how many of them so that no server can be made
    /// of the world.
    faults: usize,
    refused: usize,
    /// How many changes say no reason.
    unsaid: usize,
    /// Nothing has changed since the file was made.
    same: bool,
    text: String,
}

/// A text of a picture's for others to read, laid out in one of the two looks.
#[derive(Debug)]
pub(crate) struct Laid {
    /// The picture, and which of its texts it is.
    of: (u64, bool),
    dark: bool,
    job: LayoutJob,
}

impl Ready {
    fn of(picture: &Picture, saved: Option<&Saved>) -> Self {
        let (work, about) = (&picture.work, &*picture.about);
        let told = picture.told();
        let months: BTreeSet<&str> = work.acts().map(|a| a.month.as_str()).collect();
        Self {
            revision: picture.revision,
            things: told.sum().things().len(),
            files: files_of(work),
            months: months.len(),
            open: waiting(told.open()),
            faults: told.wronged(),
            refused: told.refused(),
            unsaid: told.unsaid().len(),
            same: saved.is_some_and(|s| s.about == *about && s.work == work.table()),
            text: told.markdown(about),
        }
    }

    /// What keeps the changes from being sent, in a few words each.
    fn missing(&self, now: &Now<'_>) -> Vec<&'static str> {
        let about = &now.picture.about;
        let mut out = Vec::new();
        if about.title.trim().is_empty() {
            out.push("a name");
        }
        if self.unsaid > 0 {
            out.push("a reason for every change");
        }
        if self.open > 0 {
            out.push("a fix for every change that needs attention");
        }
        if about.terms.is_none() {
            out.push("your agreement to the terms");
        }
        out
    }
}

impl Sending {
    /// Goes to where the changes are written into the world's files, and asks whether that is meant.
    pub fn merge(&mut self) {
        self.comes = true;
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        if now.picture.work.acts().len() == 0 {
            written(ui, now, &mut self.merged);
            return;
        }
        if now.picture.theirs.is_some() {
            self.finish.show(ui, now);
            return;
        }
        let saved = now.sent.saved.clone();
        let made = saved.as_ref().map(|s| (s.about.revision, s.finished));
        let picture = Arc::clone(now.picture);
        let of = (picture.revision, made);
        let job = move || Arc::new(Ready::of(&picture, saved.as_deref()));
        self.ready.want(now.jobs, &of, job);
        let ready = self.ready.get().cloned();
        let ready = ready.as_deref();
        let Self {
            form,
            panes,
            laid,
            comes,
            asked,
            writes,
            ..
        } = self;
        let here = ready.is_some() && std::mem::take(comes);
        // Where something keeps them from it, the page says what instead.
        *asked |= here && ready.is_some_and(|r| r.open == 0);
        Split::across()
            .pane("what you say", 480.0)
            .rest("what others read")
            .show(ui, panes, |ui, name| match name {
                "what you say" => {
                    let inner = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
                    let mut ui = draw::area(ui, inner);
                    ScrollArea::vertical()
                        .id_salt("send")
                        .auto_shrink(false)
                        .show(&mut ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            ui.add_space(8.0);
                            say(ui, now, form, ready);
                            checks(ui, now, ready);
                            send(ui, now, ready);
                            keep(ui, now, ready, (asked, writes));
                            if here {
                                ui.scroll_to_cursor(None);
                            }
                            ui.add_space(12.0);
                        });
                }
                _ => {
                    if let Some(ready) = ready {
                        read(ui, now, ready, laid);
                    }
                }
            });
    }
}

/// What the changes are called and why they were done, all to be typed into.
fn say(ui: &mut Ui, now: &Now<'_>, form: &mut FormState, ready: Option<&Ready>) {
    let look = Look::of(ui);
    let (work, about) = (&now.picture.work, &now.picture.about);
    draw::say(ui, "Send for Review", theme::title(), look.text);
    let changes = count(work.acts().len(), "change");
    draw::weak(
        ui,
        match ready {
            Some(r) => format!(
                "{changes} to {} in {}",
                and_files(r.things, r.files),
                count(r.months, "month")
            ),
            None => changes,
        },
    );
    if let Some(answer) = &now.sent.answer {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if draw::link(ui, "View Review Results").clicked() {
                now.wish(Wish::Open(Page::Answer));
            }
            draw::weak(ui, answer.counts().said());
        });
    }
    ui.add_space(4.0);
    form.about("send");
    (form.names, form.from) = (84.0, 0.0);
    let mut next = (**about).clone();
    let a = Field::new("title", "Name")
        .hint("One line that sums up your changes. Reviewers see this first.")
        .nothing("Enter a name")
        .optional()
        .text(ui, form, &about.title);
    put(&mut next.title, a.set, a.emptied);
    let whole = work.reason();
    let mut why = whole.clone();
    let a = Field::new("why", "Reason")
        .hint("Used for every change that has no reason of its own")
        .nothing("Why did you make these changes?")
        .optional()
        .long_text(ui, form, &whole.text);
    put(&mut why.text, a.set, a.emptied);
    how(ui, form, &mut why);
    let a = Field::new("credit", "Credit")
        .hint("The name to credit when your changes are merged. Leave empty to stay anonymous.")
        .nothing("Anonymous")
        .optional()
        .text(ui, form, &about.credit);
    put(&mut next.credit, a.set, a.emptied);
    if why != whole {
        now.order(Order::Say(why), false);
    }
    if next != **about {
        now.order(Order::About(Box::new(next)), false);
    }
}

/// What has to be settled before the changes go, and what is only worth a look.
fn checks(ui: &mut Ui, now: &Now<'_>, ready: Option<&Ready>) {
    ui.add_space(6.0);
    let Some(r) = ready else {
        draw::weak(ui, "Checking your changes…");
        return;
    };
    let named = !now.picture.about.title.trim().is_empty();
    let answer = now.sent.answer.as_deref();
    let (asked, unanswered) = answer.map_or((0, 0), |a| answer::questions(now, a));
    let all = [
        Check {
            well: named,
            yes: "Has a name",
            no: "Needs a name".to_owned(),
            waits: false,
            // The line for it is right above.
            to: None,
        },
        Check {
            well: r.unsaid == 0,
            yes: "Every change has a reason",
            no: match r.unsaid {
                1 => "1 change has no reason".to_owned(),
                n => format!("{} changes have no reason", number(n)),
            },
            waits: false,
            to: Some(Page::ChangesThat(Are::Unsaid)),
        },
        Check {
            well: r.open == 0,
            yes: "No conflicts with the current world",
            no: attention(r.open),
            waits: false,
            to: Some(Page::ChangesThat(Are::Open)),
        },
        wrong(
            r.faults,
            r.refused,
            "Causes problems in",
            "can still be sent",
        ),
    ];
    all.iter().for_each(|c| c.show(ui, now));
    if asked > 0 {
        let asked = Check {
            well: unanswered == 0,
            yes: "Every question is answered",
            no: answer::unanswered(asked, unanswered),
            waits: true,
            to: Some(Page::Answer),
        };
        asked.show(ui, now);
    }
}

/// How many changes `open` is of: one is counted once, however many of its values conflict.
pub(crate) fn waiting<'o>(open: impl IntoIterator<Item = &'o Open>) -> usize {
    let mut acts = BTreeSet::new();
    let mut others = 0;
    for o in open {
        match o.act() {
            Some(act) => drop(acts.insert(act)),
            None => others += 1,
        }
    }
    acts.len() + others
}

/// That so many changes wait for the person.
pub(crate) fn attention(n: usize) -> String {
    match n {
        1 => "1 change needs attention".to_owned(),
        n => format!("{} changes need attention", number(n)),
    }
}

/// Whether changes make something wrong: `n` things, `refused` of them so that no server can be
/// made of the world. `makes`: how the sentence begins; `but`: what they can all the same.
pub(crate) fn wrong(n: usize, refused: usize, makes: &str, but: &str) -> Check {
    let no = match refused {
        0 => format!("{makes} {}, but {but}", count(n, "entry")),
        r => format!(
            "{makes} {}. The server can't load the world because of {}.",
            count(n, "entry"),
            match (n == r, r) {
                (true, 1) => "it".to_owned(),
                (true, _) => "them".to_owned(),
                (false, 1) => "one of them".to_owned(),
                (false, r) => format!("{} of them", number(r)),
            }
        ),
    };
    Check {
        well: n == 0,
        yes: "No new problems",
        no,
        waits: refused == 0,
        to: Some(Page::ChangesThat(Are::Wrong)),
    }
}

/// Which of the world's files writing the changes would write, worked out once that is asked for.
#[derive(Debug, Default)]
pub(crate) struct Writes(Slot<u64, Arc<str>>);

impl Writes {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let picture = Arc::clone(now.picture);
        let job = move || writes(&picture).into();
        self.0.want(now.jobs, &now.picture.revision, job);
        let known = self.0.key() == Some(&now.picture.revision);
        let said = self.0.get().filter(|_| known);
        note(
            ui,
            said.map_or("Checking which files will change…", |s| &**s),
        );
    }
}

/// The files that the changes of `picture` are written into, by the months they are of.
fn writes(picture: &Picture) -> String {
    const MOST: usize = 5;
    let annals = &picture.world.annals;
    let view = picture.view();
    let mut files = match view.files() {
        Ok(files) => files,
        Err(why) => return format!("Can't merge right now: {why}"),
    };
    let art = view.art().into_iter();
    files.extend(art.map(|(path, now)| (path, now.map(|_| String::new()))));
    let mut by: BTreeMap<Option<usize>, usize> = BTreeMap::new();
    for (folder, n) in folders(&files, annals.root()) {
        let at = folder.split('/').find_map(|part| annals.layer(part));
        *by.entry(at).or_default() += n;
    }
    let name = |at: Option<usize>| match at.and_then(|at| picture.world.months.get(at)) {
        Some(m) => format!("in {}", m.name),
        None => match picture.world.months.first() {
            Some(first) => format!("in {} or the shared files", first.name),
            None => "in the shared files".to_owned(),
        },
    };
    let mut all: Vec<String> = (by.iter())
        .map(|(at, n)| format!("{} {}", number(*n), name(*at)))
        .collect();
    if all.len() > MOST {
        let rest = number(all.len() - MOST + 1);
        all.truncate(MOST - 1);
        all.push(format!("some in {rest} later months"));
    }
    let n = count(files.len(), "file");
    if let (1, Some(at)) = (by.len(), by.keys().next()) {
        return format!("This will change {n} {}.", name(*at));
    }
    let mut out = format!("This will change {n}: {}.", all.join(", "));
    if by.len() > 1 {
        out.push_str(
            " Later months change only where they repeat the old value, or where their reference \
             world has a different one.",
        );
    }
    out
}

/// Something that is looked at before changes go anywhere.
#[derive(Debug)]
pub(crate) struct Check {
    pub well: bool,
    /// What is said when it is well, and when it isn't.
    pub yes: &'static str,
    pub no: String,
    /// It keeps nothing back.
    pub waits: bool,
    /// Where what isn't well is seen.
    pub to: Option<Page>,
}

impl Check {
    pub fn show(&self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let (icon, tone, words) = match (self.well, self.waits) {
            (true, _) => (Icon::Check, look.new.ink, self.yes),
            (false, true) => (Icon::Ask, look.weak, self.no.as_str()),
            (false, false) => (Icon::Ask, look.ask.ink, self.no.as_str()),
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            let (_, at) = ui.allocate_space(vec2(14.0, ROW));
            icon.paint(ui.painter(), at.center(), 12.0, tone);
            // A long one goes on below, beside its sign, with the way to what it is about after it.
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(ROW);
                draw::say(ui, words, theme::text(), look.text);
                let to = self.to.as_ref().filter(|_| !self.well);
                if let Some(to) = to {
                    if draw::link(ui, "Show").clicked() {
                        now.wish(Wish::Open(to.clone()));
                    }
                }
            });
        });
    }
}

/// The person's word, and the file.
fn send(ui: &mut Ui, now: &Now<'_>, ready: Option<&Ready>) {
    let look = Look::of(ui);
    let about = &now.picture.about;
    let home = &now.world.home;
    ui.add_space(6.0);
    let terms = Terms::of(home);
    let mut agreed = about.terms.is_some();
    if tick(ui, &mut agreed, &terms.text).changed() {
        let mut next = (**about).clone();
        next.terms = agreed.then_some(terms);
        now.order(Order::About(Box::new(next)), false);
    }
    ui.add_space(6.0);
    let missing = ready.map(|r| r.missing(now));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let can = missing.as_ref().is_some_and(Vec::is_empty);
        let button = draw::main_button(ui, "Save Change File", can);
        if can && button.clicked() {
            now.order(Order::Save { finished: true }, false);
        }
        if !can {
            let words = "Save Draft";
            let hint = "Saves an unfinished change file, to show someone or ask for help. It \
                        isn't meant to be merged yet.";
            let r = draw::quiet_button(ui, words, true);
            if r.on_hover_text(hint).clicked() {
                now.order(Order::Save { finished: false }, false);
            }
        }
    });
    if let Some(all) = missing.filter(|all| !all.is_empty()) {
        note(ui, &format!("Still needed: {}", all.join(", ")));
    }
    let Some(saved) = &now.sent.saved else { return };
    let name = saved.path.file_name().unwrap_or_default().to_string_lossy();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (_, at) = ui.allocate_space(vec2(14.0, ROW));
        Icon::Check.paint(ui.painter(), at.center(), 12.0, look.new.ink);
        ui.add(Label::new(RichText::new(&*name).font(theme::bold()).color(look.text)).truncate())
            .on_hover_text(saved.path.to_string_lossy());
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(22.0);
        // While a new picture is looked at, nobody knows yet.
        let same = ready.filter(|r| r.revision == now.picture.revision);
        match same.map(|r| r.same) {
            Some(true) if now.taken.is_some_and(|t| t.things > 0) => {
                let taken = now.taken.unwrap_or_default();
                let words = if taken.is_all() {
                    "All of these changes are now in the world.".to_owned()
                } else {
                    let (n, of) = (number(taken.things), count(taken.of, "entry"));
                    format!("Your changes to {n} of {of} are now in the world.")
                };
                draw::say(ui, words, theme::text(), look.new.ink)
            }
            Some(true) if saved.finished => {
                draw::weak(ui, "Saved to your computer, ready to send.")
            }
            Some(true) => draw::weak(ui, "Saved as a draft."),
            Some(false) => {
                let words = "Out of date: you've made changes since. Save it again.";
                draw::say(ui, words, theme::text(), look.ask.ink)
            }
            None => draw::weak(ui, "…"),
        };
        if now.sent.reveals && draw::link(ui, "Show in Folder").clicked() {
            now.wish(Wish::Reveal(saved.path.clone()));
        }
    });
    if !saved.finished {
        return;
    }
    ui.add_space(4.0);
    if home.form.is_none() && home.discord.is_none() {
        note(
            ui,
            "Send the file to this world's maintainer. The world doesn't say where to submit it.",
        );
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if let Some(form) = &home.form {
                let place = form.trim_start_matches("https://");
                let place = place.split('/').next().unwrap_or(place);
                if ui.button(format!("Submit on {place}")).clicked() {
                    now.wish(Wish::Browse(form.clone()));
                }
            }
            if let Some(discord) = &home.discord {
                if ui.button("Post on Discord").clicked() {
                    now.wish(Wish::Browse(discord.clone()));
                }
            }
        });
        note(
            ui,
            "Opens in your browser. Nothing is sent until you add the file there yourself.",
        );
    }
    ui.add_space(4.0);
    note(
        ui,
        "Lyceum tells you when your changes are merged. To keep working in the meantime, start a \
         new change set.",
    );
    if draw::link(ui, "New Change Set").clicked() {
        now.wish(Wish::Work(Which::New));
    }
}

/// The way of who keeps the world: into its own files.
fn keep(
    ui: &mut Ui,
    now: &Now<'_>,
    ready: Option<&Ready>,
    (asked, writes): (&mut bool, &mut Writes),
) {
    let look = Look::of(ui);
    ui.add_space(10.0);
    let (_, line) = ui.allocate_space(vec2(ui.available_width(), 1.0));
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        egui::Stroke::new(1.0, look.edge),
    );
    ui.add_space(4.0);
    let own = now.world.home.whose == Whose::Own;
    let title = match now.world.home.whose {
        Whose::Release => {
            note(ui, RELEASE);
            return;
        }
        Whose::Own => "Save to this world",
        Whose::Unsaid => "Do you maintain this world?",
    };
    draw::say(ui, title, theme::bold(), look.text);
    let commit = now.world.home.commit.as_deref();
    let checkout = commit.map(|c| {
        format!(
            " The files are checked out at commit {}. Commit them as usual, with the commit \
             message Lyceum writes for you.",
            &c[..c.len().min(9)]
        )
    });
    let what = if own {
        "Save puts your changes into the world files. You can undo it until those files change \
         again."
    } else {
        "You can merge your changes into the world files yourself, and undo it until those files \
         change again. Your change list starts empty again."
    };
    note(ui, &format!("{what}{}", checkout.unwrap_or_default()));
    let can = ready.is_some_and(|r| r.open == 0);
    if *asked {
        writes.show(ui, now);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if !*asked {
            let words = if own {
                "Save…"
            } else {
                "Merge into World…"
            };
            let button = ui.add_enabled(can, egui::Button::new(words));
            if button.clicked() {
                *asked = true;
            }
            if !can && ready.is_some() {
                draw::weak(ui, "First fix the changes that need attention.");
            }
            return;
        }
        let words = match (own, ready.map_or(0, |r| r.refused)) {
            (true, 0) => "Save",
            (true, _) => "Save Anyway",
            (false, 0) => "Merge",
            (false, _) => "Merge Anyway",
        };
        if draw::main_button(ui, words, can).clicked() && can {
            *asked = false;
            now.order(Order::Write { seen: true }, false);
        }
        if ui.button("Cancel").clicked() {
            *asked = false;
        }
    });
}

/// What others will read of the changes, as it will be in the file.
fn read(ui: &mut Ui, now: &Now<'_>, ready: &Ready, laid: &mut Option<Laid>) {
    let look = Look::of(ui);
    let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, 0.0));
    let mut top = draw::area(ui, inner);
    top.spacing_mut().item_spacing.y = 3.0;
    top.add_space(9.0);
    top.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        draw::say(ui, "What reviewers will see", theme::bold(), look.text);
        if draw::link(ui, "Copy").clicked() {
            now.wish(Wish::Copy(ready.text.clone()));
            now.wish(Wish::Say("Copied".to_owned()));
        }
    });
    let more = match now.picture.work.has_files() {
        true => "the text below, every changed value, and your looks, textures and models",
        false => "the text below and every changed value",
    };
    note(
        &mut top,
        &format!(
            "Everything in this file becomes public: {more}. It contains nothing else about you or \
             your computer."
        ),
    );
    let (_, rest) = draw::cut(inner, top.min_rect().height() + 8.0);
    let mut below = draw::area(ui, rest);
    let of = (ready.revision, false);
    shows(&mut below, "what others will read", of, &ready.text, laid);
}

/// `text`, which is that `of` a picture, to be read and copied from; `laid` is what it was laid out
/// as before.
pub(crate) fn shows(ui: &mut Ui, id: &str, of: (u64, bool), text: &str, laid: &mut Option<Laid>) {
    let dark = ui.visuals().dark_mode;
    if !laid.as_ref().is_some_and(|l| (l.of, l.dark) == (of, dark)) {
        let job = lay(text, Look::of(ui));
        *laid = Some(Laid { of, dark, job });
    }
    let Some(laid) = laid else { return };
    ScrollArea::vertical()
        .id_salt((id, of.1))
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut job = laid.job.clone();
            job.wrap.max_width = ui.available_width() - 12.0;
            ui.add(Label::new(job).selectable(true));
            ui.add_space(12.0);
        });
}

/// `text` with its headings and its lines of rules as they look on a page.
fn lay(text: &str, look: &Look) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut put = |words: &str, font: FontId, ink: Color32| {
        job.append(words, 0.0, TextFormat::simple(font, ink));
        job.append("\n", 0.0, TextFormat::simple(theme::text(), ink));
    };
    let mut lines = text.lines();
    for line in lines.by_ref().take(LINES) {
        if let Some(title) = line.strip_prefix("# ") {
            put(title, theme::title(), look.text);
        } else if let Some(title) = line.strip_prefix("## ") {
            put(&title.replace('`', ""), theme::bold(), look.text);
        } else if line.starts_with("    ") {
            put(line, theme::mono(), look.text);
        } else {
            put(&line.replace('`', ""), theme::text(), look.text);
        }
    }
    let more = lines.count();
    if more > 0 {
        let words = format!("… and {}. Copy to get the full text.", count(more, "line"));
        put(&words, theme::text(), look.weak);
    }
    job
}

/// Whether what was written into the world's files last can be taken back, once that is known.
#[derive(Debug, Default)]
pub(crate) struct Merged {
    undo: Slot<(), Result<(), String>>,
}

/// What was written into the world's files last, and what a commit of it says.
pub(crate) fn written(ui: &mut Ui, now: &Now<'_>, merged: &mut Merged) {
    let look = Look::of(ui);
    let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, 10.0));
    let mut ui = draw::area(ui, inner);
    ui.spacing_mut().item_spacing.y = 6.0;
    let Some(Wrote {
        name,
        title,
        folders,
        message,
        kept,
        answer,
    }) = &now.sent.wrote
    else {
        draw::say(&mut ui, "Send for Review", theme::title(), look.text);
        draw::weak(
            &mut ui,
            "Nothing to send yet. Once you've made changes, save them to a file here and submit \
             it for review.",
        );
        return;
    };
    let what = if title.is_empty() {
        "Your changes are merged"
    } else {
        title
    };
    draw::say(&mut ui, what, theme::title(), look.text);
    let files: usize = folders.iter().map(|f| f.1).sum();
    let words = format!("Changed {}:", count(files, "file"));
    draw::weak(&mut ui, words);
    for (folder, n) in folders {
        let folder = if folder.is_empty() { "." } else { folder };
        draw::say(
            &mut ui,
            format!("{folder}  ({})", number(*n)),
            theme::mono(),
            look.text,
        );
    }
    if let Some(folder) = now.folder {
        let (folder, name) = (folder.to_owned(), name.clone());
        let root = now.world.annals.root().to_owned();
        let look = move || merges::can_undo(&folder, &name, &root);
        merged.undo.want(now.jobs, &(), look);
    }
    sets::undo_button(&mut ui, now, name, merged.undo.get());
    if let Some(kept) = kept {
        let words = format!("A copy of your changes is saved in {}.", kept.display());
        note(&mut ui, &words);
    }
    if let Some(answer) = answer {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let name = answer.file_name().unwrap_or_default().to_string_lossy();
            let words = format!("Your review is saved as {name}. Send it back to the author.");
            draw::say(ui, words, theme::text(), look.text);
            if now.sent.reveals && draw::link(ui, "Show in Folder").clicked() {
                now.wish(Wish::Reveal(answer.clone()));
            }
        });
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        draw::say(ui, "Commit message", theme::bold(), look.text);
        if draw::link(ui, "Copy").clicked() {
            now.wish(Wish::Copy(message.clone()));
            now.wish(Wish::Say("Copied".to_owned()));
        }
    });
    let words = RichText::new(message).font(theme::mono()).color(look.text);
    ui.add(Label::new(words).wrap().selectable(true));
}

/// A few weak words, on as many lines as they need.
pub(crate) fn note(ui: &mut Ui, words: &str) {
    noted(ui, words, Look::of(ui).weak);
}

/// The same, which is to be read before anything is done.
pub(crate) fn warn(ui: &mut Ui, words: &str) {
    noted(ui, words, Look::of(ui).ask.ink);
}

fn noted(ui: &mut Ui, words: &str, ink: egui::Color32) {
    let words = RichText::new(words).font(theme::text()).color(ink);
    ui.add(Label::new(words).wrap().selectable(false));
}
