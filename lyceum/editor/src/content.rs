//! What Edit Content does in the place of the editor's own forms, on a world repository with land of
//! its own and on a world that starts from a month of another: the forms it covers are hidden unless
//! the person has them shown, which only the first can, and what led to them opens Edit Content at
//! that thing ([`crate::beside`]). It writes into the same world, so what it changed is noticed
//! here when the person comes back to this window, and the world is read again when they say so. The
//! rows of a world that starts from a month are read again by themselves ([`crate::follow`]).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::UNIX_EPOCH;

use dereth_pack::turns;
use lyceum_desk::At;
use lyceum_foundry::edit::Weenie;
use lyceum_foundry::standing::{stamps, Stamps, Standing};

use super::rows_edit::Removable;
use super::{EditorApp, Selection, UiAction};
use crate::beside;
use crate::catalog::{Reader, Reading};
use crate::docks;
use crate::follow::Follow;
use crate::mistake::{self, Mistake};

/// The settings' file that says whether the content forms are shown.
const FILE_NAME: &str = "content-tools.toml";

/// What the editor keeps of the content of a world Edit Content opens.
#[derive(Debug, Default)]
pub struct Content {
    /// The world is one that Edit Content opens too: a repository on land of its own, or a world
    /// that starts from a month of another.
    pub elsewhere: bool,
    /// It is a world that starts from a month of another, whose content is only Edit Content's.
    pub begun: bool,
    /// The forms Edit Content covers are shown here as well.
    pub shown: bool,
    /// Where that is kept; a run without settings has none.
    file: Option<PathBuf>,
    /// The folder Edit Content keeps what it downloads in, when it was named.
    pub keep: Option<PathBuf>,
    /// Where Edit Content is asked.
    pub meets: PathBuf,
    /// The Edit Content that was started from here last.
    started: Option<std::process::Child>,
    /// What reads the rows again when another program saves some, and the files of the rows as they
    /// were when they were first read.
    reader: Option<(Reader, Stamps)>,
    /// Who looks for that.
    follow: Option<Follow<Reading>>,
    /// What was wrong in them when they were read last, and why they didn't read, if they didn't.
    pub mistakes: Vec<Mistake>,
    pub unread: Option<String>,
    /// It is that a database has to be downloaded first, which Edit Content does.
    pub to_get: bool,
    /// The world's files as they were last read or saved here, without the rows that are read
    /// again anyway.
    stood: Option<u64>,
    /// They are being looked at.
    looks: Option<Receiver<u64>>,
    /// They were changed by another program since; what they are now.
    pub changed: Option<u64>,
    /// The world is to be read again: the window closes for it.
    pub again: bool,
    /// Edit Content's buttons, at the top and in the Definition pane, and those of the notice that
    /// the world was changed.
    pub top_button: Option<egui::Rect>,
    pub definition_button: Option<egui::Rect>,
    pub notice_rects: Vec<egui::Rect>,
    /// The notice that something is wrong in a file.
    pub mistake_rect: Option<egui::Rect>,
}

impl Content {
    /// What there is of it for the world whose file is `world`, by a person whose settings are in
    /// `settings`.
    #[must_use]
    pub fn of(world: &Path, settings: Option<&Path>) -> Self {
        let repository = lyceum_foundry::repo_world::is_repository(world);
        let text = std::fs::read_to_string(world).unwrap_or_default();
        let begun = repository && dereth_pack::begun::from_of(&text).is_some();
        let elsewhere = begun || (repository && dereth_pack::land::is_own(world));
        let file = settings.map(|s| s.join(FILE_NAME));
        let shown = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
            .and_then(|t| t.get("show")?.as_bool());
        Self {
            elsewhere,
            begun,
            shown: shown.unwrap_or_default(),
            file,
            meets: beside::folder(world),
            stood: repository.then(|| stamp(world, begun)),
            ..Self::default()
        }
    }

    /// The same, where Edit Content keeps what it downloads in `keep`.
    #[must_use]
    pub fn keeping(self, keep: Option<PathBuf>) -> Self {
        Self { keep, ..self }
    }

    /// The same, whose rows are read again with `reader` whenever another program saves some.
    #[must_use]
    pub fn following(self, reader: Option<(Reader, Stamps)>) -> Self {
        Self { reader, ..self }
    }

    /// What reads the rows.
    pub(super) fn reader(&self) -> Option<Reader> {
        self.reader.as_ref().map(|(r, _)| r.clone())
    }

    /// Whether the forms Edit Content covers are hidden.
    #[must_use]
    pub const fn hides(&self) -> bool {
        self.begun || (self.elsewhere && !self.shown)
    }
}

