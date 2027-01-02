//! Build a restored month's pack and the overlay it was checked on in one new folder.
//! A failed check must leave both the previous month and the destination alone.

use std::cell::RefCell;
use std::fs;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_datfetch::Catalogue;
use dereth_pack::lineage::Restore;
use dereth_restore::recipe::Recipe;
use empyrean_common::era::EraFeatures;
use empyrean_content::WorldContent;
use empyrean_world_db::closure::Dats;
use empyrean_world_db::layers::{Folding, Restored};

use dereth_artwork::own::Own;

use super::borrow::AtHand;
use super::restores::{self, Scratch};

/// The pack's name in a month's folder.
pub(super) const PACK: &str = "world.pack";

/// How the folder a month is built in begins, until it is whole and takes its name.
pub(super) const UNFINISHED: &str = ".empyrean-month-";

/// The overlay's folder in a month's folder.
pub(super) const OVERLAY: &str = "overlay";

pub(super) struct Destination {
    scratch: Scratch,
    destination: PathBuf,
}

impl Destination {
    pub(super) fn new(destination: PathBuf, option: &str) -> Result<Self, String> {
        if destination.try_exists().map_err(|e| e.to_string())? {
            return Err(format!(
                "{option} must be a new folder: {}",
                destination.display()
            ));
        }
        let parent = destination
            .parent()
            .ok_or_else(|| format!("{option} needs a folder name"))?;
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        // Build beside the destination so the final rename stays on one file system.
        let dir = parent.join(format!("{UNFINISHED}{}", std::process::id()));
        fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let scratch = Scratch(dir);
        fs::create_dir(scratch.0.join("ready")).map_err(|e| e.to_string())?;
        Ok(Self {
            scratch,
            destination,
        })
    }

    pub(super) fn ready(&self) -> PathBuf {
        self.scratch.0.join("ready")
    }

    /// What is made takes its place. It is on the disk by then: what names it may outlast the power
    /// going, and so must it.
    pub(super) fn publish(self) -> Result<PathBuf, String> {
        sync(&self.ready())?;
        fs::rename(self.ready(), &self.destination)
            .map_err(|e| format!("{}: {e}", self.destination.display()))?;
        Ok(self.destination)
    }
}

/// The folder `ready` takes the place of `out`, which isn't there or is empty, once it is on the disk.
pub(crate) fn publish(ready: &Path, out: &Path) -> Result<(), String> {
    sync(ready)?;
    let why = |e: std::io::Error| format!("{}: {e}", out.display());
    if out.try_exists().map_err(why)? {
        // Only an empty one goes.
        fs::remove_dir(out).map_err(why)?;
    }
    fs::rename(ready, out).map_err(why)
}

/// Sees to it that every file in `folder` is on the disk.
fn sync(folder: &Path) -> Result<(), String> {
    let said = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for e in fs::read_dir(folder).map_err(|e| said(folder, e))? {
        let path = e.map_err(|e| said(folder, e))?.path();
        if path.is_dir() {
            sync(&path)?;
        } else {
            // Windows syncs only what is open to be written, which a copy of a file that is only
            // to be read can't be: that one is left to the system.
            let file = fs::OpenOptions::new()
                .read(true)
                .write(cfg!(windows))
                .open(&path);
            match file.and_then(|f| f.sync_all()) {
                Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {}
                done => done.map_err(|e| said(&path, e))?,
            }
        }
    }
    Ok(())
}

/// The folder `from` with all that is in it copied to `to`, which isn't there.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let said = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    fs::create_dir_all(to).map_err(|e| said(to, e))?;
    for e in fs::read_dir(from).map_err(|e| said(from, e))? {
        let from = e.map_err(|e| said(from, e))?.path();
        let to = to.join(from.file_name().unwrap_or_default());
        if from.is_dir() {
            copy(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| said(&to, e))?;
        }
    }
    Ok(())
}

pub(super) struct Stage {
    folder: Destination,
    key: String,
    previous: Option<PathBuf>,
    shard: Option<PathBuf>,
    /// What the world brings of its own.
    own: Own,
}

impl Stage {
    pub(super) fn new(
        destination: PathBuf,
        key: String,
        previous: Option<PathBuf>,
        shard: Option<PathBuf>,
        own: Own,
    ) -> Result<Self, String> {
        if key.trim().is_empty() {
            return Err("--world-key needs a name".into());
        }
        Ok(Self {
            folder: Destination::new(destination, "--stage")?,
            key,
            previous,
            shard,
            own,
        })
    }

    pub(super) fn content(
        &self,
        world: &Path,
        layer: &str,
        dumps: Option<&Path>,
        dats: &[PathBuf],
        captures: &Path,
    ) -> Result<WorldContent, String> {
        let (f, mut recipes) = self.open(world, layer, dumps)?;
        let (_, restore) = recipes.pop().filter(|(id, _)| id == layer).ok_or_else(|| {
            format!("{layer} has no restore.toml. Use --out to build its pack alone")
        })?;
        let catalogue = Catalogue::built_in();
        let dats = Dats::scan(dats)?;
        let capture = |id: &str| restores::capture_file(&captures.join(id));
        let overlay = self.restore(layer, &restore, &catalogue, &dats, &capture)?;
        // Earlier layers still have their own checks. Only the requested month's
        // restored files survive the build, including any revised deletions.
        let scratch = Scratch::fresh();
        let mut built = restores::build(
            &recipes,
            &catalogue,
            Some(&dats),
            Some(captures),
            &scratch.0,
            &self.own,
        );
        built.insert(layer.to_owned(), overlay);
        super::checked(f.with_restored(built, Arc::new(scratch)).with_dats(dats))
    }

