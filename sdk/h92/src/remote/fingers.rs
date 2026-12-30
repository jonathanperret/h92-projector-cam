//! Keys that the computer holds. What it holds goes through [`crate::keys::Keys`] like the real ones: the time counts from
//! the moment at which the app has seen the key, so that a short press is not lost while the app is busy.
use crate::keys::Key;
use crate::Micros;

/// An app that does not look at its keys for so long does not get them
const UNSEEN: Micros = Micros::from_secs(5);
const POWER: u8 = 1 << Key::Power as u8;
/// Those of one input, of which only one can be seen at a time
const FIVE: u8 = 0x3F & !POWER;
const KEYS: [Key; 6] = [Key::Projector, Key::Left, Key::Power, Key::Shutter, Key::Right, Key::Ok];

#[derive(Default)]
pub struct Fingers {
    /// A bit for each key, by its place in [`Key`]
    keys: u8,
    time: Micros,
    since: Micros,
    seen: Option<Micros>,
}

impl Fingers {
    /// Holds `keys` for `time`, in the place of those of before. The same keys again: `time` more from now on. `false` for
    /// what no hand can do on this camera: two keys of the five that share an input.
    pub fn press(&mut self, keys: u8, time: Micros, now: Micros) -> bool {
        if keys & !(FIVE | POWER) != 0 || (keys & FIVE).count_ones() > 1 {
            return false;
        }
        let goes_on = self.held(now) == keys && self.seen.is_some();
        *self = Fingers {
            keys,
            time,
            since: now,
            seen: goes_on.then_some(now),
        };
        true
    }
    pub fn held(&self, now: Micros) -> u8 {
        let end = match self.seen {
            Some(at) => at + self.time,
            None => self.since + UNSEEN,
        };
        if now < end {
            self.keys
        } else {
            0
        }
    }
    /// The held key of the five, and whether the power key is held.
    pub fn pressed(&self, now: Micros) -> (Option<Key>, bool) {
        let held = self.held(now);
        let five = KEYS.into_iter().find(|k| held & FIVE & 1 << *k as u8 != 0);
        (five, held & POWER != 0)
    }
    /// The app has seen this key go down.
    pub fn seen(&mut self, key: Key, now: Micros) {
        if self.keys & 1 << key as u8 != 0 && self.seen.is_none() {
            self.seen = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Micros = Micros::from_millis;
    const OK: u8 = 1 << Key::Ok as u8;
    const LEFT: u8 = 1 << Key::Left as u8;

    #[test]
    fn places_of_the_keys() {
        assert!(KEYS.iter().enumerate().all(|(i, k)| *k as usize == i));
    }
    #[test]
    fn time_counts_from_when_the_app_looks() {
        let mut f = Fingers::default();
        assert!(f.press(OK, MS(80), MS(1000)));
        assert_eq!(f.pressed(MS(1900)), (Some(Key::Ok), false));
        f.seen(Key::Left, MS(1900));
        f.seen(Key::Ok, MS(2000));
        f.seen(Key::Ok, MS(2050));
        assert_eq!((f.held(MS(2079)), f.held(MS(2080))), (OK, 0));
        assert!(f.press(OK, MS(80), MS(3000)));
        assert_eq!((f.held(MS(7999)), f.held(MS(8000))), (OK, 0));
    }
    #[test]
    fn renewed_replaced_released() {
        let mut f = Fingers::default();
        f.press(OK, MS(500), MS(0));
        f.seen(Key::Ok, MS(10));
        f.press(OK, MS(500), MS(400));
        assert_eq!((f.held(MS(899)), f.held(MS(900))), (OK, 0));
        f.press(OK, MS(500), MS(1000));
        f.press(LEFT | POWER, MS(500), MS(1010));
        assert_eq!(f.pressed(MS(1011)), (Some(Key::Left), true));
        f.press(0, MS(0), MS(1020));
        assert_eq!(f.pressed(MS(1021)), (None, false));
    }
    #[test]
    fn what_no_hand_can_do() {
        let mut f = Fingers::default();
        assert!(!f.press(OK | LEFT, MS(80), MS(0)) && !f.press(0x40, MS(80), MS(0)));
        assert_eq!(f.held(MS(1)), 0);
    }
}
