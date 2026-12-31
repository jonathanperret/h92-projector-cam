//! The alarm clock: when it rings next, whether it is due, and its bell. All by the date and time of the clock: the power
//! unit's alarm only switches the camera on, and may come early or at a wrong time.
use alloc::format;
use alloc::string::String;
use h92::clock::DateTime;
use h92::Micros;

/// How long it rings if nobody presses a key, and how late it may begin
pub const RING_FOR: Micros = Micros::from_secs(LATE);
/// Seconds after its time in which it is due: the first of them, and not the last
const LATE: u64 = 300;
/// The power unit may switch the camera on this many seconds too early: the camera then waits
pub const EARLY: u64 = 5;
const DAY: u64 = 86_400;
const EVERY_DAY: u8 = 0x7F;

/// What the user chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alarm {
    on: bool,
    pub hour: u8,
    pub minute: u8,
    /// Bit 0 for Monday to bit 6 for Sunday
    days: u8,
}
impl Default for Alarm {
    fn default() -> Alarm {
        Alarm {
            on: false,
            hour: 7,
            minute: 0,
            days: EVERY_DAY,
        }
    }
}

impl Alarm {
    pub fn is_on(&self) -> bool {
        self.on
    }
    /// False if it cannot be switched on: it has no day.
    pub fn switch(&mut self) -> bool {
        self.on = !self.on && self.days != 0;
        self.on || self.days != 0
    }
    /// `day`: 0 for Monday
    pub fn has_day(&self, day: usize) -> bool {
        self.days >> day & 1 != 0
    }
    /// Chooses a day, or takes it back. Without the last one the alarm is off.
    pub fn turn_day(&mut self, day: usize) {
        self.days ^= 1 << day;
        self.on &= self.days != 0;
    }

    /// `on 07:30 12345`, with 1 for Monday; `-` for no day
    pub fn to_text(self) -> String {
        let state = if self.on { "on" } else { "off" };
        let mut days: String = (0..7)
            .filter(|d| self.has_day(*d))
            .map(|d| (b'1' + d as u8) as char)
            .collect();
        if days.is_empty() {
            days.push('-');
        }
        format!("{state} {:02}:{:02} {days}", self.hour, self.minute)
    }
    /// `None` if anything in it is wrong.
    pub fn from_text(text: &str) -> Option<Alarm> {
        let mut words = text.split_whitespace();
        let on = match words.next()? {
            "on" => true,
            "off" => false,
            _ => return None,
        };
        let (hour, minute) = words.next()?.split_once(':')?;
        let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
        let days = match words.next()? {
            "-" => 0,
            days => days.chars().try_fold(0, |all, d| match d {
                '1'..='7' => Some(all | 1 << (d as u8 - b'1')),
                _ => None,
            })?,
        };
        let right = hour < 24 && minute < 60 && words.next().is_none() && !(on && days == 0);
        right.then_some(Alarm { on, hour, minute, days })
    }

    /// The first time after this moment at which it rings.
    pub fn next(&self, after: DateTime) -> Option<DateTime> {
        if !self.on {
            return None;
        }
        let midnight = after.seconds() / DAY * DAY;
        let time = self.hour as u64 * 3600 + self.minute as u64 * 60;
        // Today's may be over: up to the same day of the next week
        (0..=7)
            .map(|d| DateTime::from_seconds(midnight + d * DAY + time))
            .find(|t| *t > after && self.has_day(t.weekday() as usize))
    }
}

/// Which ringing comes next. What is armed in the power unit outlives a power-off and tells which one is over already.
#[derive(Clone, Copy, Debug)]
pub struct Watch {
    alarm: Alarm,
    next: Option<DateTime>,
}

