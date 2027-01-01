//! Date and time: a page that sets them.
use super::*;
use crate::art;
use crate::draw::{Area, PictureSize, W};
use crate::text;
use alloc::format;
use h92::buttons::Button;

/// The clock counts for eleven years from the one of the stock firmware's settings, 2026.
const YEARS: core::ops::RangeInclusive<u16> = 2026..=2036;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Day,
    Month,
    Year,
    Hour,
    Minute,
}
const FIELDS: [Field; 5] = [Field::Day, Field::Month, Field::Year, Field::Hour, Field::Minute];

pub struct SetDate {
    look: Look,
    /// Until it is saved this may be a day that does not exist, 31 February
    date: DateTime,
    at: usize,
    /// The clock's own time is shown until the first change
    changed: bool,
}

/// One step up or down; from the last to the first.
fn turned(d: DateTime, field: Field, up: bool) -> DateTime {
    let turn = |v: u16, first: u16, last: u16| match up {
        true if v >= last => first,
        true => v + 1,
        false if v <= first => last,
        false => v - 1,
    };
    let mut n = d;
    match field {
        Field::Day => n.day = turn(d.day as u16, 1, 31) as u8,
        Field::Month => n.month = turn(d.month as u16, 1, 12) as u8,
        Field::Year => n.year = turn(d.year, *YEARS.start(), *YEARS.end()),
        Field::Hour => n.hour = turn(d.hour as u16, 0, 23) as u8,
        Field::Minute => n.minute = turn(d.minute as u16, 0, 59) as u8,
    }
    n
}

impl SetDate {
    pub fn new(look: Look, now: Option<DateTime>) -> SetDate {
        let first = DateTime {
            year: *YEARS.start(),
            month: 1,
            day: 1,
            hour: 12,
            minute: 0,
            second: 0,
        };
        SetDate {
            look,
            date: now.unwrap_or(first),
            at: 0,
            changed: false,
        }
    }
}

impl Screen for SetDate {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let (t, language) = (v.texts(), v.settings.get(crate::settings::Item::Language));
        c.centred(&art::TEXT, W / 2, 46, t.date, self.look.colour);
        let d = &self.date;
        let texts = [
            format!("{}", d.day),
            text::month_name(language, d.month).into(),
            format!("{}", d.year),
            format!("{:02}", d.hour),
            format!("{:02}", d.minute),
        ];
        let font = &art::BIG;
        for (fields, y, gap) in [(0..3, 98, 18), (3..5, 152, 28)] {
            let width: i32 = texts[fields.clone()].iter().map(|s| font.width(s) + gap).sum();
            let mut x = (W - width + gap) / 2;
            for i in fields {
                let w = font.width(&texts[i]);
                let chosen = i == self.at;
                if chosen {
                    c.round(Area::new(x - 8, y - 21, w + 16, 42), 12, self.look.colour);
                }
                c.text(
                    font,
                    x,
                    y - font.height / 2,
                    &texts[i],
                    if chosen { BLACK } else { WHITE },
                );
                if FIELDS[i] == Field::Hour {
                    c.centred(font, x + w + gap / 2, y, ":", WHITE);
                }
                x += w + gap;
            }
        }
        for (picture, x, words) in [
            (Picture::Up, 60, "+"),
            (Picture::Shutter, 116, "-"),
            (Picture::Check, 176, t.set),
        ] {
            c.picture(picture, PictureSize::Small, x, 214, GREY);
            c.text(&art::TEXT, x + 15, 214 - art::TEXT.height / 2, words, WHITE);
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        use Input::{Click, Press, Repeat};
        match input {
            Press(Button::Left) | Repeat(Button::Left) => self.at = (self.at + FIELDS.len() - 1) % FIELDS.len(),
            Press(Button::Right) | Repeat(Button::Right) => self.at = (self.at + 1) % FIELDS.len(),
            Click(Button::Projector) | Press(Button::Shutter) | Repeat(Button::Shutter) => {
                self.date = turned(self.date, FIELDS[self.at], input == Click(Button::Projector));
                self.changed = true;
            }
            Press(Button::Ok) if !self.changed => return Action::Back,
            Press(Button::Ok) => {
                let d = self.date;
                return match DateTime::new(d.year, d.month, d.day, d.hour, d.minute, 0) {
                    None => Action::Say(|t| t.no_such_date),
                    Some(d) if cx.board.set_date(d) => Action::BackSaying(|t| t.done),
                    Some(_) => Action::BackSaying(|t| t.clock_fails),
                };
            }
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        match cx.date {
            Some(d) if !self.changed && d.minute != self.date.minute => {
                self.date = d;
                Action::Draw
            }
            _ => Action::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Item;
    #[test]
    fn fields_go_round() {
        let d = DateTime::new(2036, 12, 31, 0, 59, 0).unwrap();
        let up = FIELDS.iter().fold(d, |d, f| turned(d, *f, true));
        assert_eq!(up, DateTime::new(2026, 1, 1, 1, 0, 0).unwrap());
        let down = FIELDS.iter().fold(up, |d, f| turned(d, *f, false));
        assert_eq!(down, d);
    }
    #[test]
    fn the_longest_date_fits() {
        for l in 0..Item::Language.count() {
            for m in 1..=12 {
                let text = format!("30{}2030", text::month_name(l, m));
                assert!(art::BIG.width(&text) + 2 * 18 + 16 <= W, "{text}");
            }
        }
    }
}
