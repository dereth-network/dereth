//! What the keys mean to a table: while its cursor walks, and while a cell is open.

use egui::{Event, Key, Modifiers};

use super::picked::Step;

/// What a key asks of a table whose cells are all closed.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    /// The cursor goes, or the block grows.
    Go(Step, bool),
    /// A view's height of rows down, or up; or the block grows by as much.
    Page(bool, bool),
    /// On to the next column, or back.
    Along(bool),
    /// Chooses everything.
    All,
    /// Chooses whole rows.
    WholeRows,
    /// Chooses whole columns.
    WholeColumns,
    /// Opens the cell with what it holds, all of it chosen or not.
    Open(bool),
    /// Opens the cell for what is typed, which the event holds.
    Type,
    /// Empties the chosen cells.
    Empty,
    /// Empties the cell and opens it.
    EmptyAndOpen,
    /// Fills the block down from its first row.
    Fill,
    /// Copies the chosen cells, with the columns' titles or without.
    Copy(bool),
    /// Copies and empties.
    Cut,
    /// Puts a copied block in.
    Paste(String),
    /// Moves the chosen rows down, or up.
    Move(bool),
    /// Lets go: of the block, then of the keyboard.
    LetGo,
}

/// How typing into an open cell ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// The value is taken and the cursor goes down (or to the right), or back.
    Next {
        /// Down, or to the right.
        down: bool,
        /// The other way.
        back: bool,
    },
    /// The value is taken and the cursor steps away.
    Step(Step),
    /// The value is taken and a view's height passed, down or up.
    Page(bool),
    /// The value goes into every chosen cell.
    Everywhere,
    /// The value is taken and the cursor stays.
    Here,
    /// The value is let go of.
    LetGo,
}

/// What `event` asks of the table, if it is the table's; `grows`: its rows can be moved.
pub(super) fn act(event: &Event, editable: bool, grows: bool) -> Option<Act> {
    let (key, m) = match event {
        Event::Copy => return Some(Act::Copy(false)),
        Event::Cut if editable => return Some(Act::Cut),
        Event::Paste(text) if editable => return Some(Act::Paste(text.clone())),
        // A space alone opens no cell: with Shift or Ctrl it chooses rows and columns.
        Event::Text(text) if editable && !text.trim().is_empty() => return Some(Act::Type),
        Event::Ime(egui::ImeEvent::Preedit { text, .. } | egui::ImeEvent::Commit(text))
            if editable && !text.is_empty() =>
        {
            return Some(Act::Type)
        }
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => (*key, *modifiers),
        _ => return None,
    };
    let ctrl = m.command || m.ctrl;
    if m.alt {
        return match key {
            Key::ArrowUp | Key::ArrowDown if grows && !ctrl && !m.shift => {
                Some(Act::Move(key == Key::ArrowDown))
            }
            _ => None,
        };
    }
    Some(match key {
        Key::ArrowUp if ctrl => Act::Go(Step::RowEnd(false), m.shift),
        Key::ArrowDown if ctrl => Act::Go(Step::RowEnd(true), m.shift),
        Key::ArrowLeft if ctrl => Act::Go(Step::ColumnEnd(false), m.shift),
        Key::ArrowRight if ctrl => Act::Go(Step::ColumnEnd(true), m.shift),
        Key::ArrowUp => Act::Go(Step::Rows(-1), m.shift),
        Key::ArrowDown => Act::Go(Step::Rows(1), m.shift),
        Key::ArrowLeft => Act::Go(Step::Columns(-1), m.shift),
        Key::ArrowRight => Act::Go(Step::Columns(1), m.shift),
        Key::PageUp if !ctrl => Act::Page(false, m.shift),
        Key::PageDown if !ctrl => Act::Page(true, m.shift),
        Key::Home if ctrl => Act::Go(Step::Corner(false), m.shift),
        Key::End if ctrl => Act::Go(Step::Corner(true), m.shift),
        Key::Home => Act::Go(Step::ColumnEnd(false), m.shift),
        Key::End => Act::Go(Step::ColumnEnd(true), m.shift),
        // In a table that is only read, Tab leads on to the next thing in the window.
        Key::Tab if editable && !ctrl => Act::Along(m.shift),
        Key::Enter if m.is_none() => Act::Open(true),
        Key::F2 if editable && m.is_none() => Act::Open(false),
        Key::Delete if editable && m.is_none() => Act::Empty,
        Key::Backspace if editable && m.is_none() => Act::EmptyAndOpen,
        Key::D if editable && ctrl && !m.shift => Act::Fill,
        Key::C if ctrl && m.shift => Act::Copy(true),
        Key::A if ctrl && !m.shift => Act::All,
        Key::Space if ctrl => Act::WholeColumns,
        Key::Space if m.shift => Act::WholeRows,
        Key::Escape if m.is_none() => Act::LetGo,
        _ => return None,
    })
}

/// How `event` ends the typing, if it does. `over` is typing that took the cell's place, where the
/// arrows to the sides lead away; in a cell that was opened they walk in its text.
pub(super) fn end(event: &Event, over: bool) -> Option<End> {
    let Event::Key {
        key,
        pressed: true,
        modifiers: m,
        ..
    } = event
    else {
        return None;
    };
    let plain = m.is_none();
    Some(match key {
        Key::Enter if m.command || m.ctrl => End::Everywhere,
        Key::Enter => End::Next {
            down: true,
            back: m.shift,
        },
        Key::Tab if plain || m.matches_exact(Modifiers::SHIFT) => End::Next {
            down: false,
            back: m.shift,
        },
        Key::ArrowUp if plain => End::Step(Step::Rows(-1)),
        Key::ArrowDown if plain => End::Step(Step::Rows(1)),
        Key::ArrowLeft if plain && over => End::Step(Step::Columns(-1)),
        Key::ArrowRight if plain && over => End::Step(Step::Columns(1)),
        Key::PageUp if plain => End::Page(false),
        Key::PageDown if plain => End::Page(true),
        Key::Escape => End::LetGo,
        _ => return None,
    })
}
