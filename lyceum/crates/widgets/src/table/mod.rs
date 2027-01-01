//! A table for as many rows as there are, read and typed into like a sheet.
//!
//! The program says how many rows there are and answers for one cell at a time; only the cells in
//! view are asked for, so four hundred thousand rows cost what forty do. The table holds none of
//! the values: what a person types, pastes or fills down comes back as [`Edits`], and the cells
//! show it when the program next answers with it.
//!
//! | Keys | What they do |
//! |---|---|
//! | arrows, Page Up and Down, Home, End | the cursor goes; with Ctrl to the end, with Shift the block grows |
//! | Tab, Shift+Tab | to the right, to the left, around the row's end |
//! | a letter or a digit | what is typed takes the cell's place |
//! | Enter, F2, a double click | the cell opens with what it holds; one that can't change opens its row |
//! | Enter, Shift+Enter, Tab, Up, Down while typing | the value is taken and the cursor goes on |
//! | Up, Down while something is [offered](Table::offers) | through the [offers](crate::offer), which Enter and Tab take |
//! | Ctrl+Enter while typing | the value goes into every chosen cell |
//! | Escape | the offers are closed; the value is let go of; then the block; then the table |
//! | Delete, Backspace | the chosen cells are emptied; the cell is emptied and typed into |
//! | Ctrl+C, Ctrl+X, Ctrl+V | a block as a spreadsheet has it; Ctrl+Shift+C takes the titles along |
//! | Ctrl+D | the block's first row goes into those below it |
//! | Ctrl+A, Shift+Space, Ctrl+Space | everything, whole rows, whole columns |
//!
//! In a table that [grows](Table::grows) the last row is empty, and what is typed or pasted there
//! is a new row. Its rows are taken out, doubled and moved as well, and those of one whose rows
//! [can be taken out](Table::takes_out) are taken out:
//!
//! | Keys | What they do to whole rows |
//! |---|---|
//! | Delete, Ctrl+X, where whole rows are chosen, or the first cell of each of several | they are taken out |
//! | Ctrl+D, where whole rows are chosen | others like them come after them |
//! | Alt+Up, Alt+Down | the rows with a chosen cell are moved |
//!
//! A copied block that brings its titles along goes into the columns with these titles, wherever
//! they are here.
//!
//! A press with Shift draws the block to that cell; one with Ctrl begins another block beside it,
//! or takes a chosen cell out.

use std::borrow::Cow;

use egui::{Id, Response};

use crate::chip::Chip;
use crate::image::Image;
use crate::offer::Offer;
use crate::theme::Mark;

pub mod block;
mod columns;
mod grid;
mod keys;
mod open;
pub(crate) mod picked;
mod show;

pub use columns::Columns;
pub use show::TableState;

pub(crate) use grid::whole;

/// On which side of its cells a column's values stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// Text.
    #[default]
    Left,
    /// Numbers, whose digits then stand in columns.
    Right,
}

/// A column a table can show.
#[derive(Clone, Debug)]
pub struct Column<'a> {
    pub(crate) key: Cow<'a, str>,
    pub(crate) title: Cow<'a, str>,
    pub(crate) width: f32,
    pub(crate) side: Side,
    pub(crate) hint: Option<Cow<'a, str>>,
    pub(crate) sorts: bool,
    pub(crate) aside: bool,
}

impl<'a> Column<'a> {
    /// A column of text. Its key is what its width and place are kept under between starts; its
    /// title is what is read above it.
    pub fn new(key: impl Into<Cow<'a, str>>, title: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: 120.0,
            side: Side::Left,
            hint: None,
            sorts: true,
            aside: false,
        }
    }

    /// Its key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Its title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// How wide it is until the person says otherwise.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Of numbers: they stand to the right.
    #[must_use]
    pub fn numbers(mut self) -> Self {
        self.side = Side::Right;
        self
    }

    /// What it means, shown when the pointer rests on its title.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<Cow<'a, str>>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Its rows can't be put in its order.
    #[must_use]
    pub fn unsorted(mut self) -> Self {
        self.sorts = false;
        self
    }

    /// It isn't shown until the person asks for it in the menu of the columns.
    #[must_use]
    pub fn aside(mut self) -> Self {
        self.aside = true;
        self
    }
}

/// What a cell shows.
#[derive(Clone, Debug, Default)]
pub struct Cell<'a> {
    pub(crate) text: Cow<'a, str>,
    pub(crate) value: Option<Cow<'a, str>>,
    pub(crate) weak: bool,
    pub(crate) bold: bool,
    pub(crate) mark: Option<Mark>,
    pub(crate) chip: Option<Chip<'a>>,
    pub(crate) picture: Option<Image>,
    pub(crate) locked: bool,
    pub(crate) note: Option<Cow<'a, str>>,
    pub(crate) wrong: Option<Cow<'a, str>>,
}

