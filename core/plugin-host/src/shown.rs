//! What a plugin wrote that the host's own dialog, panel and lines show (its name, a file
//! request's prompt, the lines it prints): put on one line, rid of control and direction
//! characters, and cut to a length, so a plugin's words can neither break their lines nor push the
//! buttons off the screen.

/// The most characters of a plugin's name shown.
pub const NAME: usize = 48;
/// The most characters of a file request's prompt shown.
pub const PROMPT: usize = 200;
/// The most characters of a line a plugin printed, or of its error, shown.
pub const LINE: usize = 200;

/// The colour a plugin's words are shown in inside the plugin panel, apart from the host's own
/// lines.
pub const PLUGIN_COLOUR: i64 = 0x00C8_B4F0;

/// Whether `c` may stand in a line the host shows: not a control character, a line or
/// paragraph separator, or a mark that turns the direction text runs in.
fn plain(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// Whether `c` is a mark nothing is drawn for (a zero-width space or joiner, a soft hyphen, a tag):
/// taken out of what is shown, so it can't hide in a plugin's words or split them.
fn unseen(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}' | '\u{034F}' | '\u{0600}'..='\u{0605}' | '\u{061C}' | '\u{06DD}' | '\u{070F}'
            | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2065}' | '\u{206A}'..='\u{206F}'
            | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}' | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// `text` as the host's dialog and panel show it: line breaks, control characters and the characters
/// that turn the direction text runs in made spaces, the unseen ones taken out, runs of spaces one,
/// trimmed, and at most
/// `max` characters, the last an ellipsis where it was cut.
#[must_use]
pub fn bounded(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars().filter(|&c| !unseen(c)) {
        if plain(c) && !c.is_whitespace() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        } else {
            space = true;
        }
    }
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect();
        out.push('\u{2026}');
    }
    out
}

/// A line a plugin printed as the chat shows it: each control, line-breaking or direction
/// character a space, the unseen ones taken out, its own spacing otherwise kept (an indented line
/// stays indented), its end trimmed, and at most `max` characters, the last an ellipsis where it was cut.
#[must_use]
pub fn one_line(text: &str, max: usize) -> String {
    let spaced: String = text
        .chars()
        .filter(|&c| !unseen(c))
        .map(|c| if plain(c) { c } else { ' ' })
        .collect();
    let mut out = spaced.trim_end().to_owned();
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect();
        out.push('\u{2026}');
    }
    out
}

/// A plugin's own words as the plugin panel shows them, apart from the host's: [`bounded`] to
/// `max`, its double quotes made single, between double quotes.
#[must_use]
pub fn quoted(text: &str, max: usize) -> String {
    format!("\"{}\"", bounded(text, max).replace('"', "'"))
}

/// A plugin's own words as a cell of a list in the plugin panel: [`quoted`], in
/// [`PLUGIN_COLOUR`].
#[must_use]
pub fn plugin_cell(text: &str, max: usize) -> dereth_plugin_api::Value {
    dereth_plugin_api::Value::map()
        .with("text", quoted(text, max))
        .with("color", PLUGIN_COLOUR)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the plugin host's own dialog and panel)
    use super::*;

    /// A plugin's words are shown on one line, without control or direction characters, and cut
    /// to their length.
    #[test]
    fn a_plugins_words_are_one_plain_line_cut_to_their_length() {
        assert_eq!(bounded("  Loot\nnow\r\n\tplease ", 48), "Loot now please");
        assert_eq!(bounded("ab\u{202E}cd\u{0007}e", 48), "ab cd e");
        assert_eq!(bounded("\u{200B}Ta\u{200D}n\u{00AD}k\u{FEFF}", 48), "Tank");
        assert_eq!(
            bounded("\u{200B}\u{2060}\u{E0041}", 48),
            "",
            "nothing to see"
        );
        let long = "x".repeat(500);
        let cut = bounded(&long, PROMPT);
        assert_eq!(cut.chars().count(), PROMPT);
        assert!(cut.ends_with('\u{2026}'));
        assert_eq!(bounded("short", NAME), "short");
    }

    /// A line a plugin printed keeps its own spacing on one line, without control or direction
    /// characters, cut to its length.
    #[test]
    fn a_printed_line_keeps_its_spacing_on_one_line() {
        assert_eq!(one_line("  Head:\tHelm\nnext  ", LINE), "  Head: Helm next");
        assert_eq!(one_line("ab\u{202E}cd", LINE), "ab cd");
        let cut = one_line(&"x".repeat(500), LINE);
        assert_eq!(cut.chars().count(), LINE);
        assert!(cut.ends_with('\u{2026}'));
    }
}
