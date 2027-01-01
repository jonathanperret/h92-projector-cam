//! 0xC00D0000: the analogue-to-digital converter, with the battery and five buttons on one input. Read in the
//! firmware: set-up at 0x1300C, start at 0x12F50, interrupt handler at 0x12F84, use of the value at 0x63CA0.
//!
//! +4 bits 2-0 input, 5-4 set at the start and clear when it is over, 6 start, 7 over, 14 interrupt enable,
//!    15 interrupt flag (write 1 to clear); +8 value, 16 bits, of which the stock firmware keeps the top 12. IRQ 0x3D.
//!
//! The stock firmware takes a value up to 1400 (0x578) as the battery, and what exceeds 1400 as a button: up to 500,
//! 1000,
//! 1500, 2000 or 2500 (table at 0xB1290), codes 2, 8, 7, 1 and 12 (table at 0xB12A8).
use crate::log::Model;

const FLAG: u32 = 1 << 15;
const ENABLE: u32 = 1 << 14;
const OVER: u32 = 1 << 7;
const START: u32 = 1 << 6;
const BUSY: u32 = 0x30;

/// The stock firmware's codes for the buttons, in the order of its table
pub const BUTTONS: [u32; 5] = [2, 8, 7, 1, 12];
/// What the converter gives for each on the camera
const VALUES: [u32; 5] = [1781, 2126, 2473, 2938, 3701];

pub struct Adc {
    ctrl: u32,
    /// Index in `BUTTONS` of the button held down
    pub button: Option<usize>,
    /// A second one, held with it
    pub second: Option<usize>,
    /// Value with no button held
    pub battery: u32,
    /// For tests: it never finishes a conversion
    pub dead: bool,
    /// Bit 15 of +0
    on: bool,
    /// What the input is at now, on its way to `value`. It starts from 0 when the converter is switched on. GUESS: on the camera it
    /// was still rising some ms after the reset; from when on is not known
    level: f64,
}
/// Seconds. Seen: 9.7 ms when all the buttons are let go; with a button, by the conductances
/// (`docs/hardware/camera/buttons.md`)
const TIME_CONSTANT: f64 = 9.7e-3;

impl Default for Adc {
    fn default() -> Self {
        Adc {
            ctrl: 0,
            button: None,
            second: None,
            // GUESS: a full battery (above the highest step of the stock firmware's table at 0xB12C0, 495)
            battery: 512,
            dead: false,
            on: false,
            level: 0.0,
        }
    }
}

impl Adc {
    /// Two buttons are two resistors in parallel to the same supply: their conductances add up, that of the battery's
    /// divider being in both values. On the camera the ten pairs are within 1 of this.
    fn value(&self) -> u32 {
        let conductance = |v: u32| f64::from(v) / f64::from(4096 - v);
        match (self.button, self.second) {
            (Some(a), Some(b)) if a != b => {
                let g = conductance(VALUES[a]) + conductance(VALUES[b]) - conductance(self.battery);
                (4096.0 * g / (1.0 + g)).round() as u32
            }
            (Some(i), _) | (None, Some(i)) => VALUES[i],
            (None, None) => self.battery,
        }
    }
    /// For tests: the converter has been on for long.
    pub fn settle(&mut self) {
        (self.on, self.level) = (true, f64::from(self.value()));
    }
    /// The input goes to its value exponentially, the faster the more its buttons conduct.
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        if !self.on {
            return;
        }
        let to = f64::from(self.value());
        let left = self.level - to;
        if left == 0.0 {
            return;
        }
        if left.abs() < 0.5 {
            self.level = to;
            return;
        }
        // 1 + G = (4096 - battery) / (4096 - value)
        let faster = f64::from(4096 - self.battery) / f64::from(4096 - self.value());
        let seconds = cycles as f64 / hz as f64;
        self.level = to + left * (-seconds * faster / TIME_CONSTANT).exp();
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        match o {
            4 => Some((self.ctrl, Model::Modelled)),
            8 => Some(((self.level.round() as u32) << 4, Model::Guess)),
            _ => None,
        }
    }
    /// Conversions take no time.
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        if o == 0 {
            self.on = v & 1 << 15 != 0;
        }
        if o != 4 {
            return Model::Unmodelled;
        }
        let flag = self.ctrl & FLAG & !v;
        self.ctrl = v & !FLAG | flag;
        if v & START != 0 && !self.dead {
            self.ctrl = self.ctrl & !(START | BUSY) | OVER | FLAG;
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.ctrl & (FLAG | ENABLE) == FLAG | ENABLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the camera, tools/button_pairs.py
    #[test]
    fn pairs() {
        let seen = [
            (0, 1, 2581),
            (0, 2, 2797),
            (0, 3, 3111),
            (0, 4, 3724),
            (1, 2, 2912),
            (1, 3, 3180),
            (1, 4, 3733),
            (2, 3, 3264),
            (2, 4, 3747),
            (3, 4, 3776),
        ];
        for (a, b, v) in seen {
            for (button, second) in [(a, b), (b, a)] {
                let adc = Adc {
                    button: Some(button),
                    second: Some(second),
                    ..Adc::default()
                };
                assert!(adc.value().abs_diff(v) <= 1, "{a} {b}: {}", adc.value());
            }
        }
    }

    /// As the first stage saw it on the camera, the check mark held at power-on: from 1505 to 2107 in some 1.7 ms
    #[test]
    fn rises() {
        let mut adc = Adc {
            button: Some(3),
            on: true,
            level: 1505.0,
            ..Adc::default()
        };
        adc.advance(1_700 * 144, 144_000_000);
        assert!((2050.0..2150.0).contains(&adc.level), "{}", adc.level);
        for _ in 0..100 {
            adc.advance(144_000, 144_000_000);
        }
        assert_eq!(adc.level, 2938.0);
    }
}
