//! An outline: lines that a person puts in, takes out and moves, each a few words on one thing.
//! What a merchant sells; what somebody says and does, under a heading for when they do.
//!
//! The program gives the [`Line`]s as they read and hears what a person [asks](Ask) of them: it
//! changes what they are the lines of, and gives them as they read then. The line the cursor is on
//! can be open: the program draws its parts below it, as a small form. Only lines in view are
//! drawn, in all the width there is and as high as they need: what scrolls is around them.
//!
//! | Keys | What they do |
//! |---|---|
//! | Up, Down, Page Up and Down, Home, End | the cursor goes; with Shift the lines on the way are chosen too |
//! | Enter | the line opens, and the keyboard goes to its parts; one that is gone is put back |
//! | Escape | from the parts back to the line; then they close |
//! | Delete | the chosen lines are taken out |
//! | Ctrl+D | another like it |
//! | Alt+Up, Alt+Down | the chosen lines are moved |
//! | Insert, or a letter | a line is added after this one; past the last line Down leads there |
//! | Ctrl+Enter | to the thing the line names; a menu, when there are several |
//! | Ctrl+C, X, V | the chosen lines are copied, cut; what was copied is put in after them |
//!
//! Where a line is [added](Outline::adds) the first [offer](crate::offer) is the chosen one: a few
//! letters and Enter are enough, and the next can be typed at once. Under headings, Enter with
//! nothing typed ends the part: what is added then is another heading, and after that its lines.

mod keys;
mod lay;
mod show;

use std::borrow::Cow;

use egui::{Event, Id, Response};

use self::lay::Laid;

use crate::press::Press;
use crate::question::{Offers, QuestionState};
use crate::table::picked::{Picked, Spot};
use crate::theme::Mark;

/// A line, as it reads.
#[derive(Clone, Debug, Default)]
pub struct Line<'a> {
    label: Cow<'a, str>,
    text: Cow<'a, str>,
    more: Cow<'a, str>,
    note: Cow<'a, str>,
    mark: Option<Mark>,
    strong: bool,
    head: bool,
    leads: bool,
    /// Where it leads, when there is a choice.
    ways: Vec<String>,
    door: bool,
}

impl<'a> Line<'a> {
    /// A line with this text.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// What sort of line it is, before its text: in a column with those of the others.
    #[must_use]
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// What else there is to say, less loud, behind its text.
    #[must_use]
    pub fn more(mut self, more: impl Into<Cow<'a, str>>) -> Self {
        self.more = more.into();
        self
    }

    /// A few words at its right end.
    #[must_use]
    pub fn note(mut self, note: impl Into<Cow<'a, str>>) -> Self {
        self.note = note.into();
        self
    }

    /// A mark before it. One that is [gone](Mark::Gone) isn't there any more: all that can be done
    /// with it is to put it back.
    #[must_use]
    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// It stands out: what the person did themselves.
    #[must_use]
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    /// A heading: the lines after it, up to the next, are inside of it, and go where it goes.
    #[must_use]
    pub fn head(mut self) -> Self {
        self.head = true;
        self
    }

    /// It names a thing to [go](Ask::Go) to.
    #[must_use]
    pub fn leads(mut self) -> Self {
        self.leads = true;
        self
    }

    /// It leads to each of these: a person [chooses](Ask::GoTo) where there are several.
    #[must_use]
    pub fn leads_to(mut self, ways: Vec<String>) -> Self {
        self.leads = !ways.is_empty();
        self.ways = ways;
        self
    }

    /// Whether a person chooses where it leads.
    fn forks(&self) -> bool {
        self.ways.len() > 1
    }

    /// It has no parts to open here: it [leads](Ask::Through) to where there is more of it.
    #[must_use]
    pub fn door(mut self) -> Self {
        self.door = true;
        self
    }

    fn is_gone(&self) -> bool {
        self.mark == Some(Mark::Gone)
    }

    /// It has parts that can be shown.
    fn opens(&self) -> bool {
        !self.door && !self.is_gone()
    }

    /// What it is called where it is read out: as it reads.
    #[must_use]
    pub fn name(&self) -> String {
        match (self.label.is_empty(), self.text.is_empty()) {
            (false, false) => format!("{} {}", self.label, self.text),
            (false, true) => self.label.to_string(),
            _ => self.text.to_string(),
        }
    }
}

