//! The data files of an era, as a sentence names them.

use dereth_dat::{ContainerEra, FileSet, ModernDat};
use dereth_primitives::EraId;

/// An era's files as a sentence names them.
#[must_use]
pub fn files_of(era: EraId) -> String {
    let set = file_set(era);
    let name = |t| set.name(t).unwrap_or_default();
    match era.container_era() {
        ContainerEra::Classic => format!(
            "the {} files ({} and {})",
            era_name(era),
            name(ModernDat::Portal),
            name(ModernDat::Cell)
        ),
        ContainerEra::Modern => {
            format!("the {} files ({})", era_name(era), name(ModernDat::Portal))
        }
    }
}

/// The files of `era`: their names on disk and their layout.
#[must_use]
pub const fn file_set(era: EraId) -> FileSet {
    FileSet::of_era(era.container_era())
}

/// An era's name as a sentence says it.
#[must_use]
pub const fn era_name(era: EraId) -> &'static str {
    match era {
        EraId::Launch => "Launch",
        EraId::Infiltration => "Infiltration",
        EraId::Eor => "end-of-retail",
        EraId::NewDereth => "New Dereth",
    }
}
