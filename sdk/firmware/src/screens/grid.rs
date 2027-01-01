//! A menu of pictures in rows, with the name of the chosen one below: the home menu and those like it.
use super::*;
use crate::art;
use crate::draw::{mix, Area, PictureSize, W};
use crate::input::step_of;
use h92::buttons::Button;

pub type Name = fn(&Texts) -> &'static str;

pub struct Entry {
    pub look: Look,
    pub name: Name,
    pub open: fn(Look, Name) -> Box<dyn Screen>,
}
pub const fn entry(picture: Picture, colour: Colour, name: Name, open: fn(Look, Name) -> Box<dyn Screen>) -> Entry {
    let look = Look { picture, colour };
    Entry { look, name, open }
}
impl Entry {
    pub fn action(&self) -> Action {
        Action::Open((self.open)(self.look, self.name))
    }
}

const TILE: i32 = 66;
const STEP: i32 = 76;
const TOP: i32 = 36;
/// By how much the chosen tile is larger, on each side, once it has grown
const GROWN: i32 = 5;

pub struct Grid {
    entries: &'static [Entry],
    across: usize,
    chosen: usize,
    grown: i32,
}

impl Grid {
    pub fn new(entries: &'static [Entry], across: usize) -> Grid {
        Grid {
            entries,
            across,
            chosen: 0,
            grown: 0,
        }
    }
}

impl Screen for Grid {
    fn draw(&self, c: &mut Canvas, v: &View) {
        for (i, e) in self.entries.iter().enumerate() {
            let row = i / self.across;
            let in_row = (self.entries.len() - row * self.across).min(self.across) as i32;
            let left = (W - (in_row - 1) * STEP - TILE) / 2;
            let at = (i % self.across) as i32;
            let tile = Area::new(left + at * STEP, TOP + row as i32 * STEP, TILE, TILE);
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
        let chosen = &self.entries[self.chosen];
        c.centred(&art::BIG, W / 2, 212, (chosen.name)(v.texts()), chosen.look.colour);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        if input == Input::Press(Button::Ok) {
            return self.entries[self.chosen].action();
        }
        match step_of(input) {
            Some(step) => {
                self.chosen = (self.chosen as i32 + step).rem_euclid(self.entries.len() as i32) as usize;
                self.grown = 0;
                Action::Draw
            }
            None => Action::None,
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
