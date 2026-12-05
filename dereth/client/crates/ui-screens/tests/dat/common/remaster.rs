//! The remaster's part of the Client Options page, read off the shared options set.
//!
//! The options carry the remaster only in a build that has it, and a test run that builds this
//! crate beside one that turns it on (the classic interface's tests do) gets that build. The page
//! then ends with the remaster's heading and rows, and the store holds its preferences. Every
//! count below is zero in a build without it, so a test adds them to the counts of the page as
//! it is without the remaster and holds in either build.

use dereth_client_contract::options::interface::Interface;
use dereth_client_contract::options::remaster;
use dereth_client_contract::options::sheet::{self, PageId, Row, Value};

/// The remaster's heading on the modern Client Options page, with the rows that page offers.
fn offered() -> Vec<&'static Row> {
    sheet::headings_for(PageId::Client, Interface::Modern)
        .filter(|(h, _)| h.title == remaster::HEADING)
        .flat_map(|(_, rows)| rows)
        .collect()
}

/// Whether this build's Client Options page has the remaster's heading.
pub(crate) fn built_in() -> bool {
    !offered().is_empty()
}

/// The remaster's heading as the page writes it, in a build with it.
pub(crate) fn heading() -> Option<&'static str> {
    built_in().then_some(remaster::HEADING)
}

/// The remaster's headings on the page: one in a build with it.
pub(crate) fn headings() -> usize {
    usize::from(built_in())
}

/// The remaster's options the modern page builds: each of its rows that edits a preference,
/// less the art pack's box, which stays off the page while no pack is open.
pub(crate) fn options() -> usize {
    offered()
        .into_iter()
        .filter_map(Row::preference)
        .filter(|p| !remaster::left_off(p))
        .count()
}

/// The remaster's check boxes the modern page builds: its own box and each of its features',
/// less the art pack's while no pack is open.
pub(crate) fn checks() -> usize {
    offered()
        .into_iter()
        .filter_map(|r| match r.value {
            Value::Check(p) => Some(p),
            _ => None,
        })
        .filter(|p| !remaster::left_off(p))
        .count()
}

/// The rows the remaster adds to the page's option box: its options, its heading and the
/// separator before it.
pub(crate) fn box_rows() -> usize {
    options() + 2 * headings()
}

/// The remaster's drop-downs the page builds.
pub(crate) fn menus() -> usize {
    offered()
        .into_iter()
        .filter(|r| matches!(r.value, Value::Menu(_)))
        .count()
}

/// The entries of the remaster's drop-downs: its render scales, god ray strengths, scenery
/// distances and reflection sizes. They are the remaster's own lists, not the registry's.
pub(crate) fn menu_entries() -> usize {
    if menus() == 0 {
        return 0;
    }
    remaster::SCALE_CHOICES.len()
        + remaster::GOD_RAYS_CHOICES.len()
        + remaster::SCENERY_CHOICES.len()
        + remaster::REFLECTIONS_CHOICES.len()
}

/// The remaster's preferences the value store registers: every one its heading names, whether
/// or not this build's page shows its row.
pub(crate) fn preferences() -> usize {
    sheet::page(PageId::Client)
        .headings
        .iter()
        .filter(|h| h.title == remaster::HEADING)
        .flat_map(|h| h.rows.iter())
        .filter_map(Row::preference)
        .count()
}
