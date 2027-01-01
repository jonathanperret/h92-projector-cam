//! The buttons' symbols as the camera has them, each cut out of a round disc. Four levels a pixel, two sizes.
//!
//! In a line of text a button is one character, its marker: `"✓ start   ▣ ▷ turn"`. [`layout`] splits such a line into
//! runs of text and buttons, and [`width`] measures it.
use crate::icons_data::{LARGE, SMALL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The button for up, left, top: it has a projection screen on it
    Projector,
    /// The button for left, right, top: it has a camera on it
    Shutter,
    /// The button for down, left, middle: a triangle to the left
    Left,
    /// The button for right, right, middle: a triangle to the right
    Right,
    Ok,
    Power,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSize {
    /// 15 x 15: in a line of 6x10 or 7x13 letters. Lines with icons want to be 16 pixels apart.
    Small,
    /// 21 x 21: with 10x20 letters, or by itself.
    Large,
}

impl IconSize {
    pub const fn side(self) -> i32 {
        match self {
            IconSize::Small => 15,
            IconSize::Large => 21,
        }
    }
    /// The room an icon takes in a line: itself and a pixel, so that two in a row stay apart.
    pub const fn advance(self) -> i32 {
        self.side() + 1
    }
}

/// The place of the whole disc in the tables, after the icons.
const DISC: usize = Icon::ALL.len();

impl Icon {
    pub const ALL: [Icon; 6] = [
        Icon::Projector,
        Icon::Shutter,
        Icon::Left,
        Icon::Right,
        Icon::Ok,
        Icon::Power,
    ];

    /// The character that stands for this button in a line of text.
    pub const fn marker(self) -> char {
        match self {
            Icon::Projector => '⏏',
            Icon::Shutter => '▣',
            Icon::Left => '◁',
            Icon::Right => '▷',
            Icon::Ok => '✓',
            Icon::Power => '⏻',
        }
    }

    pub fn from_marker(c: char) -> Option<Icon> {
        Icon::ALL.into_iter().find(|i| i.marker() == c)
    }

    /// Calls `pixel(x, y, cover, light)` for every pixel of the disc whose top left is at (x, y). `cover` (1 to 3) is
    /// how much of the pixel the disc takes; of those thirds `light` (0 to `cover`) are the disc's colour and the rest
    /// the symbol's.
    pub fn pixels(self, size: IconSize, x: i32, y: i32, mut pixel: impl FnMut(i32, i32, u8, u8)) {
        let row = |which: usize, y: usize| match size {
            IconSize::Small => SMALL[which][y] as u64,
            IconSize::Large => LARGE[which][y],
        };
        for j in 0..size.side() {
            let (mut cover, mut light) = (row(DISC, j as usize), row(self as usize, j as usize));
            let mut i = 0;
            while cover != 0 {
                if cover & 3 != 0 {
                    pixel(x + i, y + j, (cover & 3) as u8, (light & 3) as u8);
                }
                cover >>= 2;
                light >>= 2;
                i += 1;
            }
        }
    }
}

/// The top of an icon centred on a line of letters `height` pixels high whose top is `text_top`.
pub const fn top(text_top: i32, height: i32, size: IconSize) -> i32 {
    text_top + (height - size.side()).div_euclid(2)
}

/// A part of a line: letters starting at x, or a button's icon whose left edge is x.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str, i32),
    Button(Icon, i32),
}

/// Splits `s`, set from `x` in letters `advance` pixels apart, into its pieces, left to right. Returns where the line
/// ends.
pub fn layout<'a>(s: &'a str, mut x: i32, advance: i32, size: IconSize, mut piece: impl FnMut(Piece<'a>)) -> i32 {
    let (mut start, mut letters) = (0, 0);
    for (at, c) in s.char_indices() {
        match Icon::from_marker(c) {
            Some(icon) => {
                if at > start {
                    piece(Piece::Text(&s[start..at], x));
                    x += letters * advance;
                }
                piece(Piece::Button(icon, x));
                x += size.advance();
                (start, letters) = (at + c.len_utf8(), 0);
            }
            None => letters += 1,
        }
    }
    if s.len() > start {
        piece(Piece::Text(&s[start..], x));
        x += letters * advance;
    }
    x
}

/// The width of such a line.
pub fn width(s: &str, advance: i32, size: IconSize) -> i32 {
    layout(s, 0, advance, size, |_| {})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_with_buttons() {
        let mut pieces = Vec::new();
        let end = layout("✓ go ◁▷", 10, 7, IconSize::Small, |p| pieces.push(p));
        let expected = [
            Piece::Button(Icon::Ok, 10),
            Piece::Text(" go ", 26),
            Piece::Button(Icon::Left, 54),
            Piece::Button(Icon::Right, 70),
        ];
        assert_eq!((pieces.as_slice(), end), (&expected[..], 86));
        assert_eq!(width("✓ go ◁▷", 7, IconSize::Small), 76);
    }
    #[test]
    fn symbols_stay_inside_their_disc() {
        for icon in Icon::ALL {
            for size in [IconSize::Small, IconSize::Large] {
                let mut dark = 0;
                icon.pixels(size, 0, 0, |_, _, cover, light| {
                    assert!(light <= cover);
                    dark += (cover == 3 && light == 0) as u32;
                });
                assert!(dark > 5, "{icon:?}");
            }
        }
    }
}
