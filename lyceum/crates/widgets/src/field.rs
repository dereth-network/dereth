//! A form's lines: a name, a value to change, and where the value is from.
//!
//! What a person types stays in the line until they press Enter or Tab or go elsewhere; only then
//! the program hears of it, as one change. Escape brings back what was there. A text that isn't a
//! value for the line stays in it, and a line below says what belongs there.
//!
//! What a person may mean can be [offered](Field::offers) under the line while they type; Down
//! opens the list as well. From a line that [names another thing](Field::thing) Ctrl+Enter leads
//! to it. A value that is a [picture](Field::picture) is seen before its number, and where there
//! are [others](Field::pictures) a press on it asks for them, as Down does.
//!
//! Under a value that was changed a small line tells what it [was](Field::was), with words to press
//! that put it back; Ctrl+Shift+Backspace in the value does the same. A changed value has as much
//! room as any other.
//!
//! ```
//! # let ctx = egui::Context::default();
//! # lyceum_widgets::theme::put_on(&ctx);
//! use lyceum_widgets::field::{Field, FormState};
//! use lyceum_widgets::{value::Whole, Chip};
//!
//! let mut form = FormState::default();
//! let mut damage = 24;
//! # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
//! form.about("Copper Axe");
//! let answer = Field::new("damage", "Damage")
//!     .from(Chip::new("From May 2003"))
//!     .whole(ui, &mut form, damage, &Whole::new().within(0..=500));
//! if let Some(value) = answer.set {
//!     damage = value;
//! }
//! # }).drop_without_applying_deltas();
//! ```

use std::borrow::Cow;

use egui::text_edit::{TextEditOutput, TextEditState};
use egui::{
    pos2, vec2, Align2, CornerRadius, CursorIcon, Event, EventFilter, FocusDirection, Frame, Id,
    Key, KeyboardShortcut, Margin, Modifiers, Rect, Response, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, WidgetType,
};

use crate::chip::Chip;
use crate::find::Words;
use crate::icon::Icon;
use crate::image::Image;
use crate::list::{finder, Entry, List, ListState};
use crate::offer::{self, Go, Looking, Offer, Offered};
use crate::palette::key_words;
use crate::parts;
use crate::press;
use crate::text::{self, one_line};
use crate::theme::{self, Look, Mark, PAD, ROW};
use crate::tick;
use crate::value::{Real, Whole};

/// The height of a value.
const HIGH: f32 = ROW + 2.0;
/// The height of what stands under it.
pub(crate) const UNDER: f32 = 20.0;
/// The room between two lines.
const BETWEEN: f32 = 3.0;
/// The room between a value and what stands at its side.
const ASIDE: f32 = 6.0;
/// The room between the parts of what stands under it.
const APART: f32 = 10.0;
/// How far in a value's text begins.
pub(crate) const IN: f32 = 8.0;
/// The least room for a value: where there is less, what stands beside it gives way.
const LEAST: f32 = 80.0;
/// The most room for a short value.
const SHORT: f32 = 92.0;
/// The least room for a short value that has something else at its side.
const SHORTEST: f32 = 52.0;
/// The least room for a brief text beside its name.
const BESIDE: f32 = 360.0;
/// The room for the arrow that leads to a thing.
const WAY: f32 = 26.0;
/// The side of the picture of a value, and the room between it and the text.
const PICTURE: f32 = 20.0;
const BESIDE_IT: f32 = 3.0;
/// From a line that names a thing they lead to it.
const THERE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
/// In a line whose value was changed they put back what it was.
const BACK: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Backspace);

/// Says why a text can't be the value.
type Check<'a> = &'a dyn Fn(&str) -> Result<(), String>;
/// Says what may be meant by what is typed so far.
type Offering<'a> = &'a dyn Fn(&str) -> Vec<Offer<'a>>;

/// What is typed and opened in a form, kept by the program from frame to frame.
#[derive(Clone, Debug)]
pub struct FormState {
    /// How wide the lines' names are.
    pub names: f32,
    /// How wide the room is for where the values are from, at their right: nought in a form whose
    /// values aren't from anywhere. What can't be read whole there stands under the value.
    pub from: f32,
    about: Option<Id>,
    typing: Vec<Typing>,
    popup: Option<Popup>,
    /// From this line the keyboard goes on to the next, or back.
    go_on: Option<(Id, FocusDirection)>,
    lost: Vec<Lost>,
}

/// What a person typed that was let go of without becoming a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost {
    /// The name of the line.
    pub name: String,
    pub text: String,
    /// Why it couldn't be taken, when that was tried.
    pub why: Option<String>,
}

impl Default for FormState {
    fn default() -> Self {
        Self {
            names: 132.0,
            // For a month, and for the words of a mark.
            from: 108.0,
            about: None,
            typing: Vec::new(),
            popup: None,
            go_on: None,
            lost: Vec::new(),
        }
    }
}

impl FormState {
    /// Says what the form shows from here on: the thing, and the month it is seen in. When that is
    /// another than before, what is still being typed is let go of: what was typed for one thing
    /// never lands in another. It is [lost](Self::lost), then.
    pub fn about(&mut self, thing: impl std::hash::Hash + std::fmt::Debug) {
        let about = Some(Id::new(&thing));
        if self.about != about {
            self.about = about;
            let begun = self.typing.drain(..).filter(|t| t.text != t.before);
            self.lost.extend(begun.map(|t| Lost {
                why: t.why().map(str::to_owned),
                name: t.name,
                text: t.text,
            }));
            self.popup = None;
        }
    }

    /// What was typed and let go of since this was asked last, for the program to tell of: nobody
    /// types for nothing without being told.
    pub fn lost(&mut self) -> Vec<Lost> {
        std::mem::take(&mut self.lost)
    }

    /// How wide the names are in a form of this width, and the room for where values are from. In
    /// a narrow one the values keep theirs.
    pub(crate) fn sides(&self, width: f32) -> (f32, f32) {
        let from = if self.names + LEAST + self.from <= width {
            self.from
        } else {
            0.0
        };
        (self.names.min((width - LEAST).max(0.0)), from)
    }

    /// What stands in the line called `name` while a person types there, before the program hears
    /// of it.
    #[must_use]
    pub fn typed(&self, name: &str) -> Option<&str> {
        let begun = self.typing.iter().filter(|t| t.is_begun());
        begun
            .map(|t| (&t.name, &t.text))
            .find(|t| t.0 == name)
            .map(|t| t.1.as_str())
    }

    /// Something is typed or being chosen that the program hasn't heard of yet.
    #[must_use]
    pub fn is_typing(&self) -> bool {
        self.popup.is_some() || self.typing.iter().any(Typing::is_begun)
    }
}

/// A text that is being typed.
#[derive(Clone, Debug)]
struct Typing {
    line: Id,
    /// The line's name.
    name: String,
    text: String,
    before: String,
    /// The text that was tried, and why it can't be taken.
    refused: Option<(String, String)>,
    /// The keyboard is in it, and came with a press that is still held.
    here: bool,
    pressed: bool,
    /// What the person may mean by the text.
    offered: Offered,
}

