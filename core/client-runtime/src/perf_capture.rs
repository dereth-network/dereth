//! The performance capture (`@perfcapture`, CD-report-commands): every frame's time for a few
//! seconds, where it went on the processor, step by step and in the presentation's own parts,
//! each pass's time on the GPU where the device times them, and how much the frame drew, saved to
//! a file with what `@report` says about the frame.
//!
//! Nothing is kept while no capture runs. While one does, a frame costs one row of text.
//!
//! The file is a few lines of `# name: value` saying what was recorded, then a table with a
//! header row and a row a frame:
//!
//! - `frame`: the frame's number in the capture;
//! - `frame_ms`: from the start of the frame before to the start of this one;
//! - the frame loop's steps, milliseconds each, in the order a frame runs them (`ui_queue` to
//!   `pace`, [`STEP_COLUMNS`](crate::perf_capture::STEP_COLUMNS));
//! - the presentation's parts: `walk` (the walk that records the frame's draws) and `remaster`
//!   (the remaster's time on the processor);
//! - what the frame drew: `draws` (the draws the walk issued on the device, next to none while the
//!   remaster draws the world), `cells` (the cells the walk drew), `objects` (the objects whose
//!   parts reached the draw), and the remaster's draw items, `items` in its G-buffer and
//!   `forward` in its forward pass, empty while it is off;
//! - `gpu_total`, the sum of the passes' GPU times;
//! - `gpu_passes`: each pass's GPU time, as `name=ms` a space between;
//! - `device_frame`, the device's number of the frame, and `gpu_frame`, the device's number of
//!   the frame the GPU times measured: they are a few frames late, so the two differ by the lag;
//! - what the remaster asked of the device for its frame: `remaster_draws` (draws one by one),
//!   `remaster_indirect` (indirect draw calls, each drawing as many as its commands say) and
//!   `remaster_dispatches`, empty while it is off;
//! - the parts of the login events and of the interface step, milliseconds each
//!   ([`SUB_STEP_COLUMNS`](crate::perf_capture::SUB_STEP_COLUMNS));
//! - `offset_calls`, how many times the frame asked for the local time zone's offset,
//!   `offset_asked`, how many of those the host answered rather than a kept answer, and
//!   `offset_ms`, the time the host's answers took.
//!
//! The GPU's times are those the device has handed back by the frame, a few frames late, each
//! set on one row only: a row with no new set leaves `gpu_total`, `gpu_passes` and `gpu_frame`
//! empty.
//!
//! A frame drawn without the world (in a portal's tunnel) leaves what the world's parts took and
//! drew empty too: `walk`, `remaster`, `draws`, `cells`, `objects`, `items`, `forward` and the
//! `remaster_` counts.

use std::fmt::Write as _;

use crate::frame::{FrameStep, SubStep, STEPS, SUB_STEPS};
use crate::platform::clock::OffsetCost;
use crate::report::PresentCosts;

/// The columns of the frame loop's steps, in [`FrameStep::ORDER`].
pub const STEP_COLUMNS: [&str; STEPS] = [
    "ui_queue",
    "clock",
    "window_events",
    "network",
    "login_events",
    "packets",
    "asset_cache",
    "ui",
    "world",
    "prepare_device",
    "begin_frame",
    "draw_world",
    "present_frame",
    "pace",
];

/// The columns of the parts of steps, in [`SubStep::ORDER`].
pub const SUB_STEP_COLUMNS: [&str; SUB_STEPS] = [
    "logon_drain",
    "hud_events",
    "hook_chat",
    "bulk_records",
    "logon_checks",
    "ui_interface",
    "ui_input",
];

/// The table's header row.
#[must_use]
pub fn header() -> String {
    let mut h = String::from("frame,frame_ms");
    for c in STEP_COLUMNS {
        h.push(',');
        h.push_str(c);
    }
    h.push_str(",walk,remaster,draws,cells,objects,items,forward,gpu_total,gpu_passes");
    h.push_str(",device_frame,gpu_frame,remaster_draws,remaster_indirect,remaster_dispatches");
    for c in SUB_STEP_COLUMNS {
        h.push(',');
        h.push_str(c);
    }
    h.push_str(",offset_calls,offset_asked,offset_ms");
    h
}

