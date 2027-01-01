//! What is kept beside the game: the ground's tiles, the letters, and the player's pictures, small, for the roofs.
use crate::palette::{BLACK, CUBE, ICON_INKS, ICON_SHADES, RUG3, cube};
use crate::tiles::{Tile, Tiles, paint_all};
use crate::town::tile;
use games_kit::icons::{self, Icon, IconSize, Piece};
use games_kit::letters::{Letters, Size};
use games_kit::{HEIGHT, Pixels, WIDTH};

/// A picture for a roof, palette indices.
pub const SMALL_W: usize = 48;
pub const SMALL_H: usize = 36;
/// Pictures that can hang in the town at a time.
pub const HUNG: usize = 4;
/// The slot of the portrait, after those.
pub const PORTRAIT: usize = HUNG;

/// A button's icon: a disc in the letters' colour with a black symbol. Smoothed on a card, for the colours that have
/// their shades.
fn button(b: &mut Pixels, icon: Icon, x: i32, y: i32, ink: u8) {
    let shades = ICON_INKS
        .iter()
        .position(|&c| c == ink)
        .map(|i| ICON_SHADES + 4 * i as u8);
    icon.pixels(IconSize::Small, x, y, |x, y, cover, light| {
        if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
            let p = &mut b[y as usize * WIDTH + x as usize];
            *p = match (shades, cover, light) {
                (_, 3, 3) => ink,
                (_, 3, 0) => BLACK,
                // the edges of the symbol
                (Some(first), 3, _) => first + 1 + light,
                // the edge of the disc
                (Some(first), _, _) if *p == RUG3 => first + cover - 1,
                (_, 2.., 2..) => ink,
                (_, 2.., _) => BLACK,
                _ => *p,
            };
        }
    });
}

pub struct Album {
    letters: Letters,
    pub(crate) tiles: Tiles,
    pub small: [[u8; SMALL_W * SMALL_H]; HUNG + 1],
    /// Pictures hung since the start; the last four are to be seen.
    pub hung: usize,
    pub portrait: bool,
}

impl Album {
    pub const fn new() -> Self {
        Album {
            letters: Letters::blank(),
            tiles: [const { Tile([0; 1028]) }; tile::COUNT],
            small: [[0; SMALL_W * SMALL_H]; HUNG + 1],
            hung: 0,
            portrait: false,
        }
    }
    /// Empty, with its letters. To be called before anything else: its memory may hold anything.
    pub fn open(&mut self) {
        self.letters.load();
        (self.hung, self.portrait) = (0, false);
        paint_all(&mut self.tiles);
    }
    /// Latin 1 text, 7 x 13 or 10 x 20.
    /// A button's marker (`icons`) is drawn as the button's icon.
    pub fn text(&self, b: &mut Pixels, s: &str, x: i32, y: i32, big: bool, colour: u8) {
        let size = if big { Size::Big } else { Size::Bold };
        icons::layout(s, x, size.advance(), IconSize::Small, |piece| match piece {
            Piece::Text(run, x) => self.letters.draw(b, run, x, y, size, colour),
            // no shadow under an icon: it would muddy its edge
            Piece::Button(_, _) if colour == BLACK => {}
            Piece::Button(icon, x) => button(b, icon, x, icons::top(y, size.height(), IconSize::Small), colour),
        });
    }
    /// How many pictures are to be seen in the town.
    pub fn seen(&self) -> usize {
        self.hung.min(HUNG)
    }
    /// Keeps a picture in a slot. `at` gives its colours, red, green and blue up to 255, for a place in 144 x 108.
    pub fn keep(&mut self, slot: usize, at: impl Fn(usize, usize) -> [i32; 3]) {
        const W: usize = 3 * SMALL_W;
        const H: usize = 3 * SMALL_H;
        let bright = |[r, g, b]: [i32; 3]| (77 * r + 150 * g + 29 * b) >> 8;
        // the contrast: the darkest and the brightest 2 % are let go
        let mut count = [0u32; 256];
        for y in 0..H {
            for x in 0..W {
                count[bright(at(x, y)).clamp(0, 255) as usize] += 1;
            }
        }
        let cut = (W * H / 50) as u32;
        let find = |back: bool| {
            let mut n = 0;
            for i in 0..256 {
                let v = if back { 255 - i } else { i };
                n += count[v];
                if n > cut {
                    return v as i32;
                }
            }
            0
        };
        let (low, high) = (find(false), find(true));
        // no more than three times the contrast: a dark room stays one
        let gain = (255 << 8) / (high - low).max(85);
        let clear = |v: i32| (((v - low) * gain) >> 8).clamp(0, 255);
        const DITHER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        for y in 0..SMALL_H {
            for x in 0..SMALL_W {
                // the brightness is made clearer, the colour stays
                let (mut l, mut sum) = (0, [0; 3]);
                for r in 0..3 {
                    for c in 0..3 {
                        let rgb = at(3 * x + c, 3 * y + r);
                        l += clear(bright(rgb)) - bright(rgb);
                        sum.iter_mut().zip(rgb).for_each(|(s, v)| *s += v);
                    }
                }
                let more = l / 9 + DITHER[(y & 3) * 4 + (x & 3)] * 3 - 22;
                self.small[slot][y * SMALL_W + x] = CUBE + cube(sum.map(|s| s / 9 + more));
            }
        }
    }
    /// Draws a small picture into the rectangle, cut off at row `bottom`.
    #[allow(clippy::too_many_arguments)] // plain numbers, one call a line
    pub fn show(&self, b: &mut Pixels, slot: usize, l: i32, t: i32, r: i32, u: i32, bottom: i32) {
        if r - l < 8 || u - t < 6 {
            return;
        }
        let (dx, dy) = (((SMALL_W as i32) << 16) / (r - l), ((SMALL_H as i32) << 16) / (u - t));
        let (x0, x1) = (l.max(0), r.min(WIDTH as i32));
        for y in t.max(0)..u.min(bottom) {
            let row = &self.small[slot][(((y - t) * dy) >> 16) as usize * SMALL_W..][..SMALL_W];
            let mut fx = (x0 - l) * dx;
            for x in x0..x1 {
                b[y as usize * WIDTH + x as usize] = row[((fx >> 16) as usize).min(SMALL_W - 1)];
                fx += dx;
            }
        }
    }
}
impl Default for Album {
    fn default() -> Self {
        Self::new()
    }
}
