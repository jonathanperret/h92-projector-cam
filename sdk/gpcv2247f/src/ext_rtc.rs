//! The clock that goes on while the camera is off, and its alarm, which can switch it on: 8-bit registers behind a window
//! (`soc/clocks-power.md`, Power unit).
use crate::interrupt::{self, Handler, Irq};
use crate::regs::ext_rtc::*;
use crate::time::Micros;
use crate::{peripherals, TimedOut};
use core::cell::Cell;
use critical_section::Mutex;

const CTRL: u8 = 0x00;
const LOAD_TIME: u8 = 0x10;
/// Of bits 47:8 of the counter
const ALARM: u8 = 0x21;
const TIME: u8 = 0x30;
const INT_STATUS: u8 = 0x40;
const INT_ENABLE: u8 = 0x50;

const WRITE: u32 = 1;
const READ: u32 = 2;
const READY: u32 = 1;
/// Of [`CTRL`]
const BUSY: u8 = 1 << 4;
/// Counts up, clock on; written with [`BUSY`] set, as by the stock firmware
const RUN: u8 = 5;
const ALARM_RANG: u8 = 1 << 1;
/// Of [`INT_ENABLE`]: with [`ALARM_RANG`] the alarm powers the chip on
const WAKE_UP: u8 = 1 << 2;
/// The stock firmware allows about as much
const LIMIT: Micros = Micros(10_000);

/// Counts in a second.
pub const HZ: u64 = 32_768;

/// One access to the window. It cannot be shared, so no interrupt comes between.
fn read(register: u8) -> Result<u8, TimedOut> {
    critical_section::with(|_| {
        R_EXT_RTC_ADDR.write(register as u32);
        R_EXT_RTC_REQ.write(READ);
        R_EXT_RTC_READY.wait_set(READY, LIMIT)?;
        Ok(R_EXT_RTC_RD_DATA.read() as u8)
    })
}
fn write(register: u8, value: u8) -> Result<(), TimedOut> {
    critical_section::with(|_| {
        R_EXT_RTC_ADDR.write(register as u32);
        R_EXT_RTC_WR_DATA.write(value as u32);
        R_EXT_RTC_REQ.set(WRITE);
        R_EXT_RTC_READY.wait_set(READY, LIMIT)
    })?;
    // The alarm's registers are the only ones used here that need no wait
    if register & 0xF0 == ALARM & 0xF0 {
        return Ok(());
    }
    let mut busy = Ok(BUSY);
    crate::time::wait_until(LIMIT, || {
        busy = read(CTRL);
        !matches!(busy, Ok(b) if b & BUSY != 0)
    })?;
    busy.map(|_| ())
}

pub struct ExtRtc {
    ready: bool,
}

static HANDLER: Mutex<Handler> = Mutex::new(Cell::new(None));

fn alarm_rang() {
    let rang = matches!(read(INT_STATUS), Ok(status) if status & ALARM_RANG != 0);
    // As the stock firmware clears it. If that fails the line must rest, or it would come back for ever
    if write(INT_STATUS, 0).is_err() {
        interrupt::ignore(Irq::ExtRtc);
    }
    if let (true, Some(handler)) = (rang, critical_section::with(|cs| HANDLER.borrow(cs).get())) {
        handler()
    }
}

impl ExtRtc {
    /// Touches nothing yet.
    pub fn new(_: peripherals::ExtRtc) -> ExtRtc {
        ExtRtc { ready: false }
    }
    /// The clock runs already, unless the battery was away and the stock firmware has not started since.
    fn prepare(&mut self) -> Result<(), TimedOut> {
        if !self.ready {
            R_EXT_RTC_CTRL.write(1);
            EXT_RTC_2C.write(0x20);
            if read(CTRL)? & 0xF != RUN {
                write(CTRL, RUN | BUSY)?;
            }
            self.ready = true;
        }
        Ok(())
    }
    /// The counter, 48 bits, [`HZ`] a second.
    pub fn counter(&mut self) -> Result<u64, TimedOut> {
        self.prepare()?;
        let once = || (0..6).try_fold(0, |v, i| Ok(v | (read(TIME + i)? as u64) << (8 * i)));
        // Whether the six bytes are held together is not known: twice, until the two are close
        let mut last = once()?;
        for _ in 0..5 {
            let now = once()?;
            if (last..last + HZ).contains(&now) {
                return Ok(now);
            }
            last = now;
        }
        Err(TimedOut)
    }
    pub fn set_counter(&mut self, value: u64) -> Result<(), TimedOut> {
        self.prepare()?;
        (0..6).try_for_each(|i| write(LOAD_TIME + i, (value >> (8 * i)) as u8))
    }
    /// Calls `handler` in the interrupt when the counter reaches `value`, or a fraction of a second earlier. It does not
    /// switch the camera on: [`ExtRtc::set_power_on_alarm`] does. The stock firmware forgets the alarm at its next start.
    pub fn set_alarm(&mut self, value: u64, handler: fn()) -> Result<(), TimedOut> {
        self.clear_alarm()?;
        critical_section::with(|cs| HANDLER.borrow(cs).set(Some(handler)));
        self.write_alarm(value, ALARM_RANG)?;
        interrupt::listen(Irq::ExtRtc, alarm_rang);
        Ok(())
    }
    fn write_alarm(&mut self, value: u64, enable: u8) -> Result<(), TimedOut> {
        (0..5).try_for_each(|i| write(ALARM + i, (value >> (8 * i + 8)) as u8))?;
        write(INT_ENABLE, enable)
    }
    /// Powers the chip on when the counter reaches `value`, if it is off then, in the place of any other alarm. The
    /// program in the flash starts, with the power key not held. It raises no interrupt. The exact moment is not known:
    /// compare the counter with `value`.
    pub fn set_power_on_alarm(&mut self, value: u64) -> Result<(), TimedOut> {
        self.clear_alarm()?;
        self.write_alarm(value, ALARM_RANG | WAKE_UP)
    }
    /// What [`ExtRtc::set_power_on_alarm`] was given, before a power-off too, to 1/128 s. `None` if there is no such alarm.
    /// Changes nothing.
    pub fn power_on_alarm(&mut self) -> Result<Option<u64>, TimedOut> {
        self.prepare()?;
        let both = ALARM_RANG | WAKE_UP;
        if read(INT_ENABLE)? & both != both {
            return Ok(None);
        }
        let value = (0..5).try_fold(0, |v, i| Ok(v | (read(ALARM + i)? as u64) << (8 * i + 8)))?;
        Ok(Some(value))
    }
    pub fn clear_alarm(&mut self) -> Result<(), TimedOut> {
        self.prepare()?;
        interrupt::ignore(Irq::ExtRtc);
        write(INT_ENABLE, 0)?;
        write(INT_STATUS, 0)
    }
}
