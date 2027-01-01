//! Buttons that the computer holds. What it holds goes through [`crate::buttons::Buttons`] like the real ones: the time counts
//! from the moment at which the app has seen the button, so that a short press is not lost while the app is busy.
use crate::buttons::Button;
use crate::Micros;

/// An app that does not look at its buttons for so long does not get them
const UNSEEN: Micros = Micros::from_secs(5);
const POWER: u8 = 1 << Button::Power as u8;
const SHUTTER: u8 = 1 << Button::Shutter as u8;
const RIGHT: u8 = 1 << Button::Right as u8;
const ALL: u8 = 0x3F;

#[derive(Default)]
pub struct Fingers {
    /// A bit for each button, by its place in [`Button`]
    buttons: u8,
    time: Micros,
    since: Micros,
    /// Those that the app knows of, and since when it knows of all
    known: u8,
    seen: Option<Micros>,
}

impl Fingers {
    /// Holds `buttons` for `time`, in the place of those of before. The same buttons again: `time` more from now on. `false` for
    /// what the app would never see from a hand: the shutter with [`Button::Right`], or three; the power button goes with all.
    pub fn press(&mut self, buttons: u8, time: Micros, now: Micros) -> bool {
        let others = buttons & !POWER;
        if others & !ALL != 0 || others == SHUTTER | RIGHT || others.count_ones() > 2 {
            return false;
        }
        let known = self.held(now) & self.known & buttons;
        let goes_on = known == buttons;
        *self = Fingers {
            buttons,
            time,
            since: now,
            known,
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
            self.buttons
        } else {
            0
        }
    }
    /// The app has seen this button go down.
    pub fn seen(&mut self, button: Button, now: Micros) {
        self.known |= self.buttons & 1 << button as u8;
        if self.known == self.buttons && self.seen.is_none() {
            self.seen = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Micros = Micros::from_millis;
    const OK: u8 = 1 << Button::Ok as u8;
    const LEFT: u8 = 1 << Button::Left as u8;

    #[test]
    fn time_counts_from_when_the_app_looks() {
        let mut f = Fingers::default();
        assert!(f.press(OK, MS(80), MS(1000)));
        assert_eq!(f.held(MS(1900)), OK);
        f.seen(Button::Left, MS(1900));
        f.seen(Button::Ok, MS(2000));
        f.seen(Button::Ok, MS(2050));
        assert_eq!((f.held(MS(2079)), f.held(MS(2080))), (OK, 0));
        assert!(f.press(OK, MS(80), MS(3000)));
        assert_eq!((f.held(MS(7999)), f.held(MS(8000))), (OK, 0));
    }
    #[test]
    fn renewed_replaced_released() {
        let mut f = Fingers::default();
        f.press(OK, MS(500), MS(0));
        f.seen(Button::Ok, MS(10));
        f.press(OK, MS(500), MS(400));
        assert_eq!((f.held(MS(899)), f.held(MS(900))), (OK, 0));
        f.press(OK, MS(500), MS(1000));
        f.press(LEFT | POWER, MS(500), MS(1010));
        assert_eq!(f.held(MS(1011)), LEFT | POWER);
        // The time counts from the second button
        f.seen(Button::Power, MS(1100));
        assert_eq!(f.held(MS(1700)), LEFT | POWER);
        f.seen(Button::Left, MS(1700));
        assert_eq!((f.held(MS(2199)), f.held(MS(2200))), (LEFT | POWER, 0));
        f.press(OK, MS(500), MS(2300));
        f.press(0, MS(0), MS(2310));
        assert_eq!(f.held(MS(2311)), 0);
    }
    #[test]
    fn what_no_hand_can_do() {
        let mut f = Fingers::default();
        for buttons in [RIGHT | SHUTTER, OK | LEFT | 1, OK | SHUTTER | LEFT, 0x40] {
            assert!(!f.press(buttons, MS(80), MS(0)));
        }
        assert_eq!(f.held(MS(1)), 0);
        assert!(f.press(OK | SHUTTER, MS(80), MS(0)) && f.press(LEFT | SHUTTER | POWER, MS(80), MS(0)));
        assert!(f.press(SHUTTER | POWER, MS(80), MS(0)) && f.press(OK | LEFT | POWER, MS(80), MS(0)));
    }
}
