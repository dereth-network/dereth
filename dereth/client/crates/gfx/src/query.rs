//! Timestamps: marks written by the device as it reaches them, read once the work is done.
//! What they measure is reported, never asserted.

use ash::vk;

use crate::device::vkr;
use crate::Error;

/// The marks one recording can write.
pub const MARKS: u32 = 64;

/// One span the device measured: from the mark named `label` to the next mark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    /// The mark the span starts at.
    pub label: &'static str,
    /// Its length in the device's ticks.
    pub ticks: u64,
    /// Its length in milliseconds.
    pub ms: f64,
}

/// The spans one recording's marks measured, and the owner's frame they measured (`None` for a
/// recording of the layer's own).
pub type FrameTimings = (Option<u64>, Vec<Timing>);

/// One recording's marks: the query pool they are written into, their names, and the frame of
/// its owner's the recording belongs to (negative for one of the layer's own).
#[derive(Debug)]
pub(crate) struct Slot {
    pub pool: vk::QueryPool,
    pub labels: Vec<&'static str>,
    pub frame: i64,
}

/// The spans of the last recording read, the frame they measured, and whether they have been
/// handed out as new yet.
#[derive(Debug, Default)]
pub(crate) struct Measured {
    pub last: Vec<Timing>,
    frame: Option<u64>,
    fresh: bool,
}

impl Measured {
    /// A recording of `frame` (negative for one of the layer's own) measured `spans`.
    pub(crate) fn read(&mut self, spans: Vec<Timing>, frame: i64) {
        self.last = spans;
        self.frame = u64::try_from(frame).ok();
        self.fresh = true;
    }

    /// The spans, and the frame they measured, if none have been read since the last call.
    pub(crate) fn take_new(&mut self) -> Option<FrameTimings> {
        if !std::mem::take(&mut self.fresh) {
            return None;
        }
        Some((self.frame, self.last.clone()))
    }
}

/// The query pools, and the spans of the last recording read.
#[derive(Debug, Default)]
pub(crate) struct Timers {
    free: Vec<vk::QueryPool>,
    all: Vec<vk::QueryPool>,
    pub measured: Measured,
}

impl Timers {
    /// A pool for one recording's marks.
    pub(crate) fn take(&mut self, device: &ash::Device) -> Result<vk::QueryPool, Error> {
        if let Some(p) = self.free.pop() {
            return Ok(p);
        }
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(MARKS);
        // SAFETY: a live local; destroyed with the timers.
        let pool = vkr("vkCreateQueryPool", unsafe {
            device.create_query_pool(&info, None)
        })?;
        self.all.push(pool);
        Ok(pool)
    }

    /// The recording `slot` was written by is done: read its marks into the last spans, and
    /// give its pool back.
    pub(crate) fn retired(&mut self, device: &ash::Device, slot: Slot, period_ns: f32) {
        let n = slot.labels.len();
        if n > 0 {
            let mut ticks = vec![0u64; n];
            // SAFETY: the work that wrote the queries is done; `ticks` holds one per mark.
            let read = unsafe {
                device.get_query_pool_results(
                    slot.pool,
                    0,
                    &mut ticks,
                    vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                )
            };
            if read.is_ok() {
                let spans = slot
                    .labels
                    .iter()
                    .zip(ticks.windows(2))
                    .map(|(label, w)| {
                        let t = w[1].saturating_sub(w[0]);
                        #[allow(clippy::cast_precision_loss)] // a span of ticks
                        let ms = t as f64 * f64::from(period_ns) / 1.0e6;
                        Timing {
                            label,
                            ticks: t,
                            ms,
                        }
                    })
                    .collect();
                self.measured.read(spans, slot.frame);
            }
        }
        self.free.push(slot.pool);
    }

    /// # Safety
    /// Nothing the device runs writes the pools any more.
    pub(crate) unsafe fn destroy(&self, device: &ash::Device) {
        for p in &self.all {
            device.destroy_query_pool(*p, None);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the device's timed spans, handed to a performance capture once each).
    use super::*;

    fn span(label: &'static str, ms: f64) -> Timing {
        Timing {
            label,
            ticks: 0,
            ms,
        }
    }

    #[test]
    fn a_set_of_spans_is_new_once_and_names_the_frame_it_measured() {
        let mut m = Measured::default();
        assert_eq!(m.take_new(), None, "nothing measured yet");
        m.read(vec![span("g-buffer", 4.0)], 41);
        assert_eq!(m.take_new(), Some((Some(41), vec![span("g-buffer", 4.0)])));
        // The same set is not new a second time, though it is still the last one.
        assert_eq!(m.take_new(), None);
        assert_eq!(m.last, vec![span("g-buffer", 4.0)]);
        // A later frame's set is new again, and a recording of the layer's own names no frame.
        m.read(vec![span("cull", 0.5)], 42);
        m.read(vec![span("upload", 0.1)], -1);
        assert_eq!(m.take_new(), Some((None, vec![span("upload", 0.1)])));
    }
}
