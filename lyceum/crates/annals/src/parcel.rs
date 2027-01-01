//! A file people send each other: texts and pictures in a zip, with nothing in it of the machine it was made on.
//!
//! It comes from strangers, so it is read as data and at limits: how large it is, packed and
//! unpacked, how much there is in it, and what its texts may hold ([`line()`], [`prose`]). Nothing of
//! it names a file here, and nothing is unpacked but what is asked for by its name, into memory.

use std::io::{Cursor, Read as _, Write as _};

/// A packed file larger than this isn't read, nor a text of more than [`WHOLE`], packed or not.
pub(crate) const PACKED: usize = 8 << 20;
const WHOLE: usize = 64 << 20;

const LARGE: &str = "it's too large to be a change file";

/// Nor one with more than so many signs that part one thing from the next: what a text costs to
/// read is counted by them, not by its letters. Ten thousand things changed have a million and a
/// half.
const MARKS: usize = 8 << 20;

/// The bytes of the file at `path`, whoever it is from.
///
/// # Errors
/// One that can't be read, or is larger than anything people send each other.
pub fn bytes(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let said = |e: std::io::Error| e.to_string();
    let file = std::fs::File::open(path).map_err(said)?;
    let mut out = Vec::new();
    // One that grows meanwhile, or says nothing of its size, is read no further than that.
    let most = WHOLE as u64 + 1;
    file.take(most).read_to_end(&mut out).map_err(said)?;
    if out.len() > largest(&out) {
        return Err(LARGE.to_owned());
    }
    Ok(out)
}

/// How long a file that begins as `bytes` may be.
fn largest(bytes: &[u8]) -> usize {
    if is_zip(bytes) {
        PACKED
    } else {
        WHOLE
    }
}

/// The file that holds `texts` and `files`, each by its name.
///
/// # Errors
/// So much that [`unpack`] and [`unpack_files`] wouldn't read it.
pub(crate) fn pack<'a>(
    texts: &[(&str, &str)],
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<u8>, String> {
    let said = |e: zip::result::ZipError| e.to_string();
    let large = || {
        let most = PACKED >> 20;
        format!(
            "it's too large for one file, which can have {most} MB. Send fewer changes at a time."
        )
    };
    if texts.iter().any(|(_, t)| is_large(t.as_bytes())) {
        return Err(large());
    }
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // Nothing of the machine it was made on is in it, the hour neither.
    let plain = zip::write::SimpleFileOptions::default()
        .last_modified_time(zip::DateTime::default())
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in texts {
        z.start_file(*name, plain).map_err(said)?;
        z.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let mut room = WHOLE;
    for (name, bytes) in files {
        room = room.checked_sub(bytes.len()).ok_or_else(large)?;
        z.start_file(name, plain).map_err(said)?;
        z.write_all(bytes).map_err(|e| e.to_string())?;
    }
    let file = z.finish().map_err(said)?.into_inner();
    if file.len() > PACKED {
        return Err(large());
    }
    Ok(file)
}

fn is_large(text: &[u8]) -> bool {
    let marks = || {
        let mark = |b: &&u8| matches!(b, b',' | b'=' | b'.' | b'"' | b'\'' | b'#' | b'\n');
        let open = |b: &&u8| matches!(b, b'[' | b']' | b'{' | b'}');
        text.iter().filter(|b| mark(b) || open(b)).count()
    };
    text.len() > WHOLE || marks() > MARKS
}

/// Whether the file `bytes` is a zip.
pub(crate) fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK")
}

/// Whether a text called `name` is in the zip `bytes`.
pub(crate) fn has(bytes: &[u8], name: &str) -> bool {
    let z = (bytes.len() <= PACKED).then(|| zip::ZipArchive::new(Cursor::new(bytes)));
    z.is_some_and(|z| z.is_ok_and(|z| z.index_for_name(name).is_some()))
}

/// The text called `name` in the file `bytes`, or all of a file that is no zip.
///
/// # Errors
/// A file that has no such text, is damaged, or is past the limits.
pub(crate) fn unpack(bytes: &[u8], name: &str) -> Result<String, String> {
    if bytes.len() > largest(bytes) {
        return Err(LARGE.to_owned());
    }
    let mut text = Vec::new();
    if is_zip(bytes) {
        let said = |e: zip::result::ZipError| format!("it isn't a valid zip file: {e}");
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(said)?;
        let f = z
            .by_name(name)
            .map_err(|_| format!("{name} is missing from it"))?;
        // How large it says it is, is only what it says.
        f.take(WHOLE as u64 + 1)
            .read_to_end(&mut text)
            .map_err(|e| format!("it's damaged: {e}"))?;
    } else {
        text.extend_from_slice(bytes);
    }
    if is_large(&text) {
        return Err(LARGE.to_owned());
    }
    String::from_utf8(text).map_err(|_| "it isn't a text file".to_owned())
}

