//! Screens that only say something.
use super::*;
use crate::art;
use crate::draw::{Area, PictureSize, W};
use h92::keys::Key;

/// A part of the firmware that does not exist yet.
pub struct Notice {
    look: Look,
    title: fn(&Texts) -> &'static str,
}
impl Notice {
    pub fn being_made(look: Look, title: fn(&Texts) -> &'static str) -> Box<dyn Screen> {
        Box::new(Notice { look, title })
    }
}
impl Screen for Notice {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        c.round(Area::new(W / 2 - 42, 42, 84, 84), 22, self.look.colour);
        c.picture(self.look.picture, PictureSize::Large, W / 2, 84, BLACK);
        c.centred(&art::BIG, W / 2, 156, (self.title)(t), self.look.colour);
        c.picture(Picture::Cone, PictureSize::Middle, W / 2, 190, ORANGE);
        c.centred(&art::TEXT, W / 2, 218, t.being_made, WHITE);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(Key::Ok | Key::Left) => Action::Back,
            _ => Action::None,
        }
    }
}

/// Shown when the camera is switched on with the charger in: a battery that fills. Any key leads to the home menu.
pub struct Charging {
    since: Option<Micros>,
    filled: i32,
}
impl Charging {
    pub fn new() -> Charging {
        Charging { since: None, filled: 0 }
    }
}
impl Default for Charging {
    fn default() -> Self {
        Charging::new()
    }
}

const CELLS: i32 = 5;
const CELL_TIME: u64 = 600;

impl Screen for Charging {
    fn draw(&self, c: &mut Canvas, v: &View) {
        big_battery(c, self.filled, GREEN);
        c.picture(Picture::Bolt, PictureSize::Large, W / 2, 104, WHITE);
        c.centred(&art::BIG, W / 2, 190, v.texts().charging, GREEN);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(_) => Action::Back,
            _ => Action::None,
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        let since = *self.since.get_or_insert(cx.now);
        let filled = ((cx.now - since).as_millis() / CELL_TIME) as i32 % (CELLS + 1);
        if filled == self.filled {
            return Action::None;
        }
        self.filled = filled;
        Action::Draw
    }
}

/// A battery of five cells in the middle of the screen.
fn big_battery(c: &mut Canvas, filled: i32, colour: Colour) {
    let body = Area::new(W / 2 - 82, 60, 156, 88);
    c.round(Area::new(body.x + body.w - 6, 86, 22, 36), 8, WHITE);
    c.round(body, 18, WHITE);
    c.round(body.grown(-6), 13, BLACK);
    for i in 0..filled {
        c.round(Area::new(body.x + 12 + i * 27, body.y + 12, 24, body.h - 24), 6, colour);
    }
}

/// The last picture before the camera switches off.
pub fn draw_farewell(c: &mut Canvas, t: &Texts, empty: bool) {
    if empty {
        big_battery(c, 1, RED);
        c.centred(&art::BIG, W / 2, 190, t.charge_me, RED);
    } else {
        c.picture(Picture::Bye, PictureSize::Large, W / 2, 96, YELLOW);
        c.centred(&art::BIG, W / 2, 150, t.bye, YELLOW);
    }
}
