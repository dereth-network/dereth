//! The per-frame order, and the recorder that asserts it.
//!
//! `FrameStep` transcribes the per-frame order one-for-one. The outer client frame prepends
//! exactly one call.
//!
//! The order is asserted by a recording harness, not by eyeball, and that is what
//! `FrameRecorder` is for: [`crate::app::App::frame`] pushes a step before performing it, and
//! the test compares the recording against `FrameStep::ORDER`.
//!
//! The recorder stores nothing. A step is one
//! [`crate::frame_events::FrameEvent::Step`] in the frame's event log, pushed by the same call
//! that records everything else the frame did, and `FrameRecorder` is the borrowed view of that
//! log's step order. There is one store, not two.
//!
//! A step is recorded whether or not anything performs it yet, so the recording says what a frame
//! *is*, and filling a step in turns a hole into a call without moving anything.

/// One operation in the client's per-frame order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStep {
    /// The gameplay client prepends UI-queue simulation and chains the base.
    UiQueueStep,
    /// 1. Update the timer, sampled **once** per frame; every consumer reads the same
    ///    value. "Sampling the clock more than once per frame changes physics results."
    ClockSample,
    /// 2. Run the event loop. **If it returns true, the frame returns false
    ///    immediately** — the network is not pumped and no frame is drawn.
    ProcessWindowEvents,
    /// 3. Advance the client network.
    NetworkStep,
    /// 4. Process the login events.
    LoginEvents,
    /// 5. Advance the packet controller.
    PacketStep,
    /// 6. advance the database cache.
    AssetCacheStep,
    /// 7. Advance the UI element manager — **where the phase state machine
    ///    advances**, via a global message broadcast with arguments `(3, 0)`.
    UiStep,
    /// 8. Advance smart-box world simulation.
    WorldViewStep,
    /// 9. Prepare the graphics device — lost-device check plus changed prefs.
    PrepareDevice,
    /// 10. Start the scene frame — advance the scene timestamp, `Clear(7, black, z=1.0)`,
    ///     `BeginScene()`.
    BeginFrame,
    /// 11. Draw the 3D world; a no-op while the world is hidden.
    DrawWorld,
    /// 12. End the frame with the 2D UI overlay, `EndScene`, and `Present`.
    PresentFrame,
    /// 13. Pace the completed frame.
    PaceFrame,
}

impl FrameStep {
    /// The whole frame, in order. The frame loop's step 14 is `return true`, not a call.
    pub const ORDER: &'static [FrameStep] = &[
        FrameStep::UiQueueStep,
        FrameStep::ClockSample,
        FrameStep::ProcessWindowEvents,
        FrameStep::NetworkStep,
        FrameStep::LoginEvents,
        FrameStep::PacketStep,
        FrameStep::AssetCacheStep,
        FrameStep::UiStep,
        FrameStep::WorldViewStep,
        FrameStep::PrepareDevice,
        FrameStep::BeginFrame,
        FrameStep::DrawWorld,
        FrameStep::PresentFrame,
        FrameStep::PaceFrame,
    ];

    /// The step's place in [`Self::ORDER`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ORDER.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The name of the client function represented by this step.
    #[must_use]
    pub const fn call(self) -> &'static str {
        match self {
            Self::UiQueueStep => "ui-queue",
            Self::ClockSample => "clock-sample",
            Self::ProcessWindowEvents => "window-events",
            Self::NetworkStep => "network",
            Self::LoginEvents => "login-events",
            Self::PacketStep => "packets",
            Self::AssetCacheStep => "asset-cache",
            Self::UiStep => "ui",
            Self::WorldViewStep => "world-view",
            Self::PrepareDevice => "prepare-device",
            Self::BeginFrame => "begin-frame",
            Self::DrawWorld => "draw-world",
            Self::PresentFrame => "present-frame",
            Self::PaceFrame => "pace-frame",
        }
    }
}

