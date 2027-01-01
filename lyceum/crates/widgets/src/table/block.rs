//! A block of cells as text: how spreadsheets put one on the clipboard, and read one from it.
//!
//! Cells are parted by tabs and rows by line ends. A cell that holds either, or begins with a
//! quote, stands in quotes with its own quotes doubled.

use std::fmt::Write as _;

/// The cells of a copied block, row by row. A line end after the last row adds none, and the
/// spaces around a value (a web page leaves them) are not part of it.
#[must_use]
pub fn read(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut rest = text;
    loop {
        let (cell, after) = cell(rest);
        row.push(
            cell.trim_matches(|c: char| c.is_whitespace() || c == '\u{a0}')
                .to_owned(),
        );
        let mut next = after.chars();
        match next.next() {
            Some('\t') => rest = next.as_str(),
            Some(end) => {
                rows.push(std::mem::take(&mut row));
                rest = next.as_str();
                if end == '\r' {
                    rest = rest.strip_prefix('\n').unwrap_or(rest);
                }
                if rest.is_empty() {
                    break;
                }
            }
            None => {
                rows.push(row);
                break;
            }
        }
    }
    rows
}

/// The first cell of `text`, and what follows it: a tab, a line end or nothing.
fn cell(text: &str) -> (String, &str) {
    if let Some(quoted) = text.strip_prefix('"') {
        let mut out = String::new();
        let mut rest = quoted;
        while let Some(end) = rest.find('"') {
            out.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            if let Some(more) = rest.strip_prefix('"') {
                out.push('"');
                rest = more;
            } else if rest.is_empty() || rest.starts_with(['\t', '\n', '\r']) {
                return (out, rest);
            } else {
                break;
            }
        }
        // The quote was only a letter of the text.
    }
    let end = text.find(['\t', '\n', '\r']).unwrap_or(text.len());
    (text[..end].to_owned(), &text[end..])
}

/// Writes blocks of cells as text.
#[derive(Debug, Default)]
pub struct Writer {
    text: String,
    begun: bool,
}

impl Writer {
    /// The next cell of the row.
    pub fn cell(&mut self, value: &str) {
        if self.begun {
            self.text.push('\t');
        }
        self.begun = true;
        if value.starts_with('"') || value.contains(['\t', '\n', '\r']) {
            let _ = write!(self.text, "\"{}\"", value.replace('"', "\"\""));
        } else {
            self.text.push_str(value);
        }
    }

    /// The row is complete.
    pub fn end_row(&mut self) {
        self.text.push_str("\r\n");
        self.begun = false;
    }

    /// What goes on the clipboard: no line end after the last row, so that a single value stays
    /// one.
    #[must_use]
    pub fn finish(mut self) -> String {
        if self.text.ends_with("\r\n") {
            self.text.truncate(self.text.len() - 2);
        }
        self.text
    }
}
