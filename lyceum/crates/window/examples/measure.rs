//! How long the frames of a window full of table take, on this machine's graphics card and without
//! a window: `cargo run --profile test-release -p lyceum-window --example measure`.
//!
//! What a person waits for after a move of the mouse is one frame that is run, painted and drawn.
//! The two that egui wants after it show nothing new and are run while the display shows the
//! first, so they are told apart: their time is taken off what a move costs altogether.

use std::time::Instant;

use egui::{pos2, vec2};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::{theme, Mark};
use lyceum_window::{App, Counts, Frame, Gpu, Needs, Offscreen, Setup};

const ROWS: usize = 400_000;
/// Enough to fill the widest window.
const COLUMNS: usize = 60;
/// How often everything is done.
const TIMES: usize = 300;

/// A window that is all table.
struct Sheet {
    columns: Vec<Column<'static>>,
    state: TableState,
}

impl Sheet {
    #[allow(clippy::unnecessary_wraps)] // what a window is opened with
    fn new(setup: &mut Setup<'_>) -> Result<Self, String> {
        theme::put_on(setup.ctx);
        let columns = (0..COLUMNS)
            .map(|c| match c {
                0 => Column::new("name", "Name").width(200.0),
                c if c % 7 == 2 => Column::new(format!("c{c}"), "Kind").width(80.0),
                c => Column::new(format!("c{c}"), format!("Value {c}"))
                    .width(64.0)
                    .numbers(),
            })
            .collect();
        Ok(Self {
            columns,
            state: TableState::default(),
        })
    }
}

impl App for Sheet {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame<'_>) {
        Table::new("sheet", &self.columns, ROWS)
            .editable()
            .stuck(1)
            .show(ui, &mut self.state, cell);
    }
}

/// Every cell has something in it, and no two rows the same.
fn cell(row: usize, column: usize) -> Cell<'static> {
    const KINDS: [&str; 6] = ["Axe", "Bow", "Crossbow", "Dagger", "Spear", "Sword"];
    let n = (row + 1).wrapping_mul(2_654_435_761).rotate_left(7) ^ (column * 7919);
    match column {
        0 => Cell::new(format!("Marrow Hammer of Row {row}")),
        c if c % 7 == 2 => Cell::new(KINDS[n % KINDS.len()]),
        _ if n.is_multiple_of(41) => Cell::new((n % 6000).to_string()).mark(Mark::Changed),
        _ => Cell::new((n % 6000).to_string()),
    }
}

/// Something a person does, the so-manieth time.
type Act<'a> = dyn Fn(&mut Offscreen<Sheet>, usize) + 'a;

/// What a thing that was done `TIMES` times took.
struct Took {
    /// Until the window is at rest again, from the shortest to the longest.
    ours: Vec<f64>,
    /// And from then on until the card has drawn it.
    card: Vec<f64>,
    cost: Counts,
}

fn time(
    window: &mut Offscreen<Sheet>,
    gpu: &Gpu,
    mut act: impl FnMut(&mut Offscreen<Sheet>, usize),
) -> Took {
    let before = window.counts();
    let (mut ours, mut card) = (Vec::new(), Vec::new());
    for i in 0..TIMES {
        let since = Instant::now();
        act(window, i);
        ours.push(since.elapsed().as_secs_f64() * 1000.0);
        let since = Instant::now();
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        card.push(since.elapsed().as_secs_f64() * 1000.0);
    }
    ours.sort_unstable_by(f64::total_cmp);
    card.sort_unstable_by(f64::total_cmp);
    Took {
        ours,
        card,
        cost: window.counts() - before,
    }
}

/// The one in the middle, and the one that only one of twenty is longer than.
fn of(times: &[f64]) -> (f64, f64) {
    (times[times.len() / 2], times[times.len() * 19 / 20])
}

#[allow(clippy::cast_precision_loss)] // a window's size, and a few thousand frames
fn main() -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let card = gpu.adapter.get_info();
    println!("{} ({})", card.name, card.backend);
    println!("In brackets: what one frame of twenty takes longer than.");
    for (size, scale) in [
        ([1920, 1080], 1.0),
        ([3840, 2160], 2.0),
        ([3840, 2160], 1.0),
    ] {
        let mut window = Offscreen::new(&gpu, size, scale, Sheet::new)?;
        // What a script finds things by is not made in a window.
        window.ctx().disable_accesskit();
        let [wide, high] = size.map(|v| v as f32 / scale);
        window.move_to(pos2(wide / 2.0, high / 2.0));
        println!("\n{} x {} at scale {scale}", size[0], size[1]);

        let still = time(&mut window, &gpu, |w, _| {
            w.wake();
        });
        let (still, slow) = of(&still.ours);
        println!(
            "  {:<32}{still:>6.2} ms ({slow:.2})",
            "a frame that shows nothing new"
        );
        let point = |i: usize| pos2(wide / 2.0, high / 2.0 + (i % 9 + 1) as f32 * theme::ROW);
        let acts: [(&str, &Act); 3] = [
            ("the pointer goes to another row", &|w, i| {
                w.move_to(point(i));
            }),
            ("the wheel turns by three rows", &|w, _| {
                w.wheel(vec2(0.0, -1.0));
            }),
            ("a view of nothing but new rows", &|w, i| {
                w.app_mut().state.go_to_row((i * 7919) % ROWS);
                w.wake();
            }),
        ];
        for (what, act) in acts {
            let took = time(&mut window, &gpu, act);
            let times = TIMES as f64;
            let painted = took.cost.painted as f64 / times;
            let others = (took.cost.run as f64 / times - painted) * still;
            let a_frame = |ms: f64| (ms - others) / painted;
            let (ours, slow) = of(&took.ours);
            let each = |v: u64| v as f64 / took.cost.painted as f64;
            println!(
                "  {what:<32}{:>6.2} ms ({:.2}) for each of {painted:.0} frames, {:.2} ms on the card, \
                 {:.0} vertices, {:.0} KB",
                a_frame(ours),
                a_frame(slow),
                of(&took.card).0,
                each(took.cost.vertices),
                each(took.cost.bytes) / 1024.0,
            );
        }
    }
    Ok(())
}
