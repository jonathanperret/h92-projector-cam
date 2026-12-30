//! Eight 16-bit timers, 0xC0020000, 0x20 bytes apart. Read in the stock firmware (set-up at 0x16304, handlers from
//! 0x1634C, IRQ numbers in 0x16D98) and in the BootROM (delays at 0x24E8 and 0x2502).
//!
//! +0x00 control: bits 3-0 source A, 7-4 source B, 13 run, 14 interrupt enable, 15 overflow flag (write 1 to clear)
//! +0x08 preload, +0x10 count (up; reloads from the preload on overflow)
//!
//! Source A: 0 = clock/2, 1 = clock/256, 4 = 4096 Hz: read, from how the code works out its preloads.
//! 2 = 32768 Hz, 3 = 8192 Hz, 5 = constantly 1. All but 0 are seen on the camera, docs/hardware/examples.md, clock and
//! timers. The preload keeps 32 bits, the count has 16 (seen).
//!
//! Source B gates source A (seen, docs/hardware/soc/timers.md, for each value): 0, 1, 2 = square waves of 2048, 1024 and
//! 256 Hz, 3 and 4 = time bases B and A, 6, 12, 13, 15 = constantly 1, the others 0. What is counted is the rises of
//! (A and B). Here only source A 5 counts the rises of B; for the others the count goes on while B is at 1, and the rise
//! more or less that B can make at its edges is left out.
//!
//! Source B 7 is a short pulse at each fall of IOC13, the end of the projector's refresh signal: one count with source A
//! 1 and with 5 (seen). GUESS: one with the other sources too.
//!
//! Not modelled: source A 6 to 15. The timer stands still with them.
use super::timebase::{Span, TimeBases};
use crate::log::Model;

const IRQ: [u32; 8] = [0x39, 0x31, 0x2a, 0x29, 0x32, 0x1c, 0x18, 0x17];

/// Source A that is constantly 1
const ONE: u32 = 5;
/// The count that a timer with sources constantly 1 makes at its start comes after the first read of the count (seen).
/// GUESS: this many cycles after the start.
const FIRST_COUNT: u64 = 64;

/// Source B
enum Gate {
    Open,
    Closed,
    /// A square wave: half its period, in counts of 32768 Hz
    Wave(u64),
    /// Pulses shorter than a count
    Pulses,
}

#[derive(Default, Clone)]
struct Timer {
    ctrl: u32,
    preload: u32,
    count: u32,
    /// Fraction of a tick, in units of 1/(CPU clock) (or of 1/256 tick)
    frac: u64,
    /// Part of a clock cycle that a square wave let through, in units of 1/32768
    part: u64,
    /// Clock cycles until the count that a start makes with sources constantly 1
    first: Option<u64>,
    regs: [u32; 8],
    /// Overflows not yet collected with `overflows`
    overflows: u64,
}

impl Timer {
    /// Ticks for each cycle of a CPU clock of `hz`: numerator and denominator
    fn source(&self, hz: u64) -> Option<(u64, u64)> {
        Some(match self.ctrl & 15 {
            0 => (1, 2),
            1 => (1, 256),
            2 => (32768, hz),
            3 => (8192, hz),
            4 => (4096, hz),
            _ => return None,
        })
    }
    fn gate(&self, bases: &TimeBases) -> Gate {
        // A time base that is off is at 0 (seen on B). GUESS: one that runs is a square wave of its rate. That fits A,
        // with 2 Hz: at 1 for the whole of 62.5 ms once, and without a rise in 62.5 ms another time.
        let base = |n| bases.half_period(n).map_or(Gate::Closed, Gate::Wave);
        match self.ctrl >> 4 & 15 {
            0 => Gate::Wave(8),
            1 => Gate::Wave(16),
            2 => Gate::Wave(64),
            3 => base(1),
            4 => base(0),
            6 | 12 | 13 | 15 => Gate::Open,
            7 => Gate::Pulses,
            _ => Gate::Closed,
        }
    }
    /// Whether source A is modelled
    fn known(&self) -> bool {
        self.ctrl & 15 <= ONE
    }
    /// How far it counts in `cycles`, which are `span` on the divider of the slow clocks
    fn ticks(&mut self, cycles: u64, hz: u64, span: &Span, bases: &TimeBases, pulse: bool) -> u64 {
        let gate = self.gate(bases);
        if self.ctrl & 15 == ONE {
            let first = self.first.is_some_and(|left| left <= cycles);
            self.first = self.first.filter(|_| !first).map(|left| left - cycles);
            let rises = match gate {
                Gate::Wave(half) => span.rises(half),
                Gate::Pulses => pulse as u64,
                _ => 0,
            };
            return rises + first as u64;
        }
        let Some((num, den)) = self.source(hz) else {
            return 0;
        };
        let open = match gate {
            Gate::Open => cycles,
            Gate::Closed => 0,
            Gate::Pulses => return pulse as u64,
            Gate::Wave(half) => {
                self.part += span.high(half);
                let whole = self.part >> 15;
                self.part &= 0x7fff;
                whole
            }
        };
        self.frac += open * num;
        let ticks = self.frac / den;
        self.frac %= den;
        ticks
    }
}