/// What a frame's steps did inside them, for the capture: the seconds each part of a step took
/// ([`SubStep`]), and what asking for the local offset cost.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameDetail {
    pub subs: [f32; SUB_STEPS],
    pub offset: OffsetCost,
}

/// A frame is a hitch when it takes more than this many times the median frame.
pub const HITCH: f32 = 2.0;

/// A capture that is recording.
#[derive(Debug, Clone)]
pub struct PerfCapture {
    /// How long to record, seconds of the frame loop's clock.
    seconds: f64,
    /// The frame loop's clock when the capture began: the start of the first whole frame after
    /// the command, `None` until then.
    started: Option<f64>,
    /// The chat window the command came from, which the answer goes to.
    pub window: u32,
    /// What `@report` said as the capture began.
    pub report: String,
    /// The table's rows so far.
    rows: String,
    /// Each frame's time, milliseconds.
    frame_ms: Vec<f32>,
}

/// What a finished capture found.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CaptureSummary {
    pub frames: usize,
    pub median_ms: f32,
    pub p95_ms: f32,
    pub worst_ms: f32,
    /// Frames longer than [`HITCH`] times the median.
    pub hitches: usize,
}

impl CaptureSummary {
    /// The summary as one plain sentence.
    #[must_use]
    pub fn sentence(&self) -> String {
        let hitches = if self.hitches == 1 {
            "1 hitch".to_owned()
        } else {
            format!("{} hitches", self.hitches)
        };
        format!(
            "{} frames: median {:.1} ms, 95% under {:.1} ms, worst {:.1} ms, {hitches}.",
            self.frames, self.median_ms, self.p95_ms, self.worst_ms
        )
    }
}

/// The value a share `p` of the way up `sorted`.
fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    // LINT-OK: an index into a list of at most a few hundred thousand frames.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let i = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

