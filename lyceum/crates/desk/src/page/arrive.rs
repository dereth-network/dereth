//! Opening what someone sent: a change to look through, or the answer to one of the person's own.
//! The file is dropped on the window, chosen among those that are where such files mostly are, or
//! named.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{vec2, Label, RichText, Ui};
use lyceum_annals::parcel::prose;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Icon;
use lyceum_window::Browse;

use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::paths;

/// So many files are shown, the newest first.
const MOST: usize = 200;

/// The page a file is opened from.
#[derive(Debug, Default)]
pub(crate) struct Arriving {
    found: Slot<Vec<PathBuf>, Vec<Arrival>>,
    list: ListState,
    form: FormState,
}

/// A file that is called as those of changes and of answers are.
#[derive(Clone, Debug)]
pub struct Arrival {
    pub path: PathBuf,
    /// What it is called, with nothing in it that isn't seen: a stranger gave it the name.
    pub name: String,
    /// The folder it is in.
    pub folder: String,
    /// It is an answer to a change, not one.
    pub answers: bool,
}

/// The files in `folders` that someone may have sent, the newest first.
#[must_use]
pub fn arrivals(folders: &[PathBuf]) -> Vec<Arrival> {
    let of = |folder: &PathBuf| {
        let there = std::fs::read_dir(folder).into_iter().flatten().flatten();
        there.filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is = |end: &str| {
                // A browser numbers a second one: `name.world-change (1).zip`.
                name.ends_with(".zip") && name.contains(end)
            };
            let answers = is(".world-answer");
            if !answers && !is(".world-change") {
                return None;
            }
            let changed = e.metadata().and_then(|m| m.modified());
            let found = Arrival {
                path: e.path(),
                name: prose(&name).replace('\n', " "),
                folder: e
                    .path()
                    .parent()
                    .map(Path::display)
                    .map_or_else(String::new, |p| p.to_string()),
                answers,
            };
            Some((changed.unwrap_or(SystemTime::UNIX_EPOCH), found))
        })
    };
    let mut all: Vec<(SystemTime, Arrival)> = folders.iter().flat_map(of).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    all.into_iter().map(|f| f.1).take(MOST).collect()
}

/// The file a person means by `text`: as it is copied from a folder it has quotes around it.
fn path(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text.trim().trim_matches('"'));
    if path.is_file() {
        Ok(path)
    } else {
        Err("file not found".to_owned())
    }
}

impl Arriving {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        let rect = ui.max_rect();
        let mut top = draw::area(ui, rect.shrink2(vec2(PAD + 4.0, 10.0)));
        top.spacing_mut().item_spacing.y = 6.0;
        let title = "Open Change File or Review";
        draw::say(&mut top, title, theme::title(), look.text);
        let words = "Open changes that someone sent you to review, or a review of your own \
                     changes. Drop the file anywhere on this window, or browse for it. \
                     Your own changes aren't affected, and nothing in the file is run.";
        let words = RichText::new(words).font(theme::text()).color(look.weak);
        top.add(Label::new(words).wrap().selectable(false));
        let form = &mut self.form;
        form.about("a file that was sent");
        (form.names, form.from) = (60.0, 0.0);
        let field = Field::new("file", "File")
            .hint("Path of the file")
            .nothing("File path");
        let one = Browse {
            title: title.to_owned(),
            ..Browse::default()
        };
        for path in paths::asked(&mut top, now, form, (field, ""), one, path) {
            now.wish(Wish::File(path));
        }
        let (_, rest) = draw::cut(rect, top.min_rect().height() + 18.0);
        let folders = now.looks.to_vec();
        let of = folders.clone();
        (self.found).want(now.jobs, &of, move || arrivals(&folders));
        let Some(all) = self.found.get() else { return };
        let mut below = draw::area(ui, rest);
        let empty = "No change files or reviews found";
        let answer = List::new("files that were sent", all.len())
            .two_lines()
            .icons()
            .empty(if now.looks.is_empty() { "" } else { empty })
            .show(&mut below, &mut self.list, |i| {
                let f = &all[i];
                let icon = if f.answers { Icon::Back } else { Icon::Ring };
                let note = if f.answers { "review" } else { "changes" };
                Entry::new(f.name.as_str())
                    .second(f.folder.as_str())
                    .icon(icon)
                    .note(note)
            });
        now.hands.first(answer.response.id);
        if let Some(f) = answer.opened.and_then(|i| all.get(i)) {
            now.wish(Wish::File(f.path.clone()));
        }
    }
}
