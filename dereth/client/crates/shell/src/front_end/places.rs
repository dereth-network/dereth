//! The modern interface's window places at each interface scale.
//!
//! At its own size the interface keeps the player's window places as it always has: the character's
//! own record, and the layout files the player saves. Drawn larger it has a smaller screen, whose
//! places are another set, kept apart so that the first is there unchanged when the player comes
//! back to it:
//!
//! * While the game screen is up, each scale's places are remembered as the player leaves it and
//!   put back as they return.
//! * In a window of another size they are carried to its screen, and only what the player moves
//!   there changes the ones remembered. A window that is too small for the player's scale for a
//!   while leaves no trace on the places at 100%.
//! * A scale met for the first time takes the places of the interface at its own size, carried to
//!   the smaller screen ([`WindowPlaces::on`]).
//! * The windows whose moves the character's record keeps are kept at a larger scale in a file of
//!   that scale's own, beside the layout files; the record itself is not written.
//! * A layout the player saves by name at a larger scale is that scale's own too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_client_contract::persist::ScreenLayout;
use dereth_ui_screens::hud::places::WindowPlaces;
use dereth_ui_screens::screens::gameplay_host::{GameCall, PlacesCall};

use super::{ModernFrontEnd, Ui};
use crate::platform::host::Host;
use crate::ui::UiShell;

/// What the modern interface knows of its window places at each scale.
#[derive(Debug)]
pub(super) struct ScaledPlaces {
    /// How many times its own size the interface is drawn.
    step: u32,
    /// The window's own size, which is the interface's screen at its own size.
    window: (i32, i32),
    /// The game screen, by its number, and the step its windows were last placed for.
    placed: Option<(u64, u32)>,
    /// The game screen the kept places are of.
    screen: u64,
    /// The places the player left at each step of this game screen.
    kept: BTreeMap<u32, WindowPlaces>,
    /// How the windows stood when they were put on this screen from the places kept on a screen
    /// of another size.
    carried: Option<WindowPlaces>,
    /// The windows the player moved at the step it is at, as its file has them.
    moved: WindowPlaces,
    /// `moved` has something the file does not.
    unsaved: bool,
}

impl Default for ScaledPlaces {
    fn default() -> Self {
        Self {
            step: 1,
            window: (0, 0),
            placed: None,
            screen: 0,
            kept: BTreeMap::new(),
            carried: None,
            moved: WindowPlaces::default(),
            unsaved: false,
        }
    }
}

/// Whose windows they are: where the layout files are, and the names in the files' names.
struct Whose {
    folder: PathBuf,
    character: String,
    world: String,
}

impl Whose {
    /// The layout file saved for the player on a screen of `screen`.
    fn saved(&self, screen: (i32, i32)) -> PathBuf {
        let name = ScreenLayout::auto_path("", &self.character, &self.world, screen.1, screen.0);
        self.folder.join(name)
    }

    /// The file of the windows moved at `step`, on a screen of `screen`.
    fn moved(&self, screen: (i32, i32), step: u32) -> PathBuf {
        at_step(&self.saved(screen), step)
    }
}

/// The name of `file` for the interface drawn `step` times its own size: its own name at one.
fn at_step(file: &Path, step: u32) -> PathBuf {
    if step <= 1 {
        return file.to_owned();
    }
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!("{stem}-{}.txt", step * 100))
}

/// The layout file at `path`, or `None` when there is none or it does not read.
fn read(path: &Path) -> Option<ScreenLayout> {
    crate::persist::load_layout_file(path).unwrap_or_else(|e| {
        tracing::warn!("screen layout will not load: {e}");
        None
    })
}

/// One window place call on the game screen, when it is up.
fn call(shell: &mut UiShell, call: PlacesCall) -> Option<PlacesCall> {
    let screen = crate::hud_drive::game_screen(&mut shell.flow)?;
    match crate::hud_drive::game_call(&mut shell.ui, screen, GameCall::WindowPlaces(call)) {
        GameCall::WindowPlaces(answer) => Some(answer),
        _ => None,
    }
}

/// Where the windows are now.
fn now(shell: &mut UiShell) -> Option<WindowPlaces> {
    match call(shell, PlacesCall::Now(WindowPlaces::default()))? {
        PlacesCall::Now(places) => Some(places),
        _ => None,
    }
}

/// Places with nothing in them on a screen of `screen`, for the game screen to fill in.
fn on(screen: (i32, i32)) -> WindowPlaces {
    WindowPlaces {
        screen,
        ..WindowPlaces::default()
    }
}

impl ModernFrontEnd {
    /// The interface is drawn `step` times its own size from here on: the places the player
    /// leaves are remembered before anything is laid out again.
    pub(super) fn set_interface_scale(&mut self, step: u32) {
        let step = step.max(1);
        let from = std::mem::replace(&mut self.places.step, step);
        if from == step {
            return;
        }
        self.remember_places(from);
        self.place_again();
    }

