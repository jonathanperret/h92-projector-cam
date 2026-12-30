//! Settings: a list, and a page for each choice. The app itself keeps what was changed, on the way back.
use super::date::SetDate;
use super::rows::{self, draw_list, first_shown, round_trip, Mark, ROW};
use super::update::Update;
use super::*;
use crate::art;
use crate::board::FileError;
use crate::draw::{Area, PictureSize, H, W};
use crate::input::step_of;
use crate::settings::{Item, FILE, VOLUME_MAX};
use crate::update;
use h92::keys::Key;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Choice(Item),
    Date,
    Update,
    Format,
    Defaults,
    About,
}

const ROWS: [Row; 12] = [
    Row::Choice(Item::Volume),
    Row::Choice(Item::PhotoSize),
    Row::Choice(Item::VideoSize),
    Row::Choice(Item::Loop),
    Row::Choice(Item::ScreenOff),
    Row::Choice(Item::AutoOff),
    Row::Choice(Item::Language),
    Row::Date,
    Row::Update,
    Row::Format,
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
            Row::Date => t.date,
            Row::Update => t.update,
            Row::Format => t.format,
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
            Row::Date => (Picture::Clock, WHITE),
            Row::Update => (Picture::Update, GREEN),
            Row::Format => (Picture::Card, RED),
            Row::Defaults => (Picture::Reset, VIOLET),
            Row::About => (Picture::Info, GREY),
        };
        Look { picture, colour }
    }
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

impl Screen for List {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        draw_list(c, t.settings, self.look, ROWS.len(), self.chosen, |i| rows::Row {
            mark: Mark::Picture(ROWS[i].look().picture),
            colour: ROWS[i].look().colour,
            text: ROWS[i].name(t),
            value: match ROWS[i] {
                Row::Choice(item) => item.label(v.settings.get(item), t),
                _ => String::new(),
            },
        });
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
            Row::Date => Box::new(SetDate::new(row.look(), cx.date)),
            Row::Update => Box::new(Update::new(row.look(), cx.card)),
            Row::Format => Box::new(Format {
                row,
                yes: false,
                card: cx.card,
                starts: None,
            }),
            Row::Defaults => Box::new(AskDefaults { row, yes: false }),
            Row::About => Box::new(About { row }),
        })
    }
}

fn title(c: &mut Canvas, row: Row, t: &Texts) {
    draw_title(c, row.look(), row.name(t));
}
/// At the top of a page of the settings
pub fn draw_title(c: &mut Canvas, look: Look, name: &str) {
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
    fn draw(&self, c: &mut Canvas, v: &View) {
        const SHOWN: usize = 4;
        let t = v.texts();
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
            if value == v.settings.get(self.item) as usize {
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
    fn draw(&self, c: &mut Canvas, v: &View) {
        title(c, self.row, v.texts());
        let volume = v.settings.get(Item::Volume) as i32;
        for i in 1..=VOLUME_MAX as i32 {
            let height = 14 + 8 * i;
            let colour = if i <= volume { GREEN } else { NIGHT };
            c.round(Area::new(20 + 26 * i, 176 - height, 20, height), 6, colour);
        }
        c.picture(Picture::Left, PictureSize::Middle, 24, 206, WHITE);
        c.picture(Picture::Right, PictureSize::Middle, W - 24, 206, WHITE);
        let value = Item::Volume.label(volume as u8, v.texts());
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
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        title(c, self.row, t);
        draw_question(c, t, t.ask_defaults, self.yes);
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
            return Action::BackSaying(|t| t.done);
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

/// Makes the card empty, after a question.
struct Format {
    row: Row,
    yes: bool,
    /// The one that was asked about: [`Context::card`]
    card: u32,
    /// The answer was yes; true once the screen has said so
    starts: Option<bool>,
}
impl Screen for Format {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        title(c, self.row, t);
        if self.starts.is_some() {
            c.centred(&art::BIG, W / 2, 120, t.one_moment, WHITE);
            return c.centred(&art::TEXT, W / 2, 160, t.leave_card, WHITE);
        }
        draw_question(c, t, t.ask_format, self.yes);
        c.centred(&art::TEXT, W / 2, 220, t.all_lost, RED);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            _ if self.starts.is_some() => return Action::None,
            Input::Press(Key::Ok) if !self.yes => return Action::Back,
            Input::Press(Key::Ok) => self.starts = Some(false),
            Input::Press(Key::Left | Key::Right) => self.yes = !self.yes,
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.card != cx.card {
            // The answer was not for this one
            return Action::Back;
        }
        match self.starts {
            None => Action::None,
            Some(false) => {
                self.starts = Some(true);
                Action::Draw
            }
            Some(true) => {
                let files = cx.board.files();
                match files.format() {
                    Ok(()) => {}
                    Err(FileError::NoCard) => return Action::BackSaying(|t| t.no_card),
                    Err(_) => return Action::BackSaying(|t| t.format_fails),
                }
                // They were on the card
                match files.write(FILE, cx.settings.to_file().as_bytes()) {
                    Ok(()) => Action::BackSaying(|t| t.done),
                    Err(_) => Action::BackSaying(|t| t.format_fails),
                }
            }
        }
    }
}

struct About {
    row: Row,
}
impl Screen for About {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        title(c, self.row, t);
        c.centred(&art::BIG, W / 2, 110, &format!("H92  {}", update::version()), WHITE);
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
                let free = rows::RIGHT - rows::TEXT_AT - value.unwrap_or(0);
                assert!(art::TEXT.width(row.name(t)) + 8 <= free, "{}", row.name(t));
            }
        }
    }
}
