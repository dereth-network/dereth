//! A question: one line of text, asked with Enter, with offers for the part of it that is typed.
//!
//! Of a question a person types one part after the other, and an [`Offer`] is for one part: the
//! program answers the text and the place in it where the person types with the [`Offers`] for the
//! part there. The one that is taken takes that part's place, and what may come after it is
//! offered at once.
//!
//! | Keys | What they do |
//! |---|---|
//! | Down, Up, Page Down, Page Up | through the [offers](crate::offer); Down opens them as well |
//! | Enter | the chosen offer takes its part's place; without one the question is asked |
//! | Tab | the chosen offer takes its part's place; without one the keyboard goes on |
//! | Escape | the offers are closed; the text is emptied; the keyboard leaves |
//!
//! [`Lines`](crate::lines::Lines) are asked the same way, several at once.

use std::ops::Range;

use egui::text::CCursor;
use egui::text_edit::TextEditOutput;
use egui::{Id, Key, Modifiers, Rect, Response, Ui};

use crate::icon::Icon;
use crate::offer::{self, Go, Offer, Offered, INSIDE};
use crate::press;
use crate::text::{self, FIND};

/// The offers for one part of a question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers<'a> {
    /// The part, by its bytes: the offer that is taken takes its place. An empty one is a place
    /// where something can begin.
    pub range: Range<usize>,
    /// What a person may mean there.
    pub list: Vec<Offer<'a>>,
    /// What is typed there says nothing by itself, so the first is the chosen one.
    pub begun: bool,
}

/// Says what may be meant in a question: the text, and the byte in it where the person types.
pub(crate) type Offering<'a> = &'a dyn Fn(&str, usize) -> Offers<'a>;

/// Where a question stands: kept by the program from frame to frame, one for each question.
#[derive(Clone, Debug, Default)]
pub struct QuestionState {
    pub(crate) offered: Offered,
    /// The part of the text they are for.
    part: Range<usize>,
    /// The byte the person types at.
    pub(crate) at: usize,
    /// The keyboard has been in it.
    pub(crate) here: bool,
    /// And was in the last frame.
    pub(crate) had: bool,
    /// What the offers were made of.
    of: u64,
}

/// What a widget has the program asked, and how.
#[derive(Clone, Copy)]
pub(crate) struct Asks<'a> {
    pub offers: Offering<'a>,
    /// What the offers are made of.
    pub of: u64,
    /// The first is chosen as soon as something is typed.
    pub first: bool,
}

impl QuestionState {
    /// What the chosen offer puts in its part's place, if that is another text.
    pub(crate) fn new_part(&self, text: &str) -> Option<String> {
        let new = self.offered.chosen(true, true)?.typed();
        let is = text.get(self.part.clone())?;
        (new != is).then(|| new.to_owned())
    }

    /// What is typed next takes the place of all that is in the question, as it does when the
    /// keyboard comes to it.
    pub fn begin_again(&mut self) {
        self.had = false;
    }

    /// Nothing is typed in the question now.
    pub(crate) fn rest(&mut self, text: &str) {
        self.offered = Offered::resting(text);
    }

    /// Opens the offers for the part of `text` where the person types, unless it begins before
    /// `least`.
    fn ask(&mut self, ui: &Ui, text: &str, asks: Asks<'_>, least: usize) {
        let again = self.offered.are_open() && self.offered.are_of(text) && self.of != asks.of;
        if !again {
            self.offered = Offered::resting(text);
        }
        self.of = asks.of;
        let Offers { range, list, begun } = (asks.offers)(text, self.at);
        let Some(whole) = text.get(range.clone()).filter(|_| range.start >= least) else {
            return;
        };
        let typed = self.at.checked_sub(range.start);
        let typed = typed.and_then(|n| whole.get(..n)).unwrap_or(whole);
        if again && range == self.part {
            self.offered.renew(ui.painter(), typed, whole, list);
        } else {
            self.offered.open(ui.painter(), text, typed, whole, list);
        }
        self.part = range;
        if (asks.first || begun) && !typed.trim().is_empty() {
            self.offered.choose_first();
        }
    }

