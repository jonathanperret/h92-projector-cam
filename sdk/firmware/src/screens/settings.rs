//! Settings: a list, and a page for each choice. The app itself keeps what was changed, on the way back.
use super::*;
use crate::art;
use crate::draw::{Area, PictureSize, H, W};
use crate::input::step_of;
use crate::settings::{Item, VOLUME_MAX};
use h92::keys::Key;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Choice(Item),
    Defaults,
    About,
}

const ROWS: [Row; 9] = [
    Row::Choice(Item::Volume),
    Row::Choice(Item::PhotoSize),
    Row::Choice(Item::VideoSize),
    Row::Choice(Item::Loop),
    Row::Choice(Item::ScreenOff),
    Row::Choice(Item::AutoOff),
    Row::Choice(Item::Language),
    Row::Defaults,
    Row::About,
];

impl Row {
    fn name(self, t: &Texts) -> &'static str {
        match self {
            Row::Choice(Item::Volume) => t.volume,
            Row::Choice(Item::PhotoSize) => t.photo_size,
            Row::Choice(Item::VideoSize) => t.video_size,
            Row::Choice(Item::Loop) => t.loop_recording,
            Row::Choice(Item::ScreenOff) => t.screen_off,
            Row::Choice(Item::AutoOff) => t.auto_off,
            Row::Choice(Item::Language) => t.language,
            Row::Defaults => t.defaults,
            Row::About => t.about,
        }
    }
    fn look(self) -> Look {
        let (picture, colour) = match self {
            Row::Choice(Item::Volume) => (Picture::Speaker, GREEN),
            Row::Choice(Item::PhotoSize) => (Picture::Photo, RED),
            Row::Choice(Item::VideoSize) => (Picture::Video, ORANGE),
            Row::Choice(Item::Loop) => (Picture::Loop, YELLOW),
            Row::Choice(Item::ScreenOff) => (Picture::Moon, BLUE),
            Row::Choice(Item::AutoOff) => (Picture::Power, TEAL),
            Row::Choice(Item::Language) => (Picture::Language, PINK),
            Row::Defaults => (Picture::Reset, VIOLET),
            Row::About => (Picture::Info, GREY),
        };
        Look { picture, colour }
    }
}

/// Moves by `step` in a list of `count` that goes round.
fn round_trip(at: usize, step: i32, count: usize) -> usize {
    (at as i32 + step).rem_euclid(count as i32) as usize
}
/// The first row to show so that `chosen` is in sight, near the middle if it can be.
fn first_shown(chosen: usize, count: usize, shown: usize) -> usize {
    chosen.saturating_sub(shown / 2).min(count.saturating_sub(shown))
}

pub struct List {
    look: Look,
    chosen: usize,
}
impl List {
    pub fn new(look: Look) -> List {
        List { look, chosen: 0 }
    }
}

const ROW: i32 = 40;
const SHOWN: usize = 5;
const TOP: i32 = 36;

impl Screen for List {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        let t = cx.texts();
        c.centred(&art::TEXT, W / 2, 14, t.settings, self.look.colour);
        let first = first_shown(self.chosen, ROWS.len(), SHOWN);
        for (i, row) in ROWS.iter().enumerate().skip(first).take(SHOWN) {
            let y = TOP + (i - first) as i32 * ROW;
            let (area, look) = (Area::new(8, y, W - 24, ROW - 4), row.look());
            let chosen = i == self.chosen;
            c.round(area, 12, if chosen { look.colour } else { NIGHT });
            let (ink, faint) = if chosen { (BLACK, BLACK) } else { (WHITE, look.colour) };
            let middle = y + area.h / 2;
            c.picture(look.picture, PictureSize::Middle, 28, middle, faint);
            c.text(&art::TEXT, 50, middle - art::TEXT.height / 2, row.name(t), ink);
            if let Row::Choice(item) = row {
                let value = item.label(cx.settings.get(*item), t);
                c.ending(&art::TEXT, area.x + area.w - 12, middle, &value, faint);
            }
        }
        // Where in the list these rows are
        let (track, part) = (SHOWN as i32 * ROW - 4, ROWS.len() as i32);
        c.round(Area::new(W - 10, TOP, 4, track), 2, NIGHT);
        let thumb = Area::new(
            W - 10,
            TOP + track * first as i32 / part,
            4,
            track * SHOWN as i32 / part,
        );
        c.round(thumb, 2, GREY);
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if let Some(step) = step_of(input) {
            self.chosen = round_trip(self.chosen, step, ROWS.len());
            return Action::Draw;
        }
        if input != Input::Press(Key::Ok) {
            return Action::None;
        }
        let row = ROWS[self.chosen];
        Action::Open(match row {
            Row::Choice(Item::Volume) => Box::new(Volume { row }),
            Row::Choice(item) => Box::new(Values {
                row,
                item,
                chosen: cx.settings.get(item),
            }),
            Row::Defaults => Box::new(AskDefaults { row, yes: false }),
            Row::About => Box::new(About { row }),
        })
    }
}

fn title(c: &mut Canvas, row: Row, t: &Texts) {
    let look = row.look();
    let name = row.name(t);
    let left = (W - art::TEXT.width(name) - 34) / 2;
    c.picture(look.picture, PictureSize::Middle, left + 13, 48, look.colour);
    c.text(&art::TEXT, left + 34, 48 - art::TEXT.height / 2, name, look.colour);
}

