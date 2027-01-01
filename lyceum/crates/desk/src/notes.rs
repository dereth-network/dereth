//! The notes a world has of a month: what it was about, and where to read more. They are written
//! for whoever keeps the world's files, with a few of Markdown's marks; what is read here is the
//! words and where they lead.

use std::path::Path;

use lyceum_annals::Phrase;

/// The file a month's notes are in, in its folder.
const FILE: &str = "NOTES.md";
/// The longest notes that are read: what is longer is something else.
const MOST: u64 = 1 << 18;

/// A paragraph, or a line of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Block {
    pub how: How,
    pub words: Vec<Phrase>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum How {
    #[default]
    Plain,
    Title,
    /// One of a list.
    Each,
    /// As it was written: a command, a table.
    Kept,
}

/// The notes in the folder of a month, without the line that only says its name; nothing where it
/// has none.
pub(crate) fn of(folder: &Path) -> Vec<Block> {
    let file = folder.join(FILE);
    let small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MOST);
    let text = small.then(|| std::fs::read_to_string(&file).ok()).flatten();
    let mut all = read(&text.unwrap_or_default());
    if all.first().is_some_and(|b| b.how == How::Title) {
        all.remove(0);
    }
    all
}

/// What `text` says.
fn read(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut open: Option<(How, String)> = None;
    let mut kept = false;
    let mut end = |open: &mut Option<(How, String)>| {
        if let Some((how, text)) = open.take() {
            let words = match how {
                How::Kept => vec![Phrase::plain(text)],
                _ => words(&text),
            };
            out.push(Block { how, words });
        }
    };
    for line in text.lines() {
        let said = line.trim();
        if said.starts_with("```") {
            end(&mut open);
            kept = !kept;
            open = kept.then(|| (How::Kept, String::new()));
            continue;
        }
        if kept {
            if let Some((_, text)) = &mut open {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(line);
            }
            continue;
        }
        let titled = said.trim_start_matches('#');
        let each = said.strip_prefix("- ").or_else(|| said.strip_prefix("* "));
        if said.is_empty() {
            end(&mut open);
        } else if titled.len() < said.len() && titled.starts_with(' ') {
            end(&mut open);
            open = Some((How::Title, titled.trim().to_owned()));
            end(&mut open);
        } else if let Some(one) = each {
            end(&mut open);
            open = Some((How::Each, one.trim().to_owned()));
        } else if let Some((_, text)) = &mut open {
            text.push(' ');
            text.push_str(said);
        } else {
            open = Some((How::Plain, said.to_owned()));
        }
    }
    end(&mut open);
    out.retain(|b| b.words.iter().any(|w| !w.text.is_empty()));
    out
}

/// The words of `text`, and those that lead somewhere: `[words](page)`.
fn words(text: &str) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = Vec::new();
    let mut say = |text: &str, to: Option<&str>| {
        let text = text.replace("**", "").replace('`', "");
        if !text.is_empty() {
            let to = to.map(str::to_owned);
            out.push(Phrase { text, to });
        }
    };
    let mut rest = text;
    while let Some((before, more)) = rest.split_once('[') {
        let leads = more.split_once("](").and_then(|(said, more)| {
            let (to, after) = address(more).or_else(|| more.split_once(')'))?;
            (!said.contains('[')).then_some((said, to, after))
        });
        let Some((said, to, after)) = leads else {
            say(&rest[..=before.len()], None);
            rest = more;
            continue;
        };
        say(before, None);
        say(said, to.starts_with("https://").then_some(to));
        rest = after;
    }
    say(rest, None);
    out
}

/// The address a link's text begins with, and what comes after the bracket that ends it: an address
/// may have brackets of its own.
fn address(text: &str) -> Option<(&str, &str)> {
    let mut open = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' => open += 1,
            ')' if open == 0 => return Some((&text[..at], &text[at + 1..])),
            ')' => open -= 1,
            c if c.is_whitespace() => return None,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Phrase {
        Phrase::plain(text)
    }

    #[test]
    fn notes_are_read_as_words_and_where_they_lead() {
        let text = "# A Month\n\nIt went live on a **Tuesday**.\nNew: `a sword` [and [more].\n\n\
                    ## Where to read\n- [The page](https://a.example/It_(b)) of it,\n  and on\n\
                    - [a file](notes.txt)\n```text\nrun it\n  now\n```\nafter\n";
        let all = read(text);
        let says = |how, words: Vec<Phrase>| Block { how, words };
        let page = Phrase {
            text: "The page".to_owned(),
            to: Some("https://a.example/It_(b)".to_owned()),
        };
        assert_eq!(
            all,
            [
                says(How::Title, vec![plain("A Month")]),
                says(
                    How::Plain,
                    vec![
                        plain("It went live on a Tuesday. New: a sword ["),
                        plain("and ["),
                        plain("more].")
                    ]
                ),
                says(How::Title, vec![plain("Where to read")]),
                says(How::Each, vec![page, plain(" of it, and on")]),
                // Only a page of the web is somewhere to go.
                says(How::Each, vec![plain("a file")]),
                says(How::Kept, vec![plain("run it\n  now")]),
                says(How::Plain, vec![plain("after")]),
            ]
        );
        assert!(read("").is_empty() && read("```\nopen").len() == 1);
    }
}
