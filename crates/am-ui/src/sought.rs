//! The point of a song just asked for, while the engine gets there.

use std::time::{Duration, Instant};

/// How long the engine may take to get there.
const WAIT: Duration = Duration::from_secs(1);
/// How far before the point it may say it is, as it rounds down.
const SLACK_MS: u64 = 5;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Sought {
    place_ms: u64,
    asked: Instant,
}

impl Sought {
    pub(crate) fn new(place_ms: u64) -> Self {
        Self {
            place_ms,
            asked: Instant::now(),
        }
    }

    /// Whether `position_ms`, told by the engine, is from before the jump.
    pub(crate) fn outdates(&self, position_ms: u64) -> bool {
        let passed = self.asked.elapsed();
        // A song may play at twice its speed.
        let furthest = self.place_ms + 2 * passed.as_millis() as u64 + 300;
        passed < WAIT && !(self.place_ms.saturating_sub(SLACK_MS)..=furthest).contains(&position_ms)
    }

    /// The point in seconds, which the words do not go back from while the song
    /// is at `position_ms`: the sound of it is still on its way to the speakers.
    pub(crate) fn floor(&self, position_ms: u64) -> Option<f64> {
        // The line that starts there begins within this millisecond.
        (position_ms >= self.place_ms.saturating_sub(SLACK_MS))
            .then(|| (self.place_ms + 1) as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_from_before_the_jump_is_left() {
        let sought = Sought::new(60_000);
        for (told, old) in [(12_000, true), (90_000, true), (59_990, true)] {
            assert_eq!(sought.outdates(told), old);
        }
        for told in [59_999, 60_000, 60_200] {
            assert!(!sought.outdates(told));
        }
    }

    #[test]
    fn the_engine_is_believed_after_a_second() {
        let sought = Sought {
            place_ms: 60_000,
            asked: Instant::now() - Duration::from_millis(1100),
        };
        assert!(!sought.outdates(12_000));
    }

    #[test]
    fn the_words_stay_at_the_point_while_the_song_does() {
        // However long it is paused there.
        let sought = Sought {
            place_ms: 60_000,
            asked: Instant::now() - Duration::from_secs(20),
        };
        assert_eq!(sought.floor(60_000), Some(60.001));
        assert_eq!(sought.floor(59_999), Some(60.001));
        // The song was moved elsewhere, or is another one.
        assert!(sought.floor(20_000).is_none());
    }
}