/// `list` as `name=ms`, a space between.
fn pairs(list: &[(&'static str, f32)]) -> String {
    let mut out = String::new();
    for (name, ms) in list {
        if !out.is_empty() {
            out.push(' ');
        }
        let _ = write!(out, "{}={ms:.3}", name.replace(' ', "_"));
    }
    out
}

impl PerfCapture {
    /// A capture of `seconds`, answering in `window`, with what `@report` says. It starts with
    /// the next frame ([`Self::frame`]).
    #[must_use]
    pub fn new(seconds: u32, window: u32, report: String) -> Self {
        Self {
            seconds: f64::from(seconds),
            started: None,
            window,
            report,
            rows: String::new(),
            frame_ms: Vec::new(),
        }
    }

    /// A frame is starting, and the frame loop's clock read `now` in the frame before it: the
    /// first time, the capture starts; after that, the frame before is recorded with `record`.
    /// Whether the capture has recorded its seconds.
    pub fn frame(&mut self, now: f64, record: impl FnOnce(&mut Self)) -> bool {
        let Some(started) = self.started else {
            self.started = Some(now);
            return false;
        };
        record(self);
        // A microsecond's grace, so seconds made of whole steps of a stepped clock end on the
        // step that completes them.
        now - started >= self.seconds - 1e-6
    }

    /// How many frames it has recorded.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.frame_ms.len()
    }

    /// `gpu_total` and `gpu_passes` for a frame: a set that came back since the last row, or
    /// empty fields.
    fn gpu_fields(&mut self, c: &PresentCosts) {
        if c.gpu_new {
            let gpu: f32 = c.gpu.iter().map(|(_, ms)| ms).sum();
            let _ = write!(self.rows, ",{gpu:.3},\"{}\"", pairs(&c.gpu));
        } else {
            self.rows.push_str(",,\"\"");
        }
    }

    /// Record one frame: `interval` seconds since the frame before began, `steps` seconds in
    /// each of its steps, what the presentation's parts took, and what the steps did inside them.
    pub fn record(
        &mut self,
        interval: f32,
        steps: &[f32; STEPS],
        costs: Option<&PresentCosts>,
        detail: &FrameDetail,
    ) {
        let ms = interval * 1000.0;
        let _ = write!(self.rows, "{},{ms:.3}", self.frame_ms.len());
        for step in FrameStep::ORDER {
            let _ = write!(self.rows, ",{:.3}", steps[step.index()] * 1000.0);
        }
        let some = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        let some64 = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
        match costs {
            Some(c) if c.world_undrawn => {
                self.rows.push_str(",,,,,,,");
                self.gpu_fields(c);
                let gpu_frame = c.gpu_frame.filter(|_| c.gpu_new);
                let _ = write!(
                    self.rows,
                    ",{},{},,,",
                    some64(c.device_frame),
                    some64(gpu_frame)
                );
            }
            Some(c) => {
                let _ = write!(
                    self.rows,
                    ",{:.3},{:.3},{},{},{},{},{}",
                    c.walk,
                    c.remaster,
                    c.draws,
                    c.cells,
                    c.objects,
                    some(c.items),
                    some(c.forward),
                );
                self.gpu_fields(c);
                let gpu_frame = c.gpu_frame.filter(|_| c.gpu_new);
                let _ = write!(
                    self.rows,
                    ",{},{},{},{},{}",
                    some64(c.device_frame),
                    some64(gpu_frame),
                    some(c.remaster_draws),
                    some(c.remaster_indirect),
                    some(c.remaster_dispatches),
                );
            }
            None => self.rows.push_str(",,,,,,,,,\"\",,,,,"),
        }
        for sub in SubStep::ORDER {
            let _ = write!(self.rows, ",{:.3}", detail.subs[sub.index()] * 1000.0);
        }
        let _ = write!(
            self.rows,
            ",{},{},{:.3}",
            detail.offset.calls,
            detail.offset.asked,
            detail.offset.secs * 1000.0
        );
        self.rows.push('\n');
        self.frame_ms.push(ms);
    }

    /// What the frames recorded so far found.
    #[must_use]
    pub fn summary(&self) -> CaptureSummary {
        let mut sorted = self.frame_ms.clone();
        sorted.sort_by(f32::total_cmp);
        let median = percentile(&sorted, 0.5);
        CaptureSummary {
            frames: sorted.len(),
            median_ms: median,
            p95_ms: percentile(&sorted, 0.95),
            worst_ms: sorted.last().copied().unwrap_or(0.0),
            hitches: sorted.iter().filter(|ms| **ms > HITCH * median).count(),
        }
    }

    /// The file: what was recorded, then the table. `context` is more `name: value` lines for
    /// the head (the GPU, its driver, the present mode).
    #[must_use]
    pub fn file_text(&self, context: &[(&str, String)]) -> String {
        let s = self.summary();
        let mut out = String::from("# Dereth performance capture\n");
        let _ = writeln!(out, "# report: {}", self.report);
        for (name, value) in context {
            let _ = writeln!(out, "# {name}: {}", value.replace(['\r', '\n'], " "));
        }
        let _ = writeln!(out, "# seconds: {}", self.seconds);
        let _ = writeln!(out, "# frames: {}", s.frames);
        let _ = writeln!(
            out,
            "# frame ms: median {:.3}, p95 {:.3}, worst {:.3}, hitches {}",
            s.median_ms, s.p95_ms, s.worst_ms, s.hitches
        );
        out.push_str(&header());
        out.push('\n');
        out.push_str(&self.rows);
        out
    }
}

/// The file's name for a capture finished at `unix_secs` in a zone `utc_offset` seconds east:
/// `perf-capture-YYYYMMDD-HHMMSS.csv`, local time.
#[must_use]
pub fn file_name(unix_secs: i64, utc_offset: i32) -> String {
    let t = unix_secs + i64::from(utc_offset);
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // The civil date of a day count from 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "perf-capture-{year:04}{month:02}{day:02}-{:02}{:02}{:02}.csv",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the capture file's own arithmetic and form; the command that writes it is
    //! asserted through the whole client).
    use super::*;

    #[test]
    fn the_summary_counts_frames_and_names_the_median_the_tail_and_the_hitches() {
        let mut c = PerfCapture::new(1, 1, "dereth report 1".into());
        let steps = [0.001; STEPS];
        for ms in [10.0_f32, 10.0, 11.0, 12.0, 40.0] {
            c.record(ms / 1000.0, &steps, None, &FrameDetail::default());
        }
        let s = c.summary();
        assert_eq!(s.frames, 5);
        assert!((s.median_ms - 11.0).abs() < 1e-3, "{s:?}");
        assert!((s.worst_ms - 40.0).abs() < 1e-3);
        assert_eq!(s.hitches, 1);
        assert_eq!(
            s.sentence(),
            "5 frames: median 11.0 ms, 95% under 40.0 ms, worst 40.0 ms, 1 hitch."
        );
    }

    #[test]
    fn every_row_has_a_value_or_an_empty_field_for_every_column() {
        let mut c = PerfCapture::new(1, 1, "dereth report 1".into());
        let steps = [0.002; STEPS];
        c.record(0.016, &steps, None, &FrameDetail::default());
        c.record(
            0.017,
            &steps,
            Some(&PresentCosts {
                walk: 1.0,
                gpu: vec![("sky", 0.25), ("lighting", 1.5)],
                gpu_new: true,
                remaster: 0.5,
                ..PresentCosts::default()
            }),
            &FrameDetail::default(),
        );
        let text = c.file_text(&[("gpu", "a card".into())]);
        let table: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        let columns = header().split(',').count();
        assert_eq!(table[0], header());
        assert_eq!(table.len(), 3);
        for row in &table[1..] {
            // The pass lists are quoted and hold no commas.
            assert_eq!(row.split(',').count(), columns, "{row}");
        }
        assert!(
            table[2].contains("\"sky=0.250 lighting=1.500\""),
            "{}",
            table[2]
        );
        assert!(
            table[2].contains(",1.750,"),
            "the GPU's total: {}",
            table[2]
        );
        assert!(text.contains("# gpu: a card\n"));
    }

    #[test]
    fn each_row_names_what_the_frame_drew_and_its_steps_under_their_columns() {
        let mut c = PerfCapture::new(1, 1, "dereth report 1".into());
        let mut steps = [0.0; STEPS];
        steps[FrameStep::DrawWorld.index()] = 0.020;
        steps[FrameStep::PresentFrame.index()] = 0.004;
        // A frame from the classic look, then one from the remaster; the clock steps a thirtieth.
        let mut now = 0.0;
        let mut frames = [
            PresentCosts {
                walk: 3.0,
                draws: 2900,
                cells: 41,
                objects: 120,
                ..PresentCosts::default()
            },
            PresentCosts {
                walk: 1.5,
                remaster: 18.0,
                gpu: vec![("cull", 0.5), ("g-buffer", 4.0)],
                gpu_new: true,
                draws: 2,
                cells: 41,
                objects: 118,
                items: Some(3100),
                forward: Some(240),
                ..PresentCosts::default()
            },
        ]
        .into_iter();
        assert!(!c.frame(now, |_| {}));
        let mut done = false;
        while !done {
            now += 1.0 / 30.0;
            let costs = frames.next();
            done = c.frame(now, |c| {
                c.record(1.0 / 30.0, &steps, costs.as_ref(), &FrameDetail::default());
            });
        }
        let text = c.file_text(&[]);
        let mut table = text.lines().filter(|l| !l.starts_with('#'));
        let names: Vec<&str> = table.next().unwrap_or_default().split(',').collect();
        let rows: Vec<Vec<&str>> = table.map(|r| r.split(',').collect()).collect();
        assert_eq!(rows.len(), 30, "a second of thirtieths");
        let field = |row: usize, name: &str| {
            let at = names.iter().position(|n| *n == name).unwrap_or(usize::MAX);
            rows[row].get(at).copied().unwrap_or("missing")
        };
        assert_eq!(field(0, "draw_world"), "20.000");
        assert_eq!(field(0, "present_frame"), "4.000");
        assert_eq!(field(0, "draws"), "2900");
        assert_eq!(field(0, "cells"), "41");
        assert_eq!(field(0, "objects"), "120");
        assert_eq!(
            field(0, "items"),
            "",
            "the classic look has no remaster items"
        );
        assert_eq!(field(1, "remaster"), "18.000");
        assert_eq!(field(1, "items"), "3100");
        assert_eq!(field(1, "forward"), "240");
        assert_eq!(field(1, "gpu_total"), "4.500");
        assert_eq!(field(1, "gpu_passes"), "\"cull=0.500 g-buffer=4.000\"");
        assert_eq!(
            field(2, "draws"),
            "",
            "a frame with nothing timed leaves the counts empty"
        );
    }

    #[test]
    fn a_capture_starts_with_the_frame_after_the_command_and_ends_on_its_last_whole_step() {
        let step = 1.0 / 30.0;
        let mut c = PerfCapture::new(1, 1, String::new());
        let mut now = 5.0;
        let mut frames = 0;
        assert!(
            !c.frame(now, |_| frames += 1),
            "the first frame only starts it"
        );
        let mut done = false;
        while !done {
            now += step;
            done = c.frame(now, |c| {
                c.record(0.016, &[0.0; STEPS], None, &FrameDetail::default());
                frames += 1;
            });
        }
        assert_eq!(frames, 30, "a second of thirtieths");
        assert_eq!(c.frames(), 30);
    }

    /// The table as rows of fields under their column names.
    fn table(c: &PerfCapture) -> (Vec<String>, Vec<Vec<String>>) {
        let text = c.file_text(&[]);
        let mut lines = text.lines().filter(|l| !l.starts_with('#'));
        let names = lines
            .next()
            .unwrap_or_default()
            .split(',')
            .map(str::to_owned)
            .collect();
        let rows = lines
            .map(|r| r.split(',').map(str::to_owned).collect())
            .collect();
        (names, rows)
    }

    fn field<'a>(names: &[String], row: &'a [String], name: &str) -> &'a str {
        let at = names.iter().position(|n| n == name).unwrap_or(usize::MAX);
        row.get(at).map_or("missing", String::as_str)
    }

    #[test]
    fn a_set_of_gpu_times_is_written_on_one_row_with_the_frame_it_measured() {
        let mut c = PerfCapture::new(1, 1, String::new());
        let steps = [0.0; STEPS];
        let detail = FrameDetail::default();
        let drawn = |device_frame: u64| PresentCosts {
            remaster: 9.0,
            device_frame: Some(device_frame),
            remaster_draws: Some(12),
            remaster_indirect: Some(30),
            remaster_dispatches: Some(7),
            ..PresentCosts::default()
        };
        // Frame 100 brings the times of frame 97; frame 101 brings none; frame 102 brings 98's.
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                gpu: vec![("g-buffer", 4.0), ("upscale", 1.0)],
                gpu_new: true,
                gpu_frame: Some(97),
                ..drawn(100)
            }),
            &detail,
        );
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                // What the device held last is not new, so it is not written again.
                gpu: vec![("g-buffer", 4.0), ("upscale", 1.0)],
                gpu_frame: Some(97),
                ..drawn(101)
            }),
            &detail,
        );
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                gpu: vec![("g-buffer", 4.5)],
                gpu_new: true,
                gpu_frame: Some(98),
                ..drawn(102)
            }),
            &detail,
        );
        let (names, rows) = table(&c);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.len(), names.len(), "{row:?}");
        }
        let f = |row: usize, name: &str| field(&names, &rows[row], name).to_owned();
        assert_eq!(f(0, "device_frame"), "100");
        assert_eq!(f(0, "gpu_frame"), "97");
        assert_eq!(f(0, "gpu_total"), "5.000");
        assert_eq!(f(0, "gpu_passes"), "\"g-buffer=4.000 upscale=1.000\"");
        assert_eq!(f(1, "device_frame"), "101");
        assert_eq!(f(1, "gpu_frame"), "", "no new set: nothing repeated");
        assert_eq!(f(1, "gpu_total"), "");
        assert_eq!(f(1, "gpu_passes"), "\"\"");
        assert_eq!(f(2, "gpu_frame"), "98");
        assert_eq!(f(2, "gpu_total"), "4.500");
        assert_eq!(f(1, "remaster_draws"), "12");
        assert_eq!(f(1, "remaster_indirect"), "30");
        assert_eq!(f(1, "remaster_dispatches"), "7");
    }

    #[test]
    fn a_frame_drawn_without_the_world_leaves_what_the_world_took_and_drew_empty() {
        let mut c = PerfCapture::new(1, 1, String::new());
        let steps = [0.0; STEPS];
        let detail = FrameDetail::default();
        let held = PresentCosts {
            walk: 2.0,
            remaster: 9.0,
            draws: 4,
            cells: 14,
            objects: 11,
            items: Some(250),
            forward: Some(99),
            remaster_draws: Some(12),
            remaster_indirect: Some(30),
            remaster_dispatches: Some(7),
            ..PresentCosts::default()
        };
        // Frame 100 draws the world; 101 and 102 are a portal's tunnel, still holding 100's
        // costs, and 102 brings a late set of GPU times.
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                device_frame: Some(100),
                ..held.clone()
            }),
            &detail,
        );
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                device_frame: Some(101),
                world_undrawn: true,
                ..held.clone()
            }),
            &detail,
        );
        c.record(
            0.016,
            &steps,
            Some(&PresentCosts {
                device_frame: Some(102),
                world_undrawn: true,
                gpu: vec![("g-buffer", 4.0)],
                gpu_new: true,
                gpu_frame: Some(99),
                ..held.clone()
            }),
            &detail,
        );
        let (names, rows) = table(&c);
        for row in &rows {
            assert_eq!(row.len(), names.len(), "{row:?}");
        }
        let f = |row: usize, name: &str| field(&names, &rows[row], name).to_owned();
        let world = [
            "walk",
            "remaster",
            "draws",
            "cells",
            "objects",
            "items",
            "forward",
            "remaster_draws",
            "remaster_indirect",
            "remaster_dispatches",
        ];
        assert_eq!(f(0, "remaster"), "9.000");
        assert_eq!(f(0, "items"), "250");
        assert_eq!(f(0, "remaster_dispatches"), "7");
        for row in [1, 2] {
            for name in world {
                assert_eq!(f(row, name), "", "row {row}, {name}: nothing repeated");
            }
        }
        assert_eq!(f(1, "device_frame"), "101");
        assert_eq!(f(1, "gpu_total"), "");
        assert_eq!(f(2, "device_frame"), "102");
        assert_eq!(f(2, "gpu_total"), "4.000", "a late set is still written");
        assert_eq!(f(2, "gpu_frame"), "99");
    }

    #[test]
    fn the_parts_of_steps_and_the_offsets_cost_are_written_under_their_columns() {
        let mut c = PerfCapture::new(1, 1, String::new());
        let mut detail = FrameDetail::default();
        detail.subs[SubStep::LogonDrain.index()] = 0.000_5;
        detail.subs[SubStep::HudEvents.index()] = 0.025;
        detail.subs[SubStep::Interface.index()] = 0.002;
        detail.offset = OffsetCost {
            calls: 9,
            asked: 1,
            secs: 0.024,
        };
        c.record(0.04, &[0.0; STEPS], None, &detail);
        let (names, rows) = table(&c);
        assert_eq!(rows[0].len(), names.len(), "{:?}", rows[0]);
        let f = |name: &str| field(&names, &rows[0], name).to_owned();
        assert_eq!(f("logon_drain"), "0.500");
        assert_eq!(f("hud_events"), "25.000");
        assert_eq!(f("ui_interface"), "2.000");
        assert_eq!(f("bulk_records"), "0.000");
        assert_eq!(f("offset_calls"), "9");
        assert_eq!(f("offset_asked"), "1");
        assert_eq!(f("offset_ms"), "24.000");
        // The columns before keep their places: the new ones come after the GPU's passes.
        let at = |n: &str| names.iter().position(|c| c == n).unwrap_or(usize::MAX);
        assert!(at("gpu_passes") < at("device_frame"));
        assert_eq!(at("frame"), 0);
        assert_eq!(names.last().map(String::as_str), Some("offset_ms"));
    }

    #[test]
    fn the_file_is_named_for_the_local_time_it_was_saved() {
        // 2026-10-16 14:22:33 UTC, two hours east.
        assert_eq!(
            file_name(1_792_160_553, 7200),
            "perf-capture-20261016-162233.csv"
        );
        assert_eq!(file_name(0, 0), "perf-capture-19700101-000000.csv");
    }
}
