//! Letters as rows of bits, read once from embedded-graphics' pictures: its own way of drawing them, pixel by pixel, takes
//! too long for each picture of a game. Latin 1, for the French accents.
use crate::{HEIGHT, Pixels, WIDTH};
use core::convert::Infallible;
use embedded_graphics::mono_font::iso_8859_1::{FONT_6X10, FONT_7X13_BOLD, FONT_10X20};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    /// 6 x 10
    Small,
    /// 7 x 13, bold
    Bold,
    /// 10 x 20
    Big,
}
impl Size {
    /// From one letter to the next.
    pub const fn advance(self) -> i32 {
        match self {
            Size::Small => 6,
            Size::Bold => 7,
            Size::Big => 10,
        }
    }
    pub const fn height(self) -> i32 {
        match self {
            Size::Small => 10,
            Size::Bold => 13,
            Size::Big => 20,
        }
    }
}

/// Characters kept, from the space on.
const CHARS: usize = 224;
pub struct Letters {
    small: [[u16; 10]; CHARS],
    bold: [[u16; 13]; CHARS],
    big: [[u16; 20]; CHARS],
}

struct Rows<'a>(&'a mut [u16]);
impl OriginDimensions for Rows<'_> {
    fn size(&self) -> embedded_graphics::geometry::Size {
        embedded_graphics::geometry::Size::new(16, 20)
    }
}
impl DrawTarget for Rows<'_> {
    type Color = BinaryColor;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, _) in pixels {
            if let Some(r) = self.0.get_mut(p.y as usize) {
                *r |= 0x8000 >> (p.x & 15);
            }
        }
        Ok(())
    }
}

impl Letters {
    pub const fn blank() -> Self {
        Letters {
            small: [[0; 10]; CHARS],
            bold: [[0; 13]; CHARS],
            big: [[0; 20]; CHARS],
        }
    }
    /// Reads the fonts. Once, before the first text.
    pub fn load(&mut self) {
        fn read<const N: usize>(rows: &mut [[u16; N]; CHARS], font: &MonoFont) {
            for (i, rows) in rows.iter_mut().enumerate() {
                *rows = [0; N];
                let mut c = [0; 2];
                let s = char::from(32 + i as u8).encode_utf8(&mut c);
                let style = MonoTextStyle::new(font, BinaryColor::On);
                let _ = Text::with_baseline(s, Point::zero(), style, Baseline::Top).draw(&mut Rows(rows));
            }
        }
        read(&mut self.small, &FONT_6X10);
        read(&mut self.bold, &FONT_7X13_BOLD);
        read(&mut self.big, &FONT_10X20);
    }
    /// The rows of a letter from the top, its first column in the highest bit.
    #[inline]
    pub fn rows(&self, c: char, size: Size) -> &[u16] {
        let i = Some((c as usize).wrapping_sub(32)).filter(|&i| i < CHARS).unwrap_or(0);
        match size {
            Size::Small => &self.small[i],
            Size::Bold => &self.bold[i],
            Size::Big => &self.big[i],
        }
    }
    /// Calls `dot` for each dot of the text. Buttons' markers are letters like others here: see
    /// [`crate::icons::layout`].
    #[inline]
    pub fn dots(&self, s: &str, x: i32, y: i32, size: Size, dot: &mut impl FnMut(i32, i32)) {
        let mut x = x;
        for c in s.chars() {
            for (r, &bits) in self.rows(c, size).iter().enumerate() {
                let (yy, mut bits, mut xx) = (y + r as i32, bits, x);
                while bits != 0 {
                    if bits & 0x8000 != 0 {
                        dot(xx, yy);
                    }
                    bits <<= 1;
                    xx += 1;
                }
            }
            x += size.advance();
        }
    }
    /// Draws the text in one colour, clipped.
    pub fn draw(&self, b: &mut Pixels, s: &str, x: i32, y: i32, size: Size, colour: u8) {
        self.dots(s, x, y, size, &mut |x, y| {
            if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
                b[y as usize * WIDTH + x as usize] = colour;
            }
        });
    }
}

/// A short line of text, made in place with `write!`. What does not fit is left out.
#[derive(Clone, Copy)]
pub struct Line {
    bytes: [u8; 64],
    len: usize,
}
impl Line {
    pub const fn new() -> Self {
        Line { bytes: [0; 64], len: 0 }
    }
    pub fn str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}
impl Default for Line {
    fn default() -> Self {
        Self::new()
    }
}
impl core::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            let n = c.len_utf8();
            if self.len + n <= self.bytes.len() {
                c.encode_utf8(&mut self.bytes[self.len..]);
                self.len += n;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_have_their_accents() {
        let mut l = Box::new(Letters::blank());
        l.load();
        let count = |s: &str| {
            let mut n = 0;
            l.dots(s, 0, 0, Size::Bold, &mut |_, _| n += 1);
            n
        };
        assert_eq!(count(" "), 0);
        assert!(count("é") > count("e") && count("e") > 10);
        assert_eq!(count("ee"), 2 * count("e"));
    }
}
