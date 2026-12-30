//! RTC, the real-time clock, 0xC0040000, IRQ 0x11. Read in the stock firmware: set-up at 0x14320, handler at 0x13AD8,
//! start of its
//! interrupts at 0x146EC. It has the time of day only: the stock firmware counts the days in RAM, and at start takes
//! the
//! time from the counter of EXT_RTC ([`super::pmu`]), which goes on while the camera is off.
//!
//! The names are the maker's for related chips; the same facts are in docs/hardware/soc/clocks-power.md.
//!
//! +0x00 R_RTC_SEC, +0x04 R_RTC_MIN, +0x08 R_RTC_HOUR; +0x10, +0x14, +0x18 R_RTC_ALARM_SEC, _MIN, _HOUR
//! +0x50 R_RTC_CTRL: bit 15 run (GUESS: set once, before the time is written)
//! +0x54 R_RTC_INT_STATUS, write 1 to clear: bits 1, 2 and 3 = a new second, minute, hour (read: what the handlers count)
//! +0x58 R_RTC_INT_CTRL: interrupt enable, same bits
//! +0x5C R_RTC_BUSY: bits 15, 14 and 13 while seconds, minutes, hours are written; always ready here
//!
//! Not modelled, for the stock firmware never turns them on (read: no caller): the alarm (control and status bit 10),
//! the
//! periodic interrupt (bit 8), and status bits 0 and 4: half a second and a day in the maker's code for related chips.
use crate::log::Model;

const RUN: u32 = 1 << 15;
const LIMITS: [u32; 3] = [60, 60, 24];

#[derive(Default)]
pub struct Rtc {
    /// Seconds, minutes, hours
    time: [u32; 3],
    alarm: [u32; 3],
    ctrl: u32,
    status: u32,
    enable: u32,
}

impl Rtc {
    /// `seconds` go by on the counter of EXT_RTC.
    /// GUESS: the two clocks change second together. If instead a write of the time started a new second, this clock
    /// would be up to 1 s late after a start, and the alarm (set on the counter) would ring at 00:59:59 for 01:00.
    pub fn advance(&mut self, seconds: u64) {
        if self.ctrl & RUN != 0 {
            (0..seconds).for_each(|_| self.second());
        }
    }
    fn second(&mut self) {
        for (n, (t, limit)) in self.time.iter_mut().zip(LIMITS).enumerate() {
            self.status |= 2 << n;
            *t += 1;
            if *t < limit {
                return;
            }
            *t = 0;
        }
    }
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0 | 4 | 8 => self.time[o as usize / 4],
            0x10 | 0x14 | 0x18 => self.alarm[o as usize / 4 - 4],
            0x50 => self.ctrl,
            0x54 => self.status,
            0x58 => self.enable,
            0x5c => 0,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }
    /// `v` is the whole register, `mask` the bits that this access writes.
    pub fn write(&mut self, o: u32, v: u32, mask: u32) -> Model {
        match o {
            0 | 4 | 8 => self.time[o as usize / 4] = v,
            0x10 | 0x14 | 0x18 => {
                self.alarm[o as usize / 4 - 4] = v;
                return Model::Unmodelled;
            }
            0x50 => self.ctrl = v,
            0x54 => self.status &= !(v & mask),
            0x58 => self.enable = v,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.status & self.enable != 0
    }
}

/// 2026-01-01 00:00 in seconds since 1970: the date that the flash dump gives to a counter at 0. The stock firmware
/// keeps
/// the year in its settings, in the flash, and the counter holds the time since that year began (read, 0x7ECC8;
/// run). A year set in the camera's own menu changes this.
const EPOCH: i64 = 1_767_225_600;
/// The stock firmware packs the days in 12 bits (read, 0x70EF8)
const MAX_DAYS: i64 = 1 << 12;

/// The counter of EXT_RTC, in seconds, for a local date and time given in seconds since 1970.
pub fn counter_seconds(local: i64) -> Result<u64, String> {
    let s = local - EPOCH;
    if !(0..MAX_DAYS * 86400).contains(&s) {
        return Err("the camera's clock goes from 2026-01-01 to 2037-03-19".into());
    }
    Ok(s as u64)
}

/// Reads "YYYY-MM-DD HH:MM[:SS]" (or a T between) as seconds since 1970.
pub fn parse_date(text: &str) -> Result<i64, String> {
    let bad = || format!("not a date and time, YYYY-MM-DD HH:MM[:SS]: {text}");
    let (date, time) = text.split_once([' ', 'T']).ok_or_else(bad)?;
    let numbers = |s: &str, by: char| -> Result<Vec<i64>, String> {
        s.split(by)
            .map(|n| n.parse::<u16>().map(i64::from).map_err(|_| bad()))
            .collect()
    };
    let [year, month, day] = numbers(date, '-')?[..] else {
        return Err(bad());
    };
    let mut time = numbers(time, ':')?;
    if time.len() == 2 {
        time.push(0);
    }
    let [hour, minute, second] = time[..] else {
        return Err(bad());
    };
    let leap = year % 4 == 0 && year % 100 != 0 || year % 400 == 0;
    let lengths = [31, 28 + leap as i64, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if year < 1970
        || !(1..=12).contains(&month)
        || !(1..=lengths[month as usize - 1]).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(bad());
    }
    let before = year - 1; // whole years before this one
    let days = (year - 1970) * 365 + before / 4 - before / 100 + before / 400 - 477
        + lengths[..month as usize - 1].iter().sum::<i64>()
        + day
        - 1;
    Ok(((days * 24 + hour) * 60 + minute) * 60 + second)
}