/// A part of a frame step that a performance capture times on its own: the parts of the login
/// events and of the interface step, which a long frame can then be traced to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubStep {
    /// The login events: the login-event queue's messages, each delivered.
    LogonDrain,
    /// The login events: the once-a-frame pass of the interface's events.
    HudEvents,
    /// The login events: the chat lines handed to the installed frame hook.
    HookChat,
    /// The login events: this frame's share of a patch stream's records.
    BulkRecords,
    /// The login events: the once-a-frame login checks.
    LogonChecks,
    /// The interface step: the interface's own frame.
    Interface,
    /// The interface step: travel, places, the actions the interface declined, and the camera.
    UiInput,
}

/// How many parts [`SubStep`] names.
pub const SUB_STEPS: usize = 7;

impl SubStep {
    /// Every part, in the order a frame runs them.
    pub const ORDER: [SubStep; SUB_STEPS] = [
        SubStep::LogonDrain,
        SubStep::HudEvents,
        SubStep::HookChat,
        SubStep::BulkRecords,
        SubStep::LogonChecks,
        SubStep::Interface,
        SubStep::UiInput,
    ];

    /// The part's place in [`Self::ORDER`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ORDER.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// The parts of a frame's steps timed on their own ([`SubStep`]): the part in progress and when
/// it began, and the seconds each has taken, on whatever clock the caller reads.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SubSpans {
    current: Option<(SubStep, f64)>,
    secs: [f64; SUB_STEPS],
}

impl SubSpans {
    /// Close the part in progress at `now`, if any, and begin `sub`.
    pub fn enter(&mut self, sub: SubStep, now: f64) {
        self.close(now);
        self.current = Some((sub, now));
    }

    /// Close the part in progress at `now`, if any.
    pub fn close(&mut self, now: f64) {
        if let Some((sub, at)) = self.current.take() {
            self.secs[sub.index()] += (now - at).max(0.0);
        }
    }

    /// The seconds each part has taken, by its place in [`SubStep::ORDER`].
    #[must_use]
    pub fn times(&self) -> [f32; SUB_STEPS] {
        // LINT-OK: seconds within a frame.
        #[allow(clippy::cast_possible_truncation)]
        self.secs.map(|s| s as f32)
    }
}

/// The target the frame loop's spans are recorded under, so a filter can ask for them alone
/// (`dereth_client_runtime::frame=trace` next to any other level).
pub const SPAN_TARGET: &str = "dereth_client_runtime::frame";

/// The frame loop's spans: a `debug` span per frame (`frame`, with its number) and, inside it, a
/// `trace` span per [`FrameStep`] (`step`, with the step's name), entered as the step starts and
/// closed as the next one does.
///
/// A step is a stretch of the frame and not a block of code, so it is held here rather than as a
/// lexical guard: [`Self::step`] closes the step in progress and opens the next, and dropping the
/// value closes the last one, on an early return as on the ordinary end of the frame. Any event
/// logged during the frame carries the frame number and the step it happened in, and a subscriber
/// that times spans gets each step's duration.
///
/// With neither level enabled a span costs one cached check and records nothing.
///
/// It also times the steps on the clock, whatever the levels: [`Self::times`] is how long each
/// step of the frame has taken so far, which the performance panel shows.
#[derive(Debug)]
pub struct FrameSpans {
    // Declared after `step`: fields drop in declaration order, so the step closes inside its
    // frame.
    step: Option<tracing::span::EnteredSpan>,
    _frame: tracing::span::EnteredSpan,
    /// The step in progress and when it started.
    current: Option<(FrameStep, web_time::Instant)>,
    /// Seconds spent in each step of [`FrameStep::ORDER`], by its index.
    times: [f32; STEPS],
    /// When the frame began, which the parts of steps are timed from.
    began: web_time::Instant,
    /// The parts of steps timed on their own.
    subs: SubSpans,
}