impl Typing {
    /// The person comes to a line that has this value, and there is this text in it.
    fn begin((line, name): (Id, &str), value: &str, text: &str) -> Self {
        Self {
            line,
            name: name.to_owned(),
            text: text.to_owned(),
            before: value.to_owned(),
            refused: None,
            here: false,
            pressed: false,
            offered: Offered::resting(value),
        }
    }

    /// The line has this value, and nothing is typed.
    fn rest(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        text.clone_into(&mut self.before);
        self.refused = None;
        self.offered = Offered::resting(text);
    }

    /// The person is at another value.
    fn is_begun(&self) -> bool {
        self.text != self.before || self.offered.are_open()
    }

    /// Offers what may be meant by the text, below or above the line's value, and does what the
    /// keys ask of it. The first is chosen where the text isn't one that `is_value` already.
    /// Answers whether one was clicked.
    fn offer(
        &mut self,
        ui: &Ui,
        value: Rect,
        (offers, is_value): (Offering<'_>, &dyn Fn(&str) -> bool),
        looks: Option<Looking<'_>>,
        asks: Vec<Go>,
    ) -> bool {
        let ask = |offered: &mut Offered, typed: &str| {
            offered.open(ui.painter(), &self.text, typed, &self.text, offers(typed));
            let new = self.text != self.before && !typed.trim().is_empty();
            if new && !is_value(&self.text) {
                offered.choose_first();
            }
        };
        if !self.offered.are_of(&self.text) {
            ask(&mut self.offered, &self.text);
        }
        for go in asks {
            if self.offered.are_open() {
                self.offered.go(go);
            } else if go == Go::Down {
                // Where nothing is typed the person chooses among all there is.
                let new = self.text != self.before;
                ask(&mut self.offered, if new { &self.text } else { "" });
            }
        }
        if !self.here {
            return false;
        }
        let why = self.why().map(str::to_owned);
        let (from, least) = (value.min.x, value.width());
        let offered = &mut self.offered;
        offered.show(ui, self.line, value, (from, least), why.as_deref(), looks)
    }

    /// Why the text as it is now can't be taken, if it was tried.
    fn why(&self) -> Option<&str> {
        self.refused
            .as_ref()
            .filter(|(text, _)| *text == self.text)
            .map(|(_, why)| why.as_str())
    }
}

/// The names to choose from, open under a line.
#[derive(Clone, Debug)]
struct Popup {
    line: Id,
    typed: String,
    /// The names keep their own order.
    ordered: bool,
    /// The names that fit, the nearest first, and what was typed for them.
    order: Vec<usize>,
    found: Option<String>,
    list: ListState,
    /// The number the chosen flags make.
    bits: u64,
}

/// What was done in the names to choose from.
enum Did {
    Nothing,
    /// This one was chosen.
    Chose(usize),
    /// The person went elsewhere, with the keyboard in this direction.
    Left(FocusDirection),
    /// The person wants it as it was.
    LetGo,
}

/// What a person did with a line this frame.
#[derive(Debug)]
pub struct Answer<T> {
    /// Of the whole line: for a menu of the program's own ([`menu::on`](crate::menu::on)).
    pub response: Response,
    /// The value it shall have.
    pub set: Option<T>,
    /// It was emptied: only an [optional](Field::optional) one is.
    pub emptied: bool,
    /// What was there before shall be put back.
    pub put_back: bool,
    /// Where the value is from was pressed: the person asks for its story.
    pub asked: bool,
    /// The person goes to the [thing](Field::thing) that the value names.
    pub go: bool,
    /// They want to see the other [pictures](Field::pictures) it could be.
    pub pictures: bool,
    /// It has the keyboard.
    pub here: bool,
    /// The [room](Field::room) at the side of the value, or under it.
    pub room: Rect,
}

/// A line of a form, drawn by the method for the kind of its value.
#[must_use = "a line is drawn by the method for the kind of its value"]
#[derive(Clone)]
pub struct Field<'a> {
    key: Cow<'a, str>,
    name: Cow<'a, str>,
    hint: Option<Cow<'a, str>>,
    from: Option<Chip<'a>>,
    was: Option<Cow<'a, str>>,
    mark: Option<Mark>,
    wrong: Option<Cow<'a, str>>,
    nothing: Cow<'a, str>,
    locked: bool,
    optional: bool,
    check: Option<Check<'a>>,
    offers: Option<Offering<'a>>,
    /// What each of the offers looks like.
    offered: Option<Looking<'a>>,
    /// What is read for its value while nobody types another.
    reads: Option<Cow<'a, str>>,
    /// Its value names a thing to go to.
    leads: bool,
    /// What its value looks like, and whether there are others to choose from.
    picture: Option<Image>,
    pictures: bool,
    focus: bool,
    brief: bool,
    short: bool,
    room: f32,
    ordered: bool,
}

impl std::fmt::Debug for Field<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field")
            .field("key", &self.key)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Where a line's parts are.
struct Line {
    id: Id,
    /// It had the keyboard when the frame began.
    had: bool,
    /// All of it.
    rect: Rect,
    /// The box its value is in.
    value: Rect,
}

/// How a value's box looks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Boxed {
    Idle,
    Over,
    Active,
    Wrong,
}

