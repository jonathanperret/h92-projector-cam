//! The home menu: eight pictures, two rows of four, and the name of the chosen one.
use super::notice::Notice;
use super::settings::List;
use super::*;
use crate::art;
use crate::draw::{mix, Area, PictureSize, W};
use crate::input::step_of;
use h92::keys::Key;

struct Entry {
    look: Look,
    name: fn(&Texts) -> &'static str,
}
const fn entry(picture: Picture, colour: Colour, name: fn(&Texts) -> &'static str) -> Entry {
    let look = Look { picture, colour };
    Entry { look, name }
}

const CAMERA: usize = 0;
const SETTINGS: usize = 6;
const ENTRIES: [Entry; 8] = [
    entry(Picture::Camera, RED, |t| t.camera),
    entry(Picture::Video, ORANGE, |t| t.video),
    entry(Picture::Album, YELLOW, |t| t.album),
    entry(Picture::Music, GREEN, |t| t.music),
    entry(Picture::Apps, TEAL, |t| t.apps),
    entry(Picture::Tools, BLUE, |t| t.tools),
    entry(Picture::Settings, VIOLET, |t| t.settings),
    entry(Picture::Computer, PINK, |t| t.computer),
];

const ACROSS: i32 = 4;
const TILE: i32 = 66;
const STEP: i32 = 76;
const TOP: i32 = 36;
/// By how much the chosen tile is larger, on each side, once it has grown
const GROWN: i32 = 5;

#[derive(Default)]
pub struct Home {
    chosen: usize,
    grown: i32,
}

impl Home {
    fn open(&self, entry: usize) -> Action {
        match entry {
            SETTINGS => Action::Open(Box::new(List::new(ENTRIES[entry].look))),
            // Their screens come with their drivers
            _ => Action::Open(Box::new(Notice::being_made(ENTRIES[entry].look, ENTRIES[entry].name))),
        }
    }
}

impl Screen for Home {
    fn draw(&self, c: &mut Canvas, cx: &Context) {
        for (i, e) in ENTRIES.iter().enumerate() {
            let (column, row) = (i as i32 % ACROSS, i as i32 / ACROSS);
            let left = (W - (ACROSS - 1) * STEP - TILE) / 2;
            let tile = Area::new(left + column * STEP, TOP + row * STEP, TILE, TILE);
            let (x, y) = tile.middle();
            let colour = e.look.colour;
            if i == self.chosen {
                c.round(tile.grown(self.grown), 16 + self.grown, colour);
                c.picture(e.look.picture, PictureSize::Large, x, y, BLACK);
            } else {
                c.round(tile, 16, mix(BLACK, colour, 3));
                c.picture(e.look.picture, PictureSize::Large, x, y, colour);
            }
        }
        let chosen = &ENTRIES[self.chosen];
        c.centred(&art::BIG, W / 2, 212, (chosen.name)(cx.texts()), chosen.look.colour);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(Key::Ok) => self.open(self.chosen),
            Input::Press(Key::Shutter) => self.open(CAMERA),
            Input::Repeat(Key::Shutter) | Input::Click(Key::Projector) => Action::None,
            _ => match step_of(input) {
                Some(step) => {
                    self.chosen = (self.chosen as i32 + step).rem_euclid(ENTRIES.len() as i32) as usize;
                    self.grown = 0;
                    Action::Draw
                }
                None => Action::None,
            },
        }
    }
    fn tick(&mut self, _: &mut Context) -> Action {
        if self.grown == GROWN {
            return Action::None;
        }
        self.grown += 1;
        Action::Draw
    }
}
