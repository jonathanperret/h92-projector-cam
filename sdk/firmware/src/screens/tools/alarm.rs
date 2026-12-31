//! The alarm clock: the page that sets it, and the one that rings. When it rings: [`crate::alarm`].
use super::*;
use crate::alarm::{Alarm, Bell, RING_FOR};
use crate::draw::{Area, W};
use crate::settings::Item;
use crate::text;
use h92::keys::Key;

const COLOUR: Colour = YELLOW;
/// In this order Left and Right go through them; the days come after
const HOUR: usize = 0;
const MINUTE: usize = 1;
const SWITCH: usize = 2;
const DAYS: usize = 3;
const FIELDS: usize = DAYS + 7;

/// How loud it rings: as chosen, but never so softly that nobody hears it.
pub fn volume(settings: &Settings) -> u8 {
    settings.get(Item::Volume).max(Settings::default().get(Item::Volume))
}

/// Every change holds at once.
#[derive(Default)]
pub struct SetAlarm {
    /// The field that the keys change
    at: usize,
}

/// One field a step up or down, the time going round; false if the alarm cannot be switched on.
fn changed(alarm: &mut Alarm, field: usize, up: bool) -> bool {
    let turn = |v: u8, count: u8| (v + if up { 1 } else { count - 1 }) % count;
    match field {
        HOUR => alarm.hour = turn(alarm.hour, 24),
        MINUTE => alarm.minute = turn(alarm.minute, 60),
        SWITCH => return alarm.switch(),
        day => alarm.turn_day(day - DAYS),
    }
    true
}

impl Screen for SetAlarm {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let (t, alarm) = (v.texts(), &v.settings.alarm);
        c.centred(&art::TEXT, W / 2, 42, t.alarm, COLOUR);
        let ink = if alarm.is_on() { COLOUR } else { WHITE };
        let (font, middle) = (&art::HUGE, 100);
        let y = middle - font.height / 2;
        let mut x = 18;
        for (field, value) in [(HOUR, alarm.hour), (MINUTE, alarm.minute)] {
            let value = format!("{value:02}");
            let w = font.width(&value);
            if self.at == field {
                c.round(Area::new(x - 6, middle - 38, w + 12, 76), 14, NIGHT);
            }
            x = c.text(font, x, y, &value, ink);
            if field == HOUR {
                x = c.text(font, x + 2, y, ":", ink) + 2;
            }
        }
        let switch = Area::new(212, middle - 22, 92, 44);
        if self.at == SWITCH {
            c.round(switch.grown(4), 20, WHITE);
            c.round(switch.grown(2), 18, BLACK);
        }
        let (words, colour) = match alarm.is_on() {
            true => (t.alarm_on, COLOUR),
            false => (t.alarm_off, NIGHT),
        };
        c.round(switch, 16, colour);
        let (x, y) = switch.middle();
        c.centred(&art::TEXT, x, y, words, if alarm.is_on() { BLACK } else { WHITE });
        for (day, name) in text::day_names(v.settings.get(Item::Language)).iter().enumerate() {
            let area = Area::new(16 + 42 * day as i32, 152, 36, 36);
            if self.at == DAYS + day {
                c.round(area.grown(4), 16, WHITE);
                c.round(area.grown(2), 14, BLACK);
            }
            let chosen = alarm.has_day(day);
            c.round(area, 12, if chosen { COLOUR } else { NIGHT });
            let (x, y) = area.middle();
            c.centred(&art::TEXT, x, y, name, if chosen { BLACK } else { GREY });
        }
        let turn = if alarm.is_on() { t.turn_off } else { t.turn_on };
        match self.at {
            HOUR | MINUTE => hints(
                c,
                &[(Picture::Up, "+"), (Picture::Shutter, "-"), (Picture::Check, turn)],
            ),
            SWITCH => hints(c, &[(Picture::Check, turn)]),
            _ => hints(c, &[(Picture::Check, t.change)]),
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        use Input::{Click, Press, Repeat};
        let (field, up) = match input {
            Press(Key::Left) | Repeat(Key::Left) => {
                self.at = (self.at + FIELDS - 1) % FIELDS;
                return Action::Draw;
            }
            Press(Key::Right) | Repeat(Key::Right) => {
                self.at = (self.at + 1) % FIELDS;
                return Action::Draw;
            }
            Press(Key::Ok) => (self.at.max(SWITCH), true),
            Click(Key::Projector) | Press(Key::Shutter) => (self.at, input == Click(Key::Projector)),
            Repeat(Key::Shutter) if self.at < SWITCH => (self.at, false),
            _ => return Action::None,
        };
        let mut alarm = cx.settings.alarm;
        if !changed(&mut alarm, field, up) {
            return Action::Say(|t| t.no_day);
        }
        // Without a date there are no days
        if alarm.is_on() && !cx.settings.alarm.is_on() && cx.date.is_none() {
            return Action::Say(|t| t.no_date);
        }
        cx.settings.alarm = alarm;
        Action::Draw
    }
}