/// What tells the files of the world whose file is `world` from what they were: their names, sizes
/// and times. Without its rows, where they are `followed`.
#[must_use]
pub fn stamp(world: &Path, followed: bool) -> u64 {
    let rows = if followed {
        rows_of(world)
    } else {
        Stamps::new()
    };
    let mut found = Vec::new();
    let mut folders: Vec<PathBuf> = world.parent().map(Path::to_owned).into_iter().collect();
    while let Some(folder) = folders.pop() {
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = e.file_name();
            // What programs keep for themselves isn't the world's.
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            match e.metadata() {
                Ok(m) if m.is_dir() => folders.push(e.path()),
                Ok(_) if rows.contains_key(&e.path()) => {}
                Ok(m) => {
                    let time = m.modified().ok();
                    let time = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                    found.push((e.path(), m.len(), time));
                }
                Err(_) => {}
            }
        }
    }
    found.sort();
    let text = format!("{found:?}");
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |n, b| {
        (n ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The files of the rows of the world whose file is `world`, as they are now.
pub(super) fn rows_of(world: &Path) -> Stamps {
    stamps(world.parent().unwrap_or(Path::new(".")))
}

impl EditorApp {
    /// The rows were read for the first time: from now on they are read again whenever another
    /// program saves some.
    pub(super) fn follow_rows(&mut self) {
        if self.content.follow.is_some() {
            return;
        }
        let Some((reader, known)) = self.content.reader.clone() else {
            return;
        };
        let home = self.world_path.parent().unwrap_or(Path::new("."));
        let read = move || reader.read();
        self.content.follow = Some(Follow::start(home.to_owned(), known, read));
    }

    /// Has the rows read with `reader` from now on, as if the world had just been opened; `known` is
    /// how their files are now.
    pub fn read_rows_with(&mut self, reader: Reader, known: Stamps) {
        self.content.reader = Some((reader, known));
        self.content.follow = None;
        self.gather_again();
    }

    /// Keeps what is wrong with the rows that were just read, and says it in the log.
    pub(super) fn hear_mistakes(&mut self, read: &Reading) {
        let before = self.mistake_words();
        self.content.mistakes.clone_from(&read.mistakes);
        self.content.unread = read.stands.as_ref().err().cloned();
        self.content.to_get = read.to_get;
        let now = self
            .mistake_words()
            .filter(|now| before.as_ref() != Some(now));
        if let Some(said) = now {
            self.log_line(said);
        }
    }

    /// What is wrong with the rows, as a person is told.
    #[must_use]
    pub fn mistake_words(&self) -> Option<String> {
        let Content {
            mistakes,
            unread,
            to_get,
            ..
        } = &self.content;
        let Some(first) = mistakes.first() else {
            let why = unread.as_ref()?;
            if *to_get {
                return Some(self.say("begun.to_download"));
            }
            return Some(self.say("begun.no_content").replace("{why}", why));
        };
        let file = self.session.shown_path(&first.file);
        let why = first.why.trim_end_matches('.');
        let mut words = match &first.line {
            Some(line) => self.say_with(
                "begun.mistake",
                &[("line", line), ("file", &file), ("why", &why)],
            ),
            None => self.say_with("begun.mistake_file", &[("file", &file), ("why", &why)]),
        };
        let mut and = |more: String| words = format!("{words} {more}");
        if mistakes.len() > 1 {
            and(self.say_with("begun.mistakes_more", &[("n", &(mistakes.len() - 1))]));
        }
        if unread.is_some() {
            and(self.say(match self.session.mirror() {
                Some(_) => "begun.as_before",
                None => "begun.not_shown",
            }));
        }
        Some(words)
    }

    /// That a file of the world's rows is to be put right first, when one doesn't read as it is now.
    pub(super) fn fix_first(&self) -> Result<(), String> {
        if !self.content.begun {
            return Ok(());
        }
        let home = self.world_path.parent().unwrap_or(Path::new("."));
        let Some(m) = mistake::unread(home).into_iter().next() else {
            return Ok(());
        };
        let file = self.session.shown_path(&m.file);
        Err(match &m.line {
            Some(line) => self.say_with("begun.fix_first", &[("line", line), ("file", &file)]),
            None => self.say_with("begun.fix_file_first", &[("file", &file)]),
        })
    }

    /// Why the session refused an edit, `why`; where it is a file that doesn't read, that it is to be
    /// put right.
    pub(super) fn refused(&self, why: String) -> String {
        let files = self.content.mistakes.iter().map(|m| m.file.display());
        let mut names = files.map(|f| f.to_string());
        let in_one = names.any(|f| why.contains(&f));
        let fix = in_one.then(|| self.fix_first().err()).flatten();
        fix.unwrap_or(why)
    }

    /// The notice of what is wrong with the rows, as long as it is.
    pub(super) fn mistake_notice(&mut self, ctx: &egui::Context) {
        self.content.mistake_rect = None;
        let (Some(words), Some(world)) = (self.mistake_words(), self.world_rect) else {
            return;
        };
        // Under the notice that the world was changed.
        let over = self.content.notice_rects.first();
        let top = over.map_or(world.top(), |r| r.bottom() + 8.0) + 12.0;
        let notice = egui::Area::new(egui::Id::new("row mistakes"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(egui::pos2(world.center().x, top))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width((world.width() - 48.0).clamp(200.0, 560.0));
                    ui.label(words);
                });
            });
        self.content.mistake_rect = Some(notice.response.rect);
    }

    /// Takes in the rows another program saved, once they are read; not while something is dragged.
    pub(super) fn take_rows(&mut self) {
        if self.stroke || self.drag.is_some() {
            return;
        }
        let Some(follow) = &self.content.follow else {
            return;
        };
        let Some((was, read)) = follow.came() else {
            return;
        };
        if was != rows_of(&self.world_path) {
            // Saved once more since, perhaps here.
            follow.again();
            return;
        }
        self.hear_mistakes(&read);
        let Ok(standing) = read.stands else {
            return;
        };
        if standing.newer().is_some() {
            // Another program added an update: the notice says so, in this window too.
            self.look_at_the_world();
        }
        if self.session.mirror().is_none() {
            // They read for the first time: all that is made from them is made now.
            self.gather_again();
            return;
        }
        if let Err(why) = self.stand_again(*standing) {
            self.panels.message = why;
        }
    }

    fn stand_again(&mut self, standing: Standing) -> Result<(), String> {
        let again = self.session.stand_again(standing);
        self.editor.docs.clear();
        let all = self.selection.iter_mut().chain(&mut self.also);
        for s in all {
            if let (Selection::Spawn { guid, .. }, Ok(again)) = (s, &again) {
                if let Some(other) = again.numbers.get(guid) {
                    guid.clone_from(other);
                }
            }
        }
        self.keep_selected();
        self.rooms.clear();
        self.nearby.stale();
        self.rebuild_weenies();
        // What it asked about is read again, and asked about by the next save.
        self.asks_which = !self.session.changed_elsewhere().is_empty();
        let again = again.map_err(|e| e.to_string())?;
        self.reload_spawns(&again.touched)?;
        for why in &again.lost {
            let said = self.say("begun.lost").replace("{why}", why);
            self.log_line(said.clone());
            self.panels.message = said;
        }
        Ok(())
    }

    /// The content forms shown or hidden, now and from the next start on.
    ///
    /// # Errors
    /// It can't be kept.
    pub fn show_content_tools(&mut self, shown: bool) -> Result<(), String> {
        self.content.shown = shown;
        self.fit_content_tabs();
        let Some(file) = &self.content.file else {
            return Ok(());
        };
        let text = format!(
            "# Whether Edit Land & Dungeons shows the forms of Edit Content too.\nshow = {shown}\n"
        );
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// The tabs of the content forms taken out of both layouts while they are hidden, and put back
    /// when they aren't.
    pub(super) fn fit_content_tabs(&mut self) {
        let hides = self.content.hides();
        if hides {
            self.editor.open = false;
        }
        for dock in [&mut self.dock, &mut self.dungeon_dock]
            .into_iter()
            .flatten()
        {
            docks::show_content(dock, !hides);
            if hides {
                docks::close(dock, docks::Tab::Editor);
            }
        }
    }

    /// The world's month that is edited, by its layer's id.
    fn month_edited(&self) -> Option<String> {
        let repo = self.rows.repo.as_ref()?;
        let at = self.rows.editing.as_ref().map(|e| e.layer);
        let at = at.unwrap_or(repo.shown_layers().saturating_sub(1));
        Some(repo.layers.get(at)?.id.clone())
    }

    /// `thing` as the world's rows name it.
    fn row_of(&self, thing: &Removable) -> Option<String> {
        thing.item(self.rows.vocabulary.as_ref()?)
    }

    /// Weenie `w` in Edit Content.
    pub(super) fn weenie_in_content(&mut self, w: &Weenie) -> Result<(), String> {
        match w {
            Weenie::Class(c) => self.thing_in_content(&Removable::Weenie(*c)),
            // A pack's own file isn't a row.
            Weenie::Symbol(_) => self.edit_content(None),
        }
    }

    /// What a link to weenie `w` does, as when it is clicked.
    pub fn edit_weenie_of(&mut self, w: &Weenie) {
        self.ui_action(UiAction::EditWeenie(w.clone(), None));
    }

    /// `thing` in Edit Content.
    pub(super) fn thing_in_content(&mut self, thing: &Removable) -> Result<(), String> {
        let item = self.row_of(thing);
        self.edit_content(item)
    }

    /// Edit Content opened at `item` in the month edited: in its window when that is open, else in
    /// one that is started.
    ///
    /// # Errors
    /// It can't be started or asked.
    pub fn edit_content(&mut self, item: Option<String>) -> Result<(), String> {
        let month = self.month_edited();
        let at = At { item, month };
        if !beside::ask(&self.content.meets, &at)? {
            let started = self.content.started.as_mut();
            // It was started a moment ago and isn't there yet.
            if started.is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
                return Ok(());
            }
            if let Some(keep) = &self.content.keep {
                // What is still downloaded is found there once it is whole.
                let _ = std::fs::create_dir_all(keep);
            }
            let argv = self.content_argv(&at);
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            let started = std::process::Command::new(me).args(argv).spawn();
            self.content.started = Some(started.map_err(|e| e.to_string())?);
        }
        if self.session.unsaved() {
            self.panels.message = self.say("content.unsaved");
        }
        Ok(())
    }

    /// The command line Edit Content is started with to show `at`.
    #[must_use]
    pub fn content_argv(&self, at: &At) -> Vec<std::ffi::OsString> {
        // The game's data files, the land the world was opened over, and what was downloaded.
        let land = crate::world_home::remembered_land(&self.world_path);
        let keep = self.content.keep.as_deref();
        let dats = [
            Some(self.core.cfg.dat_dir.clone()),
            land,
            keep.map(Path::to_owned),
        ];
        let dats: Vec<PathBuf> = dats.into_iter().flatten().filter(|d| d.is_dir()).collect();
        beside::argv(
            &self.world_path,
            at,
            self.live_args.empyrean.as_deref(),
            &dats,
            keep,
        )
    }

    /// Begins to look whether another program changed the world: the person came back to the window.
    pub(super) fn look_at_the_world(&mut self) {
        if !self.content.elsewhere || self.content.looks.is_some() {
            return;
        }
        let (tell, looks) = channel();
        let (world, begun) = (self.world_path.clone(), self.content.begun);
        let look = move || {
            let _ = tell.send(stamp(&world, begun));
        };
        if std::thread::Builder::new().spawn(look).is_ok() {
            self.content.looks = Some(looks);
        }
    }

    /// The person comes back to the window, as the window says it.
    pub fn shell_came_back(&mut self) {
        self.shell.came_back = true;
        self.seen_the_world();
    }

    /// Whether the world's files are being looked at.
    #[must_use]
    pub const fn looks_at_the_world(&self) -> bool {
        self.content.looks.is_some()
    }

    /// Takes in what was found of the world's files.
    pub(super) fn seen_the_world(&mut self) {
        if std::mem::take(&mut self.shell.came_back) {
            self.look_at_the_world();
            if let Some(follow) = self.content.follow.as_ref().filter(|_| self.content.to_get) {
                // It may have been downloaded meanwhile.
                follow.again();
            }
        }
        let Some(now) = self.content.looks.as_ref().and_then(|l| l.try_recv().ok()) else {
            return;
        };
        self.content.looks = None;
        self.content.changed = self.content.stood.filter(|was| *was != now).map(|_| now);
    }

    /// `save` done as the only program that writes into the world, which is known by its files
    /// afterwards.
    pub(super) fn alone<T>(
        &mut self,
        save: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        if !self.content.elsewhere {
            return save(self);
        }
        let root = self.world_path.parent().unwrap_or(Path::new("."));
        let Some(_turn) = turns::hold(root)? else {
            return Err(self.say("content.busy"));
        };
        let begun = self.content.begun;
        let before = stamp(&self.world_path, begun);
        let rows = (self.content.follow.is_some()).then(|| rows_of(&self.world_path));
        let done = save(self);
        // What is looked at meanwhile would be this save.
        self.content.looks = None;
        let now = stamp(&self.world_path, begun);
        if let (Some(follow), Some(was)) = (&self.content.follow, rows) {
            let is = rows_of(&self.world_path);
            let saved = (was.keys().chain(is.keys())).filter(|f| was.get(*f) != is.get(*f));
            follow.wrote(saved.map(PathBuf::as_path));
        }
        if self.content.stood.is_some_and(|was| was != before) {
            self.content.changed = Some(now);
        }
        self.content.stood = Some(now);
        done
    }

    /// The world read again from its files, once what was changed here is saved: the editor is
    /// started again where it is.
    pub(super) fn read_world_again(&mut self) -> Result<(), String> {
        if self.session.unsaved() {
            self.save()?;
        }
        self.content.again = true;
        Ok(())
    }

    /// The notice that another program changed the world.
    pub(super) fn changed_notice(&mut self, ctx: &egui::Context, out: &mut Vec<UiAction>) {
        self.content.notice_rects.clear();
        let (Some(_), Some(world)) = (self.content.changed, self.world_rect) else {
            return;
        };
        let t = self.text.table();
        let unsaved = self.session.unsaved();
        let rects = egui::Area::new(egui::Id::new("world changed"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(world.center_top() + egui::vec2(0.0, 12.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(t.get("content.changed"));
                            let again = ui.button(t.get(if unsaved {
                                "content.save_and_reload"
                            } else {
                                "content.reload"
                            }));
                            if again.clicked() {
                                out.push(UiAction::ReadAgain);
                            }
                            let later = ui.button(t.get("content.later"));
                            if later.clicked() {
                                out.push(UiAction::ReadLater);
                            }
                            vec![again.rect, later.rect]
                        })
                        .inner
                    })
                    .inner
            });
        self.content.notice_rects = rects.inner;
    }

    /// The world stays as it was read, until another program changes it once more.
    pub(super) fn read_world_later(&mut self) {
        if let Some(now) = self.content.changed.take() {
            self.content.stood = Some(now);
        }
    }

    /// The button that opens Edit Content.
    pub(super) fn content_button(
        &mut self,
        ui: &mut egui::Ui,
        out: &mut Vec<UiAction>,
        thing: Option<&Weenie>,
    ) {
        let t = self.text.table();
        let button = ui
            .button(t.get("content.edit"))
            .on_hover_text(t.get("content.edit_tip"));
        if thing.is_some() {
            self.content.definition_button = Some(button.rect);
        } else {
            self.content.top_button = Some(button.rect);
        }
        if button.clicked() {
            out.push(UiAction::EditContent(thing.cloned()));
        }
    }

    /// Whether the World data menu offers a repository's rows and rules.
    #[must_use]
    pub const fn offers_rows(&self) -> bool {
        self.show_rows && !self.content.hides()
    }
}

