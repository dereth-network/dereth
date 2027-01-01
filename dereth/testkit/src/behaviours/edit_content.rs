//! Edit Content -- what the world builder's content editor promises whoever edits a world with it.
//!
//! Every row is [`TOOLING`]: a player never meets it. They are the promises the rest of the editor
//! rests on, a few broad ones; its other tests are of the editor alone and name no row.
//!
//! One file per subject, so that two changes adding rows at the same time do not edit the same
//! file. [`ROWS`] is in id order; the registry's own test asserts that, and that no id and no
//! evidence handle is repeated anywhere in it.

// `behaviour!` is `#[macro_export]`ed by `mod.rs` above this module's declaration, so it is in
// textual scope here and needs no import.
use super::{Behaviour, Evidence, Tier, TOOLING};

/// This subject's rows, in id order.
pub static ROWS: &[Behaviour] = &[
    behaviour! {
        id: "edit-content.artwork.what-an-update-brings-is-seen-from-its-month-on",
        says: "Artwork an update of a world brings is among the data files of that update's month \
               and of every later one, and of none before it.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-ARTWORK"),
        station: "lyceum-dats::cpu::brought::what_a_world_brings_is_in_its_month_and_the_later_ones_in_either_layout",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.changes.are-undone-redone-and-opened-again-as-they-were",
        says: "A change can be undone and done again, and changes that were kept and are opened \
               again do to the world what they did before.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-UNDO"),
        station: "lyceum-annals::cpu::changes::works::work_is_undone_done_again_and_read_again_as_it_was",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.changes.the-world-shown-is-the-one-its-saved-files-hold",
        says: "While a person changes a world, every month is shown as the world's files will hold \
               it once the changes are saved.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-DRAFT"),
        station: "lyceum-annals::cpu::world::drafts::a_draft_shows_the_world_its_files_will_hold",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.files.nothing-is-downloaded-until-it-is-asked-for",
        says: "The editor says how much a month's data files are to download and shows the month on \
               the nearest files at hand; nothing is downloaded until the person asks for it.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-DOWNLOADS"),
        station: "lyceum-dats::cpu::got::nothing_is_got_until_a_person_asks_for_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.looks.a-thing-is-drawn-in-its-clothing-and-color-as-changed",
        says: "A creature or item is drawn in the clothing and color it has in the month, and \
               follows a change of them and its undoing.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-LOOKS"),
        station: "lyceum-desk::gpu::looks::a_thing_is_seen_in_its_clothes_in_their_color_and_follows_what_is_changed",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "edit-content.map.every-object-and-building-outdoors-is-where-the-game-has-it",
        says: "The map has every object and building the data files put outdoors, each where the \
               game has it.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-MAP"),
        station: "lyceum-stage::dat::places::every_object_and_building_of_the_world_stands_there",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "edit-content.months.a-month-reads-as-the-world-is-built",
        says: "Every month of a world reads in the editor as the world's build has it, and the \
               editor finds the faults the build finds.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-MONTHS"),
        station: "lyceum-annals::cpu::world::parity::the_annals_say_of_any_world_what_its_fold_says",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.play.one-press-serves-the-month-and-joins-it",
        says: "Playing a month makes it ready with the changes in it, serves it, makes the \
               character that is wanted and opens the game with it at the place that is wanted.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-PLAY"),
        station: "lyceum-play::cpu::course::a_month_is_made_ready_served_and_joined_and_the_character_put_where_it_is_wanted",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.review.a-received-change-writes-only-inside-the-world",
        says: "A change somebody sent can write files only inside the world's own folder, whatever \
               names it gives its things.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-STRANGERS"),
        station: "lyceum-annals::cpu::given::writes::a_strangers_change_writes_in_the_worlds_folder_and_nowhere_else",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.review.what-is-accepted-is-merged-and-the-author-gets-an-answer",
        says: "Changes somebody sent are accepted or left one by one; what was accepted is merged \
               into the world, and the review is saved as an answer for whoever sent them.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-REVIEW"),
        station: "lyceum-desk::cpu::given::reviewing::a_review_ends_with_the_answer_and_the_change_in_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.save.what-someone-else-wrote-meanwhile-is-never-overwritten",
        says: "Nothing is written into a world whose files changed since it was read; once it is \
               read again, both changes are in it.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-SAVE"),
        station: "lyceum-annals::cpu::given::writes::what_someone_else_wrote_meanwhile_is_never_written_over",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "edit-content.window.goes-on-after-the-graphics-device-was-lost",
        says: "When the graphics device is lost the window stays open and is drawn whole again on a \
               new one.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-EDIT-CONTENT-DEVICE-LOST"),
        station: "lyceum-window::cpu::device::everything_is_sent_to_the_new_device_and_painted_again",
        tier: Tier::Cpu,
    },
];