/// How many steps a frame has.
pub const STEPS: usize = 14;

impl FrameSpans {
    /// Open the span of frame `n` (counted from 1).
    #[must_use]
    pub fn begin(n: u64) -> Self {
        Self {
            step: None,
            _frame: tracing::debug_span!(target: SPAN_TARGET, "frame", n).entered(),
            current: None,
            times: [0.0; STEPS],
            began: web_time::Instant::now(),
            subs: SubSpans::default(),
        }
    }

    /// Begin timing `sub`, a part of the step in progress, closing the part before it.
    pub fn sub(&mut self, sub: SubStep) {
        let now = self.began.elapsed().as_secs_f64();
        self.subs.enter(sub, now);
    }

    /// The seconds each part of a step has taken so far, closing the part in progress.
    pub fn sub_times(&mut self) -> [f32; SUB_STEPS] {
        let now = self.began.elapsed().as_secs_f64();
        self.subs.close(now);
        self.subs.times()
    }

    /// Close the step in progress, if any, and open `step`'s.
    pub fn step(&mut self, step: FrameStep) {
        self.step_at(step, web_time::Instant::now());
    }

    /// [`Self::step`] at `now`.
    fn step_at(&mut self, step: FrameStep, now: web_time::Instant) {
        self.step = None;
        // A part of a step ends with its step.
        self.subs
            .close(now.duration_since(self.began).as_secs_f64());
        self.close(now);
        self.current = Some((step, now));
        self.step =
            Some(tracing::trace_span!(target: SPAN_TARGET, "step", name = step.call()).entered());
    }

    /// Close the step in progress, and the seconds each step of the frame took, by its place in
    /// [`FrameStep::ORDER`].
    pub fn times(&mut self) -> [f32; STEPS] {
        self.times_at(web_time::Instant::now())
    }

    /// [`Self::times`] at `now`.
    fn times_at(&mut self, now: web_time::Instant) -> [f32; STEPS] {
        self.close(now);
        self.times
    }

    fn close(&mut self, now: web_time::Instant) {
        if let Some((step, at)) = self.current.take() {
            if let Some(t) = self.times.get_mut(step.index()) {
                *t += now.duration_since(at).as_secs_f32();
            }
        }
    }
}

/// What a frame actually did, in call order: a **view** of the step order in a
/// [`crate::frame_events::FrameEvents`], not a store of its own.
///
/// [`crate::app::App::last_frame_steps`] is this view over the app's own log.
#[derive(Debug, Clone, Copy)]
pub struct FrameRecorder<'a> {
    events: &'a crate::frame_events::FrameEvents,
}

impl<'a> FrameRecorder<'a> {
    /// View `events`' step order.
    #[must_use]
    pub const fn new(events: &'a crate::frame_events::FrameEvents) -> Self {
        Self { events }
    }

    /// The frame in progress, in call order — which, once `App::frame` has returned, is the
    /// frame that just ran.
    #[must_use]
    pub fn steps(&self) -> &'a [FrameStep] {
        self.events.frame_steps()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Oracle: the numbered per-frame order, with the outer frame's prepended call in front.
    #[test]
    fn the_spans_time_each_step_in_its_own_place() {
        assert_eq!(FrameStep::ORDER.len(), STEPS);
        let mut s = FrameSpans::begin(1);
        // Five milliseconds of the interface's step, then one of drawing the world.
        let at = web_time::Instant::now();
        let ms = std::time::Duration::from_millis;
        s.step_at(FrameStep::UiStep, at);
        s.step_at(FrameStep::DrawWorld, at + ms(5));
        let t = s.times_at(at + ms(6));
        assert_eq!(t[FrameStep::UiStep.index()], 0.005, "{t:?}");
        assert_eq!(t[FrameStep::DrawWorld.index()], 0.001, "{t:?}");
        assert_eq!(t[FrameStep::PaceFrame.index()], 0.0);
    }

