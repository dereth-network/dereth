//! Build a separate pack for each layer, including drafts. An unchanged
//! world can still acquire migrations or table rows at the next layer.

use std::fs;
use std::path::{Path, PathBuf};

use empyrean_content::WorldContent;
use empyrean_world_db::layers::Folding;

use super::stage::Destination;

fn write_layers(world: &Path, root: &Path, ids: &[String], c: &WorldContent) -> Result<(), String> {
    for id in ids {
        let pack = super::pack_at(world, id, c, None).map_err(|e| format!("{id}: {e}"))?;
        let dir = root.join(id);
        fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join("world.pack");
        fs::write(&path, pack.bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

pub(super) fn build(world: &Path, folding: Folding, destination: PathBuf) -> Result<bool, String> {
    let folder = Destination::new(destination, "--each")?;
    let root = folder.ready();
    let ids = folding.ids.clone();
    let mut result = Ok(());
    let mut pending = None;
    // The fold hands us the rows only when they change. At the next such
    // layer we know how far the previous rows reach.
    let checks = folding.check_each(&mut |n, mut c| {
        if result.is_err() {
            return;
        }
        if let Some((start, previous)) = pending.take() {
            result = write_layers(world, &root, &ids[start..n], &previous);
        }
        empyrean_world_db::number(&mut c);
        pending = Some((n, c));
    });
    let errors: Vec<_> = checks
        .iter()
        .flat_map(|l| {
            l.errors()
                .into_iter()
                .map(move |e| format!("{}: {e}", l.id))
        })
        .collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    result?;
    let (start, c) = pending.ok_or("no world to build")?;
    write_layers(world, &root, &ids[start..], &c)?;
    let out = folder.publish()?;
    println!("{} packs in {}", ids.len(), out.display());
    Ok(true)
}
