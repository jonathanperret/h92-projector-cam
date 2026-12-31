//! Sound from the computer, beside its pictures: samples for a queue of [`crate::sound`]. The computer sends them at the
//! pace of its own clock, which is never quite the camera's: the queue's level tells, and its rate follows.
use crate::sound::{Queue, Sound};

/// Samples a second, signed, 16 bits, one channel
pub const RATE: u32 = 48_000;
const PER_MS: usize = RATE as usize / 1000;
/// The queue
const ROOM: usize = 200 * PER_MS;
/// What is ahead of the loudspeaker when samples come, for those that come late
const AHEAD: usize = 40 * PER_MS;
/// How far the rate may go from [`RATE`], 0.5 %: less than one hears, and far more than two clocks differ
const MOST: i32 = RATE as i32 / 200;

/// How full the queue is, on average
struct Level {
    /// Times 16
    mean: i32,
}
#[derive(Debug, PartialEq)]
struct Then {
    /// Samples of silence to play first
    silence: usize,
    rate: u32,
}
impl Level {
    /// `new` samples come while `waiting` are still to be played. `None`: there is no room, and they are left out.
    fn came(&mut self, waiting: usize, new: usize) -> Option<Then> {
        // The first ones, or too late: the last sample always stays in the queue
        let silence = if waiting < 2 { AHEAD } else { 0 };
        let level = silence + waiting + new;
        if level > ROOM {
            return None;
        }
        if silence > 0 {
            self.mean = 16 * level as i32;
        }
        self.mean += level as i32 - self.mean / 16;
        let more = self.mean / 16 - (AHEAD + new) as i32;
        let rate = RATE as i32 + (more / 4).clamp(-MOST, MOST);
        Some(Then {
            silence,
            rate: rate as u32,
        })
    }
}

pub(super) struct Speaker {
    queue: Queue,
    level: Level,
}
impl Speaker {
    pub fn new(sound: &mut Sound) -> Speaker {
        sound.set_output_rate(RATE);
        Speaker {
            queue: sound.queue(ROOM, RATE),
            level: Level { mean: 0 },
        }
    }
    /// Samples, the low byte first. Works in an interrupt.
    pub fn play(&mut self, d: &[u8]) {
        let (samples, _) = d.as_chunks();
        let Some(then) = self.level.came(self.queue.len(), samples.len()) else {
            return;
        };
        for _ in 0..then.silence / 64 {
            self.queue.write(&[0; 64]);
        }
        self.queue.voice().set_rate(then.rate);
        for part in samples.chunks(64) {
            let mut to = [0; 64];
            part.iter().zip(&mut to).for_each(|(b, s)| *s = i16::from_le_bytes(*b));
            self.queue.write(&to[..part.len()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NEW: usize = 20 * PER_MS;

    #[test]
    fn begins_with_silence() {
        let mut l = Level { mean: 0 };
        let first = Then {
            silence: AHEAD,
            rate: RATE,
        };
        assert_eq!(l.came(0, NEW).as_ref(), Some(&first));
        assert_eq!(l.came(AHEAD, NEW), Some(Then { silence: 0, rate: RATE }));
        // After a gap again, whatever was before
        l.came(ROOM - NEW, NEW).unwrap();
        assert_eq!(l.came(1, NEW).unwrap().silence, AHEAD);
        assert_eq!(AHEAD % 64, 0);
    }
    #[test]
    fn no_more_than_there_is_room_for() {
        let mut l = Level { mean: 0 };
        assert!(l.came(ROOM - NEW, NEW).is_some());
        assert_eq!(l.came(ROOM - NEW + 1, NEW), None);
    }
    /// Pieces of a millisecond, played in blocks of 10 ms: no gap at the right pace. Too slow by a third, the queue runs dry
    /// every 120 ms or so, and the silence that fills it is heard as a drop
    #[test]
    fn small_pieces() {
        for (percent, most, least) in [(100, 0, 0), (67, 90, 70)] {
            let mut l = Level { mean: 0 };
            let (mut waiting, mut gaps, mut played) = (0, 0, 0);
            for i in 1..=6700 {
                let then = l.came(waiting, PER_MS).unwrap();
                gaps += (i > 1 && then.silence > 0) as i32;
                waiting += then.silence + PER_MS;
                while played < i * 10 / percent {
                    (waiting, played) = (waiting.saturating_sub(10 * PER_MS), played + 1);
                }
            }
            assert!((least..=most).contains(&gaps), "{gaps} gaps at {percent} %");
        }
    }
    /// Ten minutes with clocks that differ by more than those of computers do, and with samples that come up to 15 ms late,
    /// 20 ms at once in four units
    #[test]
    fn follows_the_other_clock() {
        for parts_per_million in [-500, 0, 500] {
            let mut l = Level { mean: 0 };
            let (mut waiting, mut late) = (0.0, 0.0);
            let mut rate = RATE;
            for i in 0..30_000u32 {
                let now_late = (i.wrapping_mul(2_654_435_761) >> 16) as f64 / 65536.0 * 0.015;
                let time = 0.02 * (1.0 + parts_per_million as f64 / 1e6) + now_late - late;
                late = now_late;
                waiting -= time * rate as f64;
                assert!(i == 0 || waiting > 2.0, "a gap after {i}");
                waiting = waiting.max(0.0);
                for unit in 0..4 {
                    let then = l.came(waiting as usize, NEW / 4).unwrap();
                    assert!((i, unit) == (0, 0) || then.silence == 0);
                    waiting += (then.silence + NEW / 4) as f64;
                    rate = then.rate;
                    assert!((rate as i32 - RATE as i32).abs() <= MOST);
                }
                assert!(waiting < (AHEAD + 2 * NEW) as f64);
            }
        }
    }
}
