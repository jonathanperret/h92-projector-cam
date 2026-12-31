//! The last picture before the camera goes off.
use super::*;
use crate::art;
use crate::draw::{Area, PictureSize, W};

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