impl<'a> Field<'a> {
    /// A line told from the form's others by `key`, with this name.
    pub fn new(key: impl Into<Cow<'a, str>>, name: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            hint: None,
            from: None,
            was: None,
            mark: None,
            wrong: None,
            nothing: "none".into(),
            locked: false,
            optional: false,
            check: None,
            offers: None,
            offered: None,
            reads: None,
            leads: false,
            picture: None,
            pictures: false,
            focus: false,
            brief: false,
            short: false,
            room: 0.0,
            ordered: false,
        }
    }

    /// What a value that is typed in one line looks like, seen before it.
    pub fn picture(mut self, picture: Image) -> Self {
        self.picture = Some(picture);
        self
    }

    /// There are other pictures to choose from: a press on the [one](Self::picture) there is asks
    /// for them ([`Answer::pictures`]), and so does Down, which opens no [offers](Self::offers)
    /// here.
    pub fn pictures(mut self) -> Self {
        self.pictures = true;
        self
    }

    /// What it means, shown when the pointer rests on its name.
    pub fn hint(mut self, hint: impl Into<Cow<'a, str>>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Where the value is from: at its side, or under it if there is no room for all of it.
    pub fn from(mut self, chip: Chip<'a>) -> Self {
        self.from = Some(chip.quiet());
        self
    }

    /// It was changed here and had this value before, which is told under it and can be put back.
    pub fn was(mut self, before: impl Into<Cow<'a, str>>) -> Self {
        self.was = Some(before.into());
        self.mark.get_or_insert(Mark::Changed);
        self
    }

    /// Its value has a mark.
    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// Its value is never long, as an amount isn't: its box is a small one, and what stands at its
    /// side has the room.
    pub fn short(mut self) -> Self {
        self.short = true;
        self
    }

    /// It leaves so much room at the side of its [short](Self::short) value for what the program
    /// draws there itself ([`Answer::room`]); where a form is too narrow for that, under it.
    pub fn room(mut self, wide: f32) -> Self {
        self.room = wide;
        self
    }

    /// The names it is [one of](Self::one_of) stand in an order that says something, as months do:
    /// those that are found by typing keep it.
    pub fn ordered(mut self) -> Self {
        self.ordered = true;
        self
    }

    /// What is wrong with its value.
    pub fn wrong(mut self, why: impl Into<Cow<'a, str>>) -> Self {
        self.wrong = Some(why.into());
        self
    }

    /// What is read where there is no value.
    pub fn nothing(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.nothing = words.into();
        self
    }

    /// It can be emptied.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// It can only be read, and copied.
    pub fn locked(mut self) -> Self {
        self.locked = true;
        self
    }

    /// The keyboard comes to it in this frame, as with Tab.
    pub fn focus(mut self) -> Self {
        self.focus = true;
        self
    }

    /// Of a [long text](Self::long_text): it is one line as a rule. Enter takes it, as it does any
    /// other value, and Shift+Enter begins a new line. In a wide form it stands beside its name.
    pub fn brief(mut self) -> Self {
        self.brief = true;
        self
    }

    /// Asked before a text that was typed is taken. One that can't be the value stays in the line,
    /// which says why.
    pub fn check(mut self, check: &'a dyn Fn(&str) -> Result<(), String>) -> Self {
        self.check = Some(check);
        self
    }

    /// What a person may mean by what they type: a [list](crate::offer) under the line to take one
    /// from. Asked when they type, again when the text is another, and with an empty text when
    /// they open the list with Down before they type. For a value that is typed in one line.
    pub fn offers(mut self, offers: &'a dyn Fn(&str) -> Vec<Offer<'a>>) -> Self {
        self.offers = Some(offers);
        self
    }

    /// What each of the [offers](Self::offers) looks like, by what is typed when it is taken: asked
    /// of those that are seen, in every frame.
    pub fn offered(mut self, looks: &'a dyn Fn(&str) -> Option<Image>) -> Self {
        self.offered = Some(looks);
        self
    }

    /// What is read for the value while nobody types another, for one that is typed as data. Of
    /// [flags](Self::flags) it is read while their names aren't shown.
    pub fn reads(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.reads = Some(words.into());
        self
    }

    /// A whole number.
    pub fn whole(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        value: impl Into<Option<i64>>,
        kind: &Whole<'_>,
    ) -> Answer<i64> {
        let value = value.into();
        let shown = value.map(|v| kind.show(v)).unwrap_or_default();
        let mut answer = self.typed(ui, form, &shown, kind.unit_words(), |t| kind.read(t));
        answer.set = answer.set.filter(|v| value != Some(*v));
        answer
    }

    /// A number that needn't be whole.
    pub fn number(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        value: impl Into<Option<f64>>,
        kind: &Real<'_>,
    ) -> Answer<f64> {
        let value = value.into();
        let shown = value.map(|v| kind.show(v)).unwrap_or_default();
        let mut answer = self.typed(ui, form, &shown, kind.unit_words(), |t| kind.read(t));
        answer.set = answer.set.filter(|v| value != Some(*v));
        answer
    }

    /// A line of text.
    pub fn text(self, ui: &mut Ui, form: &mut FormState, value: &str) -> Answer<String> {
        self.typed(ui, form, value, "", |t| Ok(t.to_owned()))
    }

    /// A line of text that `read` takes as a value of the program's own, or says why it is none.
    pub fn text_as<T>(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        value: &str,
        read: impl Fn(&str) -> Result<T, String>,
    ) -> Answer<T> {
        self.typed(ui, form, value, "", read)
    }

    /// The name of another thing, typed like a text. An arrow at its end leads to that thing, and
    /// so does Ctrl+Enter ([`Answer::go`]): in a line that is locked as well.
    pub fn thing(self, ui: &mut Ui, form: &mut FormState, name: &str) -> Answer<String> {
        self.thing_as(ui, form, name, |t| Ok(t.to_owned()))
    }

    /// The same, where `read` takes what is typed as a value of the program's own, or says why it
    /// is none.
    pub fn thing_as<T>(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        name: &str,
        read: impl Fn(&str) -> Result<T, String>,
    ) -> Answer<T> {
        let leads = !name.is_empty();
        Self { leads, ..self }.text_as(ui, form, name, read)
    }

    /// A text of several lines, under its name and as wide as the form: Enter begins a new one,
    /// Ctrl+Enter takes the text, unless it is a [brief](Self::brief) one.
    pub fn long_text(self, ui: &mut Ui, form: &mut FormState, value: &str) -> Answer<String> {
        let id = self.id(ui);
        let text = form
            .typing
            .iter()
            .find(|t| t.line == id)
            .map_or(value, |t| t.text.as_str());
        // As high as the text needs, within reason: a longer one scrolls.
        let whole = ui.available_width();
        let (names, from) = form.sides(whole);
        let beside = whole - names - from;
        let below = !self.brief || beside < BESIDE;
        let wide = if below { whole } else { beside } - IN - PAD;
        let words = ui.painter().layout(
            text.to_owned(),
            self.font(),
            egui::Color32::PLACEHOLDER,
            wide.max(20.0),
        );
        let least = if self.brief { HIGH } else { 2.0 * ROW };
        let high = (words.size().y + 9.0).clamp(least, 12.0 * ROW);
        let (line, mut answer) = self.begin(ui, form, high, below);
        self.edit(ui, form, &line, value, "", true, &mut answer, |t| {
            Ok(t.to_owned())
        });
        answer
    }

    fn typed<T>(
        &self,
        ui: &mut Ui,
        form: &mut FormState,
        shown: &str,
        unit: &str,
        read: impl Fn(&str) -> Result<T, String>,
    ) -> Answer<T> {
        let (line, mut answer) = self.begin(ui, form, HIGH, false);
        self.edit(ui, form, &line, shown, unit, false, &mut answer, read);
        answer
    }

    /// Yes or no.
    pub fn yes_no(self, ui: &mut Ui, form: &mut FormState, value: bool) -> Answer<bool> {
        let (line, mut answer) = self.begin(ui, form, HIGH, false);
        let look = Look::of(ui);
        let sense = if self.locked {
            Sense::hover()
        } else {
            Sense::click()
        };
        self.go_on(ui, form, &line);
        let press = ui.interact(line.value, line.id, sense);
        press.widget_info(|| {
            WidgetInfo::selected(WidgetType::Checkbox, !self.locked, value, &*self.name)
        });
        if press.clicked() {
            answer.set = Some(!value);
        }
        let painter = ui.painter();
        let at = pos2(
            line.value.min.x + PAD + tick::SIDE / 2.0,
            line.value.center().y,
        );
        let how = match (self.locked, press.hovered()) {
            (true, _) => tick::How::Locked,
            (false, true) => tick::How::Over,
            (false, false) => tick::How::Still,
        };
        tick::paint(painter, look, at, value, how);
        if press.has_focus() {
            tick::ring(painter, look, at);
        }
        self.bar(ui, &line);
        painter.text(
            at + vec2(tick::SIDE / 2.0 + tick::GAP, 0.0),
            Align2::LEFT_CENTER,
            if value { "Yes" } else { "No" },
            self.font(),
            if self.locked { look.weak } else { look.text },
        );
        self.end(ui, &line, None);
        answer
    }

    /// One of many names, by its place among them; typing finds the others.
    pub fn one_of<N: AsRef<str>>(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        value: impl Into<Option<usize>>,
        names: &[N],
    ) -> Answer<usize> {
        let value = value.into();
        let (line, mut answer) = self.begin(ui, form, HIGH, false);
        let shown = value.and_then(|v| names.get(v)).map_or("", |n| n.as_ref());
        let again = self.closed(ui, form, &line, shown, 0);
        if let Some(picture) = self.looked() {
            answer.pictures = self.looks(ui, &line, picture);
        }
        if let Some(popup) = form.popup.as_mut().filter(|p| p.line == line.id) {
            let did = popup.show(ui, line.value, again, names, value, |i, entry| {
                if value == Some(i) {
                    entry.icon(Icon::Check)
                } else {
                    entry
                }
            });
            match did {
                Did::Nothing => {}
                Did::Chose(i) => {
                    answer.set = Some(i).filter(|i| value != Some(*i));
                    form.close(ui, line.id, FocusDirection::None);
                }
                Did::Left(to) => {
                    // The name the typing led to is taken; where nothing was typed, none is. After
                    // a press elsewhere that is only the likeliest of several isn't either.
                    if !popup.typed.is_empty() {
                        let on = popup.list.cursor();
                        let said = to != FocusDirection::None || on > 0 || popup.order.len() == 1;
                        let found = popup.order.get(on).copied();
                        let lost = match found {
                            None => Some("not in the list"),
                            Some(_) if !said => Some("matches more than one"),
                            Some(_) => None,
                        };
                        answer.set = found.filter(|i| said && value != Some(*i));
                        form.lost.extend(lost.map(|why| Lost {
                            name: self.name.to_string(),
                            text: popup.typed.clone(),
                            why: Some(why.to_owned()),
                        }));
                    }
                    form.close(ui, line.id, to);
                }
                Did::LetGo => form.close(ui, line.id, FocusDirection::None),
            }
        }
        self.end(ui, &line, None);
        answer
    }

    /// Any of several names, each with its bits of the number. Bits without a name stay as they
    /// are. The number is taken when the names are closed.
    pub fn flags<N: AsRef<str>>(
        self,
        ui: &mut Ui,
        form: &mut FormState,
        value: u64,
        names: &[(N, u64)],
    ) -> Answer<u64> {
        let (line, mut answer) = self.begin(ui, form, HIGH, false);
        let bits = form
            .popup
            .as_ref()
            .filter(|p| p.line == line.id)
            .map_or(value, |p| p.bits);
        let is_open = form.popup.as_ref().is_some_and(|p| p.line == line.id);
        let words = match &self.reads {
            Some(words) if !is_open => words.to_string(),
            _ => flag_words(bits, names),
        };
        let again = self.closed(ui, form, &line, &words, value);
        if let Some(picture) = self.looked() {
            answer.pictures = self.looks(ui, &line, picture);
        }
        if let Some(popup) = form.popup.as_mut().filter(|p| p.line == line.id) {
            let only: Vec<&str> = names.iter().map(|(n, _)| n.as_ref()).collect();
            let did = popup.show(ui, line.value, again, &only, None, |i, entry| {
                entry.ticked(has(bits, names[i].1))
            });
            match did {
                Did::Nothing => {}
                Did::Chose(i) => {
                    popup.bits = bits
                        ^ if has(bits, names[i].1) {
                            names[i].1
                        } else {
                            names[i].1 & !bits
                        };
                    ui.ctx().request_repaint();
                }
                Did::Left(on) => {
                    answer.set = Some(bits).filter(|b| *b != value);
                    form.close(ui, line.id, on);
                }
                Did::LetGo => form.close(ui, line.id, FocusDirection::None),
            }
        }
        self.end(ui, &line, None);
        answer
    }

    // The parts every line has.

    fn id(&self, ui: &Ui) -> Id {
        ui.make_persistent_id(("line", &*self.key))
    }

    /// The type of the value: bold when it is new or changed here.
    fn font(&self) -> egui::FontId {
        if matches!(self.mark, Some(Mark::New | Mark::Changed)) {
            theme::bold()
        } else {
            theme::text()
        }
    }

    /// Takes the room of a line and draws all of it but its value, which is `high`: beside its
    /// name, or `below` it over the whole width.
    fn begin<T>(
        &self,
        ui: &mut Ui,
        form: &mut FormState,
        high: f32,
        below: bool,
    ) -> (Line, Answer<T>) {
        let look = Look::of(ui);
        let id = self.id(ui);
        let had = ui.memory(|m| m.has_focus(id));
        if self.focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        ui.spacing_mut().item_spacing.y = BETWEEN;
        let width = ui.available_width().max(0.0);
        let (names, from) = form.sides(width);
        let beside = width - names - from;
        // What else is at the value's side takes its room from a short one.
        let has_room = self.room > 0.0 && self.short && !below;
        let taken = if has_room { self.room + ASIDE } else { 0.0 };
        let fit = has_room && beside - taken >= SHORTEST;
        let wide = match self.short && !below {
            true if fit => (beside - taken).min(SHORT),
            true => beside.min(SHORT),
            false => beside,
        };
        let taken = if fit { taken } else { 0.0 };
        let lower = has_room && !fit;
        let aside = from + beside - wide - taken - ASIDE;
        let fits = |chip: &Chip<'_>| from > 0.0 && chip.width(ui.painter()) <= aside;
        let (aside, under) = match &self.from {
            Some(chip) if fits(chip) => (Some(chip), None),
            chip => (None, chip.as_ref()),
        };
        let top = if below { HIGH } else { 0.0 };
        let more = if self.was.is_some() || under.is_some() {
            UNDER
        } else {
            0.0
        };
        let own = if lower { HIGH } else { 0.0 };
        let (_, all) = ui.allocate_space(vec2(width, top + high + more + own));
        let rect = Rect::from_min_size(all.min, vec2(width, top + high + more));
        let first = Rect::from_min_size(rect.min, vec2(width, HIGH));
        let value = if below {
            Rect::from_min_size(first.left_bottom(), vec2(width, high))
        } else {
            Rect::from_min_size(pos2(rect.min.x + names, rect.min.y), vec2(wide, high))
        };
        let room = if lower {
            Rect::from_min_max(pos2(value.min.x, rect.max.y), all.max)
        } else {
            let at = pos2(value.max.x + ASIDE, value.min.y);
            Rect::from_min_size(at, vec2((taken - ASIDE).max(0.0), HIGH))
        };
        let response = ui.interact(rect, id.with("line"), Sense::CLICK);
        let mut answer = Answer {
            response,
            set: None,
            emptied: false,
            put_back: false,
            asked: false,
            go: false,
            pictures: false,
            here: had,
            room,
        };

        // Its name.
        let right = if below {
            rect.max.x - from
        } else {
            value.min.x
        };
        let room = Rect::from_min_max(first.min, pos2(right, first.max.y));
        let ink = if self.mark == Some(Mark::Changed) {
            look.text
        } else {
            look.weak
        };
        let words = one_line(
            ui.painter(),
            &self.name,
            theme::text(),
            ink,
            room.width() - PAD - 8.0,
        );
        let at = Align2::LEFT_CENTER.align_size_within_rect(
            words.size(),
            Rect::from_min_max(pos2(room.min.x + PAD, room.min.y), room.max),
        );
        let cut = words.elided;
        ui.painter().galley(at.min, words, ink);
        if cut || self.hint.is_some() {
            let name = ui.interact(room, id.with("name"), Sense::hover());
            name.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &*self.name));
            name.on_hover_ui(|ui| {
                if cut {
                    ui.label(&*self.name);
                }
                if let Some(hint) = &self.hint {
                    ui.label(&**hint);
                }
            });
        }
        if answer.response.clicked() && !self.locked {
            ui.memory_mut(|m| m.request_focus(id));
        }

        // Where the value is from, and what it was.
        if let Some(chip) = aside {
            // Below the others', or as far left of them as it takes to show all of it.
            let left = from.max(chip.width(ui.painter()) + ASIDE);
            let room = Rect::from_min_max(pos2(first.max.x - left + ASIDE, first.min.y), first.max);
            answer.asked = origin(ui, id, chip, room);
        }
        if more > 0.0 {
            let begin = (value.min.x + IN).min(rect.max.x);
            // In a narrow form the room under the name is needed too.
            let left = if from < form.from {
                begin.min(rect.min.x + PAD)
            } else {
                begin
            };
            let room = Rect::from_min_max(pos2(left, value.max.y), rect.max);
            let (back, asked) = self.under(ui, id, begin, room, under);
            answer.put_back = back;
            answer.asked |= asked;
        }
        // Where nothing was changed they do nothing, or they would delete a word.
        if had && ui.input_mut(|i| i.consume_shortcut(&BACK)) && self.was.is_some() && !self.locked
        {
            // What is typed is let go of.
            form.typing.retain(|t| t.line != id);
            answer.put_back = true;
        }
        if answer.put_back {
            ui.ctx().request_repaint();
        }
        let line = Line {
            id,
            had,
            rect,
            value,
        };
        (line, answer)
    }

    /// Draws what stands under a value: what it was, the words that put that back, and where it is
    /// `from` if that has no room at its side. It begins at `begin`, or as far left of it in
    /// `room` as it takes to show all; what is too long even so is cut, and read when the pointer
    /// rests on it. Answers whether the words were pressed, and whether the chip was.
    fn under(
        &self,
        ui: &Ui,
        id: Id,
        begin: f32,
        room: Rect,
        from: Option<&Chip<'_>>,
    ) -> (bool, bool) {
        let look = Look::of(ui);
        let painter = ui.painter();
        let begin = |wide: f32| begin.min(room.max.x - wide).max(room.min.x);
        let (mut left, mut back) = (room.min.x, false);
        if let Some(was) = &self.was {
            let was = if was.is_empty() { &self.nothing } else { was };
            let was = format!("was {was}");
            // One that can only be read says what it was, and no more.
            let link = (!self.locked)
                .then(|| painter.layout_no_wrap("Revert".to_owned(), theme::small(), look.accent));
            let way = link.as_ref().map_or(0.0, |l| APART + l.size().x);
            let chip = from.map_or(0.0, |c| c.width(painter) + APART);
            let rest = room.width() - way;
            let lay = |width| one_line(painter, &was, theme::small(), look.weak, width);
            let mut words = lay(rest);
            left = begin(words.size().x + way + chip);
            let rest = room.max.x - left - way;
            let wide = share(rest, words.size().x, chip);
            if wide < words.size().x {
                words = lay(wide);
            }
            let middle = |size: egui::Vec2| room.center().y - size.y / 2.0;
            let place = Rect::from_min_size(pos2(left, middle(words.size())), words.size());
            let told = ui.interact(place, id.with("was"), Sense::hover());
            told.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &was));
            if words.elided {
                told.on_hover_text(&was);
            }
            painter.galley(place.min, words, look.weak);
            left = place.max.x + APART;
            if let Some(link) = link {
                // Not one of the keyboard's stops either: the line itself has keys for it.
                let place = Rect::from_min_size(pos2(left, middle(link.size())), link.size());
                let near = place.expand(3.0).intersect(room);
                let press = ui.interact(near, id.with("back"), Sense::CLICK);
                press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Revert"));
                let of = &self.name;
                ui.ctx()
                    .accesskit_node_builder(press.id, |n| n.set_description(of.to_string()));
                painter.galley(place.min, link, look.accent);
                if press.hovered() {
                    let under = Stroke::new(1.0, look.accent);
                    painter.hline(place.x_range(), place.max.y - 0.5, under);
                }
                back = press.clicked();
                press
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Revert ({})", key_words(&BACK)));
                left = place.max.x + APART;
            }
        }
        let Some(chip) = from else {
            return (back, false);
        };
        if self.was.is_none() {
            // The words stand under the value's.
            left = begin(chip.width(painter)) - chip.margin();
        }
        let rest = Rect::from_min_max(pos2(left.min(room.max.x), room.min.y), room.max);
        (back, origin(ui, id, chip, rest))
    }

    /// Draws the arrow that leads to the thing the value names, at the right end of its box.
    /// Answers whether it was pressed.
    fn way_there(&self, ui: &Ui, line: &Line, name: &str) -> bool {
        let look = Look::of(ui);
        let right = line.value.right_center();
        let rect = Rect::from_center_size(right - vec2(14.0, 0.0), vec2(22.0, HIGH - 4.0));
        let press = ui.interact(rect, line.id.with("there"), Sense::CLICK);
        press
            .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Go to {name}")));
        if press.hovered() {
            let round = CornerRadius::same(theme::ROUND);
            ui.painter().rect_filled(rect, round, look.select);
        }
        Icon::Go.paint(ui.painter(), rect.center(), 12.0, look.accent);
        let press = press.on_hover_cursor(CursorIcon::PointingHand);
        let gone = press.clicked();
        press.on_hover_text(format!("Go to {name} ({})", key_words(&THERE)));
        gone
    }

    /// What the value looks like: where another can be chosen there is room for it without a value.
    fn looked(&self) -> Option<Image> {
        self.picture.or(self.pictures.then(Image::default))
    }

    /// Draws what the value looks like, at the left end of its box. Answers whether it was pressed
    /// to see others.
    fn looks(&self, ui: &Ui, line: &Line, picture: Image) -> bool {
        let at = line.value.left_center() + vec2(5.0 + PICTURE / 2.0, 0.0);
        let rect = Rect::from_center_size(at, vec2(PICTURE, PICTURE));
        if !self.pictures || self.locked {
            picture.paint(ui.painter(), rect);
            return false;
        }
        let words = format!("Change {}", self.name);
        let id = line.id.with("picture");
        picture.pressed(ui, rect, id, &words).clicked()
    }

    /// The box a value is in, and the bar of its mark.
    fn boxed(&self, ui: &Ui, line: &Line, how: Boxed) {
        let look = Look::of(ui);
        if !self.locked {
            let (edge, wide) = match how {
                Boxed::Idle => (look.edge, 1.0),
                Boxed::Over => (look.faint, 1.0),
                Boxed::Active => (look.accent, 1.5),
                Boxed::Wrong => (look.ask.ink, 1.5),
            };
            ui.painter().rect(
                line.value,
                CornerRadius::same(theme::ROUND),
                look.paper,
                Stroke::new(wide, edge),
                StrokeKind::Inside,
            );
        }
        self.bar(ui, line);
    }

    fn bar(&self, ui: &Ui, line: &Line) {
        if let Some(mark) = self.mark {
            let bar = Rect::from_min_max(
                pos2(line.value.min.x, line.value.min.y),
                pos2(line.value.min.x + 3.0, line.value.max.y),
            );
            let round = CornerRadius {
                nw: theme::ROUND,
                sw: theme::ROUND,
                ..CornerRadius::ZERO
            };
            ui.painter()
                .rect_filled(bar, round, Look::of(ui).tone(mark).ink);
        }
    }

    /// Below the value: what is wrong with it.
    fn end(&self, ui: &mut Ui, line: &Line, why: Option<&str>) {
        press::keep(ui, line.id, Rect::NOTHING, line.had);
        let look = Look::of(ui);
        let Some(why) = why.or(self.wrong.as_deref()) else {
            return;
        };
        let left = line.value.min.x + 18.0;
        let words = ui.painter().layout(
            why.to_owned(),
            theme::small(),
            look.ask.ink,
            (line.rect.max.x - left).max(60.0),
        );
        let high = words.size().y + 3.0;
        let (_, rect) = ui.allocate_space(vec2(0.0, high));
        let told = Rect::from_min_size(pos2(left, rect.min.y), words.size());
        ui.interact(told, line.id.with("wrong"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, why));
        let middle = rect.min.y + words.rows.first().map_or(6.0, |r| r.height() / 2.0);
        Icon::Ask.paint(
            ui.painter(),
            pos2(line.value.min.x + 8.0, middle),
            11.0,
            look.ask.ink,
        );
        ui.painter()
            .galley(pos2(left, rect.min.y), words, look.ask.ink);
    }

    /// The keyboard leaves this line in the direction it was closed with.
    fn go_on(&self, ui: &Ui, form: &mut FormState, line: &Line) {
        if let Some((_, on)) = form.go_on.take_if(|(id, _)| *id == line.id) {
            ui.memory_mut(|m| m.move_focus(on));
        }
    }

    /// A value that is typed.
    #[allow(clippy::too_many_arguments)]
    fn edit<T>(
        &self,
        ui: &mut Ui,
        form: &mut FormState,
        line: &Line,
        shown: &str,
        unit: &str,
        long: bool,
        answer: &mut Answer<T>,
        read: impl Fn(&str) -> Result<T, String>,
    ) {
        let look = Look::of(ui);
        let id = line.id;
        // What is typed next takes a value's place. A long text is gone on with where it was left.
        let choose = |ui: &Ui, text: &str| {
            if !long {
                self.choose_all(ui, line, text);
            }
        };
        let mut at = form.typing.iter().position(|t| t.line == id);
        if let Some(t) = at.map(|i| &mut form.typing[i]) {
            // What the program made of the last value, or another it has got meanwhile.
            if t.text == t.before && t.before != shown {
                t.rest(shown);
                begin_anew(ui, id);
                choose(ui, shown);
            }
        } else if self.focus && !self.locked {
            // What is typed in this frame is for it already.
            at = Some(form.typing.len());
            form.typing.push(Typing {
                here: true,
                ..Typing::begin((id, &self.name), shown, shown)
            });
            begin_anew(ui, id);
            choose(ui, shown);
            if long {
                let end = shown.chars().count();
                text::choose(ui.ctx(), id, end, end);
            }
        }

        // The keys that end the typing or go through the offers, before the field sees them.
        let offers = self.offers.filter(|_| !long && !self.locked);
        let (mut enter, mut escape, mut asks) = (false, false, Vec::new());
        if ui.memory(|m| m.has_focus(id)) {
            if self.pictures && !self.locked {
                let down =
                    |i: &mut egui::InputState| i.consume_key(Modifiers::NONE, Key::ArrowDown);
                answer.pictures = ui.input_mut(down);
            }
            let t = at.map(|i| &form.typing[i]);
            if let (Some(t), Some(_)) = (t, offers) {
                asks = t.offered.hear(ui);
            }
            if self.leads && ui.input_mut(|i| i.consume_shortcut(&THERE)) {
                // What is typed is taken first, and names another thing.
                enter = t.is_some_and(Typing::is_begun);
                answer.go = !enter;
            }
            if t.is_some() {
                ui.input_mut(|i| {
                    // With Shift it is for the text.
                    let shift = long && i.modifiers.shift;
                    enter |= match long && !self.brief {
                        true => i.consume_key(Modifiers::COMMAND, Key::Enter),
                        false => !shift && i.consume_key(Modifiers::NONE, Key::Enter),
                    };
                    escape = i.consume_key(Modifiers::NONE, Key::Escape);
                });
            }
        }
        if let (true, Some(i)) = (escape, at) {
            let t = &mut form.typing[i];
            if t.text == t.before {
                form.typing.remove(i);
                at = None;
                ui.memory_mut(|m| m.surrender_focus(id));
            } else {
                let before = std::mem::take(&mut t.before);
                t.rest(&before);
                choose(ui, &before);
            }
        }

        // The field.
        let mut room = line.value;
        if long {
            // Its scroll bar is inside its edge.
            room = room.shrink(1.5);
        }
        if self.leads {
            room.max.x -= WAY;
        }
        if self.looked().is_some() {
            room.min.x += PICTURE + BESIDE_IT;
        }
        let unit = (!unit.is_empty() && !(shown.is_empty() && at.is_none())).then(|| {
            ui.painter()
                .layout_no_wrap(unit.to_owned(), theme::text(), look.weak)
        });
        if let Some(unit) = &unit {
            room.max.x -= unit.size().x + PAD;
        }
        room.max.x = room.max.x.max(room.min.x);
        let how = if at.is_some_and(|i| form.typing[i].why().is_some()) {
            Boxed::Wrong
        } else if ui.memory(|m| m.has_focus(id)) {
            Boxed::Active
        } else if ui.rect_contains_pointer(line.value) {
            Boxed::Over
        } else {
            Boxed::Idle
        };
        self.boxed(ui, line, how);
        let reads = self.reads.as_deref().unwrap_or(shown);
        let mut fresh = reads.to_owned();
        let mut only_read = reads;
        let buffer: &mut dyn egui::TextBuffer = match at {
            _ if self.locked => &mut only_read,
            Some(i) => &mut form.typing[i].text,
            None => &mut fresh,
        };
        let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(room));
        child.set_clip_rect(room.intersect(ui.clip_rect()));
        let ink = if self.locked { look.weak } else { look.text };
        let mut show = |ui: &mut Ui| {
            let size = vec2(ui.available_width(), room.height());
            let known = (!long).then(|| (self.font(), ink));
            text::field(ui, id, buffer, long, known, |f| {
                f.font(self.font())
                    .text_color(ink)
                    .hint_text(egui::RichText::new(&*self.nothing).color(look.faint))
                    .frame(Frame::new().inner_margin(Margin {
                        left: if long { 6 } else { 8 },
                        right: 6,
                        top: if long { 3 } else { 0 },
                        bottom: if long { 3 } else { 0 },
                    }))
                    .min_size(size)
                    .desired_width(size.x)
                    .event_filter(EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        tab: false,
                        escape: true,
                    })
            })
        };
        let field = if long {
            let was = place_in(ui, id);
            let area = ScrollArea::vertical().id_salt("text").auto_shrink(false);
            let field = area.show(&mut child, show).inner;
            if was != place_in(ui, id) {
                follow(ui, &field, room);
            }
            field
        } else {
            show(&mut child)
        };
        let words = field.galley;
        let field = field.response.response;
        if let Some(unit) = unit {
            let at = pos2(
                line.value.max.x - PAD - unit.size().x,
                line.value.center().y - unit.size().y / 2.0,
            );
            ui.painter().galley(at, unit, look.weak);
        }
        if self.leads {
            answer.go |= self.way_there(ui, line, shown);
        }
        if let Some(picture) = self.looked() {
            answer.pictures |= self.looks(ui, line, picture);
        }
        // What of it is in view: a long text is higher than its box.
        let mut seen = room.intersect(ui.clip_rect());
        if !seen.is_positive() {
            seen = Rect::from_min_size(room.min, egui::Vec2::ZERO);
        }
        let name = &self.name;
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_label(name.to_string());
            n.set_bounds(parts::bounds(seen));
        });

        // How the typing goes on.
        if at.is_some_and(|i| form.typing[i].offered.are_open()) && offer::are_pressed(ui.ctx()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        if words.elided {
            field.clone().on_hover_text(words.text());
        }
        if focused && at.is_none() && !self.locked {
            // The value itself is typed in, not the words for it.
            let text = if fresh == reads { shown } else { &fresh };
            (form.typing).push(Typing::begin((id, &self.name), shown, text));
        }
        let held = field.is_pointer_button_down_on();
        let fits = |text: &str| self.check.map_or(Ok(()), |c| c(text));
        let is_value = |text: &str| fits(text).is_ok() && read(text).is_ok();
        if let Some(t) = form.typing.iter_mut().find(|t| t.line == id) {
            let came = focused && !t.here;
            t.here = focused;
            t.pressed |= came && held;
            // Whoever comes to it with the keyboard or a click types in the value's place, or at
            // the end of a long text. The next click, or drawing over the text, is for a part of
            // it.
            let clicked = !held && std::mem::take(&mut t.pressed) && field.clicked() && !long;
            if came || clicked {
                begin_anew(ui, id);
            }
            if clicked || (came && !held) {
                choose(ui, &t.text);
            }
            if came && long && !held {
                let end = t.text.chars().count();
                text::choose(ui.ctx(), id, end, end);
            }
            if let Some(offers) = offers {
                enter |= t.offer(ui, line.value, (offers, &is_value), self.offered, asks);
            }
        }
        if let Some(i) = at.filter(|_| enter || !focused) {
            let t = &mut form.typing[i];
            // What leads on from the line says as much as Enter, a press elsewhere doesn't.
            let said = enter || ui.input(|i| i.key_pressed(Key::Tab));
            if let Some(offer) = t.offered.chosen(t.text != t.before, said) {
                t.text = offer.typed().to_owned();
            }
            let tried = t.why().is_some() && !enter;
            let mut taken = true;
            if t.text != t.before && !tried {
                if self.optional && t.text.trim().is_empty() {
                    answer.emptied = true;
                } else {
                    match fits(&t.text).and_then(|()| read(&t.text)) {
                        Ok(value) => answer.set = Some(value),
                        Err(why) => {
                            t.refused = Some((t.text.clone(), why));
                            taken = false;
                        }
                    }
                }
                ui.ctx().request_repaint();
            }
            if focused {
                if taken {
                    let text = std::mem::take(&mut t.text);
                    t.rest(&text);
                    begin_anew(ui, id);
                }
                choose(ui, &t.text);
            } else if taken && !tried {
                form.typing.remove(i);
            } else {
                t.offered.close();
            }
        }
        // The keyboard may stay here after the text was taken.
        if focused && !form.typing.iter().any(|t| t.line == id && t.is_begun()) {
            text::rests(ui.ctx());
        }
        let why = form
            .typing
            .iter()
            .find(|t| t.line == id)
            .and_then(Typing::why)
            .map(str::to_owned);
        self.end(ui, line, why.as_deref());
    }

    /// Chooses the whole text of a line, so that the next letter takes its place.
    fn choose_all(&self, ui: &Ui, line: &Line, text: &str) {
        let end = text.chars().count();
        let ink = egui::Color32::PLACEHOLDER;
        let words = ui
            .painter()
            .layout_no_wrap(text.to_owned(), self.font(), ink);
        let way = if self.leads { WAY } else { 0.0 };
        let beside = IN + PAD + way + self.looked().map_or(0.0, |_| PICTURE + BESIDE_IT);
        // One that is longer than its box is seen from its beginning still.
        let (from, to) = if words.size().x > line.value.width() - beside {
            (end, 0)
        } else {
            (0, end)
        };
        text::choose(ui.ctx(), line.id, from, to);
    }

    /// A value that opens names to choose from. Answers whether another click on it closes them.
    fn closed(&self, ui: &Ui, form: &mut FormState, line: &Line, shown: &str, bits: u64) -> bool {
        let look = Look::of(ui);
        let id = line.id;
        let open = form.popup.as_ref().is_some_and(|p| p.line == id);
        self.go_on(ui, form, line);
        let sense = if self.locked {
            Sense::hover()
        } else {
            Sense::click()
        };
        let press = ui.interact(line.value, id, sense);
        press.widget_info(|| {
            let mut info = WidgetInfo::labeled(WidgetType::ComboBox, !self.locked, &*self.name);
            info.current_text_value = Some(shown.to_owned());
            info
        });
        // The second of two clicks is no other one.
        let again = open && press.clicked() && !press::twice(&press);
        let mut typed = (press.clicked() && !open).then(String::new);
        if press.has_focus() && !open {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            });
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    typed = Some(String::new());
                }
                i.events.retain(|e| match e {
                    Event::Text(t) if !t.trim().is_empty() => {
                        typed.get_or_insert_default().push_str(t);
                        false
                    }
                    _ => true,
                });
            });
        }
        let how = if press.has_focus() || open {
            Boxed::Active
        } else if press.hovered() {
            Boxed::Over
        } else {
            Boxed::Idle
        };
        self.boxed(ui, line, how);
        let mut room = line.value.shrink2(vec2(8.0, 0.0));
        if !self.locked {
            let at = pos2(line.value.max.x - 12.0, line.value.center().y);
            Icon::Down.paint(ui.painter(), at, 11.0, look.weak);
            room.max.x = at.x - 9.0;
        }
        if self.looked().is_some() {
            room.min.x += PICTURE + BESIDE_IT;
        }
        let (words, ink) = match (shown.is_empty(), self.locked) {
            (true, _) => (&*self.nothing, look.faint),
            (_, true) => (shown, look.weak),
            _ => (shown, look.text),
        };
        let words = one_line(ui.painter(), words, self.font(), ink, room.width());
        let at = Align2::LEFT_CENTER.align_size_within_rect(words.size(), room);
        let cut = words.elided;
        ui.painter().galley(at.min, words, ink);
        if cut && !open {
            press.on_hover_text(shown);
        }
        if let Some(typed) = typed {
            form.popup = Some(Popup {
                line: id,
                typed,
                ordered: self.ordered,
                order: Vec::new(),
                found: None,
                list: ListState::default(),
                bits,
            });
            ui.ctx().request_repaint();
        }
        again
    }
}