/// One value out of a few.
struct Values {
    row: Row,
    item: Item,
    chosen: u8,
}
impl Screen for Values {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        const SHOWN: usize = 4;
        let t = cx.texts();
        title(c, self.row, t);
        let count = self.item.count() as usize;
        let first = first_shown(self.chosen as usize, count, SHOWN);
        let shown = count.min(SHOWN) as i32;
        let top = 68 + (H - 68 - shown * ROW) / 2;
        for (n, value) in (first..count).take(SHOWN).enumerate() {
            let area = Area::new(70, top + n as i32 * ROW, W - 140, ROW - 4);
            let (x, y) = area.middle();
            let chosen = value == self.chosen as usize;
            c.round(area, 12, if chosen { self.row.look().colour } else { NIGHT });
            let ink = if chosen { BLACK } else { WHITE };
            c.centred(&art::TEXT, x, y, &self.item.label(value as u8, t), ink);
            if value == cx.settings.get(self.item) as usize {
                c.picture(Picture::Check, PictureSize::Small, area.x + 20, y, ink);
            }
        }
        if first > 0 {
            c.picture(Picture::Left, PictureSize::Small, 40, 140, GREY);
        }
        if first + SHOWN < count {
            c.picture(Picture::Right, PictureSize::Small, W - 40, 140, GREY);
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if let Some(step) = step_of(input) {
            self.chosen = round_trip(self.chosen as usize, step, self.item.count() as usize) as u8;
            return Action::Draw;
        }
        if input != Input::Press(Key::Ok) {
            return Action::None;
        }
        cx.settings.set(self.item, self.chosen);
        Action::Back
    }
}

/// The volume: bars that grow.
struct Volume {
    row: Row,
}
impl Screen for Volume {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        title(c, self.row, cx.texts());
        let volume = cx.settings.get(Item::Volume) as i32;
        for i in 1..=VOLUME_MAX as i32 {
            let height = 14 + 8 * i;
            let colour = if i <= volume { GREEN } else { NIGHT };
            c.round(Area::new(20 + 26 * i, 176 - height, 20, height), 6, colour);
        }
        c.picture(Picture::Left, PictureSize::Middle, 24, 206, WHITE);
        c.picture(Picture::Right, PictureSize::Middle, W - 24, 206, WHITE);
        let value = Item::Volume.label(volume as u8, cx.texts());
        c.centred(&art::BIG, W / 2, 206, &value, GREEN);
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        let volume = cx.settings.get(Item::Volume);
        let new = match input {
            Input::Press(Key::Ok) => return Action::Back,
            Input::Press(Key::Left | Key::Shutter) | Input::Repeat(Key::Left | Key::Shutter) => {
                volume.saturating_sub(1)
            }
            Input::Press(Key::Right) | Input::Repeat(Key::Right) | Input::Click(Key::Projector) => volume + 1,
            _ => return Action::None,
        };
        cx.settings.set(Item::Volume, new);
        Action::Draw
    }
}

struct AskDefaults {
    row: Row,
    yes: bool,
}
impl Screen for AskDefaults {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        let t = cx.texts();
        title(c, self.row, t);
        c.centred(&art::TEXT, W / 2, 104, t.ask_defaults, WHITE);
        for (yes, x, text, colour) in [(true, 20, t.yes, RED), (false, 170, t.no, GREEN)] {
            let area = Area::new(x, 144, 130, 56);
            let chosen = yes == self.yes;
            c.round(area, 18, if chosen { colour } else { NIGHT });
            let (x, y) = area.middle();
            c.centred(&art::BIG, x, y, text, if chosen { BLACK } else { colour });
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if input == Input::Press(Key::Ok) {
            if !self.yes {
                return Action::Back;
            }
            // In the language that the user reads
            let language = cx.settings.get(Item::Language);
            *cx.settings = Settings::default();
            cx.settings.set(Item::Language, language);
            return Action::BackSaying(cx.texts().done);
        }
        match input {
            Input::Press(Key::Left | Key::Right) => {
                self.yes = !self.yes;
                Action::Draw
            }
            _ => Action::None,
        }
    }
}

struct About {
    row: Row,
}
impl Screen for About {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        let t = cx.texts();
        title(c, self.row, t);
        c.centred(
            &art::BIG,
            W / 2,
            110,
            concat!("H92  ", env!("CARGO_PKG_VERSION")),
            WHITE,
        );
        c.centred(&art::TEXT, W / 2, 150, t.made_1, WHITE);
        c.centred(&art::TEXT, W / 2, 176, t.made_2, WHITE);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(Key::Ok | Key::Left) => Action::Back,
            _ => Action::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_values_fit_beside_each_other() {
        for language in 0..Item::Language.count() {
            let t = Texts::of(language);
            for row in ROWS {
                let value = match row {
                    Row::Choice(item) => (0..item.count()).map(|v| art::TEXT.width(&item.label(v, t))).max(),
                    _ => None,
                };
                let free = W - 24 + 8 - 12 - 50 - value.unwrap_or(0);
                assert!(art::TEXT.width(row.name(t)) + 8 <= free, "{}", row.name(t));
            }
        }
    }
    #[test]
    fn the_chosen_row_is_in_sight() {
        for chosen in 0..9 {
            let first = first_shown(chosen, 9, 5);
            assert!((first..first + 5).contains(&chosen) && first + 5 <= 9);
        }
        assert_eq!(first_shown(1, 2, 4), 0);
    }
}
