//! Letters that the program's own typefaces don't have, borrowed from the system's: a name in
//! Korean is read as it was written, and a person who types in Japanese sees what they type,
//! without a typeface for every script in the program.
//!
//! Only a window on a desktop borrows. What is drawn without one is the same on every machine.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use egui::epaint::ClippedShape;
use egui::{Context, FontData, FontFamily, Shape};

/// How deep the system's folders of typefaces are looked through.
const DEEP: usize = 4;

/// The files of typefaces that have a letter, by the names they have on Windows, on a Mac and on
/// Linux: the one that reads best first.
fn files(c: char) -> &'static [&'static str] {
    match u32::from(c) {
        // Hangul.
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF => &[
            "malgun.ttf",
            "AppleSDGothicNeo.ttc",
            "NotoSansCJK-Regular.ttc",
            "NanumGothic.ttf",
        ],
        // Kana.
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF61..=0xFF9F => &[
            "YuGothM.ttc",
            "msgothic.ttc",
            "Hiragino Sans GB.ttc",
            "NotoSansCJK-Regular.ttc",
            "DroidSansFallbackFull.ttf",
        ],
        // Han, and the signs that are written with it.
        0x2E80..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFFEF
        | 0x2_0000..=0x3_FFFF => &[
            "msyh.ttc",
            "msjh.ttc",
            "simsun.ttc",
            "Hiragino Sans GB.ttc",
            "NotoSansCJK-Regular.ttc",
            "DroidSansFallbackFull.ttf",
        ],
        // Arrows, signs, and the small pictures people write with.
        0x2000..=0x2BFF | 0x1_F000..=0x1_FAFF => &[
            "seguisym.ttf",
            "Apple Symbols.ttf",
            "DejaVuSans.ttf",
            "NotoSansSymbols2-Regular.ttf",
        ],
        _ => &[
            "segoeui.ttf",
            "LeelawUI.ttf",
            "Nirmala.ttf",
            "Arial Unicode.ttf",
            "DejaVuSans.ttf",
            "NotoSans-Regular.ttf",
        ],
    }
}

/// What was borrowed so far, and from where more is.
#[derive(Debug)]
pub(crate) struct Lent {
    folders: Vec<PathBuf>,
    /// The files in them, once one was needed: by their names in small letters.
    there: Option<HashMap<OsString, PathBuf>>,
    /// The files that were asked for already.
    asked: HashSet<&'static str>,
    /// The letters that were looked up: they can be drawn, or nobody here has them.
    known: HashMap<FontFamily, HashSet<char>>,
}

impl Lent {
    /// From the folders where the system keeps its typefaces.
    pub fn by_the_system() -> Self {
        let own = |variable: &str, folder: &str| {
            Some(Path::new(&std::env::var_os(variable)?).join(folder))
        };
        let folders = if cfg!(windows) {
            vec![
                own("WINDIR", "Fonts"),
                own("LOCALAPPDATA", "Microsoft/Windows/Fonts"),
            ]
        } else if cfg!(target_os = "macos") {
            vec![
                Some("/System/Library/Fonts".into()),
                Some("/Library/Fonts".into()),
            ]
        } else {
            vec![
                Some("/usr/share/fonts".into()),
                Some("/usr/local/share/fonts".into()),
                own("HOME", ".local/share/fonts"),
            ]
        };
        Self::from(folders.into_iter().flatten().collect())
    }