/// The alarm rings, over whatever page was there.
pub struct Ring {
    bell: Bell,
    /// To go back to
    volume: u8,
}
impl Ring {
    pub fn new(settings: &Settings, now: Micros) -> Ring {
        Ring {
            bell: Bell::new(now),
            volume: settings.get(Item::Volume),
        }
    }
}
impl Screen for Ring {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        let colour = if self.bell.flashes(v.now) { RED } else { YELLOW };
        c.picture(Picture::Clock, PictureSize::Large, W / 2, 44, colour);
        let (hour, minute) = v
            .date
            .map_or((v.settings.alarm.hour, v.settings.alarm.minute), |d| (d.hour, d.minute));
        c.centred(&art::HUGE, W / 2, 112, &format!("{hour}:{minute:02}"), WHITE);
        c.centred(&art::BIG, W / 2, 174, t.alarm, colour);
        c.centred(&art::TEXT, W / 2, 214, t.any_key, GREY);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(_) => Action::Back,
            _ => Action::None,
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.bell.rung_for(cx.now) >= RING_FOR {
            return Action::Back;
        }
        let volume = volume(cx.settings);
        self.bell.step(cx.now, |hz, ms| {
            // Each time: a key that was held before it rang has put back the one chosen
            cx.board.set_volume(volume);
            cx.board.tone(hz, ms);
        });
        Action::Draw
    }
    fn leave(&mut self, board: &mut dyn Board) {
        board.set_volume(self.volume);
    }
    fn hides_bar(&self) -> bool {
        true
    }
    fn keeps_awake(&self) -> bool {
        true
    }
    fn wakes(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Texts;
    #[test]
    fn fields_go_round() {
        let mut a = Alarm::from_text("off 23:00 1").unwrap();
        assert!(changed(&mut a, HOUR, true) && changed(&mut a, MINUTE, false));
        assert_eq!((a.hour, a.minute), (0, 59));
        assert!(changed(&mut a, SWITCH, true) && a.is_on());
        assert!(changed(&mut a, DAYS, true) && !a.is_on());
        assert!(!changed(&mut a, SWITCH, true));
    }
    #[test]
    fn texts_fit() {
        for l in 0..Item::Language.count() {
            let t = Texts::of(l);
            for words in [t.alarm_on, t.alarm_off] {
                assert!(art::TEXT.width(words) <= 92 - 12, "{words}");
            }
            for words in [t.turn_on, t.turn_off] {
                assert!(hint_width("+") + hint_width("-") + hint_width(words) + 2 * 28 <= W - 16);
            }
            for name in text::day_names(l) {
                assert!(art::TEXT.width(name) <= 34, "{name}");
            }
        }
        let time = art::HUGE.width("00") * 2 + art::HUGE.width(":") + 4;
        assert!(18 + time + 6 <= 212 - 4, "{time}");
    }
}
