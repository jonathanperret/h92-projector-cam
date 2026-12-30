//! Drawing with smooth edges on a [`Frame`]: rounded shapes, letters, pictures.
use crate::art::{self, Picture};
use alloc::string::String;
use h92::program::Icon;
use h92::screen::{Frame, HEIGHT, WIDTH};

pub const W: i32 = WIDTH as i32;
pub const H: i32 = HEIGHT as i32;

/// RGB565
pub type Colour = u16;
pub const fn rgb(r: u8, g: u8, b: u8) -> Colour {
    (r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3
}
/// `over` on `under`; `cover` from 0, nothing, to 16, all of it.
#[inline(always)]
pub const fn mix(under: Colour, over: Colour, cover: u32) -> Colour {
    // Green apart from red and blue, so that nothing runs into its neighbour
    const G: u32 = 0x07E0;
    const RB: u32 = 0xF81F;
    let (u, o) = (under as u32, over as u32);
    let g = ((u & G) * (16 - cover) + (o & G) * cover) >> 4 & G;
    let rb = ((u & RB) * (16 - cover) + (o & RB) * cover) >> 4 & RB;
    (g | rb) as u16
}

/// One letter: its place in the font's bits, its size, where it starts, and the way to the next.
pub struct Glyph {
    pub code: u16,
    pub at: u16,
    pub w: u8,
    pub h: u8,
    pub x: i8,
    pub y: i8,
    pub advance: u8,
}
/// The glyphs are in the order of their codes; 4 bits a pixel, rows of whole bytes.
pub struct Font {
    pub height: i32,
    pub glyphs: &'static [Glyph],
    pub bits: &'static [u8],
}
impl Font {
    pub fn has(&self, c: char) -> bool {
        self.find(c).is_some()
    }
    fn find(&self, c: char) -> Option<&'static Glyph> {
        let i = self.glyphs.binary_search_by_key(&(c as u32), |g| g.code as u32);
        i.ok().map(|i| &self.glyphs[i])
    }
    /// A letter that the font lacks is a question mark.
    fn glyph(&self, c: char) -> &'static Glyph {
        self.find(c).or(self.find('?')).unwrap_or(&self.glyphs[0])
    }
    pub fn width(&self, text: &str) -> i32 {
        text.chars().map(|c| self.glyph(c).advance as i32).sum()
    }
    /// The text, or as much of it as fits, with three points.
    pub fn fitted(&self, text: &str, width: i32) -> String {
        if self.width(text) <= width {
            return text.into();
        }
        const POINTS: char = '…';
        let mut left = width - self.glyph(POINTS).advance as i32;
        let fits = |c: &char| {
            left -= self.glyph(*c).advance as i32;
            left >= 0
        };
        text.chars().take_while(fits).chain([POINTS]).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }
    /// Larger by `n` on each side.
    pub const fn grown(self, n: i32) -> Area {
        Area::new(self.x - n, self.y - n, self.w + 2 * n, self.h + 2 * n)
    }
    pub const fn middle(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

pub struct Canvas<'a>(pub &'a mut Frame);

