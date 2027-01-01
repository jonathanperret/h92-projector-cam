//! Time since the start, from timer 0: 562500 counts a second at 144 MHz, and an interrupt every 10 ms (`soc/timers.md`).
use crate::interrupt::{self, Irq};
use crate::regs::timer::*;
use crate::{clock, system, TimedOut};
use core::cell::Cell;
use core::ops::{Add, Sub};
use critical_section::{CriticalSection, Mutex};

/// A length of time in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Micros(pub u64);

impl Micros {
    pub const fn from_millis(ms: u64) -> Micros {
        Micros(ms * 1000)
    }
    pub const fn from_secs(s: u64) -> Micros {
        Micros(s * 1_000_000)
    }
    pub const fn as_millis(self) -> u64 {
        self.0 / 1000
    }
}
impl Add for Micros {
    type Output = Micros;
    fn add(self, other: Micros) -> Micros {
        Micros(self.0 + other.0)
    }
}
/// 0 at least.
impl Sub for Micros {
    type Output = Micros;
    fn sub(self, other: Micros) -> Micros {
        Micros(self.0.saturating_sub(other.0))
    }
}
impl From<core::time::Duration> for Micros {
    fn from(d: core::time::Duration) -> Micros {
        Micros(d.as_micros() as u64)
    }
}

/// A moment, in microseconds since the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant(u64);

impl Instant {
    pub fn now() -> Instant {
        Instant(critical_section::with(now))
    }
    /// Time since this moment.
    pub fn elapsed(self) -> Micros {
        Instant::now() - self
    }
    pub const fn as_micros(self) -> u64 {
        self.0
    }
}
impl Sub for Instant {
    type Output = Micros;
    fn sub(self, earlier: Instant) -> Micros {
        Micros(self.0.saturating_sub(earlier.0))
    }
}
impl Add<Micros> for Instant {
    type Output = Instant;
    fn add(self, d: Micros) -> Instant {
        Instant(self.0 + d.0)
    }
}

/// CPU clock / 256, always gated on, interrupt, run
const CTRL: u32 = 0x6061;
const OVERFLOW: u32 = 1 << 15;
/// Counts in 10 ms: 5625 at 144 MHz.
const fn counts(cpu_hz: u32) -> u32 {
    (cpu_hz / 256 + 50) / 100
}

/// What the time goes on from
#[derive(Clone, Copy)]
struct Base {
    /// Microseconds at tick 0
    at: u64,
    /// Counts in 10 ms
    counts: u32,
}
static BASE: Mutex<Cell<Base>> = Mutex::new(Cell::new(Base { at: 0, counts: 5625 }));

static TICKS: Mutex<Cell<u64>> = Mutex::new(Cell::new(0));
type Hook = Cell<Option<fn()>>;
static HOOK: Mutex<Hook> = Mutex::new(Cell::new(None));

/// While an overflow waits for its interrupt: how many more came after it, and the count last read.
static AHEAD: Mutex<Cell<(u64, u32)>> = Mutex::new(Cell::new((0, 0)));

fn count() -> u32 {
    R_TIMERA_UPCOUNT.read() & 0xFFFF
}

/// The time, whether or not interrupts are on. An overflow is left to the interrupt, which does more than count it: a
/// loop that waits for a time would take most of them away from it. With interrupts off, the time goes on as long as it
/// is asked for every 10 ms. One copy: in every loop that waits, it made the rescue program 16 KB longer.
#[inline(never)]
fn now(cs: CriticalSection) -> u64 {
    let ticks = TICKS.borrow(cs).get();
    let base = BASE.borrow(cs).get();
    let before = count();
    if !R_TIMERA_CTRL.any(OVERFLOW) {
        return micros(base, ticks, before);
    }
    // Read again: the first may be of before the overflow
    let count = count();
    let ahead = AHEAD.borrow(cs);
    let missed = missed(ahead.get(), count);
    ahead.set((missed, count));
    micros(base, ticks + 1 + missed, count)
}

/// Overflows after the one that waits, now that the count is `count`.
fn missed((missed, last): (u64, u32), count: u32) -> u64 {
    missed + (count < last) as u64
}