/// Starts this program again with the command line `argv` in the place of itself, or beside itself
/// where a program can't be replaced.
///
/// # Errors
/// It can't be started.
pub fn start_again(argv: &[String]) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut again = std::process::Command::new(me);
    again.args(argv);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        Err(again.exec().to_string())
    }
    #[cfg(not(unix))]
    {
        again.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the forms Edit Content covers, hidden here)
    use super::*;

    #[test]
    fn the_forms_are_hidden_on_worlds_edit_content_opens_until_they_are_asked_for() {
        let dir = std::env::temp_dir().join(format!("lyceum-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let world = dir.join("world.toml");
        let hides = |text: &str| {
            std::fs::write(&world, text).unwrap();
            Content::of(&world, Some(&dir)).hides()
        };
        let own = "lineage = []\n[land]\nland_format = 2\n";
        assert!(hides(own));
        // A world without months has no other editor; one on the game's land isn't opened here.
        assert!(!hides("packs = []\n[land]\nland_format = 2\n"));
        assert!(!hides("lineage = []\n[land]\nledger = \"l.tsv\"\n"));
        let month = "lineage = []\n[from]\nkey = \"d\"\nmonth = \"2014-05-may-patch\"\n";
        assert!(hides(month));
        std::fs::write(dir.join(FILE_NAME), "show = true\n").unwrap();
        assert!(!hides(own));
        // There is no other way to change a month's content than Edit Content.
        assert!(hides(month));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_worlds_files_are_known_by_what_is_in_them_but_not_by_what_programs_keep_there() {
        let dir = std::env::temp_dir().join(format!("lyceum-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("patches/a")).unwrap();
        let world = dir.join("world.toml");
        std::fs::write(&world, "lineage = []\n").unwrap();
        let was = stamp(&world, false);
        std::fs::write(dir.join(".kept"), "x").unwrap();
        assert_eq!(stamp(&world, false), was);
        std::fs::write(dir.join("patches/a/rows.toml"), "x").unwrap();
        assert_ne!(stamp(&world, false), was);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
