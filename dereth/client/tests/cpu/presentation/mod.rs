//! Presentation: the window placement a resolution change produces, the display-mode list
//! the resolution drop-down is filled from, and the per-run crash log, with no device and no dats.

mod crash_log;
mod display_mode_list;
#[cfg(windows)]
mod stack;
mod window_placement;