impl FormState {
    /// Closes the names; the keyboard is on the line again, or goes on from it.
    fn close(&mut self, ui: &Ui, line: Id, on: FocusDirection) {
        self.popup = None;
        if !ui.input(|i| i.pointer.any_pressed()) {
            ui.memory_mut(|m| m.request_focus(line));
        }
        if on != FocusDirection::None {
            self.go_on = Some((line, on));
        }
        ui.ctx().request_repaint();
    }
}

impl Popup {
    /// Draws the names under `line`, which was clicked `again` or wasn't, and answers what was done
    /// with them.
    fn show<N: AsRef<str>>(
        &mut self,
        ui: &Ui,
        line: Rect,
        again: bool,
        names: &[N],
        now: Option<usize>,
        dress: impl Fn(usize, Entry<'_>) -> Entry<'_>,
    ) -> Did {
        let id = self.line.with("names");
        let first = self.found.is_none();
        if self.found.as_ref() != Some(&self.typed) {
            let words = Words::new(&self.typed);
            self.order = match self.ordered {
                true => words.in_order(names),
                false => words.among(names),
            };
            self.found = Some(self.typed.clone());
            let at = now.filter(|_| words.is_empty());
            let at = at.and_then(|n| self.order.iter().position(|i| *i == n));
            self.list.go_to(at.unwrap_or(0));
        }
        let mut did = Did::Nothing;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                did = Did::LetGo;
            } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                did = Did::Left(FocusDirection::Next);
            } else if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                did = Did::Left(FocusDirection::Previous);
            }
        });
        if !matches!(did, Did::Nothing) {
            return did;
        }
        let words = Words::new(&self.typed);
        let shown = egui::Popup::new(id, ui.ctx().clone(), line, ui.layer_id())
            .open(true)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .gap(3.0)
            .frame(Frame::popup(ui.style()).inner_margin(5.0))
            .show(|ui| {
                let width = line.width().clamp(230.0, 460.0) - 10.0;
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 5.0;
                let field = finder(
                    ui,
                    "find",
                    &mut self.typed,
                    "Type to search",
                    &mut self.list,
                );
                if first {
                    // The next letter comes behind the one that opened them.
                    let end = self.typed.chars().count();
                    begin_anew(ui, field.id);
                    text::choose(ui.ctx(), field.id, end, end);
                }
                let list = List::new("names", self.order.len())
                    .icons()
                    .options(true)
                    .words(&words)
                    .empty("No results");
                let size = vec2(width, list.height().min(11.0 * ROW));
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
                let order = &self.order;
                let answer = list.show(&mut child, &mut self.list, |row| {
                    let i = order[row];
                    dress(i, Entry::new(names[i].as_ref()))
                });
                if first || answer.response.has_focus() {
                    // The person goes on typing, whatever was pressed.
                    field.request_focus();
                }
                let chosen = answer.response.clicked().then(|| self.list.cursor());
                (chosen.or(answer.opened), field.id)
            });
        let Some(shown) = shown else {
            return Did::Nothing;
        };
        let (row, field) = shown.inner;
        if let Some(i) = row.and_then(|row| self.order.get(row)) {
            return Did::Chose(*i);
        }
        let elsewhere = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !shown.response.rect.contains(p) && !line.contains(p))
        });
        if again || (elsewhere && !first) {
            // After a press on a button the person goes on where they were.
            ui.memory_mut(|m| {
                if m.has_focus(field) {
                    m.request_focus(self.line);
                }
            });
            Did::Left(FocusDirection::None)
        } else {
            Did::Nothing
        }
    }
}