impl<'a> Cell<'a> {
    /// A cell with this text.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// What is typed over and copied, where it isn't the text shown: `1250` for `1,250 lb`.
    #[must_use]
    pub fn value(mut self, value: impl Into<Cow<'a, str>>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Beside the point: a value every row has, a unit.
    #[must_use]
    pub fn weak(mut self) -> Self {
        self.weak = true;
        self
    }

    /// Standing out.
    #[must_use]
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// With a mark: its bar at the cell's edge and its value bold, or struck through when it is
    /// taken out.
    #[must_use]
    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// With a chip at its right end.
    #[must_use]
    pub fn chip(mut self, chip: Chip<'a>) -> Self {
        self.chip = Some(chip);
        self
    }

    /// With a picture before its text. In a column where some have one every cell has at least the
    /// [default](Image), so that the texts begin at one line.
    #[must_use]
    pub fn picture(mut self, picture: Image) -> Self {
        self.picture = Some(picture);
        self
    }

    /// One that can't be typed into.
    #[must_use]
    pub fn locked(mut self) -> Self {
        self.locked = true;
        self
    }

    /// What more there is to say, shown when the pointer rests on it: `400 until May 2003`.
    #[must_use]
    pub fn note(mut self, note: impl Into<Cow<'a, str>>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// What is wrong with it.
    #[must_use]
    pub fn wrong(mut self, why: impl Into<Cow<'a, str>>) -> Self {
        self.wrong = Some(why.into());
        self
    }

    /// What is typed over and copied.
    pub(crate) fn plain(&self) -> &str {
        self.value.as_deref().unwrap_or(&self.text)
    }
}

impl<'a> From<&'a str> for Cell<'a> {
    fn from(text: &'a str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Cell<'_> {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// The order a person asked for by a column's title.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sort {
    /// The column's key.
    pub key: String,
    /// From the last to the first.
    pub down: bool,
}

/// Chosen cells that lie together: these columns of these rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// The first row and the last.
    pub rows: (usize, usize),
    /// The columns, by their places in the columns the table was given, from the left as they are
    /// shown.
    pub columns: Vec<usize>,
}

impl Chosen {
    /// How many cells they are.
    #[must_use]
    pub fn count(&self) -> usize {
        (self.rows.1 - self.rows.0 + 1) * self.columns.len()
    }

    /// Each of the cells: its row and its column.
    pub fn cells(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (first, last) = self.rows;
        (first..=last).flat_map(|row| self.columns.iter().map(move |column| (row, *column)))
    }
}

/// A value for one cell: its row, and its column by its place in the columns the table was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The row.
    pub row: usize,
    /// The column.
    pub column: usize,
    /// What it shall hold, as it was typed. Nothing when the cell was emptied.
    pub text: String,
}

/// A value that couldn't go where it was pasted or filled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The value and the cell it was meant for. One past the table's end has a row or a column
    /// that isn't there.
    pub edit: Edit,
    /// Why not.
    pub why: String,
}

/// How values came to be changed, for the words of its undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Typed into one cell, or with Ctrl+Enter into several.
    Typed,
    /// Pasted from the clipboard.
    Pasted,
    /// Filled down from the first row.
    Filled,
    /// Emptied.
    Emptied,
}

/// What one act changes: one undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edits {
    /// The act.
    pub how: How,
    /// The values, by row and column. Cells that hold them already are not among them.
    pub cells: Vec<Edit>,
    /// The values that found no place: the cell can't be changed, the value isn't one for it, or
    /// the table ends before it.
    pub refused: Vec<Refused>,
}

/// What a person does to whole rows of a table that [grows](Table::grows), or whose rows
/// [can be taken out](Table::takes_out), told by their places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rows {
    /// These are taken out.
    Take(Vec<usize>),
    /// Others like these come after the last of them.
    Again(Vec<usize>),
    /// These are moved by one place: down, or up.
    Move(Vec<usize>, bool),
}

/// What a person did with a table this frame.
#[derive(Debug)]
pub struct Answer {
    /// Of all the cells: for a menu of the program's own ([`menu::on`](crate::menu::on)), and to
    /// give the table the keyboard ([`Response::request_focus`]).
    pub response: Response,
    /// Values that were typed, pasted, filled or emptied.
    pub edits: Option<Edits>,
    /// Whole rows were taken out, doubled or moved.
    pub rows: Option<Rows>,
    /// Another order was asked for ([`TableState::sort`]): the program sorts its rows.
    pub sorted: bool,
    /// This row was opened: with Enter or a double click on a cell that can't be typed into.
    pub opened: Option<usize>,
    /// The cursor is in another cell than it was.
    pub moved: bool,
}

/// Says why a value can't be one for a cell: the row, the column, what was typed.
pub type Check<'a> = &'a dyn Fn(usize, usize, &str) -> Result<(), String>;

/// Says what may be meant in a cell: the row, the column, what is typed so far.
pub type Offering<'a> = &'a dyn Fn(usize, usize, &str) -> Vec<Offer<'a>>;

