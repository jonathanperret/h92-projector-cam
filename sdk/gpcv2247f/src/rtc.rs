//! Real-time clock: the time of day while the chip runs, and an interrupt each second (`soc/clocks-power.md`).
use crate::interrupt::{self, Handler, Irq};
use crate::regs::rtc::*;
use crate::time::Micros;
use crate::{peripherals, TimedOut};
use core::cell::Cell;
use critical_section::Mutex;

const ON: u32 = 1 << 15;
const HMS_ON: u32 = 1 << 9;
const SECOND: u32 = 1 << 1;
const LIMIT: Micros = Micros(100_000);

/// Hours, minutes, seconds.
pub type Time = (u8, u8, u8);

static HANDLER: Mutex<Handler> = Mutex::new(Cell::new(None));

fn second() {
    R_RTC_INT_STATUS.write(!0);
    if let Some(handler) = critical_section::with(|cs| HANDLER.borrow(cs).get()) {
        handler()
    }
}

pub struct Rtc(#[allow(dead_code)] peripherals::Rtc);

impl Rtc {
    /// Touches nothing yet.
    pub fn new(token: peripherals::Rtc) -> Rtc {
        Rtc(token)
    }
    /// Whether it has been started, by the stock firmware or by [`Rtc::set`].
    pub fn is_running(&self) -> bool {
        R_RTC_CTRL.any(ON)
    }
    pub fn time(&self) -> Time {
        let read = || (R_RTC_HOUR.read() as u8, R_RTC_MIN.read() as u8, R_RTC_SEC.read() as u8);
        // Twice the same, or a minute may have ended in between
        let mut last = read();
        for _ in 0..4 {
            let now = read();
            if now == last {
                break;
            }
            last = now;
        }
        last
    }
    /// Starts it if need be. The order is that of the stock firmware.
    pub fn set(&mut self, (hour, minute, second): Time) -> Result<(), TimedOut> {
        if R_RTC_CTRL.read() & (ON | HMS_ON) != ON | HMS_ON {
            R_RTC_CTRL.write(0);
            R_RTC_CTRL.set(ON);
            R_RTC_CTRL.set(HMS_ON);
        }
        for (reg, value, busy) in [(R_RTC_MIN, minute, 14), (R_RTC_HOUR, hour, 13), (R_RTC_SEC, second, 15)] {
            reg.write(value as u32);
            R_RTC_BUSY.wait_clear(1 << busy, LIMIT)?;
        }
        Ok(())
    }
    /// Calls `handler` in the interrupt at each new second.
    pub fn on_second(&mut self, handler: fn()) {
        critical_section::with(|cs| HANDLER.borrow(cs).set(Some(handler)));
        R_RTC_INT_CTRL.write(SECOND);
        R_RTC_INT_STATUS.write(!0);
        interrupt::listen(Irq::Rtc, second);
    }
}