    /// Keeps the offers to what is typed in `field`, does what the keys ask of them in `keys`,
    /// and draws them below the row where the person types in `line`, or above it. Nothing is
    /// offered by itself where nothing is typed: where `rests` says so. Answers whether one was
    /// clicked.
    #[allow(clippy::too_many_arguments)] // the field, what is typed, and what is asked of it
    pub(crate) fn follow(
        &mut self,
        ui: &Ui,
        id: Id,
        text: &str,
        field: &TextEditOutput,
        line: Rect,
        asks: Asks<'_>,
        keys: Vec<Go>,
        rests: bool,
    ) -> bool {
        let at = field.cursor_range.map(|c| byte(text, c.primary.index.0));
        let at = at.unwrap_or(self.at);
        let moved = std::mem::replace(&mut self.at, at) != at;
        let typed = !self.offered.are_of(text);
        let other = moved || self.of != asks.of;
        if typed && rests {
            // Everything could begin it: that is only offered to who asks for it.
            self.rest(text);
        } else if typed || (other && self.offered.are_open()) {
            self.ask(ui, text, asks, 0);
        }
        for go in keys {
            if self.offered.are_open() {
                self.offered.go(go);
            } else if go == Go::Down {
                self.ask(ui, text, asks, 0);
            }
        }
        if !self.offered.are_open() {
            return false;
        }
        // Below the part, its letters over the ones that are offered.
        let letters = text[..self.part.start].chars().count();
        let x = field.galley.pos_from_cursor(CCursor::new(letters)).min.x;
        let from = (field.galley_pos.x + x).clamp(line.min.x, line.max.x) - INSIDE;
        self.offered.show(ui, id, line, (from, 0.0), None, None)
    }

    /// Puts the chosen offer in its part's place, if that makes another text, and offers what may
    /// come after it. Answers whether it did.
    pub(crate) fn take(&mut self, ui: &Ui, id: Id, text: &mut String, asks: Asks<'_>) -> bool {
        let Some(new) = self.new_part(text) else {
            return false;
        };
        text.replace_range(self.part.clone(), &new);
        self.at = self.part.start + new.len();
        let end = text[..self.at].chars().count();
        text::choose(ui.ctx(), id, end, end);
        // The part is as the person wants it: what is offered begins after it.
        self.ask(ui, text, asks, self.at);
        ui.ctx().request_repaint();
        true
    }
}

/// What a person did with a question this frame.
#[derive(Debug)]
pub struct QuestionAnswer {
    /// Of its text, [changed](Response::changed) when it is another than it was; and to give it
    /// the keyboard ([`Response::request_focus`]).
    pub response: Response,
    /// It was asked, with Enter.
    pub asked: bool,
}

/// A line to ask for something in.
///
/// ```
/// # let ctx = egui::Context::default();
/// # lyceum_widgets::theme::put_on(&ctx);
/// use lyceum_widgets::question::{Offers, Question, QuestionState};
/// use lyceum_widgets::Offer;
///
/// // The last word is one of these.
/// let offers = |text: &str, at: usize| {
///     let start = text[..at].rfind(' ').map_or(0, |space| space + 1);
///     let words = ["new", "changed", "gone"].into_iter();
///     Offers {
///         range: start..at,
///         list: words.filter(|w| w.starts_with(&text[start..at])).map(Offer::new).collect(),
///         begun: true,
///     }
/// };
/// let (mut text, mut state) = (String::new(), QuestionState::default());
/// # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
/// let answer = Question::new("find").hint("Find").offers(&offers).show(ui, &mut text, &mut state);
/// if answer.asked {
///     println!("{text}");
/// }
/// # }).drop_without_applying_deltas();
/// ```
#[must_use = "a question is drawn by `show`"]
#[derive(Clone)]
pub struct Question<'a> {
    id: Id,
    hint: &'a str,
    icon: Icon,
    offers: Option<Offering<'a>>,
    of: u64,
    first: bool,
}

impl std::fmt::Debug for Question<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Question")
            .field("hint", &self.hint)
            .finish_non_exhaustive()
    }
}

