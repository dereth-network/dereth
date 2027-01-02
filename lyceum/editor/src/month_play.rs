//! Play in a world that starts from a month of another: the update being edited is played as Edit
//! Content plays it ([`lyceum_play`]), from the files as saved, in a window of its own. The
//! editor's own world, which its edits reach as they are made, is for worlds whose server content
//! the editor holds itself.

use std::path::Path;
use std::sync::Arc;

use lyceum_annals::{whole, Annals, Draft, View};
use lyceum_foundry::export::ImportProgram;
use lyceum_foundry::months;
use lyceum_play::{Place, Play, Programs, Stage, Wanted, Ways, Who};

use super::EditorApp;
use crate::months::game;
use crate::programs::{self, program_file};
use crate::world_home;

/// What plays the world's months, one after the other.
#[derive(Debug)]
pub struct MonthPlay {
    play: Play,
    /// The number of the one that is played; none once it has ended.
    turn: Option<u64>,
    /// How far it was when that was told last.
    told: Stage,
}

impl MonthPlay {
    /// How far the one that is played is. What was stopped before it may take a moment to end.
    fn stage(&self) -> Option<Stage> {
        let seen = self.play.seen();
        let turn = self.turn?;
        Some(if seen.turn == turn {
            seen.stage
        } else {
            Stage::Writing
        })
    }
}

/// The world whose file is `world` as its files say it, read with the import tool `import`.
fn read(world: &Path, import: &Path) -> Result<Annals, String> {
    let (import, kept) = (ImportProgram(import.to_owned()), world_home::kept(world));
    let ways = months::Ways {
        import: &import,
        kept: &kept,
        databases: None,
    };
    months::open(world, &ways, &lyceum_annals::Far::default())
}

impl EditorApp {
    /// Whether the month of a world that starts from another is being made ready or played.
    #[must_use]
    pub fn plays_month(&self) -> bool {
        let played = self.month_play.as_ref();
        played.is_some_and(|p| p.turn.is_some())
    }

    /// Saves the world and plays the update being edited, the character put where the camera is.
    ///
    /// # Errors
    /// What keeps it from being saved, or the server's programs when they aren't to be had.
    pub fn play_month(&mut self) -> Result<(), String> {
        self.fix_first()?;
        if self.session.unsaved() {
            self.save()?;
        }
        let text = self.text.table();
        programs::ready(&mut self.live_args.empyrean, &text)?;
        let folder = self.live_args.empyrean.clone();
        let folder = folder.ok_or_else(|| self.say("missing.empyrean"))?;
        let import = folder.join(program_file("empyrean-import"));
        let layer = self.session.mirror().map(|m| m.layer.clone());
        let month = layer.ok_or_else(|| self.say("begun.still_reading"))?;
        let world = self.world_path.clone();
        let (cell, at) = self.camera_point()?;
        let play = match &self.month_play {
            Some(p) => &p.play,
            None => {
                let ways: Arc<dyn Programs> = Arc::new(Ways {
                    server: import.with_file_name(program_file("empyrean-server")),
                    import: import.clone(),
                    game: game()?,
                    files: self.data_folders.clone(),
                    keep: self.content.keep.clone(),
                });
                let folder = world_home::kept(&world).join("land-played");
                // Every frame looks at it.
                let play = Play::new(ways, folder, Arc::new(|| ()));
                let played = self.month_play.insert(MonthPlay {
                    play,
                    turn: None,
                    told: Stage::Idle,
                });
                &played.play
            }
        };
        let (of, id) = (world.clone(), month.clone());
        let turn = play.play(Wanted {
            world,
            month,
            rows: Box::new(move |dir| {
                let annals = read(&of, &import)?;
                let at = annals.layers.iter().position(|l| l.id == id);
                let at = at.ok_or("the update is gone")?;
                let draft = Draft::default();
                let view = View {
                    annals: &annals,
                    draft: &draft,
                };
                whole::write(&view, at, dir).map(|_| ())
            }),
            artwork: None,
            says: Box::new(|_| String::new()),
            who: Who::default(),
            place: Some(Place { cell, at }),
            fetch: true,
        });
        if let Some(p) = &mut self.month_play {
            (p.turn, p.told) = (Some(turn), Stage::Idle);
        }
        Ok(())
    }

    /// Ends the game and its server.
    pub fn stop_month(&mut self) {
        let Some(p) = &mut self.month_play else {
            return;
        };
        if p.turn.take().is_some() {
            p.play.stop();
            self.panels.message = self.say("play.stopped");
        }
    }

    /// Says how far it is, when it is otherwise than it was told last.
    pub(super) fn tell_month(&mut self) {
        let Some(p) = &mut self.month_play else {
            return;
        };
        let Some(stage) = p.stage().filter(|s| *s != p.told) else {
            return;
        };
        p.told = stage.clone();
        let why = match stage {
            Stage::Idle | Stage::Writing | Stage::Making => {
                self.panels.message = self.say("begun.making");
                return;
            }
            Stage::Serving | Stage::Meeting | Stage::Leaving | Stage::Joining => {
                self.panels.message = self.say("play.waiting");
                return;
            }
            Stage::Playing => {
                self.panels.message = self.say("begun.playing");
                return;
            }
            // The game was closed.
            Stage::Left => return self.stop_month(),
            Stage::Missing(what) => what.join(" "),
            Stage::Failed(why) => why,
        };
        p.turn = None;
        self.log_line(why.clone());
        self.panels.message = why;
    }
}