    /// The world at `layer` for a host of that month alone: its overlay built from `dats` and the
    /// captures `capture` finds, when its data files aren't the base pair as it is, and the world
    /// checked on them, with the systems it has. The earlier months' own files aren't built, so
    /// their records aren't looked up: only the month served needs its captures.
    pub(super) fn month(
        &self,
        world: &Path,
        layer: &str,
        dumps: Option<&Path>,
        catalogue: &Catalogue,
        dats: Dats,
        capture: &dyn Fn(&str) -> Option<PathBuf>,
    ) -> Result<(WorldContent, EraFeatures), String> {
        let (f, mut recipes) = self.open(world, layer, dumps)?;
        let own = recipes.pop_if(|(id, _)| id == layer);
        let mut built = restores::build(&recipes, catalogue, None, None, Path::new(""), &self.own);
        if let Some((_, restore)) = own {
            let overlay = self.restore(layer, &restore, catalogue, &dats, capture)?;
            built.insert(layer.to_owned(), overlay);
        }
        let features = f.features(f.len() - 1);
        let f = f.with_restored(built, Arc::new(())).with_dats(dats);
        Ok((super::checked(f)?, features))
    }

    /// The same for a month whose rows are given ([`empyrean_world_db::month`]), in the folder
    /// `rows`: they are taken as they are, and nothing is checked. The month's data files are those
    /// `built` for it before, or built now. The last is the rows' own id.
    pub(super) fn given(
        &self,
        world: &Path,
        layer: &str,
        rows: &Path,
        (built, catalogue, dats): (Option<&Path>, &Catalogue, &Dats),
        capture: &dyn Fn(&str) -> Option<PathBuf>,
    ) -> Result<(WorldContent, EraFeatures, [u8; 16]), String> {
        let mut f = empyrean_world_db::world::open_bare(world, layer)?;
        if self.previous.is_some() {
            f.restore_unchanged_pair();
        }
        super::own::restore_files(&mut f, &self.own);
        let own = f.restores().pop().filter(|(id, _)| id == layer);
        // The files and the rows have nothing to do with each other.
        let (files, month) = std::thread::scope(|s| {
            let month = s.spawn(|| f.given(rows));
            let files = match (own, built) {
                (None, _) => Ok(()),
                (Some(_), Some(built)) => copy(built, &self.folder.ready().join(OVERLAY)),
                (Some((_, restore)), None) => self
                    .restore(layer, &restore, catalogue, dats, capture)
                    .map(drop),
            };
            let month = month.join();
            (files, month.unwrap_or_else(|why| resume_unwind(why)))
        });
        files?;
        let mut month = month?;
        empyrean_world_db::number(&mut month.content);
        // The rows have every system that differs from the era's, with those a person switched.
        let mut features = f.features(f.len() - 1);
        for (name, on) in month.content.rules.iter().flat_map(|r| &r.features) {
            features.set(name, *on);
        }
        Ok((month.content, features, month.dataset))
    }

    /// The world's layers up to `layer`, and their restores.
    fn open(
        &self,
        world: &Path,
        layer: &str,
        dumps: Option<&Path>,
    ) -> Result<(Folding, Vec<(String, Restore)>), String> {
        let mut f = empyrean_world_db::world::open_through(world, dumps, Some(layer))?;
        if self.previous.is_some() {
            f.restore_unchanged_pair();
        }
        super::own::restore_files(&mut f, &self.own);
        let recipes = f.restores();
        Ok((f, recipes))
    }

    /// The overlay of `layer`'s `restore`, built in the folder this stages.
    fn restore(
        &self,
        layer: &str,
        restore: &Restore,
        catalogue: &Catalogue,
        dats: &Dats,
        capture: &dyn Fn(&str) -> Option<PathBuf>,
    ) -> Result<Restored, String> {
        let problems = restores::wrong(restore, catalogue);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let recipe = Recipe::from_json(&super::digest::restore_of(restore).recipe)
            .map_err(|e| format!("{layer}/restore.toml: {e}"))?;
        let overlay = self.folder.ready().join(OVERLAY);
        let hand = AtHand::new(dats, capture);
        let without = RefCell::new(Vec::new());
        let fills = crate::restore::build_month(
            &recipe,
            dats,
            capture,
            &|made| {
                let from = (dats, &hand);
                let left = super::own::lay(&self.own, layer, restore, from, made, &self.key)?;
                without.replace(left);
                Ok(())
            },
            self.previous.as_deref(),
            &overlay,
            &self.key,
        )?;
        let without = without.into_inner();
        for line in &without {
            println!("{line}");
        }
        Ok(restores::said(restores::built(overlay, &fills), without))
    }

    /// Write the file `name` beside the pack and the overlay.
    pub(super) fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.folder.ready().join(name);
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(super) fn publish(self, bytes: &[u8]) -> Result<PathBuf, String> {
        let pack = self.folder.ready().join(PACK);
        fs::write(&pack, bytes).map_err(|e| format!("{}: {e}", pack.display()))?;
        if let Some(shard) = &self.shard {
            let (_, _, refusals) = super::cutover::check_pack(&pack, shard)?;
            if !refusals.is_empty() {
                return Err(format!("shard cutover refused:\n{}", refusals.join("\n")));
            }
        }
        Ok(self.folder.publish()?.join(PACK))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a month's folder made beside the others)
    use super::*;

    #[test]
    fn a_copy_that_fails_names_the_file_that_could_not_be_written() {
        let dir = std::env::temp_dir().join(format!("stage-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (from, to) = (dir.join("from"), dir.join("to"));
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("a.dat"), "a").unwrap();
        // A folder is where the copy goes.
        fs::create_dir_all(to.join("a.dat")).unwrap();
        let said = copy(&from, &to).unwrap_err();
        let file = to.join("a.dat").display().to_string();
        assert!(said.starts_with(&file), "{said}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