impl Watch {
    /// At a start, or when a program comes back. `armed`: the time in the power unit. If that is the next ringing, the one
    /// before is over; else one of the last five minutes has not rung.
    pub fn new(alarm: Alarm, now: Option<DateTime>, armed: Option<DateTime>) -> Watch {
        let next = now.and_then(|now| {
            let coming = alarm.next(now);
            match armed == coming {
                true => coming,
                false => alarm.next(DateTime::from_seconds(now.seconds().saturating_sub(LATE))),
            }
        });
        Watch { alarm, next }
    }
    /// The time to arm in the power unit
    pub fn next(&self) -> Option<DateTime> {
        self.next
    }
    /// Whether it is to ring now. Follows a change of the alarm or of the clock, and passes over what is too late.
    pub fn is_due(&mut self, alarm: Alarm, now: DateTime) -> bool {
        let same = self.alarm == alarm;
        self.alarm = alarm;
        let due = |t: DateTime| t <= now && now.seconds() < t.seconds() + LATE;
        if same && self.next.is_some_and(due) {
            return true;
        }
        self.next = alarm.next(now);
        false
    }
    /// [`Watch::is_due`], with the same alarm as before.
    pub fn is_still_due(&mut self, now: DateTime) -> bool {
        self.is_due(self.alarm, now)
    }
    /// It rings, or is not to ring any more: the next one.
    pub fn pass(&mut self, now: DateTime) {
        self.next = self.alarm.next(now);
    }
    /// For a camera that is off, or that was switched on without the power key: whether it is to ring, now or in a few
    /// seconds. If not, the camera stays off, whatever has switched it on: an alarm at a wrong time, or a cable.
    pub fn wakes(&mut self, now: DateTime) -> bool {
        self.is_still_due(now) || self.next.is_some_and(|t| t.seconds() <= now.seconds() + EARLY)
    }
}

/// One turn of the bell: notes at these times
const TURN: Micros = Micros::from_millis(1200);
const NOTES: [(u64, u32); 3] = [(0, 1047), (180, 1319), (360, 1568)];
/// Milliseconds
const NOTE: u32 = 150;

