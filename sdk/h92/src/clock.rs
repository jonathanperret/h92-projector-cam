//! Date and time, right after a power-off too (`soc/clocks-power.md`).
//!
//! ```ignore
//! let now = h.clock.now()?;
//! println!("{now}"); // 2026-12-30 14:05:09
//! ```
//!
//! The chip counts the time since the start of a year, and the stock firmware keeps that year in its settings in the
//! flash. They are only read here: a date that is set here stays right in the stock firmware too.
use core::cell::Cell;
use core::fmt;
use critical_section::Mutex;
use gpcv2247f::ext_rtc::{ExtRtc, HZ};
use gpcv2247f::rtc::Rtc;
use gpcv2247f::{mem, peripherals, TimedOut};

const DAY: u64 = 86_400;
/// The stock firmware counts the days in 12 bits
const MAX_DAYS: u32 = 1 << 12;

/// A date and a time of day, in the calendar in use since 1582.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    pub year: u16,
    /// 1 to 12
    pub month: u8,
    /// 1 to 31
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

const fn is_leap(year: u16) -> bool {
    year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400)
}
const fn month_length(year: u16, month: u8) -> u8 {
    match month {
        2 => 28 + is_leap(year) as u8,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// Days from 1970 to the start of a year.
const fn days_to(year: u16) -> u32 {
    let before = year as u32 - 1;
    (year as u32 - 1970) * 365 + before / 4 - before / 100 + before / 400 - 477
}

impl DateTime {
    /// `None` for a date that does not exist, and before 1970.
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<DateTime> {
        let date = year >= 1970 && (1..=12).contains(&month) && (1..=month_length(year, month)).contains(&day);
        (date && hour < 24 && minute < 60 && second < 60).then_some(DateTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        })
    }
    /// Seconds since 1970 began, in the same time zone.
    pub fn seconds(self) -> u64 {
        let months: u32 = (1..self.month).map(|m| month_length(self.year, m) as u32).sum();
        let days = days_to(self.year) + months + self.day as u32 - 1;
        days as u64 * DAY + self.hour as u64 * 3600 + self.minute as u64 * 60 + self.second as u64
    }
    pub fn from_seconds(seconds: u64) -> DateTime {
        let mut day = (seconds / DAY) as u32;
        let rest = (seconds % DAY) as u32;
        let mut year = 1970 + (day / 366) as u16;
        while days_to(year + 1) <= day {
            year += 1;
        }
        day -= days_to(year);
        let mut month = 1;
        while day >= month_length(year, month) as u32 {
            day -= month_length(year, month) as u32;
            month += 1;
        }
        DateTime {
            year,
            month,
            day: day as u8 + 1,
            hour: (rest / 3600) as u8,
            minute: (rest / 60 % 60) as u8,
            second: (rest % 60) as u8,
        }
    }
    /// 0 for Monday to 6 for Sunday.
    pub fn weekday(self) -> u8 {
        // 1970 began on a Thursday
        ((self.seconds() / DAY + 3) % 7) as u8
    }
}
impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockError {
    /// The clock did not answer
    TimedOut,
    /// The stock firmware's settings are not in the flash, or damaged: the year is not known
    NoYear,
    /// Before the year of the settings, or more than 11 years after it: the clock cannot hold it
    OutOfRange,
}
impl From<TimedOut> for ClockError {
    fn from(_: TimedOut) -> ClockError {
        ClockError::TimedOut
    }
}

/// The settings' own words, by their place in the flash.
const TAG: u32 = u32::from_le_bytes(*b"OJE\0");
const HEADER: u32 = u32::from_le_bytes(*b"SPII");
/// In the header of the flash: where the settings are
const SETTINGS: usize = 0x1EC;
/// Of the bytes that the sum at 0x44 adds up
const SUMMED: usize = 0x41;

/// The first day of the settings' year, in days since 1970. `flash` reads a byte.
fn first_day(flash: impl Fn(usize) -> u8) -> Option<u32> {
    let word = |at: usize| u32::from_le_bytes(core::array::from_fn(|i| flash(at + i)));
    // Another header: not this firmware, or the window does not work
    if word(0) != HEADER {
        return None;
    }
    let settings = word(SETTINGS) as usize;
    if settings >= mem::FLASH_SIZE - 0x100 || word(settings) != TAG {
        return None;
    }
    let sum: u32 = (0..SUMMED).map(|i| flash(settings + i) as u32).sum();
    let day = word(settings + 4);
    // From 1970 to 2149
    (sum == word(settings + 0x44) && day < 0x1_0000).then_some(day)
}

static RANG: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

pub struct Clock {
    rtc: Rtc,
    counter: ExtRtc,
    first_day: Option<u32>,
}

impl Clock {
    pub(crate) fn new(rtc: peripherals::Rtc, ext_rtc: peripherals::ExtRtc) -> Clock {
        Clock {
            rtc: Rtc::new(rtc),
            counter: ExtRtc::new(ext_rtc),
            first_day: None,
        }
    }
    fn first_day(&mut self) -> Result<u32, ClockError> {
        if self.first_day.is_none() {
            // SAFETY: `first_day` stays within the flash's window
            self.first_day = first_day(|at| unsafe { mem::FLASH.add(at).read_volatile() });
        }
        self.first_day.ok_or(ClockError::NoYear)
    }
    /// What the counter shows at `t`.
    fn counter_at(&mut self, t: DateTime) -> Result<u64, ClockError> {
        let start = self.first_day()?;
        let since = t.seconds().checked_sub(start as u64 * DAY);
        match since {
            Some(s) if s < MAX_DAYS as u64 * DAY => Ok(s * HZ),
            _ => Err(ClockError::OutOfRange),
        }
    }
    pub fn now(&mut self) -> Result<DateTime, ClockError> {
        let start = self.first_day()? as u64 * DAY;
        Ok(DateTime::from_seconds(start + self.counter.counter()? / HZ))
    }
    /// Sets date and time, for the stock firmware too.
    pub fn set(&mut self, t: DateTime) -> Result<(), ClockError> {
        let counter = self.counter_at(t)?;
        self.counter.set_counter(counter)?;
        Ok(self.rtc.set((t.hour, t.minute, t.second))?)
    }
    /// Sets the alarm, one at a time: [`Clock::rang`] tells when it has come. It does not switch the camera on;
    /// [`Clock::set_power_on_alarm`] does.
    pub fn set_alarm(&mut self, t: DateTime) -> Result<(), ClockError> {
        let counter = self.counter_at(t)?;
        self.rang();
        Ok(self
            .counter
            .set_alarm(counter, || critical_section::with(|cs| RANG.borrow(cs).set(true)))?)
    }
    /// Sets an alarm that switches the camera on if it is off then, in the place of any other. The program in the flash
    /// starts, with the power key not held, and decides whether it stays on: the stock firmware goes off again. It may
    /// come early: compare [`Clock::now`]. [`Clock::rang`] does not tell of it.
    pub fn set_power_on_alarm(&mut self, t: DateTime) -> Result<(), ClockError> {
        let counter = self.counter_at(t)?;
        Ok(self.counter.set_power_on_alarm(counter)?)
    }
    /// The time that [`Clock::set_power_on_alarm`] was given, by a program before this one too, whether or not it is over.
    /// `None` if there is no such alarm.
    pub fn power_on_alarm(&mut self) -> Result<Option<DateTime>, ClockError> {
        let start = self.first_day()? as u64 * DAY;
        let counter = self.counter.power_on_alarm()?;
        Ok(counter.map(|c| DateTime::from_seconds(start + c / HZ)))
    }
    /// Either kind of alarm.
    pub fn clear_alarm(&mut self) -> Result<(), ClockError> {
        Ok(self.counter.clear_alarm()?)
    }
    /// Whether the alarm has come since the last call.
    pub fn rang(&mut self) -> bool {
        critical_section::with(|cs| RANG.borrow(cs).replace(false))
    }
    /// The chip's other clock: the time of day alone, quick to read, while the stock firmware or [`Clock::set`] has
    /// started it. It can call a function each second.
    pub fn time_of_day(&mut self) -> &mut Rtc {
        &mut self.rtc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn dates_and_seconds() {
        let known = [
            ((1970, 1, 1), 0, 3),
            ((2000, 2, 29), 11_016, 1),
            ((2026, 1, 1), 20_454, 3),
            ((2026, 12, 30), 20_817, 2),
            ((2100, 3, 1), 47_541, 0),
        ];
        for ((y, m, d), days, weekday) in known {
            let t = DateTime::new(y, m, d, 23, 59, 58).unwrap();
            assert_eq!(t.seconds(), days * DAY + DAY - 2);
            assert_eq!(DateTime::from_seconds(t.seconds()), t);
            assert_eq!(t.weekday(), weekday);
        }
        for day in 0..60_000 {
            assert_eq!(DateTime::from_seconds(day * DAY).seconds(), day * DAY);
        }
        assert_eq!(DateTime::new(2027, 2, 29, 0, 0, 0), None);
        assert_eq!(DateTime::new(2027, 2, 28, 24, 0, 0), None);
    }

    #[test]
    fn the_year_needs_whole_settings() {
        let mut flash: Vec<u8> = vec![0; 0x2000];
        flash[..4].copy_from_slice(b"SPII");
        flash[SETTINGS..][..4].copy_from_slice(&0x1000u32.to_le_bytes());
        flash[0x1000..][..4].copy_from_slice(b"OJE\0");
        flash[0x1004..][..4].copy_from_slice(&20_454u32.to_le_bytes());
        let read = |flash: &Vec<u8>| first_day(|at| flash[at]);
        assert_eq!(read(&flash), None);
        let sum: u32 = flash[0x1000..][..SUMMED].iter().map(|b| *b as u32).sum();
        flash[0x1044..][..4].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(read(&flash), Some(20_454));
        flash[0] = 0xFF;
        assert_eq!(read(&flash), None);
    }
}