    fn from(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            there: None,
            asked: HashSet::new(),
            known: HashMap::new(),
        }
    }

    /// Looks for letters in a frame that can't be drawn, and borrows a typeface for the first.
    /// Says whether it did: the next frame shows it, and is to be looked through again.
    pub fn look(&mut self, ctx: &Context, frame: &[ClippedShape]) -> bool {
        let mut new = Vec::new();
        for s in frame {
            self.unknown(&s.shape, &mut new);
        }
        for (family, c) in new {
            let has = ctx.fonts_mut(|f| f.fonts.font(&family).characters().contains_key(&c));
            if !has && self.borrow(ctx, c) {
                return true;
            }
            self.known.entry(family).or_default().insert(c);
        }
        false
    }

    /// The letters of a shape that weren't looked up yet. Every typeface has the ones of ASCII.
    fn unknown(&self, shape: &Shape, new: &mut Vec<(FontFamily, char)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| self.unknown(s, new)),
            Shape::Text(t) if !t.galley.job.text.is_ascii() => {
                let job = &t.galley.job;
                for section in &job.sections {
                    let family = &section.format.font_id.family;
                    let known = self.known.get(family);
                    let text = &job.text[section.byte_range.start.0..section.byte_range.end.0];
                    let new_ones = text
                        .chars()
                        .filter(|c| !c.is_ascii() && !known.is_some_and(|k| k.contains(c)));
                    new.extend(new_ones.map(|c| (family.clone(), c)));
                }
            }
            _ => {}
        }
    }

    /// Adds the next typeface that may have this letter behind the program's own.
    fn borrow(&mut self, ctx: &Context, c: char) -> bool {
        for name in files(c) {
            if !self.asked.insert(name) {
                continue;
            }
            let folders = &self.folders;
            let there = self.there.get_or_insert_with(|| {
                let mut there = HashMap::new();
                for folder in folders {
                    list(folder, DEEP, &mut there);
                }
                there
            });
            let Some(path) = there.get(&*OsString::from(name.to_lowercase())) else {
                continue;
            };
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    tracing::warn!(?path, %e, "a typeface of the system's can't be read");
                    continue;
                }
            };
            tracing::info!(?path, letter = %c, "a typeface is borrowed");
            // It is kept until the program ends, and egui would copy what it is given to own.
            let data = FontData::from_static(Vec::leak(bytes));
            let families = ctx.fonts(|f| {
                let families = f.definitions().families.keys();
                let last = |family: &FontFamily| InsertFontFamily {
                    family: family.clone(),
                    priority: FontPriority::Lowest,
                };
                families.map(last).collect()
            });
            ctx.add_font(FontInsert::new(name, data, families));
            return true;
        }
        false
    }
}

/// Lists the files in a folder and in the ones below it.
fn list(folder: &Path, deep: usize, there: &mut HashMap<OsString, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deep > 0 {
                list(&path, deep - 1, there);
            }
        } else {
            let name = entry.file_name().to_ascii_lowercase();
            there.entry(name).or_insert(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARTH: char = '\u{2641}';

    /// A folder like the system's, in which these files are all the same typeface: it has the
    /// signs of the planets, which the one of fixed width lacks, and no Korean.
    fn folder(name: &str, files: &[&str]) -> Result<(PathBuf, Lent), String> {
        let own = std::env::temp_dir().join(format!("lyceum-window-{name}-{}", std::process::id()));
        let deep = own.join("truetype");
        std::fs::create_dir_all(&deep).map_err(|e| e.to_string())?;
        for file in files {
            let bytes = include_bytes!("../../widgets/fonts/LiberationSans-Regular.ttf");
            std::fs::write(deep.join(file), bytes).map_err(|e| e.to_string())?;
        }
        let lent = Lent::from(vec![own.join("nowhere"), own.clone()]);
        Ok((own, lent))
    }

    /// Runs frames with this text until nothing is borrowed for it, and answers how often
    /// something was.
    fn show(ctx: &Context, lent: &mut Lent, text: &str) -> usize {
        for borrowed in 0..10 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.monospace(text);
            });
            let shapes = std::mem::take(&mut out.shapes);
            out.drop_without_applying_deltas();
            if !lent.look(ctx, &shapes) {
                return borrowed;
            }
        }
        panic!("typefaces are borrowed without an end");
    }

    #[test]
    fn a_letter_is_drawn_with_a_typeface_of_the_systems() -> Result<(), String> {
        let (own, mut lent) = folder("letter", &["SEGUISYM.TTF"])?;
        let ctx = Context::default();
        lyceum_widgets::theme::put_on(&ctx);
        assert_eq!(show(&ctx, &mut lent, "Marsh Boar \u{2013} 40"), 0);
        assert_eq!(show(&ctx, &mut lent, &format!("{EARTH} and \u{2643}")), 1);
        let has = |family: &FontFamily| {
            ctx.fonts_mut(|f| f.fonts.font(family).characters().contains_key(&EARTH))
        };
        assert!(has(&FontFamily::Monospace));
        assert_eq!(show(&ctx, &mut lent, &EARTH.to_string()), 0);
        std::fs::remove_dir_all(own).map_err(|e| e.to_string())
    }

    #[test]
    fn a_letter_that_no_typeface_here_has_is_looked_for_once() -> Result<(), String> {
        let (own, mut lent) = folder("nobody", &["malgun.ttf"])?;
        let ctx = Context::default();
        lyceum_widgets::theme::put_on(&ctx);
        assert_eq!(show(&ctx, &mut lent, "\u{AC00}"), 1);
        std::fs::remove_dir_all(own).map_err(|e| e.to_string())?;
        for text in ["\u{AC00}", "\u{AC01}", "\u{3042}", "\u{4E00}", "\u{0E01}"] {
            assert_eq!(show(&ctx, &mut lent, text), 0, "{text}");
        }
        Ok(())
    }
}
