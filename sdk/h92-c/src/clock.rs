//! Date and time.
use crate::board::camera;
use core::ffi::c_int;
use h92::clock::{ClockError, DateTime};

/// `h92_date` of the header.
#[repr(C)]
pub struct Date {
    year: c_int,
    month: c_int,
    day: c_int,
    hour: c_int,
    minute: c_int,
    second: c_int,
    weekday: c_int,
}
impl From<DateTime> for Date {
    fn from(t: DateTime) -> Date {
        Date {
            year: t.year.into(),
            month: t.month.into(),
            day: t.day.into(),
            hour: t.hour.into(),
            minute: t.minute.into(),
            second: t.second.into(),
            weekday: t.weekday().into(),
        }
    }
}
impl Date {
    fn checked(&self) -> Option<DateTime> {
        let byte = |v: c_int| u8::try_from(v).ok();
        DateTime::new(
            self.year.try_into().ok()?,
            byte(self.month)?,
            byte(self.day)?,
            byte(self.hour)?,
            byte(self.minute)?,
            byte(self.second)?,
        )
    }
}

const WRONG_DATE: c_int = -22;
/// `h92_clock_problem` of the header.
fn result(r: Result<(), ClockError>) -> c_int {
    match r {
        Ok(()) => 0,
        Err(ClockError::TimedOut) => -20,
        Err(ClockError::NoYear) => -21,
        Err(ClockError::OutOfRange) => WRONG_DATE,
    }
}
/// The date that the caller gives, if there is such a date.
unsafe fn given(date: *const Date) -> Option<DateTime> {
    // SAFETY: null, or the caller's
    unsafe { date.as_ref() }?.checked()
}

#[no_mangle]
pub unsafe extern "C" fn h92_clock_now(date: *mut Date) -> c_int {
    let now = camera().clock.now();
    result(now.map(|t| {
        if !date.is_null() {
            // SAFETY: the caller's, not null
            unsafe { date.write(t.into()) }
        }
    }))
}
#[no_mangle]
pub unsafe extern "C" fn h92_clock_set(date: *const Date) -> c_int {
    // SAFETY: as the caller promises
    match unsafe { given(date) } {
        Some(t) => result(camera().clock.set(t)),
        None => WRONG_DATE,
    }
}
#[no_mangle]
pub unsafe extern "C" fn h92_clock_set_alarm(date: *const Date) -> c_int {
    // SAFETY: as the caller promises
    match unsafe { given(date) } {
        Some(t) => result(camera().clock.set_alarm(t)),
        None => WRONG_DATE,
    }
}
#[no_mangle]
pub extern "C" fn h92_clock_clear_alarm() -> c_int {
    result(camera().clock.clear_alarm())
}
#[no_mangle]
pub extern "C" fn h92_clock_rang() -> bool {
    camera().clock.rang()
}
#[no_mangle]
pub unsafe extern "C" fn h92_date_seconds(date: *const Date) -> i64 {
    // SAFETY: as the caller promises
    unsafe { given(date) }.map_or(-1, |t| t.seconds() as i64)
}
#[no_mangle]
pub extern "C" fn h92_date_from_seconds(seconds: i64) -> Date {
    // To the end of the year 9999
    DateTime::from_seconds(seconds.clamp(0, 253_402_300_799) as u64).into()
}
