//! Three time bases, 0xC0030000: periodic interrupts, and the slow clocks that gate the timers. Read in the stock
//! firmware (0x17428, 0x17698, 0x176B8, 0x17C14); names and rates of A and C from the maker's code for related chips.
//!
//! +0x00 R_TIMEBASEA_CTRL, +0x04 R_TIMEBASEB_CTRL, +0x08 R_TIMEBASEC_CTRL: bits 1-0 rate, 13 run, 14 interrupt enable,
//! 15 flag (write 1 to clear: seen on B)
//!
//! Seen on the camera: the rates of B, 8 to 64 Hz; A runs from a restart on, with setting 2; the first flag after a
//! start comes after a time that varies. So all of them are taken here from one divider of 32768 Hz that never stops.
//!
//! Not modelled: setting 0 of A, which has no rate in the maker's code, and +0x20, which takes 0x5555 "to reset them":
//! whether that is the divider or the registers is not known.
use crate::log::Model;

const RUN: u32 = 1 << 13;
const FLAG: u32 = 1 << 15;
const IRQ: [u32; 3] = [0x22, 0x14, 0x13];
/// The divider's input, and its length: the slowest rate is 1 Hz
const HZ: u64 = 32768;

/// The divider of 32768 Hz: its count, and the fraction of a count in units of 1/32768 clock cycle
#[derive(Default)]
struct Divider {
    /// How many times the count has gone round: for the emulator's own use
    seconds: u64,
    count: u64,
    frac: u64,
}

/// A stretch of time on the divider, in units of 1/32768 clock cycle; a count of the divider lasts `hz` of them.
pub struct Span {
    from: u64,
    to: u64,
    hz: u64,
}

impl Span {
    /// How long a square wave is at 1 here, in units of 1/32768 cycle. `half` is half its period, in counts.
    /// GUESS: the wave is at 0 in the first half of its period.
    pub fn high(&self, half: u64) -> u64 {
        let half = half * self.hz;
        let until = |x: u64| x / (2 * half) * half + (x % (2 * half)).saturating_sub(half);
        until(self.to) - until(self.from)
    }
    /// How many times it rises here
    pub fn rises(&self, half: u64) -> u64 {
        let half = half * self.hz;
        let until = |x: u64| (x + half) / (2 * half);
        until(self.to) - until(self.from)
    }
    /// How many of its periods end here
    fn periods(&self, half: u64) -> u64 {
        let period = 2 * half * self.hz;
        self.to / period - self.from / period
    }
}

pub struct TimeBases {
    ctrl: [u32; 3],
    divider: Divider,
}

impl Default for TimeBases {
    fn default() -> Self {
        // A reads 0xA002 after every restart, B and C 0 (seen). That it runs from reset is inferred: no code starts it.
        TimeBases {
            ctrl: [RUN | 2, 0, 0],
            divider: Default::default(),
        }
    }
}

impl TimeBases {
    /// Half the period of time base `n` in counts of 32768 Hz; none if it is off or its rate is not known.
    pub fn half_period(&self, n: usize) -> Option<u64> {
        let setting = self.ctrl[n] & 3;
        if self.ctrl[n] & RUN == 0 || (n, setting) == (0, 0) {
            return None;
        }
        // 1, 2, 4 Hz for 1 to 3; 8 to 64 Hz and 128 to 1024 Hz for 0 to 3
        let hz = [1 << setting >> 1, 8 << setting, 128 << setting][n];
        Some(HZ / 2 / hz)
    }
    /// Lets the time pass, and gives it as seen on the divider.
    pub fn advance(&mut self, cycles: u64, hz: u64) -> Span {
        let d = &mut self.divider;
        let from = d.count * hz + d.frac;
        let to = from + cycles * HZ;
        d.seconds += to / hz / HZ;
        (d.count, d.frac) = (to / hz % HZ, to % hz);
        let span = Span { from, to, hz };
        for n in 0..3 {
            if self.half_period(n).is_some_and(|h| span.periods(h) > 0) {
                self.ctrl[n] |= FLAG;
            }
        }
        span
    }
    /// Seconds since the camera started, whatever clocks the processor has had
    pub fn seconds(&self) -> f64 {
        self.divider.seconds as f64 + self.divider.count as f64 / HZ as f64
    }
    /// Whether a square wave of the divider is at 1 now
    pub fn is_high(&self, half: u64) -> bool {
        self.divider.count % (2 * half) >= half
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = *self.ctrl.get(o as usize / 4)?;
        Some((v, Model::Modelled))
    }
    /// `v` is the whole register, `mask` the bits that this access writes.
    pub fn write(&mut self, o: u32, v: u32, mask: u32) -> Model {
        let Some(c) = self.ctrl.get_mut(o as usize / 4) else {
            return Model::Unmodelled;
        };
        *c = v & !FLAG & 0xffff | *c & !(v & mask) & FLAG;
        if o == 0 && *c & (RUN | 3) == RUN {
            return Model::Unmodelled;
        }
        Model::Modelled
    }
    /// Bit n = IRQ n
    pub fn pending(&self) -> u64 {
        self.ctrl
            .iter()
            .zip(IRQ)
            .filter(|(c, _)| *c & 0xc000 == 0xc000)
            .fold(0, |p, (_, n)| p | 1 << n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPU: u64 = 144_000_000;

    #[test]
    fn rates_flags_and_interrupts() {
        for (n, setting, hz) in [
            (0, 1, 1),
            (0, 2, 2),
            (0, 3, 4),
            (1, 0, 8),
            (1, 3, 64),
            (2, 0, 128),
            (2, 3, 1024),
        ] {
            let o = n as u32 * 4;
            let mut b = TimeBases::default();
            b.advance(CPU / 7, CPU);
            b.write(o, 0xe000 | setting, !0);
            let mut flags = 0;
            for _ in 0..20_000 {
                b.advance(CPU / 10_000, CPU);
                if b.read(o).unwrap().0 & FLAG != 0 {
                    flags += 1;
                    assert_eq!(b.pending(), 1 << IRQ[n]);
                    b.write(o, 0xe000 | setting, !0);
                    assert_eq!((b.read(o).unwrap().0, b.pending()), (0x6000 | setting, 0));
                }
            }
            assert_eq!(flags, 2 * hz, "time base {n}, setting {setting}");
        }
    }

    #[test]
    fn only_a_runs_after_a_reset() {
        let mut b = TimeBases::default();
        b.advance(CPU, CPU);
        assert_eq!([0, 4, 8].map(|o| b.read(o).unwrap().0), [0xa002, 0, 0]);
        assert_eq!(b.pending(), 0);
        // A write of 0 to bit 15 leaves the flag
        b.write(0, 0x2002, !0);
        assert_eq!(b.read(0).unwrap().0, 0xa002);
    }

    #[test]
    fn seconds_go_on_when_the_clock_changes() {
        let mut b = TimeBases::default();
        b.advance(3 * CPU / 2, CPU);
        b.advance(CPU, CPU / 2);
        assert_eq!(b.seconds(), 3.5);
    }
}
