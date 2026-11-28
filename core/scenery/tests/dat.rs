//! The scenery layer's records against the retail files.

use dereth_primitives::DataId;
use dereth_scenery::layer::{FIRST_TILE, HEAD};

/// The layer's records lie past the one placeholder record of the retail portal file's
/// material-instance range, where it holds nothing else: a world's layer overlays nothing of
/// retail's, and no retail world reads as having a layer.
///
/// Behaviour: none (the layer's own record ids against the 2013 portal file)
#[test]
fn the_layers_record_range_is_empty_in_the_retail_portal_file() {
    dereth_dat::testing::require_dats();
    let store = dereth_dat::RetailDatStore::open_dir(&dereth_dat::testing::dat_dir())
        .expect("the retail files");
    let portal = store.portal();
    let held: Vec<DataId> = portal
        .iter_ids()
        .filter(|id| (FIRST_TILE..=HEAD).contains(&id.0))
        .collect();
    assert!(
        held.is_empty(),
        "retail records in the layer's range: {held:08X?}"
    );
    assert!(
        portal.iter_ids().count() > 70_000,
        "the whole portal file was read"
    );
}