#[derive(Default)]
pub struct Timers {
    t: [Timer; 8],
    /// The projector's refresh signal, and whether it has fallen since the last `advance`
    refresh: bool,
    pulse: bool,
}

impl Timers {
    /// `span` is the same time as `cycles`, as `bases` gave it.
    pub fn advance(&mut self, cycles: u64, hz: u64, span: &Span, bases: &TimeBases) {
        let pulse = std::mem::take(&mut self.pulse);
        for t in &mut self.t {
            if t.ctrl & 1 << 13 == 0 {
                continue;
            }
            let mut c = t.count as u64 + t.ticks(cycles, hz, span, bases, pulse);
            if c > 0xffff {
                let preload = t.preload as u64 & 0xffff;
                let period = 0x10000 - preload;
                t.overflows += 1 + (c - 0x10000) / period;
                c = preload + (c - 0x10000) % period;
                t.ctrl |= 1 << 15;
            }
            t.count = c as u32;
        }
    }
    /// The level of the projector's refresh signal
    pub fn refresh(&mut self, high: bool) {
        self.pulse |= self.refresh && !high;
        self.refresh = high;
    }
    /// How many times a second timer `n` overflows, running or not; none if source B is not constantly 1
    pub fn rate(&self, n: usize, hz: u64) -> Option<u64> {
        if !matches!(self.t[n].ctrl >> 4 & 15, 6 | 12 | 13 | 15) {
            return None;
        }
        let (num, den) = self.t[n].source(hz)?;
        let period = 0x10000 - (self.t[n].preload as u64 & 0xffff);
        Some(hz * num / (den * period))
    }
    /// How many times timer `n` has overflowed since the last call.
    pub fn overflows(&mut self, n: usize) -> u64 {
        std::mem::take(&mut self.t[n].overflows)
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let t = self.t.get(o as usize / 0x20)?;
        Some(match o & 0x1f {
            0 => (
                t.ctrl,
                if t.known() {
                    Model::Modelled
                } else {
                    Model::Unmodelled
                },
            ),
            8 => (t.preload, Model::Modelled),
            0x10 => (t.count, Model::Modelled),
            r => (t.regs[r as usize / 4], Model::Unmodelled),
        })
    }
    pub fn write(&mut self, o: u32, v: u32, mask: u32, bases: &TimeBases) -> Model {
        let Some(t) = self.t.get_mut(o as usize / 0x20) else {
            return Model::Unmodelled;
        };
        match o & 0x1f {
            0 => {
                let was = t.ctrl;
                let flag = was & !(v & mask) & 1 << 15;
                t.ctrl = v & 0x7fff | flag;
                if was & 1 << 13 == 0 && v & 1 << 13 != 0 {
                    t.count = t.preload & 0xffff; // seen: starting the timer loads the preload
                    (t.frac, t.part) = (0, 0);
                    let high = match t.gate(bases) {
                        Gate::Open => true,
                        Gate::Wave(half) => bases.is_high(half),
                        _ => false,
                    };
                    t.first = high.then_some(FIRST_COUNT);
                }
                if !t.known() && v & 1 << 13 != 0 {
                    return Model::Unmodelled;
                }
            }
            8 => t.preload = v,
            0x10 => {} // no effect on a stopped timer (seen)
            r => {
                t.regs[r as usize / 4] = v;
                return Model::Unmodelled;
            }
        }
        Model::Modelled
    }
    /// Bit n = IRQ n
    pub fn pending(&self) -> u64 {
        self.t
            .iter()
            .zip(IRQ)
            .filter(|(t, _)| t.ctrl & 0xc000 == 0xc000)
            .fold(0, |p, (_, n)| p | 1 << n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u64 = 144_000_000;
    const CTRL: u32 = 5 * 0x20;

    /// Counts of timer F in 62.5 ms, as the example timers measures them on the camera
    fn counts(a: u32, b: u32, bases: &mut TimeBases) -> (u32, Model) {
        let mut t = Timers::default();
        let m = t.write(CTRL, 0x2000 | b << 4 | a, !0, bases);
        assert_eq!(t.read(CTRL + 0x10).unwrap().0, 0);
        for _ in 0..HZ / 16 / 100 {
            let span = bases.advance(100, HZ);
            t.advance(100, HZ, &span, bases);
        }
        (t.read(CTRL + 0x10).unwrap().0, m)
    }

    #[test]
    fn source_b_as_on_the_camera() {
        // Time base A off: with it, the result depends on the moment
        let mut bases = TimeBases::default();
        bases.write(0, 0, !0);
        for b in 0..16 {
            let (paced, m) = counts(1, b, &mut bases);
            let (rises, _) = counts(5, b, &mut bases);
            let (want, want_rises) = match b {
                0 => (17578, 128),
                1 => (17578, 64),
                2 => (17578, 16),
                6 | 12 | 13 | 15 => (35156, 1),
                _ => (0, 0),
            };
            assert!(paced.abs_diff(want) <= 1, "source B {b}: {paced}");
            // One more if the wave is at 1 at the start
            let more = (b < 3) as u32;
            assert!(
                (want_rises..=want_rises + more).contains(&rises),
                "source B {b}: {rises}"
            );
            assert_eq!(m, Model::Modelled);
        }
    }

    /// Source B 7: one count for each fall of the projector's refresh signal, none for a rise or a level
    #[test]
    fn falls_of_the_projectors_signal() {
        let mut bases = TimeBases::default();
        for a in [1, 5] {
            let mut t = Timers::default();
            t.write(CTRL, 0x2070 | a, !0, &bases);
            for (high, want) in [
                (false, 0),
                (true, 0),
                (true, 0),
                (false, 1),
                (false, 1),
                (true, 1),
                (false, 2),
            ] {
                t.refresh(high);
                let span = bases.advance(100, HZ);
                t.advance(100, HZ, &span, &bases);
                assert_eq!(t.read(CTRL + 0x10).unwrap().0, want);
            }
        }
    }

    #[test]
    fn a_time_base_as_source_b() {
        // B at 64 Hz: 4 periods in 62.5 ms
        let mut bases = TimeBases::default();
        bases.write(4, 0x2003, !0);
        assert!(counts(1, 3, &mut bases).0.abs_diff(17578) <= 1);
        assert!((4..=5).contains(&counts(5, 3, &mut bases).0));
    }

    /// Into how many steps the time is divided changes nothing.
    #[test]
    fn one_long_step() {
        let mut bases = TimeBases::default();
        for (a, want) in [(1, 17578), (5, 16)] {
            let mut t = Timers::default();
            t.write(CTRL, 0x2020 | a, !0, &bases);
            let span = bases.advance(HZ / 16, HZ);
            t.advance(HZ / 16, HZ, &span, &bases);
            assert_eq!(t.read(CTRL + 0x10).unwrap().0, want);
        }
    }
}
