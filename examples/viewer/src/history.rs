//! The readings received so far, and the statistics the UI shows.

use std::collections::VecDeque;
use std::time::Instant;

use tof400f_wire::{Frame, Reading};

/// How long readings are kept, in seconds. The plot shows at most this much.
pub const KEEP_SECONDS: f64 = 120.0;

/// Frames after a connect in which the first sequence jump is no loss.
///
/// The firmware's USB buffer can still hold frames from before the port opened. They
/// arrive first, and the jump to the live frames would count as lost frames.
const SYNC_FRAMES: u64 = 50;

/// One distance reading.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Seconds since the history started.
    pub time: f64,
    /// The distance in millimeters.
    pub millimeters: f64,
}

/// Statistics over the readings of a time window.
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    /// The smallest distance, in millimeters.
    pub min: f64,
    /// The largest distance, in millimeters.
    pub max: f64,
    /// The mean distance, in millimeters.
    pub mean: f64,
    /// The standard deviation, in millimeters.
    pub std_dev: f64,
}

/// The readings and counters since the last [`History::clear`].
pub struct History {
    /// The time that `Sample::time` counts from.
    start: Instant,
    /// Distance readings, oldest first, at most [`KEEP_SECONDS`] old.
    samples: VecDeque<Sample>,
    /// Arrival times of the frames of the last second, for the frame rate.
    recent: VecDeque<Instant>,
    /// The sequence number of the last frame; `None` before the first.
    last_sequence: Option<u32>,
    /// Whether sequence jumps count as lost frames. `false` until the first jump or
    /// [`SYNC_FRAMES`] frames after the start.
    synced: bool,
    /// Frames the sequence numbers say were lost.
    pub lost: u64,
    /// Frames without a valid measurement (`0xFFFF`), for example a target too close.
    pub invalid: u64,
    /// Frames that reported a timeout.
    pub timeouts: u64,
    /// Frames that reported another error.
    pub errors: u64,
    /// Pieces of the stream that were no valid frame.
    pub corrupt: u64,
    /// Frames received.
    pub frames: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            samples: VecDeque::new(),
            recent: VecDeque::new(),
            last_sequence: None,
            synced: false,
            lost: 0,
            invalid: 0,
            timeouts: 0,
            errors: 0,
            corrupt: 0,
            frames: 0,
        }
    }
}

impl History {
    /// Forgets all readings and counters.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Records `frame`, which arrived at `at`.
    pub fn push(&mut self, frame: Frame, at: Instant) {
        self.count_lost(frame.sequence);
        self.frames += 1;
        self.recent.push_back(at);

        match frame.reading {
            Reading::Distance { millimeters } => self.samples.push_back(Sample {
                time: at.duration_since(self.start).as_secs_f64(),
                millimeters: f64::from(millimeters),
            }),
            Reading::Invalid => self.invalid += 1,
            Reading::Timeout => self.timeouts += 1,
            Reading::Error => self.errors += 1,
        }

        self.trim(at);
    }

    /// Adds the gap between the last and this sequence number to [`History::lost`].
    fn count_lost(&mut self, sequence: u32) {
        if let Some(last) = self.last_sequence {
            let gap = sequence.wrapping_sub(last).wrapping_sub(1);

            if !self.synced {
                self.synced = gap > 0 || self.frames >= SYNC_FRAMES;
            } else if gap < 1_000 {
                // A restarted firmware counts from 0 again; that is no loss.
                self.lost += u64::from(gap);
            }
        }

        self.last_sequence = Some(sequence);
    }

    /// Drops samples older than [`KEEP_SECONDS`] and rate entries older than one second.
    fn trim(&mut self, now: Instant) {
        let now_seconds = now.duration_since(self.start).as_secs_f64();

        while self
            .samples
            .front()
            .is_some_and(|sample| now_seconds - sample.time > KEEP_SECONDS)
        {
            self.samples.pop_front();
        }

        while self
            .recent
            .front()
            .is_some_and(|&time| now.duration_since(time).as_secs_f64() > 1.0)
        {
            self.recent.pop_front();
        }
    }

    /// Returns the seconds since the history started.
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Returns the newest reading.
    pub fn latest(&self) -> Option<Sample> {
        self.samples.back().copied()
    }

    /// Returns the frames received in the last second.
    pub fn rate(&self) -> usize {
        self.recent.len()
    }

    /// Returns the samples of the last `seconds`.
    pub fn window(&self, seconds: f64) -> impl Iterator<Item = &Sample> {
        let from = self.now() - seconds;
        self.samples
            .iter()
            .filter(move |sample| sample.time >= from)
    }

    /// Returns the statistics of the last `seconds`, or `None` without readings.
    pub fn stats(&self, seconds: f64) -> Option<Stats> {
        let (mut count, mut sum, mut sum_sq) = (0.0, 0.0, 0.0);
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);

        for sample in self.window(seconds) {
            count += 1.0;
            sum += sample.millimeters;
            sum_sq += sample.millimeters * sample.millimeters;
            min = min.min(sample.millimeters);
            max = max.max(sample.millimeters);
        }

        if count == 0.0 {
            return None;
        }

        let mean = sum / count;
        let variance = (sum_sq / count - mean * mean).max(0.0);

        Some(Stats {
            min,
            max,
            mean,
            std_dev: variance.sqrt(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame with `sequence` and a distance of `millimeters`.
    fn frame(sequence: u32, millimeters: u16) -> Frame {
        Frame {
            sequence,
            reading: Reading::Distance { millimeters },
        }
    }

    /// Statistics and the lost-frame count follow the frames.
    #[test]
    fn counts_and_stats() {
        let mut history = History::default();
        let now = Instant::now();

        history.push(frame(7, 0), now);
        history.push(frame(41, 100), now);
        history.push(frame(42, 200), now);
        history.push(frame(45, 300), now);

        let stats = history.stats(KEEP_SECONDS).expect("four readings");
        assert_eq!(
            history.lost, 2,
            "the jump from the stale frame 7 is no loss"
        );
        assert!((stats.mean - 150.0).abs() < 1e-9);
        assert!(stats.min.abs() < 1e-9);
        assert!((stats.max - 300.0).abs() < 1e-9);
    }
}