/// A place between lines where one can be put in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gap {
    /// After this line; before all of them without one.
    pub after: Option<usize>,
    /// It is a heading that comes there.
    pub head: bool,
    /// It is at the end of all of them.
    pub last: bool,
}

/// What a person asks of the lines, told by their places in what was shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// This was typed for a new line there. The program says whether it is one: with
    /// [`OutlineState::added`] or [`OutlineState::refuse`].
    Add(Gap, String),
    /// This is on the clipboard, to be put in there.
    Paste(Gap, String),
    /// These are taken out.
    Take(Vec<usize>),
    /// Others like these come after them.
    Again(Vec<usize>),
    /// These are moved by one place: down, or up.
    Move(Vec<usize>, bool),
    /// These come back, that are gone.
    PutBack(Vec<usize>),
    /// These go to the clipboard.
    Copy(Vec<usize>),
    /// The same, and they are taken out.
    Cut(Vec<usize>),
    /// The person goes to the thing this one names, the only one it leads to.
    Go(usize),
    /// The person goes this way of the several that one [leads to](Line::leads_to).
    GoTo(usize, usize),
    /// The person goes through this one, which is a [door](Line::door).
    Through(usize),
}

/// Where an outline stands: kept by the program from frame to frame, one for each.
#[derive(Clone, Debug, Default)]
pub struct OutlineState {
    picked: Picked,
    /// This line shows its parts.
    open: Option<usize>,
    /// The keyboard goes to them.
    enter: bool,
    /// The keyboard is in one of them.
    among: bool,
    /// How high they were last.
    parts: f32,
    adding: Option<Adding>,
    /// What was typed before the program was done with the last thing it was asked for.
    waits: Vec<Event>,
    press: Option<Press>,
    /// The pointer that goes on over the lines chooses them.
    draws: bool,
    /// The press was on the line that was open.
    again: bool,
    reveal: bool,
    /// The keys ask where this line leads.
    forks: Option<usize>,
    laid: Laid,
}

/// The box a new line is typed in.
#[derive(Clone, Debug, Default)]
struct Adding {
    /// It is after this line; without one at the end of all.
    after: Option<usize>,
    /// What is typed is a heading, and comes after the part that line is in.
    head: bool,
    text: String,
    question: QuestionState,
    /// Why the text is no line.
    why: Option<String>,
    /// It is given the keyboard.
    comes: bool,
}

impl OutlineState {
    /// The line the cursor is on; in an outline without any the first all the same.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.picked.cursor.row
    }

    /// Puts the cursor on this line and brings it into view: with its parts, if those of the one
    /// before were shown, and with the box a line is typed in, if that was after it.
    pub fn go_to(&mut self, line: usize) {
        self.choose(line, line);
        if let Some(after) = self.adding.as_mut().and_then(|a| a.after.as_mut()) {
            *after = line;
        }
    }

    /// Chooses these lines, and brings the first into view.
    pub fn choose(&mut self, first: usize, last: usize) {
        let open = self.open == Some(self.cursor()) && first == last;
        self.open = open.then_some(first);
        self.picked.put(row(first));
        self.picked.stretch(row(last));
        self.reveal = true;
    }

    /// The chosen lines.
    #[must_use]
    pub fn chosen(&self) -> Vec<usize> {
        let runs = self.picked.rows().into_iter();
        runs.flat_map(|(a, b)| a..=b).collect()
    }

    /// The line whose parts are shown.
    #[must_use]
    pub fn opened(&self) -> Option<usize> {
        self.open
    }

    /// Shows the parts of the line the cursor is on, and gives them the keyboard; or no parts.
    pub fn open(&mut self, open: bool) {
        (self.open, self.enter) = (open.then(|| self.cursor()), open);
    }

    /// Lets the person type a new line: after the cursor's, or at the end of all.
    pub fn add(&mut self, last: bool) {
        self.adding = Some(Adding {
            after: (!last).then(|| self.cursor()),
            comes: true,
            ..Adding::default()
        });
        self.open = None;
    }

    /// What was typed is this line now, and the next can be typed.
    pub fn added(&mut self, line: usize) {
        if let Some(a) = &mut self.adding {
            a.text.clear();
            // The lines may be drawn elsewhere by now: the keyboard comes along.
            a.comes = a.question.here;
            (a.question, a.why) = (QuestionState::default(), None);
            if std::mem::take(&mut a.head) {
                // What comes next is under it.
                a.after = Some(line);
            }
        }
        self.go_to(line);
    }

    /// What was typed is no line, for this reason.
    pub fn refuse(&mut self, why: impl Into<String>) {
        if let Some(a) = &mut self.adding {
            a.why = Some(why.into());
        }
    }

    /// Something is typed for a line that isn't there yet.
    #[must_use]
    pub fn is_typing(&self) -> bool {
        self.adding.as_ref().is_some_and(|a| !a.text.is_empty())
    }
}