/// `count`: of the timer, which begins each tick at its preload.
fn micros(base: Base, ticks: u64, count: u32) -> u64 {
    let counted = count.saturating_sub(0x1_0000 - base.counts);
    base.at + ticks * 10_000 + (counted * 10_000 / base.counts) as u64
}

fn tick() {
    critical_section::with(|cs| {
        let missed = missed(AHEAD.borrow(cs).take(), count());
        R_TIMERA_CTRL.write(CTRL | OVERFLOW);
        let ticks = TICKS.borrow(cs);
        ticks.set(ticks.get() + 1 + missed);
    });
    system::feed_watchdog();
    if let Some(hook) = critical_section::with(|cs| HOOK.borrow(cs).get()) {
        hook()
    }
}

/// Starts the time, and the feeding of the watchdog.
pub fn start() {
    critical_section::with(|cs| {
        let base = BASE.borrow(cs);
        base.set(Base {
            counts: counts(clock::cpu_hz()),
            ..base.get()
        });
        start_timer(base.get());
    });
    interrupt::listen(Irq::Timer0, tick);
}
fn start_timer(base: Base) {
    R_TIMERA_CTRL.write(OVERFLOW);
    R_TIMERA_PRELOAD.write(0x1_0000 - base.counts);
    R_TIMERA_CTRL.write(CTRL);
}

/// Around a change of the processor's clock: the time goes on from where it was.
pub(crate) fn with_another_clock(cs: CriticalSection, change: impl FnOnce()) {
    let at = now(cs);
    change();
    let base = Base {
        at,
        counts: counts(clock::cpu_hz()),
    };
    TICKS.borrow(cs).set(0);
    AHEAD.borrow(cs).set((0, 0));
    BASE.borrow(cs).set(base);
    start_timer(base);
    system::feed_watchdog();
}

/// Calls `hook` every 10 ms, in the interrupt.
pub fn on_tick(hook: fn()) {
    critical_section::with(|cs| HOOK.borrow(cs).set(Some(hook)));
}

/// Stops all timers, whoever started them.
pub fn stop_all() {
    for n in 0..8 {
        R_TIMERA_CTRL.step(n, STRIDE).write(OVERFLOW);
    }
}

pub fn sleep(d: impl Into<Micros>) {
    let start = Instant::now();
    let d = d.into();
    while start.elapsed() < d {}
}

/// Waits until `done`; not longer than `limit`.
pub fn wait_until(limit: Micros, mut done: impl FnMut() -> bool) -> Result<(), TimedOut> {
    let start = Instant::now();
    loop {
        // Asked first: an interrupt may have taken long between the two
        let late = start.elapsed() > limit;
        if done() {
            return Ok(());
        }
        if late {
            return Err(TimedOut);
        }
    }
}

/// The time as `embedded-hal`'s delay.
#[derive(Clone, Copy, Debug, Default)]
pub struct Delay;
impl embedded_hal::delay::DelayNs for Delay {
    fn delay_ns(&mut self, ns: u32) {
        sleep(Micros(ns.div_ceil(1000) as u64))
    }
    fn delay_us(&mut self, us: u32) {
        sleep(Micros(us as u64))
    }
    fn delay_ms(&mut self, ms: u32) {
        sleep(Micros::from_millis(ms as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overflows_while_one_waits() {
        assert_eq!(missed((0, 0), 0xEA07), 0);
        assert_eq!(missed((0, 0xF000), 0xF001), 0);
        assert_eq!(missed((1, 0xF000), 0xEA07), 2);
    }
    #[test]
    fn counts_to_microseconds() {
        let normal = Base {
            at: 0,
            counts: counts(144_000_000),
        };
        assert_eq!(0x1_0000 - normal.counts, 0xEA07);
        assert_eq!(micros(normal, 0, 0xEA07), 0);
        assert_eq!(micros(normal, 3, 0xEA07 + 9), 30_016);
        let fast = Base {
            at: 500,
            counts: counts(157_500_000),
        };
        assert_eq!(fast.counts, 6152);
        assert_eq!(micros(fast, 2, 0x1_0000 - 3076), 25_500);
        for base in [normal, fast] {
            assert!(micros(base, 0, 0xFFFF) < micros(base, 1, 0x1_0000 - base.counts));
        }
    }
}
