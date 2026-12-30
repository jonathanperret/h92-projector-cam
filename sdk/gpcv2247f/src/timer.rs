//! Timers 5 to 7: a function called at a steady pace (`soc/timers.md`). Timer 0 is that of [`crate::time`], timer 4 that
//! of the sound output.
use crate::interrupt::{self, Handler, Irq};
use crate::peripherals::{Timer5, Timer6, Timer7};
use crate::regs::timer::*;
use crate::time::Micros;
use core::cell::Cell;
use critical_section::Mutex;

/// Source B always on, run, interrupt; source A to be added
const ON: u32 = 0x6060;
const OVERFLOW: u32 = 1 << 15;
/// Source A by number, and its counts a second with the processor at 144 MHz
const SOURCES: [(u32, u64); 4] = [(0, 72_000_000), (1, 562_500), (3, 8192), (4, 4096)];

/// No timer can do this: from 1 microsecond to 16 seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfRange;

/// The finest source that can count `numerator / denominator` seconds in 16 bits, and the counts.
fn setting(numerator: u64, denominator: u64) -> Result<(u32, u32), OutOfRange> {
    // More would overflow below, and is too long anyway
    if denominator == 0 || numerator > 1 << 32 || denominator > numerator.saturating_mul(1_000_000) {
        return Err(OutOfRange);
    }
    SOURCES
        .iter()
        .map(|(source, rate)| (*source, (rate * numerator + denominator / 2) / denominator))
        .find(|(_, counts)| (1..=0x1_0000).contains(counts))
        .map(|(source, counts)| (source, counts as u32))
        .ok_or(OutOfRange)
}

static HANDLERS: Mutex<[Handler; 3]> = Mutex::new([const { Cell::new(None) }; 3]);

fn control(n: usize) -> crate::reg::Reg {
    R_TIMERA_CTRL.step(n, STRIDE)
}
fn overflow<const N: usize>() {
    control(N).set(OVERFLOW);
    if let Some(handler) = critical_section::with(|cs| HANDLERS.borrow(cs)[N - 5].get()) {
        handler()
    }
}

pub struct Timer {
    n: usize,
    irq: Irq,
    dispatch: fn(),
}

impl From<Timer5> for Timer {
    fn from(_: Timer5) -> Timer {
        Timer::new(5, Irq::Timer5, overflow::<5>)
    }
}
impl From<Timer6> for Timer {
    fn from(_: Timer6) -> Timer {
        Timer::new(6, Irq::Timer6, overflow::<6>)
    }
}
impl From<Timer7> for Timer {
    fn from(_: Timer7) -> Timer {
        Timer::new(7, Irq::Timer7, overflow::<7>)
    }
}

impl Timer {
    fn new(n: usize, irq: Irq, dispatch: fn()) -> Timer {
        Timer { n, irq, dispatch }
    }
    /// Calls `handler` in the interrupt every `period`, for the first time after one period. A handler that takes
    /// longer than that misses calls.
    pub fn every(&mut self, period: impl Into<Micros>, handler: fn()) -> Result<(), OutOfRange> {
        self.start(setting(period.into().0, 1_000_000)?, handler);
        Ok(())
    }
    /// The same, `hz` times a second.
    pub fn at_hz(&mut self, hz: u32, handler: fn()) -> Result<(), OutOfRange> {
        self.start(setting(1, hz as u64)?, handler);
        Ok(())
    }
    fn start(&mut self, (source, counts): (u32, u32), handler: fn()) {
        self.stop();
        critical_section::with(|cs| HANDLERS.borrow(cs)[self.n - 5].set(Some(handler)));
        R_TIMERA_PRELOAD.step(self.n, STRIDE).write(0x1_0000 - counts);
        interrupt::listen(self.irq, self.dispatch);
        control(self.n).write(ON | source);
    }
    pub fn stop(&mut self) {
        interrupt::ignore(self.irq);
        control(self.n).write(OVERFLOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources() {
        assert_eq!(setting(1, 32_000), Ok((0, 2250)));
        assert_eq!(setting(10_000, 1_000_000), Ok((1, 5625)));
        assert_eq!(setting(1, 1), Ok((3, 8192)));
        assert_eq!(setting(16_000_000, 1_000_000), Ok((4, 0x1_0000)));
        assert_eq!(setting(1, 1_000_000), Ok((0, 72)));
        for wrong in [(0, 1), (17, 1), (1, 0), (1, 1_000_001), (u64::MAX, 1_000_000)] {
            assert_eq!(setting(wrong.0, wrong.1), Err(OutOfRange));
        }
    }
}
