//! Lines of text with the buttons' icons among the letters, for a picture of palette indices.
use crate::icons::{self, Icon, IconSize, Piece};
use crate::letters::{Letters, Size};
use crate::{HEIGHT, Pixels, WIDTH};
use alloc::boxed::Box;

/// The letters with their edges, and the buttons' icons among them.
pub struct Fonts {
    pub letters: Box<Letters>,
    /// Edges, and the symbols of the buttons
    black: u8,
    /// The buttons' discs
    white: u8,
}
impl Fonts {
    /// Reads the letters. `black` and `white` are palette indices.
    pub fn load(black: u8, white: u8) -> Self {
        let mut letters = Box::new(Letters::blank());
        letters.load();
        Fonts { letters, black, white }
    }
    pub fn width(&self, s: &str, l: Size) -> i32 {
        icons::width(s, l.advance(), IconSize::Small)
    }
    pub fn put(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, colour: u8) {
        icons::layout(s, x, l.advance(), IconSize::Small, |piece| match piece {
            Piece::Text(run, x) => self.letters.draw(buf, run, x, y, l, colour),
            Piece::Button(icon, x) => self.button(buf, icon, x, icons::top(y, l.height(), IconSize::Small), colour),
        });
    }
    pub fn centred(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, colour: u8) {
        self.put(buf, s, x - self.width(s, l) / 2, y, l, colour);
    }
    /// The dark edge of a text: every letter moved by each step of `edge`, all in one go. Buttons have their own.
    fn around(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, edge: &[(i32, i32)]) {
        icons::layout(s, x, l.advance(), IconSize::Small, |piece| {
            let Piece::Text(run, mut x) = piece else { return };
            for c in run.chars() {
                let mut rows = [0u32; 24];
                for (r, &bits) in self.letters.rows(c, l).iter().enumerate().filter(|b| *b.1 != 0) {
                    for &(dx, dy) in edge {
                        rows[(r as i32 + dy + 1) as usize] |= (bits as u32) << (8 - dx);
                    }
                }
                for (r, &bits) in rows.iter().enumerate() {
                    let yy = y + r as i32 - 1;
                    let mut b = bits;
                    while b != 0 {
                        let k = b.leading_zeros() as i32;
                        b &= !(0x8000_0000 >> k);
                        // bit 23 is the letter's first column
                        dot(buf, x + k - 8, yy, self.black);
                    }
                }
                x += l.advance();
            }
        });
    }
    /// With a dark edge, to be read over anything.
    pub fn edged(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, colour: u8) {
        // small letters would be drowned by an edge all around
        let edge: &[(i32, i32)] = if l == Size::Small {
            &[(1, 1), (1, 0), (0, 1)]
        } else {
            &[(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1), (2, 2)]
        };
        self.around(buf, s, x, y, l, edge);
        self.put(buf, s, x, y, l, colour);
    }
    pub fn edged_centred(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, colour: u8) {
        self.edged(buf, s, x - self.width(s, l) / 2, y, l, colour);
    }
    /// The same with a shadow to the right and below.
    pub fn shadowed_centred(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Size, colour: u8) {
        let x = x - self.width(s, l) / 2;
        self.put(buf, s, x + 1, y + 1, l, self.black);
        self.put(buf, s, x, y, l, colour);
    }
    /// A button's icon: a disc with a black symbol; all black for a text in black.
    fn button(&self, buf: &mut Pixels, icon: Icon, x: i32, y: i32, colour: u8) {
        let light_is = if colour == self.black { self.black } else { self.white };
        icon.pixels(IconSize::Small, x, y, |x, y, cover, light| {
            if cover >= 2 {
                dot(buf, x, y, if light >= 2 { light_is } else { self.black });
            }
        });
    }
}

#[inline]
fn dot(buf: &mut Pixels, x: i32, y: i32, colour: u8) {
    if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
        buf[y as usize * WIDTH + x as usize] = colour;
    }
}