impl Canvas<'_> {
    pub fn clear(&mut self, colour: Colour) {
        self.0.fill(colour)
    }
    #[inline(always)]
    fn blend(&mut self, x: i32, y: i32, colour: Colour, cover: u32) {
        if let Some(i) = Frame::index(x, y) {
            let p = &mut self.0 .0[i];
            *p = mix(*p, colour, cover);
        }
    }
    /// Column `x` from `from` to before `to`.
    fn column(&mut self, x: i32, from: i32, to: i32, colour: Colour) {
        let (from, to) = (from.max(0), to.min(H));
        if from < to && (0..W).contains(&x) {
            // The pixels go up the columns
            if let (Some(last), Some(first)) = (Frame::index(x, from), Frame::index(x, to - 1)) {
                self.0 .0[first..=last].fill(colour);
            }
        }
    }
    pub fn fill(&mut self, a: Area, colour: Colour) {
        for x in a.x..a.x + a.w {
            self.column(x, a.y, a.y + a.h, colour);
        }
    }
    /// Darkens what is there, so that words on it can be read.
    pub fn shade(&mut self, a: Area) {
        for x in a.x.max(0)..(a.x + a.w).min(W) {
            for y in a.y.max(0)..(a.y + a.h).min(H) {
                if let Some(i) = Frame::index(x, y) {
                    let p = &mut self.0 .0[i];
                    // A quarter of each colour
                    *p = *p >> 2 & 0x39E7;
                }
            }
        }
    }
    /// A rectangle with round corners.
    pub fn round(&mut self, a: Area, radius: i32, colour: Colour) {
        let r = radius.min(a.w / 2).min(a.h / 2).max(0);
        for i in 0..a.w {
            // How far this column is inside the round part, from either side
            let inside = i.min(a.w - 1 - i);
            let x = a.x + i;
            if inside >= r {
                self.column(x, a.y, a.y + a.h, colour);
                continue;
            }
            self.column(x, a.y + r, a.y + a.h - r, colour);
            for j in 0..r {
                let cover = corner(r, inside, j);
                self.blend(x, a.y + j, colour, cover);
                self.blend(x, a.y + a.h - 1 - j, colour, cover);
            }
        }
    }
    /// Pixels of 4 bits, in rows of whole bytes.
    fn stamp(&mut self, bits: &[u8], a: Area, colour: Colour) {
        let row = (a.w as usize).div_ceil(2);
        for x in 0..a.w {
            for y in 0..a.h {
                let v = bits[y as usize * row + x as usize / 2] >> (4 * (x & 1)) & 15;
                if v != 0 {
                    self.blend(a.x + x, a.y + y, colour, (v + (v >> 3)) as u32);
                }
            }
        }
    }
    /// Text from (x, y), the top left of its line. Gives the place after it.
    pub fn text(&mut self, font: &Font, x: i32, y: i32, text: &str, colour: Colour) -> i32 {
        let mut at = x;
        for c in text.chars() {
            let g = font.glyph(c);
            let place = Area::new(at + g.x as i32, y + g.y as i32, g.w as i32, g.h as i32);
            self.stamp(&font.bits[g.at as usize..], place, colour);
            at += g.advance as i32;
        }
        at
    }
    /// Text with its middle at (x, y).
    pub fn centred(&mut self, font: &Font, x: i32, y: i32, text: &str, colour: Colour) {
        self.text(font, x - font.width(text) / 2, y - font.height / 2, text, colour);
    }
    /// Text that ends at x, its middle at y.
    pub fn ending(&mut self, font: &Font, x: i32, y: i32, text: &str, colour: Colour) {
        self.text(font, x - font.width(text), y - font.height / 2, text, colour);
    }
    /// An app's icon with its middle at (x, y), made to be `side` pixels wide.
    pub fn icon(&mut self, icon: &Icon, side: i32, x: i32, y: i32) {
        let from = icon.side as i32;
        for i in 0..side {
            for j in 0..side {
                let p = icon.pixels[(j * from / side * from + i * from / side) as usize];
                if p != Icon::CLEAR {
                    self.blend(x - side / 2 + i, y - side / 2 + j, p, 16);
                }
            }
        }
    }
    /// A picture with its middle at (x, y).
    pub fn picture(&mut self, p: Picture, size: PictureSize, x: i32, y: i32, colour: Colour) {
        let (all, side) = match size {
            PictureSize::Small => (art::PICTURES_18, 18),
            PictureSize::Middle => (art::PICTURES_26, 26),
            PictureSize::Large => (art::PICTURES_48, 48),
        };
        let bytes = side * side / 2;
        let place = Area::new(x - side as i32 / 2, y - side as i32 / 2, side as i32, side as i32);
        self.stamp(&all[p as usize * bytes..][..bytes], place, colour);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureSize {
    /// 18 pixels
    Small,
    /// 26
    Middle,
    /// 48
    Large,
}

/// How much of the pixel (i, j) of a corner of radius `r` is inside, in sixteenths: 4 x 4 points of it are tried.
fn corner(r: i32, i: i32, j: i32) -> u32 {
    let inside = |k: i32, at: i32| {
        // In eighths of a pixel
        let d = 8 * r - (8 * k + 2 * at + 1);
        d * d
    };
    let mut n = 0;
    for a in 0..4 {
        for b in 0..4 {
            n += (inside(i, a) + inside(j, b) <= 64 * r * r) as u32;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixing() {
        let (a, b) = (rgb(255, 0, 255), rgb(0, 255, 0));
        assert_eq!((mix(a, b, 0), mix(a, b, 16)), (a, b));
        assert_eq!(mix(0, 0xFFFF, 8), rgb(127, 127, 127));
    }
    #[test]
    fn long_texts_are_cut() {
        assert_eq!(art::TEXT.fitted("Snake", 200), "Snake");
        let cut = art::TEXT.fitted("A name that is much too long for it", 100);
        assert!(
            cut.ends_with('…') && (60..=100).contains(&art::TEXT.width(&cut)),
            "{cut}"
        );
    }
    #[test]
    fn corners() {
        assert_eq!((corner(10, 0, 0), corner(10, 9, 9)), (0, 16));
        assert_eq!(corner(10, 2, 5), corner(10, 5, 2));
    }
    #[test]
    fn nothing_outside_the_picture() {
        let mut f = alloc::boxed::Box::new(Frame([0; WIDTH * HEIGHT]));
        let mut c = Canvas(&mut f);
        c.round(Area::new(-20, -20, 400, 300), 30, 0xFFFF);
        c.text(&art::BIG, 300, 230, "WWW", 1);
        assert_eq!(f.get(160, 120), Some(0xFFFF));
    }
}