/// The bell of the alarm clock and of the count down.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Bell {
    since: Micros,
    played: u64,
}
impl Bell {
    pub fn new(now: Micros) -> Bell {
        Bell { since: now, played: 0 }
    }
    pub fn rung_for(&self, now: Micros) -> Micros {
        now - self.since
    }
    /// Plays the note that is due, by its hertz and milliseconds. Call it again and again.
    pub fn step(&mut self, now: Micros, tone: impl FnOnce(u32, u32)) {
        let (passed, notes) = (self.rung_for(now), NOTES.len() as u64);
        // Turns that nobody asked for are left out
        self.played = self.played.max(passed.0 / TURN.0 * notes);
        let (at, hz) = NOTES[(self.played % notes) as usize];
        if passed >= Micros(self.played / notes * TURN.0) + Micros::from_millis(at) {
            self.played += 1;
            tone(hz, NOTE);
        }
    }
    /// The bell is also seen: whether it is in the first of its two colours.
    pub fn flashes(&self, now: Micros) -> bool {
        self.rung_for(now).as_millis() / 300 % 2 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    fn at(text: &str) -> Alarm {
        Alarm::from_text(text).unwrap()
    }
    /// In January 2027, whose 1st is a Friday
    fn jan(day: u8, hour: u8, minute: u8, second: u8) -> DateTime {
        DateTime::new(2027, 1, day, hour, minute, second).unwrap()
    }

    #[test]
    fn there_and_back() {
        for text in ["on 07:30 12345", "off 00:00 -", "off 23:59 1234567", "on 09:05 7"] {
            assert_eq!(at(text).to_text(), text);
        }
        assert_eq!(at(&Alarm::default().to_text()), Alarm::default());
        let wrong = [
            "",
            "on",
            "on 07:30",
            "on 07:30 -",
            "on 24:00 1",
            "on 07:60 1",
            "on 0730 1",
            "on 07:30 8",
            "on 07:30 1 2",
            "yes 07:30 1",
            "on -1:30 1",
            "on 999:30 1",
        ];
        for text in wrong {
            assert_eq!(Alarm::from_text(text), None, "{text}");
        }
    }
    #[test]
    fn no_day_is_off() {
        let mut a = at("on 07:00 3");
        a.turn_day(2);
        assert!(!a.is_on() && !a.switch() && !a.is_on());
        a.turn_day(6);
        assert!(!a.is_on() && a.switch() && a.is_on());
        assert!(a.switch() && !a.is_on());
    }
    #[test]
    fn the_next_one() {
        let daily = at("on 07:00 1234567");
        assert_eq!(daily.next(jan(1, 6, 59, 59)), Some(jan(1, 7, 0, 0)));
        assert_eq!(daily.next(jan(1, 7, 0, 0)), Some(jan(2, 7, 0, 0)));
        // From Friday over the weekend, and from Monday to the next one
        assert_eq!(at("on 07:00 12345").next(jan(1, 8, 0, 0)), Some(jan(4, 7, 0, 0)));
        assert_eq!(at("on 07:00 1").next(jan(4, 7, 0, 0)), Some(jan(11, 7, 0, 0)));
        assert_eq!(at("on 00:00 6").next(jan(1, 23, 59, 59)), Some(jan(2, 0, 0, 0)));
        assert_eq!(
            daily.next(DateTime::new(2027, 12, 31, 12, 0, 0).unwrap()),
            DateTime::new(2028, 1, 1, 7, 0, 0)
        );
        assert_eq!(at("off 07:00 1").next(jan(1, 0, 0, 0)), None);
    }
    #[test]
    fn due_for_five_minutes_and_once() {
        let a = at("on 07:00 1234567");
        let mut w = Watch::new(a, Some(jan(1, 6, 0, 0)), None);
        assert!(!w.is_due(a, jan(1, 6, 59, 59)));
        // Held back: still due, up to the end
        assert!(w.is_due(a, jan(1, 7, 0, 0)) && w.is_due(a, jan(1, 7, 4, 59)));
        assert_eq!(w.next(), Some(jan(1, 7, 0, 0)));
        assert!(!w.is_due(a, jan(1, 7, 5, 0)));
        assert_eq!(w.next(), Some(jan(2, 7, 0, 0)));
        assert!(w.is_due(a, jan(2, 7, 0, 3)));
        w.pass(jan(2, 7, 0, 3));
        assert!(!w.is_due(a, jan(2, 7, 0, 4)));
        assert_eq!(w.next(), Some(jan(3, 7, 0, 0)));
    }
    #[test]
    fn past_midnight() {
        let a = at("on 23:58 5");
        let mut w = Watch::new(a, Some(jan(1, 23, 0, 0)), None);
        assert!(w.is_due(a, jan(2, 0, 2, 59)));
        assert!(!w.is_due(a, jan(2, 0, 3, 0)));
    }
    #[test]
    fn follows_changes() {
        let a = at("on 07:00 1234567");
        let mut w = Watch::new(a, Some(jan(1, 6, 0, 0)), None);
        // Set to a time that is just over: the next day
        let b = at("on 06:58 1234567");
        assert!(!w.is_due(b, jan(1, 7, 0, 0)));
        assert_eq!(w.next(), Some(jan(2, 6, 58, 0)));
        // The clock goes back, and forward by days
        assert!(!w.is_due(b, jan(1, 3, 0, 0)));
        assert_eq!(w.next(), Some(jan(1, 6, 58, 0)));
        assert!(!w.is_due(b, jan(9, 9, 0, 0)));
        assert_eq!(w.next(), Some(jan(10, 6, 58, 0)));
        assert!(!w.is_due(at("off 06:58 1"), jan(10, 6, 58, 0)));
        assert_eq!(w.next(), None);
    }
    #[test]
    fn a_start_without_the_power_key() {
        let a = at("on 07:00 1234567");
        let (today, tomorrow) = (Some(jan(1, 7, 0, 0)), Some(jan(2, 7, 0, 0)));
        let starts = |now, armed| {
            let mut w = Watch::new(a, Some(now), armed);
            (w.wakes(now), w.next())
        };
        // By the alarm: a little early, on time, late
        for now in [jan(1, 6, 59, 55), jan(1, 7, 0, 0), jan(1, 7, 4, 59)] {
            assert_eq!(starts(now, today), (true, today), "{now}");
        }
        // Too early, or too late: off, and armed anew
        assert_eq!(starts(jan(1, 6, 59, 54), today), (false, today));
        assert_eq!(starts(jan(1, 7, 5, 0), today), (false, tomorrow));
        // A cable, after it has rung
        assert_eq!(starts(jan(1, 7, 2, 0), tomorrow), (false, tomorrow));
        // Another program has changed what was armed
        assert_eq!(starts(jan(1, 7, 2, 0), None), (true, today));
        assert_eq!(starts(jan(1, 12, 0, 0), None), (false, tomorrow));
        // No alarm, or no date
        let off = Alarm::default();
        assert!(!Watch::new(off, Some(jan(1, 7, 0, 0)), today).wakes(jan(1, 7, 0, 0)));
        assert_eq!(Watch::new(a, None, today).next(), None);
    }
    #[test]
    fn a_bell_that_was_not_asked_for_a_while() {
        let mut b = Bell::new(Micros(0));
        let mut heard = Vec::new();
        for ms in [0, 10, 180, 360, 370, 1200, 60_000, 60_010, 60_180] {
            b.step(Micros::from_millis(ms), |hz, _| heard.push((ms, hz)));
        }
        let expected = [
            (0, 1047),
            (180, 1319),
            (360, 1568),
            (1200, 1047),
            (60_000, 1047),
            (60_180, 1319),
        ];
        assert_eq!(heard, expected);
    }
}