/// The files called `names` in the file `bytes`, in their order.
///
/// # Errors
/// A file that hasn't one of them, is damaged, or is past the limits, all of them together.
pub(crate) fn unpack_files(bytes: &[u8], names: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() > PACKED {
        return Err(LARGE.to_owned());
    }
    let said = |e: zip::result::ZipError| format!("it isn't a valid zip file: {e}");
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(said)?;
    let mut room = WHOLE;
    let mut out = Vec::new();
    for name in names {
        let f = z
            .by_name(name)
            .map_err(|_| format!("{name} is missing from it"))?;
        let mut file = Vec::new();
        f.take(room as u64 + 1)
            .read_to_end(&mut file)
            .map_err(|e| format!("it's damaged: {e}"))?;
        room = room
            .checked_sub(file.len())
            .ok_or_else(|| LARGE.to_owned())?;
        out.push(file);
    }
    Ok(out)
}

/// The table `text` is.
///
/// # Errors
/// Text that isn't one, as a sentence with its line.
pub(crate) fn table(text: &str) -> Result<toml::Table, String> {
    text.parse().map_err(|e: toml::de::Error| {
        let before = e.span().and_then(|s| text.get(..s.start));
        let line = before.map_or(1, |t| t.matches('\n').count() + 1);
        let why = e.message().lines().next().unwrap_or_default();
        format!("line {line} is invalid: {}", self::line(why))
    })
}

/// Whether `c` isn't seen, or changes how what is around it is: the marks that turn the order of
/// letters round, those of no width, and whatever steers a terminal.
pub(crate) const fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// `text` on one line, with nothing in it that isn't seen.
#[must_use]
pub(crate) fn line(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || is_hidden(c) && !is_within(c));
    let words = words.map(|w| w.chars().filter(|c| !is_hidden(*c)).collect::<String>());
    let words: Vec<String> = words.filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// `text` with its lines, and with nothing else in it that isn't seen.
#[must_use]
pub fn prose(text: &str) -> String {
    let seen = |c: &char| matches!(c, '\n' | '\t') || !is_hidden(*c);
    let text = text.replace("\r\n", "\n");
    let text = text.replace(['\u{2028}', '\u{2029}', '\r'], "\n");
    text.chars().filter(seen).collect()
}

/// Whether a word goes on after `c`: it has no width.
const fn is_within(c: char) -> bool {
    !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_told_without_what_nobody_sees() {
        let text = "  The bow\u{202e} of\r\n\u{1b}[31mfire\u{200b}works\u{2028}\u{feff}";
        assert_eq!(line(text), "The bow of [31mfireworks");
        assert_eq!(prose(text), "  The bow of\n[31mfireworks\n");
        assert_eq!(line("\u{202e}\n "), "");
        assert_eq!(line("Ægir's «Bogen» 弓"), "Ægir's «Bogen» 弓");
    }

    #[test]
    fn a_text_that_doesnt_read_is_said_with_its_line() {
        assert_eq!(table("a = 1\n").unwrap().len(), 1);
        let why = table("a = 1\nb = \n").unwrap_err();
        assert!(why.starts_with("line 2 is invalid: "), "{why}");
        assert!(!why.contains('\n'));
    }

    #[test]
    fn a_text_nested_without_end_is_refused_and_not_followed() {
        let deep = |a: &str, b: &str| a.repeat(200_000) + b;
        for text in [
            deep("[", ""),
            format!("a = {}", deep("[", "")),
            format!("a = {}", deep("{ a = ", "")),
            deep("a.", "a = 1"),
            format!("[{}]\nb = 1", deep("a.", "a")),
            format!("[[{}]]\nb = 1", deep("a.", "a")),
        ] {
            assert!(table(&text).is_err());
        }
    }

    #[test]
    fn a_file_is_read_no_further_than_its_limits() {
        // It says it is small, and unpacks to gigabytes: a megabyte of nothing, a thousand times.
        let many = "a".repeat(WHOLE + 1);
        assert!(pack(&[("a", &many)], []).unwrap_err().contains("too large"));
        let marks = ",".repeat(MARKS + 1);
        assert!(pack(&[("a", &marks)], [])
            .unwrap_err()
            .contains("too large"));
        for text in [many, marks] {
            let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
            z.start_file("a", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(text.as_bytes()).unwrap();
            let file = z.finish().unwrap().into_inner();
            assert!(file.len() < PACKED);
            assert!(unpack(&file, "a").unwrap_err().contains("too large"));
        }
        // A name is one to look up, never a place to write to.
        let file = pack(&[("../../a", "x"), ("a", "y")], []).unwrap();
        assert_eq!(unpack(&file, "a").as_deref(), Ok("y"));
        assert!(unpack(&file, "b").unwrap_err().contains("b is missing"));
        // Cut short, and with a letter of it another one.
        assert!(unpack(&file[..file.len() / 2], "a").is_err());
        let mut torn = pack(&[("a", &"some words ".repeat(50))], []).unwrap();
        torn[40] ^= 0x55;
        assert!(unpack(&torn, "a").is_err());
    }
}