impl<'a> Question<'a> {
    /// A question told from others in the same place by `id`.
    pub fn new(id: impl egui::AsIdSalt) -> Self {
        Self {
            id: Id::new(id),
            hint: "",
            icon: Icon::Find,
            offers: None,
            of: 0,
            first: false,
        }
    }

    /// What it is told by when it is drawn in `ui`: the one who has the keyboard.
    pub(crate) fn id(&self, ui: &Ui) -> Id {
        ui.make_persistent_id(self.id)
    }

    /// What is read in it while it is empty.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// The shape before it: a glass, unless something else is asked for than what there is.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    /// What a person may mean by the part they type: the text is given with the byte in it where
    /// they type. Asked again when one of the two is another, or what they are made
    /// [of](Self::of).
    pub fn offers(mut self, offers: &'a dyn Fn(&str, usize) -> Offers<'a>) -> Self {
        self.offers = Some(offers);
        self
    }

    /// What the offers are made of, as a number that is another when that is.
    pub fn of(mut self, revision: u64) -> Self {
        self.of = revision;
        self
    }

    /// The first offer is the chosen one as soon as something is typed: where only one of them can
    /// be meant, a few letters and Enter are enough.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    /// Draws it as wide as there is room, and answers what was done with it. `text` changes with
    /// every letter.
    pub fn show(self, ui: &mut Ui, text: &mut String, state: &mut QuestionState) -> QuestionAnswer {
        let id = self.id(ui);
        let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), FIND));
        let had = ui.memory(|m| m.has_focus(id));
        if !state.offered.are_of(text) {
            // The program put another question there.
            state.rest(text);
        }

        // The keys that aren't the text's, before the field sees them.
        let (mut enter, mut tab, mut changed, mut keys) = (false, false, false, Vec::new());
        if had {
            if self.offers.is_some() {
                keys = state.offered.hear(ui);
            }
            let takes = state.new_part(text).is_some();
            ui.input_mut(|i| {
                enter = i.consume_key(Modifiers::NONE, Key::Enter);
                tab = takes && i.consume_key(Modifiers::NONE, Key::Tab);
                if !text.is_empty() && i.consume_key(Modifiers::NONE, Key::Escape) {
                    text.clear();
                    changed = true;
                }
            });
        }
        let shown = text::find_box(ui, id, rect, text, self.hint, self.icon);
        if state.offered.are_open() && offer::are_pressed(ui.ctx()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let came = !std::mem::replace(&mut state.had, focused) && focused;
        state.here |= focused;
        if came && !ui.input(|i| i.pointer.any_pressed()) {
            // Whoever comes with the keyboard types another question in this one's place.
            text::choose(ui.ctx(), id, 0, text.chars().count());
        }

        // What is offered for the part they type now.
        let asks = self.offers.map(|offers| Asks {
            offers,
            of: self.of,
            first: self.first,
        });
        let mut clicked = false;
        match asks.filter(|_| focused) {
            Some(asks) => {
                let empty = text.is_empty();
                clicked = state.follow(ui, id, text, &shown, rect, asks, keys, empty);
            }
            None => state.rest(text),
        }

        // One is taken, or the question is asked.
        let mut asked = false;
        if enter || tab || clicked {
            let whole = state
                .offered
                .chosen(true, true)
                .is_some_and(Offer::is_whole);
            let taken = asks.is_some_and(|asks| state.take(ui, id, text, asks));
            changed |= taken;
            asked = !tab && (whole || (enter && !taken));
            if asked || !taken {
                state.offered.close();
            }
        }
        if focused {
            let takes = state.new_part(text).is_some();
            text::hold(ui, id, takes, !text.is_empty() || state.offered.are_open());
        }
        press::keep(ui, id, Rect::NOTHING, had);
        let mut response = shown.response.response;
        if changed {
            response.mark_changed();
        }
        QuestionAnswer { response, asked }
    }
}

/// The byte where the letter begins that has this number.
pub(crate) fn byte(text: &str, letter: usize) -> usize {
    let mut letters = text.char_indices().map(|(at, _)| at);
    letters.nth(letter).unwrap_or(text.len())
}