const fn row(row: usize) -> Spot {
    Spot { row, column: 0 }
}

/// What a person did with an outline this frame.
#[derive(Debug)]
pub struct OutlineAnswer {
    /// Of all the lines: for a menu of the program's own ([`menu::on`](crate::menu::on)), and to
    /// give them the keyboard ([`Response::request_focus`]).
    pub response: Response,
    /// The cursor is on another line than it was.
    pub moved: bool,
    /// What they ask for. There is one thing in a frame at most: the next is about the lines as
    /// they are after it.
    pub ask: Option<Ask>,
}

/// Says what may be meant by what is typed for a new line in a gap: the text, and the byte in it
/// where the person types.
type Offering<'a> = &'a dyn Fn(&Gap, &str, usize) -> Offers<'a>;

/// Lines that a person puts in, takes out and moves.
///
/// ```
/// # let ctx = egui::Context::default();
/// # lyceum_widgets::theme::put_on(&ctx);
/// use lyceum_widgets::outline::{Ask, Line, Outline, OutlineState};
///
/// let mut wares = vec!["Lamp", "Rope"];
/// let mut state = OutlineState::default();
/// # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
/// let lines: Vec<Line> = wares.iter().map(|w| Line::new(*w)).collect();
/// let answer = Outline::new("wares", &lines).show(ui, &mut state, |ui, line, _| {
///     ui.label(format!("all there is to say of {line}"));
/// });
/// if let Some(Ask::Take(lines)) = answer.ask {
///     for line in lines.into_iter().rev() {
///         wares.remove(line);
///     }
/// }
/// # }).drop_without_applying_deltas();
/// ```
#[must_use = "an outline is drawn by `show`"]
#[derive(Clone)]
pub struct Outline<'a> {
    id: Id,
    lines: &'a [Line<'a>],
    wrapped: bool,
    locked: bool,
    busy: bool,
    hint: &'a str,
    /// What is read where a heading can be added.
    heads: Option<&'a str>,
    offers: Option<Offering<'a>>,
    empty: &'a str,
}

impl std::fmt::Debug for Outline<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outline")
            .field("lines", &self.lines.len())
            .finish_non_exhaustive()
    }
}

impl<'a> Outline<'a> {
    /// An outline of these lines, told from others in the same place by `id`.
    pub fn new(id: impl egui::AsIdSalt, lines: &'a [Line<'a>]) -> Self {
        Self {
            id: Id::new(id),
            lines,
            wrapped: false,
            locked: false,
            busy: false,
            hint: "",
            heads: None,
            offers: None,
            empty: "",
        }
    }

    /// A long text is read whole, in as many lines as it needs. Without this it is cut, and read
    /// when the pointer rests on it.
    pub fn wrapped(mut self) -> Self {
        self.wrapped = true;
        self
    }

    /// It is only read: nothing is put in, taken out or moved.
    pub fn locked(mut self) -> Self {
        self.locked = true;
        self
    }

    /// The program isn't done yet with what it was asked for last: what is typed meanwhile is
    /// for the lines as they will be.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// New lines can be typed. `hint` is read where that is done, and `offers` says what a person
    /// may mean by what they typed so far, for a line in that gap: a [whole](crate::Offer::whole)
    /// one is a line as soon as it is taken.
    pub fn adds(
        mut self,
        hint: &'a str,
        offers: &'a dyn Fn(&Gap, &str, usize) -> Offers<'a>,
    ) -> Self {
        (self.hint, self.offers) = (hint, Some(offers));
        self
    }

    /// The lines stand under headings, and new ones can be typed: `hint` is read where.
    pub fn heads(mut self, hint: &'a str) -> Self {
        self.heads = Some(hint);
        self
    }

    /// What it says when it has no lines.
    pub fn empty(mut self, words: &'a str) -> Self {
        self.empty = words;
        self
    }
}
