//! A month at a time, from Monday to Sunday.
use super::*;
use crate::draw::{Area, W};
use crate::settings::Item;
use crate::text;
use h92::buttons::Button;
use h92::clock::DateTime;

const COLOUR: Colour = TEAL;
const LEFT: i32 = 20;
const COLUMN: i32 = (W - 2 * LEFT) / 7;
const ROW: i32 = 27;

/// The month shown, as months since the year 0; none before the first look at the clock
#[derive(Default)]
pub struct Calendar(Option<u32>);

fn month_of(d: DateTime) -> u32 {
    d.year as u32 * 12 + d.month as u32 - 1
}
fn first_day(month: u32) -> Option<DateTime> {
    DateTime::new((month / 12) as u16, (month % 12) as u8 + 1, 1, 0, 0, 0)
}

impl Screen for Calendar {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let (Some(month), Some(today)) = (self.0, v.date) else {
            return c.centred(&art::TEXT, W / 2, 120, v.texts().no_date, WHITE);
        };
        let Some(first) = first_day(month) else { return };
        let language = v.settings.get(Item::Language);
        let title = format!("{} {}", text::month_name(language, first.month), first.year);
        c.centred(&art::TEXT, W / 2, 40, &title, COLOUR);
        c.picture(Picture::Left, PictureSize::Small, LEFT + COLUMN / 2, 40, GREY);
        c.picture(Picture::Right, PictureSize::Small, W - LEFT - COLUMN / 2, 40, GREY);
        let column = |n: i32| LEFT + COLUMN * n + COLUMN / 2;
        for (i, name) in text::day_names(language).iter().enumerate() {
            c.centred(&art::SMALL, column(i as i32), 64, name, GREY);
        }
        for day in 1..=31 {
            let Some(d) = DateTime::new(first.year, first.month, day, 0, 0, 0) else {
                break;
            };
            let place = first.weekday() as i32 + day as i32 - 1;
            let (x, y) = (column(place % 7), 89 + ROW * (place / 7));
            let is_today = (d.year, d.month, d.day) == (today.year, today.month, today.day);
            if is_today {
                c.round(Area::new(x - 17, y - 13, 34, 26), 10, COLOUR);
            }
            let ink = match place % 7 {
                _ if is_today => BLACK,
                5 | 6 => COLOUR,
                _ => WHITE,
            };
            c.centred(&art::TEXT, x, y, &format!("{day}"), ink);
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        let Some(month) = self.0 else { return Action::None };
        let to = match input {
            Input::Press(Button::Left) | Input::Repeat(Button::Left) => month - 1,
            Input::Press(Button::Right) | Input::Repeat(Button::Right) => month + 1,
            Input::Click(Button::Projector) => month - 12,
            Input::Press(Button::Shutter) | Input::Repeat(Button::Shutter) => month + 12,
            // Back to today
            Input::Press(Button::Ok) => cx.date.map_or(month, month_of),
            _ => return Action::None,
        };
        // The dates that the clock's calendar knows, with some room
        if (1971 * 12..2149 * 12).contains(&to) {
            self.0 = Some(to);
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.0.is_some() || cx.date.is_none() {
            return Action::None;
        }
        self.0 = cx.date.map(month_of);
        Action::Draw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn months() {
        let d = DateTime::new(2026, 12, 30, 1, 2, 3).unwrap();
        let next = first_day(month_of(d) + 1).unwrap();
        assert_eq!((next.year, next.month, next.weekday()), (2027, 1, 4));
        // The sixth row still fits
        assert!(89 + ROW * 5 + 13 <= H);
    }
}
