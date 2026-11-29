//! Not ACE (V570): the creation table a world with its own starting areas serves its clients.
//!
//! A world with its own starting areas (its points of interest `Start: <area>`) lists them in the
//! creation table its clients see, one starter area each at its point, so the area a player picks
//! is one the server starts them at: by its name where the world starts characters from its
//! points, and at the table's own location where it starts them from the table. Its data overlay holds the table
//! its land was built with; the world's own is made here, from that table and the world's points,
//! when the server starts ([`CharGen::with_world_starts`], the one writer of it, which `lyceum
//! publish` writes too), and laid over the overlay in a folder of the host's own ([`SERVED`]) as
//! the overlay's next iteration, which the server then reads and patches into its clients: a
//! client that holds the overlay is sent the table alone. A world whose overlay already holds the
//! table it would make serves the overlay as it is.

use std::path::{Path, PathBuf};

use dereth_assets::tables::CharGen;
use dereth_dat::locate::ModernDat;
use dereth_dat::revise::{lay_over_folder, Laid};
use dereth_dat::DatFile;
use dereth_primitives::{CellId, DataId, Frame, Position, Quat, Vec3};
use empyrean_content::WorldDatabase;
use empyrean_entity::enums::PositionType;

/// The creation table's record.
pub const CREATION_TABLE: DataId = DataId(0x0E00_0002);

/// The folder, beside the server's configuration file, a host serves its world's creation table
/// from, laid over the world's data overlay.
pub const SERVED: &str = "served-overlay";

/// The world's points of interest, each with where its weenie sends a character: its starting
/// areas among them.
#[must_use]
pub fn world_points(content: &dyn WorldDatabase) -> Vec<(String, Position)> {
    content.cache_all_points_of_interest();
    content
        .get_points_of_interest_cache()
        .into_iter()
        .filter_map(|(_, poi)| {
            let poi = poi?;
            let weenie = content.get_cached_weenie(poi.weenie_class_id)?;
            let at = weenie.get_position(PositionType::Destination)?;
            let (o, r) = (at.pos(), at.rotation());
            Some((
                poi.name.clone(),
                Position {
                    cell: CellId(at.cell()),
                    frame: Frame {
                        origin: Vec3::new(o.x, o.y, o.z),
                        rotation: Quat {
                            w: r.w,
                            x: r.x,
                            y: r.y,
                            z: r.z,
                        },
                    },
                },
            ))
        })
        .collect()
}

/// The creation table the world serves over `table`, its files', encoded: one starter area for each
/// of its starting areas among `points`. `None` when it has none, or `table` already is it.
#[must_use]
pub fn served_table(table: &CharGen, points: &[(String, Position)]) -> Option<Vec<u8>> {
    let made = table.with_world_starts(points)?;
    (made != *table).then(|| made.encode())
}

/// Lay the creation table `payload` over the data overlay `overlay` (whose base files are `bases`)
/// into `served`, numbered after what `served` held before, else after `overlay`.
///
/// # Errors
/// The overlay's, and a folder that won't be written.
pub fn lay(
    bases: &[(ModernDat, DatFile)],
    overlay: &Path,
    payload: Vec<u8>,
    served: &Path,
) -> Result<(), String> {
    lay_over_folder(
        bases,
        overlay,
        &[Laid {
            target: ModernDat::Portal,
            id: CREATION_TABLE,
            payload,
        }],
        served,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Where the server is to read its world's data overlay from, given the world it serves: the
/// overlay `overlay` with the world's creation table laid over it in `served`, when the world has
/// its own starting areas and its overlay's table, `table`, is another; `None` to read `overlay`
/// as it is.
///
/// # Errors
/// As [`lay`].
pub fn served_overlay(
    table: Option<&CharGen>,
    content: &dyn WorldDatabase,
    bases: impl FnOnce() -> Result<Vec<(ModernDat, DatFile)>, String>,
    overlay: &Path,
    served: &Path,
) -> Result<Option<PathBuf>, String> {
    let Some(table) = table else {
        return Ok(None);
    };
    let Some(payload) = served_table(table, &world_points(content)) else {
        return Ok(None);
    };
    lay(&bases()?, overlay, payload, served)?;
    Ok(Some(served.to_path_buf()))
}
