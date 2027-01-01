//! The battery's steps, steadied: the reading trembles, and falls for a moment when the lamp goes on.
use h92::Micros;

/// The stock firmware's steps, and the value below which it switches off (`docs/hardware/camera/buttons.md`)
const STEPS: [u16; 5] = [435, 455, 465, 485, 495];
const EMPTY: u16 = 415;
/// A change must last this long to count.
const LASTS: Micros = Micros::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Switch off
    Empty,
    /// 0 to 5
    Step(u8),
}

pub fn level(raw: u16) -> Level {
    if raw < EMPTY {
        return Level::Empty;
    }
    Level::Step(STEPS.iter().filter(|s| raw >= **s).count() as u8)
}

#[derive(Default)]
pub struct Battery {
    shown: Option<Level>,
    other: Option<(Level, Micros)>,
}

impl Battery {
    pub fn step(&mut self, raw: u16, now: Micros) -> Level {
        // 0: not read yet
        let new = if raw == 0 { Level::Step(5) } else { level(raw) };
        let shown = *self.shown.get_or_insert(new);
        if new == shown {
            self.other = None;
            return shown;
        }
        // While it goes on changing in the same direction, the time runs on
        let since = match self.other {
            Some((other, since)) if (other < shown) == (new < shown) => since,
            _ => now,
        };
        self.other = Some((new, since));
        if now - since < LASTS {
            return shown;
        }
        (self.shown, self.other) = (Some(new), None);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Micros = Micros::from_millis;
    #[test]
    fn steps() {
        assert_eq!(level(414), Level::Empty);
        assert_eq!(level(415), Level::Step(0));
        assert_eq!(level(512), Level::Step(5));
    }
    #[test]
    fn a_short_fall_does_not_count() {
        let mut b = Battery::default();
        assert_eq!(b.step(500, MS(0)), Level::Step(5));
        assert_eq!(b.step(400, MS(1000)), Level::Step(5));
        assert_eq!(b.step(500, MS(2000)), Level::Step(5));
        assert_eq!(b.step(410, MS(3000)), Level::Step(5));
        assert_eq!(b.step(400, MS(5900)), Level::Step(5));
        assert_eq!(b.step(400, MS(6000)), Level::Empty);
    }
}