    #[test]
    fn each_part_of_a_step_adds_up_its_own_time_on_the_clock_it_is_given() {
        let mut s = SubSpans::default();
        assert_eq!(s.times(), [0.0; SUB_STEPS]);
        // The logon drain from 1.0 to 1.5, the interface events to 1.75, nothing until the
        // interface runs from 3.0 to 3.25, then the drain again for a quarter.
        s.enter(SubStep::LogonDrain, 1.0);
        s.enter(SubStep::HudEvents, 1.5);
        s.close(1.75);
        s.close(2.0); // nothing in progress: nothing added
        s.enter(SubStep::Interface, 3.0);
        s.enter(SubStep::LogonDrain, 3.25);
        s.close(3.5);
        let t = s.times();
        assert_eq!(t[SubStep::LogonDrain.index()], 0.75);
        assert_eq!(t[SubStep::HudEvents.index()], 0.25);
        assert_eq!(t[SubStep::Interface.index()], 0.25);
        assert_eq!(t[SubStep::BulkRecords.index()], 0.0);
        // A clock read backwards adds nothing rather than taking time away.
        s.enter(SubStep::UiInput, 5.0);
        s.close(4.0);
        assert_eq!(s.times()[SubStep::UiInput.index()], 0.0);
        let names: Vec<usize> = SubStep::ORDER.iter().map(|s| s.index()).collect();
        assert_eq!(names, (0..SUB_STEPS).collect::<Vec<_>>());
    }

    #[test]
    fn the_order_is_the_documented_one_and_has_no_gaps() {
        let names: Vec<&str> = FrameStep::ORDER.iter().map(|s| s.call()).collect();
        assert_eq!(
            names,
            vec![
                "ui-queue",
                "clock-sample",
                "window-events",
                "network",
                "login-events",
                "packets",
                "asset-cache",
                "ui",
                "world-view",
                "prepare-device",
                "begin-frame",
                "draw-world",
                "present-frame",
                "pace-frame",
            ]
        );
    }

    // "input and network are consumed **before** simulation, simulation **before** rendering, and
    // the UI tick sits between them because it advances the UI mode flow." (Rebuild notes.)
    #[test]
    fn the_three_orderings_the_rebuild_notes_call_behaviourally_significant_hold() {
        let pos = |s: FrameStep| {
            FrameStep::ORDER
                .iter()
                .position(|x| *x == s)
                .expect("present")
        };
        assert!(pos(FrameStep::ProcessWindowEvents) < pos(FrameStep::WorldViewStep));
        assert!(pos(FrameStep::NetworkStep) < pos(FrameStep::WorldViewStep));
        assert!(pos(FrameStep::WorldViewStep) < pos(FrameStep::BeginFrame));
        assert!(pos(FrameStep::UiStep) > pos(FrameStep::NetworkStep));
        assert!(pos(FrameStep::UiStep) < pos(FrameStep::WorldViewStep));
        // The clock is sampled once, first.
        assert_eq!(pos(FrameStep::ClockSample), 1);
        // The sleep is last.
        assert_eq!(pos(FrameStep::PaceFrame), FrameStep::ORDER.len() - 1);
    }

    #[test]
    fn the_recorder_reports_what_the_log_was_given() {
        use crate::frame_events::{FrameEvent, FrameEvents};
        let mut log = FrameEvents::new();
        log.push(FrameEvent::Step(FrameStep::ClockSample));
        log.push(FrameEvent::FrameDrawn);
        log.push(FrameEvent::Step(FrameStep::ProcessWindowEvents));
        assert_eq!(
            FrameRecorder::new(&log).steps(),
            &[FrameStep::ClockSample, FrameStep::ProcessWindowEvents],
            "the view reports the steps and only the steps"
        );
        log.drain_frame();
        assert!(FrameRecorder::new(&log).steps().is_empty());
    }
}