/// A table of rows and columns.
///
/// ```
/// # let ctx = egui::Context::default();
/// # lyceum_widgets::theme::put_on(&ctx);
/// use lyceum_widgets::table::{Cell, Column, Table, TableState};
///
/// let columns = [Column::new("name", "Name").width(180.0), Column::new("damage", "Damage").numbers()];
/// let weapons = [("Copper Axe", 12), ("Iron Sword", 20)];
/// let mut state = TableState::default();
/// # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
/// let answer = Table::new("weapons", &columns, weapons.len()).editable().show(ui, &mut state, |row, column| {
///     match column {
///         0 => Cell::new(weapons[row].0).locked(),
///         _ => Cell::new(weapons[row].1.to_string()),
///     }
/// });
/// for edit in answer.edits.iter().flat_map(|e| &e.cells) {
///     println!("{}: {}", weapons[edit.row].0, edit.text);
/// }
/// # }).drop_without_applying_deltas();
/// ```
#[must_use = "a table is drawn by `show`"]
pub struct Table<'a> {
    pub(crate) id: Id,
    pub(crate) columns: &'a [Column<'a>],
    pub(crate) rows: usize,
    pub(crate) editable: bool,
    pub(crate) stuck: usize,
    pub(crate) marks: Option<&'a dyn Fn(usize) -> Option<Mark>>,
    pub(crate) washed: Option<&'a dyn Fn(usize) -> bool>,
    pub(crate) check: Option<Check<'a>>,
    pub(crate) offers: Option<Offering<'a>>,
    pub(crate) empty: &'a str,
    /// What is read in the empty row at the end, where there is one.
    pub(crate) grows: Option<&'a str>,
    takes_out: bool,
    pub(crate) busy: bool,
}

impl std::fmt::Debug for Table<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Table")
            .field("rows", &self.rows)
            .field("columns", &self.columns.len())
            .field("editable", &self.editable)
            .finish_non_exhaustive()
    }
}

impl<'a> Table<'a> {
    /// A table of `rows` rows, told from others in the same place by `id`.
    pub fn new(id: impl egui::AsIdSalt, columns: &'a [Column<'a>], rows: usize) -> Self {
        Self {
            id: Id::new(id),
            columns,
            rows,
            editable: false,
            stuck: 0,
            marks: None,
            washed: None,
            check: None,
            offers: None,
            empty: "Nothing here",
            grows: None,
            takes_out: false,
            busy: false,
        }
    }

    /// Its cells can be typed into, all but the [locked](Cell::locked) ones.
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }

    /// The first `count` columns stay in view, until the person says otherwise.
    pub fn stuck(mut self, count: usize) -> Self {
        self.stuck = count;
        self
    }

    /// Whole rows carry a mark, whose shape stands at their left.
    pub fn marks(mut self, marks: &'a dyn Fn(usize) -> Option<Mark>) -> Self {
        self.marks = Some(marks);
        self
    }

    /// These rows stand out from the others: the color of their [mark](Self::marks) lies lightly
    /// on them, or the one of what is changed where they have none. For the few that matter most.
    pub fn washed(mut self, washed: &'a dyn Fn(usize) -> bool) -> Self {
        self.washed = Some(washed);
        self
    }

    /// Asked before a value is taken. A cell whose value isn't one stays open and says why.
    pub fn check(mut self, check: Check<'a>) -> Self {
        self.check = Some(check);
        self
    }

    /// What a person may mean by what they type in a cell: a [list](crate::offer) under it to take
    /// one from. Asked for the open cell alone, and again when its text is another. For a cell
    /// that is opened with what it holds it is asked with an empty text first, so that a person can
    /// choose among all there is without typing.
    pub fn offers(mut self, offers: Offering<'a>) -> Self {
        self.offers = Some(offers);
        self
    }

    /// What it says when it has no rows.
    pub fn empty(mut self, words: &'a str) -> Self {
        self.empty = words;
        self
    }

    /// Rows can be added to it: an empty one is at the end, where `hint` is read. What is typed in
    /// it is a value for the row after the last, and a block that is pasted goes on past it: rows
    /// that aren't there yet are asked about in [`check`](Self::check) and
    /// [`offers`](Self::offers) like the others, by the places they will have. Where what is typed
    /// for a new row is no value by itself, the first that is offered for it is the chosen one: a
    /// few letters and Enter add a row.
    pub fn grows(mut self, hint: &'a str) -> Self {
        (self.grows, self.editable) = (Some(hint), true);
        self.takes_out()
    }

    /// Its rows can be taken out: Delete on whole rows, or on what several are called, asks for
    /// that ([`Rows::Take`]) and empties no cell of theirs. A row is called what its first column
    /// says. One cell alone is emptied.
    pub fn takes_out(mut self) -> Self {
        self.takes_out = true;
        self
    }

    /// The program isn't done yet with what was done last, so its rows aren't what they will be:
    /// what is typed meanwhile waits for them.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// How many rows there are, without the empty one.
    pub(crate) fn own(&self) -> usize {
        self.rows - usize::from(self.grows.is_some())
    }
}