    /// The screen has a new size, `display`, with the interface at the step it was at. At a larger
    /// scale, and where the windows are on it from a screen of another size, they are carried to
    /// the new one from the places kept. Otherwise the screen moves them, as it always has.
    pub(super) fn resize_interface(&mut self, display: (i32, i32)) {
        let of = &self.places;
        let placed = of.placed == Some((self.gameplay_serial, of.step));
        let ours = placed && (of.step > 1 || of.carried.is_some());
        let changes = self.ui.as_ref().is_some_and(|u| u.ui.display() != display);
        if ours && changes {
            self.remember_places(self.places.step);
            self.place_again();
        }
        let Some(shell) = self.ui.as_mut() else {
            return;
        };
        shell.set_display(display);
        if shell.place_writes.is_some() {
            // The screen moved the windows, not the player.
            shell.ui.requests.drop_window_places();
        }
    }

    /// The windows have to be placed before what moves them is the player again.
    fn place_again(&mut self) {
        self.places.placed = None;
        self.places.carried = None;
        if let Some(shell) = self.ui.as_mut() {
            shell.place_writes = Some(std::collections::BTreeSet::new());
        }
    }

    /// Remember where the windows stand as the player's places at `step`, when they were placed
    /// for it.
    fn remember_places(&mut self, step: u32) {
        if self.places.placed != Some((self.gameplay_serial, step)) {
            return;
        }
        let Some(mut places) = self.ui.as_mut().and_then(now) else {
            return;
        };
        // A window a plugin moved goes back where the player had it.
        for (name, (_, at)) in &self.retail_ui_before {
            let window = super::retail_panel(name, false);
            if let Some(b) = window.and_then(|w| places.windows.get_mut(&w)) {
                *b = dereth_ui::Box2D::from_xywh(at.0, at.1, b.width(), b.height());
            }
        }
        if self.places.screen != self.gameplay_serial {
            self.places.kept.clear();
            self.places.screen = self.gameplay_serial;
        }
        if let (Some(kept), Some(was)) = (self.places.kept.get(&step), &self.places.carried) {
            places = kept.with_changes(was, &places);
        }
        self.places.kept.insert(step, places);
    }

    /// Whether the game screen's windows have to be placed for the step the interface is at: at a
    /// larger one whenever they have not been, and at its own size when the player came back to
    /// it. A screen that was only ever drawn at its own size is placed as it always was.
    fn places_owed(&self) -> bool {
        let serial = self.gameplay_serial;
        let came_back = self.places.screen == serial && !self.places.kept.is_empty();
        (self.places.step > 1 || came_back)
            && self.places.placed != Some((serial, self.places.step))
    }

    /// Run the player's layout commands on a larger interface: a name is that scale's own file,
    /// and a layout saved at its own size is carried over. `false` at its own size, where the
    /// commands are the shell's.
    pub(super) fn layout_command_at_scale(
        &mut self,
        command: &dereth_client_runtime::interaction::UiLayoutCommand,
        preferences: &Path,
        character: &str,
        world: &str,
    ) -> bool {
        use dereth_client_runtime::interaction::UiLayoutCommand;
        let step = self.places.step;
        let Some(shell) = self.ui.as_mut().filter(|_| step > 1) else {
            return false;
        };
        let (UiLayoutCommand::Save(name) | UiLayoutCommand::Load(name)) = command else {
            return false;
        };
        let Some(path) = shell.screen_layout_path(name, preferences, character, world) else {
            return true;
        };
        // The automatic file is named by its screen's size already.
        let automatic = name == ScreenLayout::AUTO_NAME;
        let own = if automatic {
            path.clone()
        } else {
            at_step(&path, step)
        };
        if matches!(command, UiLayoutCommand::Save(_)) {
            if let Err(e) = shell.save_ui_layout(&own) {
                tracing::warn!("screen layout command failed: {e}");
            }
            return true;
        }
        let screen = shell.ui.display();
        let places = if let Some(file) = read(&own) {
            WindowPlaces::of_file(&file, screen)
        } else {
            let whole = if automatic {
                path.with_file_name(ScreenLayout::auto_path(
                    "",
                    character,
                    world,
                    self.places.window.1,
                    self.places.window.0,
                ))
            } else {
                path
            };
            let Some(file) = read(&whole) else {
                return true;
            };
            WindowPlaces::of_file(&file, self.places.window).on(screen)
        };
        call(shell, PlacesCall::Put(places));
        true
    }
}

impl<H: Host> Ui<'_, '_, H> {
    fn whose_windows(&self) -> Option<Whose> {
        let preferences = &self.cx.config().preferences_file;
        if preferences.as_os_str().is_empty() {
            return None;
        }
        let pregame = self.cx.pregame();
        Some(Whose {
            folder: preferences.parent()?.to_owned(),
            character: pregame.entered_character.clone().unwrap_or_default(),
            world: pregame.world_name.clone().unwrap_or_default(),
        })
    }