/// Draws where the value of the line `id` is from, at the left of `room`. Answers whether it was
/// pressed.
fn origin(ui: &Ui, id: Id, chip: &Chip<'_>, room: Rect) -> bool {
    let whole = chip.width(ui.painter());
    let place = Rect::from_min_size(room.min, vec2(whole.min(room.width()), room.height()));
    // Not one of the keyboard's stops: Tab leads from value to value.
    let press = ui.interact(place, id.with("from"), Sense::CLICK);
    press.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, chip.words()));
    chip.paint(ui.painter(), Look::of(ui), room, press.hovered());
    let asked = press.clicked();
    let press = press.on_hover_cursor(CursorIcon::PointingHand);
    if whole > room.width() {
        press.on_hover_text(chip.words());
    }
    asked
}

/// How much of `room` the first of two gets, that want so much of it: what the other leaves, and
/// half of it at least.
fn share(room: f32, first: f32, second: f32) -> f32 {
    first.min((room - second).max(room / 2.0)).max(0.0)
}

/// Where in the text of the field `id` the person types.
fn place_in(ui: &Ui, id: Id) -> Option<egui::text::CCursor> {
    let state = TextEditState::load(ui.ctx(), id)?;
    Some(state.cursor.char_range()?.primary)
}

/// Keeps the place the person types at in view, when `field` lies in something that scrolls. What
/// scrolls inside its own `room` is told by egui, and nothing around it.
fn follow(ui: &Ui, field: &TextEditOutput, room: Rect) {
    if let Some(at) = field.cursor_range {
        let place = field.galley.pos_from_cursor(at.primary);
        let place = place.translate(field.galley_pos.to_vec2());
        let place = Rect::from_min_max(room.clamp(place.min), room.clamp(place.max));
        ui.scroll_to_rect(place, None);
    }
}

/// All bits of a flag are set.
fn has(bits: u64, flag: u64) -> bool {
    flag != 0 && bits & flag == flag
}

/// The names of the bits that are set, and the bits that have none as they are.
fn flag_words<N: AsRef<str>>(bits: u64, names: &[(N, u64)]) -> String {
    let mut words: Vec<Cow<'_, str>> = Vec::new();
    let mut rest = bits;
    for (name, flag) in names {
        if has(bits, *flag) {
            words.push(name.as_ref().into());
            rest &= !flag;
        }
    }
    if rest != 0 {
        words.push(format!("0x{rest:X}").into());
    }
    words.join(", ")
}

/// What was typed in a field before can't be undone in it any more: the program has it, or it was
/// typed for another thing.
fn begin_anew(ui: &Ui, id: Id) {
    if let Some(mut state) = TextEditState::load(ui.ctx(), id) {
        state.clear_undoer();
        state.store(ui.ctx(), id);
    }
}