    /// Place the game screen's windows for the step the interface is drawn at, once for each
    /// screen and step. Whether they are this module's to place now: at its own size, on a screen
    /// that was never drawn at another, they are not.
    pub(super) fn place_windows_at_scale(&mut self, screen_changed: bool) -> bool {
        let (w, h) = self.cx.present().window_extent();
        self.front.places.window = (
            i32::try_from(w).unwrap_or(i32::MAX),
            i32::try_from(h).unwrap_or(i32::MAX),
        );
        let step = self.front.places.step;
        let serial = self.front.gameplay_serial;
        let pending = self.cx.screen_layout_pending();
        let owed = self.front.places_owed();
        let Some(shell) = self.front.ui.as_mut() else {
            return false;
        };
        let fixed = shell.fixed_panels();
        if step > 1 && shell.place_writes.is_none() {
            shell.place_writes = Some(std::collections::BTreeSet::new());
        }
        // A screen built this frame still has the size of the screens before it.
        if screen_changed || crate::hud_drive::game_screen(&mut shell.flow).is_none() {
            return step > 1;
        }
        if owed || (step > 1 && pending && !fixed) {
            self.place_windows(serial, fixed);
            if !fixed {
                self.cx.screen_layout_done();
            }
            return true;
        }
        if step == 1 {
            shell.place_writes = None;
            if !pending || fixed {
                self.front.places.placed = Some((serial, 1));
            }
        }
        step > 1
    }

    fn place_windows(&mut self, serial: u64, fixed: bool) {
        let whose = self.whose_windows();
        let record = self.cx.hud().placements.clone();
        let of = &mut self.front.places;
        let (step, window) = (of.step, of.window);
        let shell = self.front.ui.as_mut().expect("the game screen is up");
        let screen = shell.ui.display();
        if of.screen != serial {
            of.kept.clear();
            of.screen = serial;
        }
        of.moved = on(screen);
        of.unsaved = false;
        if step > 1 {
            let file = whose.as_ref().and_then(|w| read(&w.moved(screen, step)));
            if let Some(file) = file {
                of.moved = WindowPlaces::of_file(&file, screen);
            }
        }
        // The layout the player saved on a screen of a size, for floating windows.
        let saved = |screen: (i32, i32)| {
            let whose = whose.as_ref().filter(|_| !fixed)?;
            Some(WindowPlaces::of_file(&read(&whose.saved(screen))?, screen))
        };
        let recorded = |shell: &mut UiShell, screen: (i32, i32)| {
            let ask = PlacesCall::Recorded(record.clone(), on(screen));
            match call(shell, ask) {
                Some(PlacesCall::Recorded(_, places)) => places,
                _ => on(screen),
            }
        };
        let mut places = if let Some(kept) = of.kept.get(&step) {
            kept.on(screen)
        } else {
            let mut places = match call(shell, PlacesCall::First(on(screen))) {
                Some(PlacesCall::First(places)) => places,
                _ => on(screen),
            };
            if let Some(file) = saved(screen) {
                places.take(&file);
                places.from_file = true;
            } else if step == 1 {
                places.take(&recorded(shell, screen));
            } else {
                let whole = match of.kept.get(&1).cloned().or_else(|| saved(window)) {
                    Some(places) => places,
                    None => recorded(shell, window),
                };
                let there = whole.on(screen);
                places.take(&there);
                places.chat = there.chat;
                places.pages = there.pages;
                places.take(&of.moved);
            }
            places
        };
        // The character's record places the windows at the interface's own size only.
        places.from_file |= step > 1;
        // A window a plugin moves goes back here when the plugin is done with it.
        for (name, (_, at)) in &mut self.front.retail_ui_before {
            let window = super::retail_panel(name, false);
            if let Some(b) = window.and_then(|w| places.windows.get(&w)) {
                *at = (b.x0, b.y0);
            }
        }
        call(shell, PlacesCall::Put(places));
        let elsewhere = of.kept.get(&step).is_some_and(|k| k.screen != screen);
        of.carried = if elsewhere { now(shell) } else { None };
        shell.ui.requests.drop_window_places();
        shell.place_writes = (step > 1).then(std::collections::BTreeSet::new);
        of.placed = Some((serial, step));
    }

    /// Keep the windows the player moved this frame at a larger scale in that scale's file, once
    /// the pointer has let go of them.
    pub(super) fn keep_moved_windows(&mut self) {
        let whose = self.whose_windows();
        let of = &mut self.front.places;
        if of.step <= 1 || of.placed != Some((self.front.gameplay_serial, of.step)) {
            return;
        }
        let Some(shell) = self.front.ui.as_mut() else {
            return;
        };
        let written = shell
            .place_writes
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        if !written.is_empty() {
            let Some(there) = now(shell) else { return };
            for number in written {
                let Some(PlacesCall::Numbered(_, Some(window))) =
                    call(shell, PlacesCall::Numbered(number, None))
                else {
                    continue;
                };
                if let Some(b) = there.windows.get(&window) {
                    of.unsaved |= of.moved.windows.insert(window, *b) != Some(*b);
                }
            }
            of.moved.screen = there.screen;
        }
        if of.unsaved && !shell.ui.mouse_is_captured() {
            of.unsaved = false;
            let Some(whose) = whose else { return };
            let path = whose.moved(of.moved.screen, of.step);
            if let Err(e) = crate::persist::save_layout_file(&of.moved.to_file(), &path) {
                tracing::warn!("the windows' places were not saved: {e}");
            }
        }
    }
}
